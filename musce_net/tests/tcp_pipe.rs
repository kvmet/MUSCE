//! Ground truth for the dumb pipe: a real TCP client in, a rendered line out.

use std::time::Duration;

use musce_net::{NetworkConfig, TcpListenerConfig, start};
use musce_proto::{
    ClientMsg, EventKind, Incoming, Input, Outgoing, TransportKind, TransportProtection,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

/// A line sent by a client surfaces as `Connected` then `Line`, and an event
/// addressed to that connection is rendered back to the same client.
#[tokio::test]
async fn line_in_event_out() {
    let (inbox_tx, mut inbox_rx) = tokio::sync::mpsc::channel::<Incoming>(32);
    let (outbox_tx, outbox_rx) = tokio::sync::mpsc::channel::<Outgoing>(32);

    let network = start(
        NetworkConfig::new(
            Some(TcpListenerConfig::new("127.0.0.1:0".parse().unwrap())),
            None,
        ),
        inbox_tx,
        outbox_rx,
    )
    .await
    .unwrap();
    let addr = network.bound().tcp.unwrap();

    let mut client = TcpStream::connect(addr).await.unwrap();
    client.write_all(b"hello\n").await.unwrap();

    let first = tokio::time::timeout(Duration::from_secs(2), inbox_rx.recv())
        .await
        .unwrap()
        .unwrap();
    let Input::Connected { security, caps } = first.input else {
        panic!("expected connected input");
    };
    assert!(!caps.structured_output);
    assert_eq!(security.transport, TransportKind::RawTcp);
    assert_eq!(security.protection, TransportProtection::Plaintext);
    assert!(security.is_loopback());
    let id = first.connection;

    let second = tokio::time::timeout(Duration::from_secs(2), inbox_rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(second.connection, id);
    assert!(matches!(second.input, Input::Client(ClientMsg::Line { line: ref s }) if s == "hello"));

    // Event out -> rendered line at the client.
    outbox_tx
        .send(Outgoing::event(id, EventKind::Feedback, "hi there"))
        .await
        .unwrap();

    let mut reader = BufReader::new(client);
    let mut line = String::new();
    tokio::time::timeout(Duration::from_secs(2), reader.read_line(&mut line))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(line, "hi there\r\n");
}

/// `Output::Close` drops the connection: the client sees EOF and the sim hears
/// `Disconnected`.
#[tokio::test]
async fn close_drops_connection() {
    let (inbox_tx, mut inbox_rx) = tokio::sync::mpsc::channel::<Incoming>(32);
    let (outbox_tx, outbox_rx) = tokio::sync::mpsc::channel::<Outgoing>(32);

    let network = start(
        NetworkConfig::new(
            Some(TcpListenerConfig::new("127.0.0.1:0".parse().unwrap())),
            None,
        ),
        inbox_tx,
        outbox_rx,
    )
    .await
    .unwrap();
    let addr = network.bound().tcp.unwrap();

    let client = TcpStream::connect(addr).await.unwrap();

    let connected = tokio::time::timeout(Duration::from_secs(2), inbox_rx.recv())
        .await
        .unwrap()
        .unwrap();
    let id = connected.connection;

    outbox_tx.send(Outgoing::close(id)).await.unwrap();

    // Client hits EOF.
    let mut reader = BufReader::new(client);
    let mut line = String::new();
    let n = tokio::time::timeout(Duration::from_secs(2), reader.read_line(&mut line))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(n, 0);

    let disc = tokio::time::timeout(Duration::from_secs(2), inbox_rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(disc.connection, id);
    assert!(matches!(disc.input, Input::Disconnected));
}

#[tokio::test]
async fn oversized_tcp_line_closes_the_connection() {
    let (inbox_tx, mut inbox_rx) = tokio::sync::mpsc::channel::<Incoming>(8);
    let (_outbox_tx, outbox_rx) = tokio::sync::mpsc::channel::<Outgoing>(8);
    let mut tcp = TcpListenerConfig::new("127.0.0.1:0".parse().unwrap());
    tcp.max_line_bytes = 4;
    let network = start(NetworkConfig::new(Some(tcp), None), inbox_tx, outbox_rx)
        .await
        .unwrap();
    let mut client = TcpStream::connect(network.bound().tcp.unwrap())
        .await
        .unwrap();
    let connected = tokio::time::timeout(Duration::from_secs(2), inbox_rx.recv())
        .await
        .unwrap()
        .unwrap();
    client.write_all(b"12345\n").await.unwrap();
    let disconnected = tokio::time::timeout(Duration::from_secs(2), inbox_rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(disconnected.connection, connected.connection);
    assert!(matches!(disconnected.input, Input::Disconnected));
}

#[tokio::test]
async fn tcp_line_limit_counts_content_not_crlf() {
    let (inbox_tx, mut inbox_rx) = tokio::sync::mpsc::channel::<Incoming>(8);
    let (_outbox_tx, outbox_rx) = tokio::sync::mpsc::channel::<Outgoing>(8);
    let mut tcp = TcpListenerConfig::new("127.0.0.1:0".parse().unwrap());
    tcp.max_line_bytes = 4;
    let network = start(NetworkConfig::new(Some(tcp), None), inbox_tx, outbox_rx)
        .await
        .unwrap();
    let mut client = TcpStream::connect(network.bound().tcp.unwrap())
        .await
        .unwrap();
    let connected = tokio::time::timeout(Duration::from_secs(2), inbox_rx.recv())
        .await
        .unwrap()
        .unwrap();
    client.write_all(b"1234\r\n").await.unwrap();
    let line = tokio::time::timeout(Duration::from_secs(2), inbox_rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(line.connection, connected.connection);
    assert!(
        matches!(line.input, Input::Client(ClientMsg::Line { line: value }) if value == "1234")
    );
}
