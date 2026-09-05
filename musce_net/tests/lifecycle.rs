use futures_util::{SinkExt, StreamExt};
use musce_proto::{Command, Delivery, EventKind, Input, Outgoing};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
async fn cmd(rx: &crossbeam_channel::Receiver<Command>) -> Command {
    let rx = rx.clone();
    tokio::task::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(2)).unwrap())
        .await
        .unwrap()
}
#[tokio::test]
async fn partial_tcp_line_survives_outbound_event() {
    let (it, ir) = crossbeam_channel::unbounded();
    let (ot, orr) = tokio::sync::mpsc::unbounded_channel();
    let network = musce_net::start(Some("127.0.0.1:0".parse().unwrap()), None, it, orr)
        .await
        .unwrap();
    let addr = network.bound().tcp.unwrap();
    let mut client = TcpStream::connect(addr).await.unwrap();
    let id = cmd(&ir).await.connection;
    client.write_all(b"say hel").await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    ot.send(Outgoing::Event(Delivery::new(
        id,
        EventKind::Narration,
        "tick",
    )))
    .unwrap();
    let mut reader = BufReader::new(client);
    let mut event = String::new();
    reader.read_line(&mut event).await.unwrap();
    reader.get_mut().write_all(b"lo\n").await.unwrap();
    let got = cmd(&ir).await;
    assert!(
        matches!(got.input,Input::Line(ref s) if s=="say hello"),
        "{got:?}"
    );
}
#[tokio::test]
async fn failed_start_releases_prior_listener() {
    let reservation = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let tcp = reservation.local_addr().unwrap();
    drop(reservation);
    let occupied = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ws = occupied.local_addr().unwrap();
    let (it, _ir) = crossbeam_channel::unbounded();
    let (_ot, orr) = tokio::sync::mpsc::unbounded_channel();
    assert!(
        musce_net::start(Some(tcp), Some(ws), it, orr)
            .await
            .is_err()
    );
    assert!(
        TcpListener::bind(tcp).await.is_ok(),
        "TCP listener leaked after WS bind failure"
    );
}
#[tokio::test]
async fn closing_outbox_closes_live_socket() {
    let (it, ir) = crossbeam_channel::unbounded();
    let (ot, orr) = tokio::sync::mpsc::unbounded_channel();
    let network = musce_net::start(Some("127.0.0.1:0".parse().unwrap()), None, it, orr)
        .await
        .unwrap();
    let addr = network.bound().tcp.unwrap();
    let client = TcpStream::connect(addr).await.unwrap();
    cmd(&ir).await;
    drop(ot);
    let mut reader = BufReader::new(client);
    let mut line = String::new();
    assert!(
        matches!(
            tokio::time::timeout(Duration::from_millis(150), reader.read_line(&mut line)).await,
            Ok(Ok(0))
        ),
        "socket survives sim outbox closure"
    );
}
#[tokio::test]
async fn websocket_server_close_sends_close_frame() {
    let (it, ir) = crossbeam_channel::unbounded();
    let (ot, orr) = tokio::sync::mpsc::unbounded_channel();
    let network = musce_net::start(None, Some("127.0.0.1:0".parse().unwrap()), it, orr)
        .await
        .unwrap();
    let addr = network.bound().ws.unwrap();
    let tcp = TcpStream::connect(addr).await.unwrap();
    let (mut client, _) = tokio_tungstenite::client_async(format!("ws://{addr}/"), tcp)
        .await
        .unwrap();
    let id = cmd(&ir).await.connection;
    ot.send(Outgoing::Close(id)).unwrap();
    let got = tokio::time::timeout(Duration::from_secs(1), client.next())
        .await
        .unwrap();
    assert!(matches!(got, Some(Ok(Message::Close(_)))), "{got:?}");
    client.flush().await.unwrap();
    assert!(matches!(cmd(&ir).await.input, Input::Disconnected));
}
#[tokio::test]
async fn websocket_client_close_receives_close_frame() {
    let (it, ir) = crossbeam_channel::unbounded();
    let (_ot, orr) = tokio::sync::mpsc::unbounded_channel();
    let network = musce_net::start(None, Some("127.0.0.1:0".parse().unwrap()), it, orr)
        .await
        .unwrap();
    let addr = network.bound().ws.unwrap();
    let tcp = TcpStream::connect(addr).await.unwrap();
    let (mut client, _) = tokio_tungstenite::client_async(format!("ws://{addr}/"), tcp)
        .await
        .unwrap();
    cmd(&ir).await;
    client.send(Message::Close(None)).await.unwrap();
    let got = tokio::time::timeout(Duration::from_secs(1), client.next())
        .await
        .unwrap();
    assert!(matches!(got, Some(Ok(Message::Close(_)))), "{got:?}");
    client.flush().await.unwrap();
    assert!(matches!(cmd(&ir).await.input, Input::Disconnected));
}

