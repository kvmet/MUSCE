use futures_util::{SinkExt, StreamExt};
use musce_net::{NetworkConfig, TcpListenerConfig, WebSocketListenerConfig};
use musce_proto::{ClientMsg, EventKind, Incoming, Input, Outgoing};
use std::net::SocketAddr;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
async fn incoming(rx: &mut tokio::sync::mpsc::Receiver<Incoming>) -> Incoming {
    tokio::time::timeout(Duration::from_secs(2), rx.recv())
        .await
        .unwrap()
        .unwrap()
}
fn config(tcp: Option<SocketAddr>, websocket: Option<SocketAddr>) -> NetworkConfig {
    NetworkConfig::new(
        tcp.map(TcpListenerConfig::new),
        websocket.map(|addr| WebSocketListenerConfig::new(addr, vec![])),
    )
}

#[tokio::test]
async fn reject_oversized_mailboxes_before_binding() {
    let mut cfg = config(Some("127.0.0.1:0".parse().unwrap()), None);
    let (it, _ir) = tokio::sync::mpsc::channel(1);
    let (_ot, orr) = tokio::sync::mpsc::channel(1);
    cfg.limits.outbound_capacity = tokio::sync::Semaphore::MAX_PERMITS;
    let network = musce_net::start(cfg.clone(), it.clone(), orr)
        .await
        .unwrap();
    cfg.tcp.as_mut().unwrap().addr = network.bound().tcp.unwrap();
    cfg.limits.outbound_capacity += 1;
    let (_ot, orr) = tokio::sync::mpsc::channel(1);
    let error = musce_net::start(cfg, it, orr).await.err().unwrap();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
    network.shutdown().await.unwrap();
}

