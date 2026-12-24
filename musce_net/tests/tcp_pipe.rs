//! Ground truth for the dumb pipe: a real TCP client in, a rendered line out.

use std::time::Duration;

use musce_net::{Network, NetworkConfig, TcpListenerConfig, start};
use musce_proto::{
    ClientMsg, ConnectionId, EventKind, Incoming, Input, Outgoing, TransportKind,
    TransportProtection,
};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::timeout;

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

async fn connect_with_one_slot() -> (
    Network,
    TcpStream,
    ConnectionId,
    mpsc::Receiver<Incoming>,
    mpsc::Sender<Outgoing>,
) {
    let (inbox_tx, mut inbox_rx) = mpsc::channel(1);
    let (outbox_tx, outbox_rx) = mpsc::channel(2);
    let tcp = TcpListenerConfig::new("127.0.0.1:0".parse().unwrap());
    let mut config = NetworkConfig::new(Some(tcp), None);
    config.limits.outbound_capacity = 1;
    let network = start(config, inbox_tx, outbox_rx).await.unwrap();
    let client = TcpStream::connect(network.bound().tcp.unwrap())
        .await
        .unwrap();
    let connected = timeout(Duration::from_secs(2), inbox_rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(connected.input, Input::Connected { .. }));
    (network, client, connected.connection, inbox_rx, outbox_tx)
}

#[tokio::test]
async fn full_inbox_preserves_command_order_while_replies_flow() {
    let (_network, mut client, id, mut inbox, outbox) = connect_with_one_slot().await;
    timeout(Duration::from_secs(2), async {
        client.write_all(b"look\nwait\n").await.unwrap();
        while inbox.is_empty() {
            tokio::task::yield_now().await;
        }

        let mut reader = BufReader::new(client);
        for text in ["one", "two", "three"] {
            outbox
                .send(Outgoing::event(id, EventKind::Feedback, text))
                .await
                .unwrap();
            let mut line = String::new();
            reader.read_line(&mut line).await.unwrap();
            assert_eq!(line, format!("{text}\r\n"));
        }

        drop(reader);
        for expected in ["look", "wait"] {
            let command = inbox.recv().await.unwrap();
            assert_eq!(command.connection, id);
            assert!(
                matches!(command.input, Input::Client(ClientMsg::Line { line }) if line == expected)
            );
        }
        assert!(matches!(
            inbox.recv().await.unwrap().input,
            Input::Disconnected
        ));
    })
    .await
    .expect("replies and commands within 2s");
}

#[tokio::test]
async fn late_tcp_input_after_sim_exit_preserves_final_reply() {
    let (network, mut client, id, inbox, outbox) = connect_with_one_slot().await;
    drop(inbox);
    client.write_all(b"look\n").await.unwrap();
    assert!(
        timeout(Duration::from_millis(50), client.read_u8())
            .await
            .is_err(),
        "early TCP close"
    );

    outbox
        .send(Outgoing::event(id, EventKind::Feedback, "saved"))
        .await
        .unwrap();
    network.shutdown().await.unwrap();
    let mut reply = String::new();
    client.read_to_string(&mut reply).await.unwrap();
    assert_eq!(reply, "saved\r\n");
}

#[tokio::test]
async fn close_drains_reply_before_eof_and_disconnect() {
    let (_network, mut client, id, mut inbox, outbox) = connect_with_one_slot().await;

    outbox
        .try_send(Outgoing::event(id, EventKind::Feedback, "bye"))
        .unwrap();
    outbox.try_send(Outgoing::close(id)).unwrap();

    let mut reply = String::new();
    timeout(Duration::from_secs(2), client.read_to_string(&mut reply))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(reply, "bye\r\n");

    let disc = timeout(Duration::from_secs(2), inbox.recv())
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
