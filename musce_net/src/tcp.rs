//! Raw TCP line-mode transport: the dumb dev transport, built first to make the
//! tick loop interactive. A plain client (telnet, `nc`) talks to it in line
//! mode. It is one `Connection` impl among future ones (WebSocket, SSH); the
//! accept loop and everything above are transport-agnostic.

use std::io;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};

use musce_proto::{Capabilities, Delivery, Input, ServerMsg, TransportKind, TransportProtection};

use crate::connection::{Connection, EventWriter, InputReader};

/// A TCP connection's read half, buffered for line framing.
pub struct TcpReader {
    reader: BufReader<OwnedReadHalf>,
    partial: Vec<u8>,
    max_line_bytes: usize,
}

impl InputReader for TcpReader {
    async fn next_input(&mut self) -> io::Result<Option<Input>> {
        loop {
            let available = self.reader.fill_buf().await?;
            if available.is_empty() {
                if self.partial.is_empty() {
                    return Ok(None);
                }
                let line = finish_line(std::mem::take(&mut self.partial), self.max_line_bytes)?;
                return Ok(Some(Input::Line(line)));
            }

            let newline = available.iter().position(|byte| *byte == b'\n');
            let content_len = newline.unwrap_or(available.len());
            let buffered_len = self.partial.len().saturating_add(content_len);
            let trailing_byte = available
                .get(content_len.wrapping_sub(1))
                .copied()
                .or_else(|| self.partial.last().copied());
            let crlf_at_limit = buffered_len == self.max_line_bytes.saturating_add(1)
                && trailing_byte == Some(b'\r');
            if buffered_len > self.max_line_bytes && !crlf_at_limit {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "TCP line exceeds configured limit",
                ));
            }
            self.partial.extend_from_slice(&available[..content_len]);
            let consumed = content_len + usize::from(newline.is_some());
            self.reader.consume(consumed);

            if newline.is_some() {
                let line = finish_line(std::mem::take(&mut self.partial), self.max_line_bytes)?;
                return Ok(Some(Input::Line(line)));
            }
        }
    }
}

fn finish_line(mut bytes: Vec<u8>, max_line_bytes: usize) -> io::Result<String> {
    if bytes.last() == Some(&b'\r') {
        bytes.pop();
    }
    if bytes.len() > max_line_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "TCP line exceeds configured limit",
        ));
    }
    String::from_utf8(bytes).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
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
pub struct TcpConnection {
    stream: tokio::net::TcpStream,
    max_line_bytes: usize,
}

impl TcpConnection {
    pub(crate) fn new(stream: tokio::net::TcpStream, max_line_bytes: usize) -> Self {
        Self {
            stream,
            max_line_bytes,
        }
    }
}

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

    fn transport_kind(&self) -> TransportKind {
        TransportKind::RawTcp
    }

    fn protection(&self) -> TransportProtection {
        TransportProtection::Plaintext
    }

    fn split(self) -> (Self::Reader, Self::Writer) {
        let (r, w) = self.stream.into_split();
        (
            TcpReader {
                reader: BufReader::new(r),
                partial: Vec::new(),
                max_line_bytes: self.max_line_bytes,
            },
            TcpWriter(w),
        )
    }
    async fn close(_reader: &mut Self::Reader, writer: &mut Self::Writer) -> io::Result<()> {
        writer.0.shutdown().await
    }
}