#[tokio::test]
async fn partial_tcp_line_survives_outbound_event() {
    let (it, mut ir) = tokio::sync::mpsc::channel(32);
    let (ot, orr) = tokio::sync::mpsc::channel(32);
    let network = musce_net::start(config(Some("127.0.0.1:0".parse().unwrap()), None), it, orr)
        .await
        .unwrap();
    let addr = network.bound().tcp.unwrap();
    let mut client = TcpStream::connect(addr).await.unwrap();
    let id = incoming(&mut ir).await.connection;
    client.write_all(b"say hel").await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    ot.send(Outgoing::event(id, EventKind::Narration, "tick"))
        .await
        .unwrap();
    let mut reader = BufReader::new(client);
    let mut event = String::new();
    reader.read_line(&mut event).await.unwrap();
    reader.get_mut().write_all(b"lo\n").await.unwrap();
    let got = incoming(&mut ir).await;
    assert!(
        matches!(got.input,Input::Client(ClientMsg::Line { line: ref s }) if s=="say hello"),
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
    let (it, _ir) = tokio::sync::mpsc::channel(32);
    let (_ot, orr) = tokio::sync::mpsc::channel(32);
    assert!(
        musce_net::start(config(Some(tcp), Some(ws)), it, orr)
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
    let (it, mut ir) = tokio::sync::mpsc::channel(32);
    let (ot, orr) = tokio::sync::mpsc::channel(32);
    let network = musce_net::start(config(Some("127.0.0.1:0".parse().unwrap()), None), it, orr)
        .await
        .unwrap();
    let addr = network.bound().tcp.unwrap();
    let client = TcpStream::connect(addr).await.unwrap();
    incoming(&mut ir).await;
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
    let (it, mut ir) = tokio::sync::mpsc::channel(32);
    let (ot, orr) = tokio::sync::mpsc::channel(32);
    let network = musce_net::start(config(None, Some("127.0.0.1:0".parse().unwrap())), it, orr)
        .await
        .unwrap();
    let addr = network.bound().ws.unwrap();
    let tcp = TcpStream::connect(addr).await.unwrap();
    let (mut client, _) = tokio_tungstenite::client_async(format!("ws://{addr}/"), tcp)
        .await
        .unwrap();
    let id = incoming(&mut ir).await.connection;
    ot.send(Outgoing::close(id)).await.unwrap();
    let got = tokio::time::timeout(Duration::from_secs(1), client.next())
        .await
        .unwrap();
    assert!(matches!(got, Some(Ok(Message::Close(_)))), "{got:?}");
    client.flush().await.unwrap();
    assert!(matches!(incoming(&mut ir).await.input, Input::Disconnected));
}
#[tokio::test]
async fn websocket_client_close_receives_close_frame() {
    let (it, mut ir) = tokio::sync::mpsc::channel(32);
    let (_ot, orr) = tokio::sync::mpsc::channel(32);
    let network = musce_net::start(config(None, Some("127.0.0.1:0".parse().unwrap())), it, orr)
        .await
        .unwrap();
    let addr = network.bound().ws.unwrap();
    let tcp = TcpStream::connect(addr).await.unwrap();
    let (mut client, _) = tokio_tungstenite::client_async(format!("ws://{addr}/"), tcp)
        .await
        .unwrap();
    incoming(&mut ir).await;
    client.send(Message::Close(None)).await.unwrap();
    let got = tokio::time::timeout(Duration::from_secs(1), client.next())
        .await
        .unwrap();
    assert!(matches!(got, Some(Ok(Message::Close(_)))), "{got:?}");
    client.flush().await.unwrap();
    assert!(matches!(incoming(&mut ir).await.input, Input::Disconnected));
}

#[tokio::test]
async fn shutdown_drains_output_and_releases_listeners_and_handshakes() {
    let (it, mut ir) = tokio::sync::mpsc::channel(32);
    let (ot, orr) = tokio::sync::mpsc::channel(32);
    let network = musce_net::start(
        config(
            Some("127.0.0.1:0".parse().unwrap()),
            Some("127.0.0.1:0".parse().unwrap()),
        ),
        it,
        orr,
    )
    .await
    .unwrap();
    let bound = network.bound();
    let client = TcpStream::connect(bound.tcp.unwrap()).await.unwrap();
    let id = incoming(&mut ir).await.connection;
    let mut handshake = TcpStream::connect(bound.ws.unwrap()).await.unwrap();
    handshake.write_all(b"GET / HTTP/1.1\r\n").await.unwrap();
    for text in ["first", "second", "last"] {
        ot.send(Outgoing::event(id, EventKind::Feedback, text))
            .await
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
    assert!(matches!(incoming(&mut ir).await.input, Input::Disconnected));
    assert!(ir.try_recv().is_err());
    assert!(TcpListener::bind(bound.tcp.unwrap()).await.is_ok());
    assert!(TcpListener::bind(bound.ws.unwrap()).await.is_ok());
    assert!(ot.send(Outgoing::close(id)).await.is_err());
}

#[tokio::test]
async fn dropping_network_aborts_live_connections() {
    let (it, mut ir) = tokio::sync::mpsc::channel(32);
    let (_ot, orr) = tokio::sync::mpsc::channel(32);
    let network = musce_net::start(config(Some("127.0.0.1:0".parse().unwrap()), None), it, orr)
        .await
        .unwrap();
    let addr = network.bound().tcp.unwrap();
    let client = TcpStream::connect(addr).await.unwrap();
    incoming(&mut ir).await;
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
async fn shutdown_times_out_with_a_held_outbox_permit() {
    let (it, mut ir) = tokio::sync::mpsc::channel(8);
    let (ot, orr) = tokio::sync::mpsc::channel(1);
    let network = musce_net::start(config(Some("127.0.0.1:0".parse().unwrap()), None), it, orr)
        .await
        .unwrap();
    let client = TcpStream::connect(network.bound().tcp.unwrap())
        .await
        .unwrap();
    incoming(&mut ir).await;
    let _permit = ot.reserve().await.unwrap();

    let error = tokio::time::timeout(Duration::from_secs(7), network.shutdown())
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(2), client.peek(&mut [0]))
            .await
            .unwrap()
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn shutdown_drains_a_reply_sent_with_an_outbox_permit() {
    let (it, mut ir) = tokio::sync::mpsc::channel(8);
    let (ot, orr) = tokio::sync::mpsc::channel(1);
    let network = musce_net::start(config(Some("127.0.0.1:0".parse().unwrap()), None), it, orr)
        .await
        .unwrap();
    let mut client = TcpStream::connect(network.bound().tcp.unwrap())
        .await
        .unwrap();
    let id = incoming(&mut ir).await.connection;
    let permit = ot.reserve().await.unwrap();

    tokio::time::timeout(Duration::from_secs(2), async {
        let (result, ()) = tokio::join!(network.shutdown(), async {
            ot.closed().await;
            permit.send(Outgoing::event(id, EventKind::Feedback, "last"));
        });
        result.unwrap();
        let mut output = String::new();
        client.read_to_string(&mut output).await.unwrap();
        assert_eq!(output, "last\r\n");
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn shutdown_bounds_an_unresponsive_websocket_close() {
    let (it, mut ir) = tokio::sync::mpsc::channel(32);
    let (_ot, orr) = tokio::sync::mpsc::channel(32);
    let network = musce_net::start(config(None, Some("127.0.0.1:0".parse().unwrap())), it, orr)
        .await
        .unwrap();
    let addr = network.bound().ws.unwrap();
    let tcp = TcpStream::connect(addr).await.unwrap();
    let (_client, _) = tokio_tungstenite::client_async(format!("ws://{addr}/"), tcp)
        .await
        .unwrap();
    incoming(&mut ir).await;
    let error = tokio::time::timeout(Duration::from_secs(7), network.shutdown())
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    assert!(TcpListener::bind(addr).await.is_ok());
}

#[tokio::test]
async fn incomplete_websocket_handshake_times_out_without_connecting() {
    let (it, mut ir) = tokio::sync::mpsc::channel(8);
    let (_ot, orr) = tokio::sync::mpsc::channel(8);
    let mut config = config(None, Some("127.0.0.1:0".parse().unwrap()));
    config.limits.handshake_timeout = Duration::from_millis(50);
    let network = musce_net::start(config, it, orr).await.unwrap();
    let client = TcpStream::connect(network.bound().ws.unwrap())
        .await
        .unwrap();
    let mut reader = BufReader::new(client);
    let mut line = String::new();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(1), reader.read_line(&mut line))
            .await
            .unwrap()
            .unwrap(),
        0
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(100), ir.recv())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn connection_limit_refuses_excess_sockets() {
    let (it, mut ir) = tokio::sync::mpsc::channel(8);
    let (_ot, orr) = tokio::sync::mpsc::channel(8);
    let mut config = config(Some("127.0.0.1:0".parse().unwrap()), None);
    config.limits.max_connections = 1;
    let network = musce_net::start(config, it, orr).await.unwrap();
    let addr = network.bound().tcp.unwrap();
    let _first = TcpStream::connect(addr).await.unwrap();
    assert!(matches!(
        incoming(&mut ir).await.input,
        Input::Connected { .. }
    ));

    let second = TcpStream::connect(addr).await.unwrap();
    let mut reader = BufReader::new(second);
    let mut line = String::new();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(1), reader.read_line(&mut line))
            .await
            .unwrap()
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn handshake_limit_refuses_excess_pending_upgrades() {
    let (it, mut ir) = tokio::sync::mpsc::channel(8);
    let (_ot, orr) = tokio::sync::mpsc::channel(8);
    let mut config = config(None, Some("127.0.0.1:0".parse().unwrap()));
    config.limits.max_pending_handshakes = 1;
    let network = musce_net::start(config, it, orr).await.unwrap();
    let addr = network.bound().ws.unwrap();

    let mut first = TcpStream::connect(addr).await.unwrap();
    first.write_all(b"GET / HTTP/1.1\r\n").await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;

    let second = TcpStream::connect(addr).await.unwrap();
    let mut reader = BufReader::new(second);
    let mut line = String::new();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(1), reader.read_line(&mut line))
            .await
            .unwrap()
            .unwrap(),
        0
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(100), ir.recv())
            .await
            .is_err()
    );
}
