//! The WebSocket transport speaks the JSON envelope both ways: a client text
//! command (`{"t":"line",...}`), a lookup (`{"t":"lookup",...}`), and an
//! action (`{"t":"perform",...}`) arrive as typed `Input` on the sim inbox, and a sim
//! `ServerMsg` arrives as one `{"t":"event"|"snapshot",...}` frame. Connect
//! and disconnect ride the same
//! channel as `Input::Connected`/`Disconnected`. This exercises the real
//! `start` -> accept -> handshake -> serve -> codec path against a tungstenite
//! client, so it is the falsifying test for the wire contract end to end.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use musce_net::{NetworkConfig, WebSocketListenerConfig};
use musce_proto::{
    ClientMsg, EventKind, Incoming, Input, Lookup, Offer, OfferStatus, Outgoing, Perform,
    ServerMsg, TransportKind, TransportProtection, WireId,
};
use serde_json::Value;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::http::header::ORIGIN;

/// Pull the next incoming message off the bounded sim inbox with a test deadline.
async fn next_incoming(rx: &mut tokio::sync::mpsc::Receiver<Incoming>) -> Incoming {
    tokio::time::timeout(Duration::from_secs(2), rx.recv())
        .await
        .expect("a command within 2s")
        .expect("command channel remains open")
}

/// The next inbound text frame, parsed as JSON.
async fn next_json(
    client: &mut (impl StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin),
) -> Value {
    let msg = client.next().await.expect("a frame").expect("no ws error");
    serde_json::from_str(msg.into_text().unwrap().as_str()).expect("a JSON frame")
}

