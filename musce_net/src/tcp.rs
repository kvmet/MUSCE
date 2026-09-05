//! Raw TCP line-mode transport: the dumb dev transport, built first to make the
//! tick loop interactive. A plain client (telnet, `nc`) talks to it in line
//! mode. It is one `Connection` impl among future ones (WebSocket, SSH); the
//! accept loop and everything above are transport-agnostic.

use std::io;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};

use musce_proto::{Capabilities, Delivery, Input, ServerMsg};

use crate::connection::{Connection, EventWriter, InputReader};

/// A TCP connection's read half, buffered for line framing.
pub struct TcpReader(Lines<BufReader<OwnedReadHalf>>);

impl InputReader for TcpReader {
    async fn next_input(&mut self) -> io::Result<Option<Input>> {
        Ok(self.0.next_line().await?.map(Input::Line))
    }
}

/// A TCP connection's write half. Frames each event with CRLF, which line-mode
/// clients (telnet, `nc`) expect as the terminator.
pub struct TcpWriter(OwnedWriteHalf);

impl EventWriter for TcpWriter {
    async fn write_event(&mut self, ev: &Delivery) -> io::Result<()> {
        self.0.write_all(ev.text.as_bytes()).await?;
        self.0.write_all(b"\r\n").await?;
        self.0.flush().await
    }

    async fn write_reply(&mut self, _reply: &ServerMsg) -> io::Result<()> {
        // A line-mode client never sends a query, so it never receives a reply. One
        // routed here is an upstream bug, not content to render; drop it with a
        // trace rather than dumping JSON onto a telnet session.
        tracing::debug!("dropping a structured reply bound for a line-mode connection");
        Ok(())
    }
}

/// One accepted TCP connection.
pub struct TcpConnection(pub(crate) tokio::net::TcpStream);

impl Connection for TcpConnection {
    type Reader = TcpReader;
    type Writer = TcpWriter;

    fn capabilities(&self) -> Capabilities {
        // A raw TCP client is line-only and of unknown color/size. SSH and
        // WebSocket will report richer capabilities.
        Capabilities {
            color: false,
            line_mode_only: true,
            size: None,
        }
    }

    fn split(self) -> (Self::Reader, Self::Writer) {
        let (r, w) = self.0.into_split();
        (TcpReader(BufReader::new(r).lines()), TcpWriter(w))
    }
    async fn close(_reader: &mut Self::Reader, writer: &mut Self::Writer) -> io::Result<()> {
        writer.0.shutdown().await
    }
}
