//! WebSocket transport for the web client. Each text frame is one typed JSON
//! envelope, so the client chooses framing and the sim receives `Input`. The
//! accept loop runs the HTTP upgrade handshake per connection, then hands the
//! upgraded socket to the same `spawn_serve`/`serve_connection` path every
//! transport shares.

use futures_util::sink::SinkExt;
use futures_util::stream::{SplitSink, SplitStream, StreamExt};
use std::io;
use tokio::net::TcpStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;

use musce_proto::{
    Capabilities, ClientMsg, Delivery, Input, Reply, ServerMsg, TransportKind, TransportProtection,
};

use crate::connection::{Connection, EventWriter, InputReader};

type Ws = WebSocketStream<TcpStream>;

/// The read half: parses each inbound text frame as the client JSON envelope and
/// hands up the typed [`Input`]. A frame that will not parse is skipped with a
/// warning rather than dropping the connection (one malformed message is a client
/// bug, not a reason to end the session). Non-text frames are ignored; a close
/// frame or a dropped stream ends input. tokio-tungstenite answers pings itself as
/// the stream is polled, so keep-alive needs nothing here.
pub struct WsReader(SplitStream<Ws>);

impl InputReader for WsReader {
    async fn next_input(&mut self) -> io::Result<Option<Input>> {
        loop {
            match self.0.next().await {
                Some(Ok(Message::Text(t))) => match serde_json::from_str::<ClientMsg>(t.as_str()) {
                    Ok(msg) => return Ok(Some(msg.into_input())),
                    Err(e) => {
                        tracing::warn!(error = %e, "unparseable client frame; skipping");
                        continue;
                    }
                },
                Some(Ok(Message::Close(_))) | None => return Ok(None),
                Some(Ok(_)) => continue, // binary / ping / pong / other: ignore
                Some(Err(e)) => return Err(io::Error::other(e)),
            }
        }
    }
}

/// The write half: each outgoing message goes out as one WebSocket text frame
/// carrying the JSON server envelope. An event is wrapped as `ServerMsg::Event`; a
/// reply converts into its `ServerMsg` variant.
pub struct WsWriter(SplitSink<Ws, Message>);

impl WsWriter {
    async fn send_json(&mut self, msg: &ServerMsg) -> io::Result<()> {
        let text = serde_json::to_string(msg).map_err(io::Error::other)?;
        self.0
            .send(Message::text(text))
            .await
            .map_err(io::Error::other)
    }
}

impl EventWriter for WsWriter {
    async fn write_event(&mut self, ev: &Delivery) -> io::Result<()> {
        self.send_json(&ServerMsg::Event {
            kind: ev.kind,
            text: ev.text.clone(),
        })
        .await
    }

    async fn write_reply(&mut self, reply: Reply) -> io::Result<()> {
        self.send_json(&reply.into()).await
    }
}

/// One upgraded WebSocket connection.
pub struct WsConnection(pub(crate) Ws);

impl Connection for WsConnection {
    type Reader = WsReader;
    type Writer = WsWriter;

    fn capabilities(&self) -> Capabilities {
        // A WebSocket client can do char-mode (it chooses framing); color and
        // size are unknown until it advertises them.
        Capabilities {
            color: false,
            line_mode_only: false,
            size: None,
        }
    }

    fn transport_kind(&self) -> TransportKind {
        TransportKind::WebSocket
    }

    fn protection(&self) -> TransportProtection {
        TransportProtection::Plaintext
    }

    fn split(self) -> (Self::Reader, Self::Writer) {
        let (sink, stream) = self.0.split();
        (WsReader(stream), WsWriter(sink))
    }
    async fn close(reader: &mut Self::Reader, writer: &mut Self::Writer) -> io::Result<()> {
        writer.0.close().await.map_err(io::Error::other)?;
        while let Some(message) = reader.0.next().await {
            match message.map_err(io::Error::other)? {
                Message::Close(_) => {
                    writer.0.flush().await.map_err(io::Error::other)?;
                    break;
                }
                _ => continue,
            }
        }
        Ok(())
    }
}