#[tokio::test]
async fn websocket_speaks_the_json_envelope_both_ways() {
    let (inbox_tx, mut inbox_rx) = tokio::sync::mpsc::channel::<Incoming>(32);
    let (event_tx, event_rx) = tokio::sync::mpsc::channel::<Outgoing>(32);

    let network = musce_net::start(
        NetworkConfig::new(
            None,
            Some(WebSocketListenerConfig::new(
                "127.0.0.1:0".parse().unwrap(),
                vec![],
            )),
        ),
        inbox_tx,
        event_rx,
    )
    .await
    .expect("start networking");
    let bound = network.bound();
    assert!(bound.tcp.is_none(), "no TCP transport was requested");
    let ws_addr = bound.ws.expect("a bound ws address");

    // Connect over an explicit TCP stream: `client_async` needs only the
    // handshake feature the server already uses, avoiding the `connect` feature.
    let tcp = tokio::net::TcpStream::connect(ws_addr).await.unwrap();
    let url = format!("ws://{ws_addr}/");
    let (mut client, _resp) = tokio_tungstenite::client_async(url.as_str(), tcp)
        .await
        .expect("ws handshake");

    // The sim hears the connection first, and learns the id it must reply to.
    let connected = next_incoming(&mut inbox_rx).await;
    let Input::Connected { security, caps } = connected.input else {
        panic!("expected connected input");
    };
    assert!(caps.structured_output);
    assert_eq!(security.transport, TransportKind::WebSocket);
    assert_eq!(security.protection, TransportProtection::Plaintext);
    assert!(security.is_loopback());
    let conn = connected.connection;

    // A text command envelope arrives as a `ClientMsg::Line`.
    client
        .send(Message::text(r#"{"t":"line","line":"look"}"#))
        .await
        .unwrap();
    let line = next_incoming(&mut inbox_rx).await;
    assert_eq!(line.connection, conn);
    assert!(matches!(line.input, Input::Client(ClientMsg::Line { line: l }) if l == "look"));

    client
        .send(Message::text(
            r#"{"t":"credentials","operation":"login","username":"builder","password":"  two words  "}"#,
        ))
        .await
        .unwrap();
    let credentials = next_incoming(&mut inbox_rx).await;
    let Input::Client(ClientMsg::Credentials(musce_proto::CredentialOp::Login {
        username,
        password,
    })) = credentials.input
    else {
        panic!("expected typed credentials");
    };
    assert_eq!(username, "builder");
    assert_eq!(password.expose(), "  two words  ");

    // A lookup envelope arrives as a typed `ClientMsg::Lookup`.
    client
        .send(Message::text(
            r#"{"t":"lookup","q":"offers","clicked":"42"}"#,
        ))
        .await
        .unwrap();
    let lookup = next_incoming(&mut inbox_rx).await;
    assert!(matches!(
        lookup.input,
        Input::Client(ClientMsg::Lookup(Lookup::Offers { clicked })) if clicked == WireId(42)
    ));

    // A perform envelope arrives as a typed `ClientMsg::Perform`; app-defined
    // parameter names and typed values survive the transport unchanged.
    client
        .send(Message::text(
            r#"{"t":"perform","affordance":"give","inputs":[{"parameter":"item","value":{"kind":"entity","id":"42"}},{"parameter":"recipient","value":{"kind":"entity","id":"9"}}]}"#,
        ))
        .await
        .unwrap();
    let perform = next_incoming(&mut inbox_rx).await;
    let Input::Client(ClientMsg::Perform(Perform { affordance, inputs })) = perform.input else {
        panic!("expected perform input");
    };
    assert_eq!(affordance, "give");
    assert_eq!(inputs.len(), 2);
    assert_eq!(inputs[0].parameter, "item");
    assert!(matches!(
        &inputs[0].value,
        musce_proto::AffordanceValue::Entity { id } if *id == WireId(42)
    ));

    // A sim event arrives as one `{"t":"event",...}` frame.
    event_tx
        .send(Outgoing::event(
            conn,
            EventKind::Narration,
            "You see a room.",
        ))
        .await
        .unwrap();
    let ev = next_json(&mut client).await;
    assert_eq!(ev["t"], "event");
    assert_eq!(ev["kind"], "narration");
    assert_eq!(ev["text"], "You see a room.");
    assert!(ev.get("node").is_none());

    let node = musce_proto::RenderNode::Mention("a hooded courier".into());
    event_tx
        .send(Outgoing::server(
            conn,
            ServerMsg::Event {
                kind: EventKind::Narration,
                text: node.text().unwrap(),
                node: Some(node),
            },
        ))
        .await
        .unwrap();
    assert_eq!(
        next_json(&mut client).await,
        serde_json::json!({
            "t": "event", "kind": "narration", "text": "a hooded courier",
            "node": { "kind": "mention", "value": "a hooded courier" }
        })
    );

    // A sim reply arrives as one `{"t":"offers",...}` frame with the status shape
    // the client renders on.
    event_tx
        .send(Outgoing::server(
            conn,
            ServerMsg::Offers {
                clicked: WireId(42),
                offers: vec![Offer {
                    affordance: "give".into(),
                    display_name: "Give".into(),
                    parameters: Vec::new(),
                    bindings: Vec::new(),
                    candidates: Vec::new(),
                    status: OfferStatus::Available,
                }],
            },
        ))
        .await
        .unwrap();
    let reply = next_json(&mut client).await;
    assert_eq!(reply["t"], "offers");
    assert_eq!(reply["clicked"], "42");
    assert_eq!(reply["offers"][0]["affordance"], "give");
    assert_eq!(reply["offers"][0]["status"]["kind"], "available");

    // Closing the client surfaces as a disconnect on the same connection.
    client.close(None).await.unwrap();
    let disconnected = next_incoming(&mut inbox_rx).await;
    assert_eq!(disconnected.connection, conn);
    assert!(matches!(disconnected.input, Input::Disconnected));
}

#[tokio::test]
async fn late_lookup_after_sim_exit_preserves_final_reply() {
    let (inbox_tx, mut inbox_rx) = tokio::sync::mpsc::channel(1);
    let (outbox_tx, outbox_rx) = tokio::sync::mpsc::channel(2);
    let listener = WebSocketListenerConfig::new("127.0.0.1:0".parse().unwrap(), vec![]);
    let mut config = NetworkConfig::new(None, Some(listener));
    config.limits.outbound_capacity = 1;
    let network = musce_net::start(config, inbox_tx, outbox_rx).await.unwrap();
    let addr = network.bound().ws.unwrap();
    let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
    let (mut client, _) = tokio_tungstenite::client_async(format!("ws://{addr}/"), tcp)
        .await
        .unwrap();
    let id = next_incoming(&mut inbox_rx).await.connection;
    drop(inbox_rx);
    client
        .send(Message::text(r#"{"t":"lookup","q":"snapshot"}"#))
        .await
        .unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(50), client.next())
            .await
            .is_err(),
        "early WebSocket close"
    );

    outbox_tx
        .try_send(Outgoing::event(id, EventKind::Feedback, "saved"))
        .unwrap();
    outbox_tx.try_send(Outgoing::close(id)).unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        assert_eq!(next_json(&mut client).await["text"], "saved");
        assert!(matches!(client.next().await, Some(Ok(Message::Close(_)))));
        client.flush().await.unwrap();
    })
    .await
    .unwrap();
    network.shutdown().await.unwrap();
}

