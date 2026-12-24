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

use musce_proto::{Capabilities, ClientMsg, Input, ServerMsg, TransportKind, TransportProtection};

use crate::connection::{Connection, InputReader, MessageWriter};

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
                    Ok(msg) => return Ok(Some(Input::Client(msg))),
                    Err(e) => {
                        tracing::warn!(
                            fault = %parse_fault(&e),
                            "unparseable client frame; skipping"
                        );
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

/// The category and position of a parse error. The error's own text can quote a
/// value from the frame, and a frame can hold a password.
fn parse_fault(error: &serde_json::Error) -> String {
    format!(
        "{:?} error at line {} column {}",
        error.classify(),
        error.line(),
        error.column()
    )
}

/// The write half: each server message goes out as one WebSocket text frame
/// carrying its JSON envelope.
pub struct WsWriter(SplitSink<Ws, Message>);

impl MessageWriter for WsWriter {
    async fn write(&mut self, message: &ServerMsg) -> io::Result<()> {
        let text = serde_json::to_string(message).map_err(io::Error::other)?;
        self.0
            .send(Message::text(text))
            .await
            .map_err(io::Error::other)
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
            structured_output: true,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parse_fault_names_no_frame_content() {
        let frame =
            r#"{"t":"credentials","operation":"login","username":"builder","password":20261126}"#;
        let error = serde_json::from_str::<ClientMsg>(frame).unwrap_err();
        let fault = parse_fault(&error);
        assert!(!fault.contains("20261126"), "{fault}");
        // A tagged enum is parsed from a buffered value, which holds no position.
        assert_eq!(fault, "Data error at line 0 column 0");

        let error =
            serde_json::from_str::<ClientMsg>(r#"{"t":"line","line":"@login a b"#).unwrap_err();
        assert_eq!(parse_fault(&error), "Eof error at line 1 column 30");
    }
}