#[tokio::test]
async fn shutdown_drains_output_and_releases_listeners_and_handshakes() {
    let (it, ir) = crossbeam_channel::unbounded();
    let (ot, orr) = tokio::sync::mpsc::unbounded_channel();
    let network = musce_net::start(
        Some("127.0.0.1:0".parse().unwrap()),
        Some("127.0.0.1:0".parse().unwrap()),
        it,
        orr,
    )
    .await
    .unwrap();
    let bound = network.bound();
    let client = TcpStream::connect(bound.tcp.unwrap()).await.unwrap();
    let id = cmd(&ir).await.connection;
    let mut handshake = TcpStream::connect(bound.ws.unwrap()).await.unwrap();
    handshake.write_all(b"GET / HTTP/1.1\r\n").await.unwrap();
    for text in ["first", "second", "last"] {
        ot.send(Outgoing::Event(Delivery::new(
            id,
            EventKind::Feedback,
            text,
        )))
        .unwrap();
    }
    tokio::time::timeout(Duration::from_secs(2), network.shutdown())
        .await
        .unwrap()
        .unwrap();
    let mut reader = BufReader::new(client);
    let mut line = String::new();
    for expected in ["first\r\n", "second\r\n", "last\r\n"] {
        reader.read_line(&mut line).await.unwrap();
        assert_eq!(line, expected);
        line.clear();
    }
    assert_eq!(reader.read_line(&mut line).await.unwrap(), 0);
    assert!(matches!(cmd(&ir).await.input, Input::Disconnected));
    assert!(ir.try_recv().is_err());
    assert!(TcpListener::bind(bound.tcp.unwrap()).await.is_ok());
    assert!(TcpListener::bind(bound.ws.unwrap()).await.is_ok());
    assert!(ot.send(Outgoing::Close(id)).is_err());
}

#[tokio::test]
async fn dropping_network_aborts_live_connections() {
    let (it, ir) = crossbeam_channel::unbounded();
    let (_ot, orr) = tokio::sync::mpsc::unbounded_channel();
    let network = musce_net::start(Some("127.0.0.1:0".parse().unwrap()), None, it, orr)
        .await
        .unwrap();
    let addr = network.bound().tcp.unwrap();
    let client = TcpStream::connect(addr).await.unwrap();
    cmd(&ir).await;
    drop(network);
    let mut reader = BufReader::new(client);
    let mut line = String::new();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(2), reader.read_line(&mut line))
            .await
            .unwrap()
            .unwrap(),
        0
    );
    assert!(TcpListener::bind(addr).await.is_ok());
}

#[tokio::test]
async fn shutdown_bounds_an_unresponsive_websocket_close() {
    let (it, ir) = crossbeam_channel::unbounded();
    let (_ot, orr) = tokio::sync::mpsc::unbounded_channel();
    let network = musce_net::start(None, Some("127.0.0.1:0".parse().unwrap()), it, orr)
        .await
        .unwrap();
    let addr = network.bound().ws.unwrap();
    let tcp = TcpStream::connect(addr).await.unwrap();
    let (_client, _) = tokio_tungstenite::client_async(format!("ws://{addr}/"), tcp)
        .await
        .unwrap();
    cmd(&ir).await;
    let error = tokio::time::timeout(Duration::from_secs(7), network.shutdown())
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    assert!(TcpListener::bind(addr).await.is_ok());
}