#[tokio::test]
async fn websocket_rejects_an_unapproved_browser_origin_before_connect() {
    let (inbox_tx, mut inbox_rx) = tokio::sync::mpsc::channel::<Incoming>(8);
    let (_event_tx, event_rx) = tokio::sync::mpsc::channel::<Outgoing>(8);
    let network = musce_net::start(
        NetworkConfig::new(
            None,
            Some(WebSocketListenerConfig::new(
                "127.0.0.1:0".parse().unwrap(),
                vec!["https://good.example".to_string()],
            )),
        ),
        inbox_tx,
        event_rx,
    )
    .await
    .unwrap();
    let addr = network.bound().ws.unwrap();
    let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
    let mut request = format!("ws://{addr}/").into_client_request().unwrap();
    request
        .headers_mut()
        .insert(ORIGIN, HeaderValue::from_static("https://evil.example"));

    let error = tokio_tungstenite::client_async(request, tcp)
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        tokio_tungstenite::tungstenite::Error::Http(response)
            if response.status() == 403
    ));
    assert!(
        tokio::time::timeout(Duration::from_millis(100), inbox_rx.recv())
            .await
            .is_err(),
        "a rejected handshake must not create a sim session"
    );
}

#[tokio::test]
async fn websocket_accepts_an_allowed_browser_origin() {
    let (inbox_tx, mut inbox_rx) = tokio::sync::mpsc::channel::<Incoming>(8);
    let (_event_tx, event_rx) = tokio::sync::mpsc::channel::<Outgoing>(8);
    let network = musce_net::start(
        NetworkConfig::new(
            None,
            Some(WebSocketListenerConfig::new(
                "127.0.0.1:0".parse().unwrap(),
                vec!["https://good.example".to_string()],
            )),
        ),
        inbox_tx,
        event_rx,
    )
    .await
    .unwrap();
    let addr = network.bound().ws.unwrap();
    let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
    let mut request = format!("ws://{addr}/").into_client_request().unwrap();
    request
        .headers_mut()
        .insert(ORIGIN, HeaderValue::from_static("https://good.example"));

    let (_client, _response) = tokio_tungstenite::client_async(request, tcp).await.unwrap();
    let connected = next_incoming(&mut inbox_rx).await;
    assert!(matches!(connected.input, Input::Connected { .. }));
}

#[tokio::test]
async fn websocket_missing_origin_follows_explicit_policy() {
    let (inbox_tx, mut inbox_rx) = tokio::sync::mpsc::channel::<Incoming>(8);
    let (_event_tx, event_rx) = tokio::sync::mpsc::channel::<Outgoing>(8);
    let mut listener = WebSocketListenerConfig::new("127.0.0.1:0".parse().unwrap(), vec![]);
    listener.allow_missing_origin = false;
    let network = musce_net::start(NetworkConfig::new(None, Some(listener)), inbox_tx, event_rx)
        .await
        .unwrap();
    let addr = network.bound().ws.unwrap();
    let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();

    let error = tokio_tungstenite::client_async(format!("ws://{addr}/"), tcp)
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        tokio_tungstenite::tungstenite::Error::Http(response)
            if response.status() == 403
    ));
    assert!(
        tokio::time::timeout(Duration::from_millis(100), inbox_rx.recv())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn websocket_input_limit_closes_the_connection() {
    let (inbox_tx, mut inbox_rx) = tokio::sync::mpsc::channel::<Incoming>(8);
    let (_event_tx, event_rx) = tokio::sync::mpsc::channel::<Outgoing>(8);
    let mut listener = WebSocketListenerConfig::new("127.0.0.1:0".parse().unwrap(), vec![]);
    listener.max_message_bytes = 16;
    listener.max_frame_bytes = 16;
    let network = musce_net::start(NetworkConfig::new(None, Some(listener)), inbox_tx, event_rx)
        .await
        .unwrap();
    let addr = network.bound().ws.unwrap();
    let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
    let (mut client, _) = tokio_tungstenite::client_async(format!("ws://{addr}/"), tcp)
        .await
        .unwrap();
    let connected = next_incoming(&mut inbox_rx).await;

    client.send(Message::text("x".repeat(17))).await.unwrap();
    let disconnected = next_incoming(&mut inbox_rx).await;
    assert_eq!(disconnected.connection, connected.connection);
    assert!(matches!(disconnected.input, Input::Disconnected));
}
