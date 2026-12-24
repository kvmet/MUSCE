//! Raw TCP line-mode transport: the dumb dev transport, built first to make the
//! tick loop interactive. A plain client (telnet, `nc`) talks to it in line
//! mode. It is one `Connection` impl among future ones (WebSocket, SSH); the
//! accept loop and everything above are transport-agnostic.

use std::io;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};

use musce_proto::{Capabilities, Input, ServerMsg, TransportKind, TransportProtection};

use crate::connection::{Connection, InputReader, MessageWriter};

/// A TCP connection's read half, buffered for line framing.
pub struct TcpReader {
    reader: BufReader<OwnedReadHalf>,
    partial: Vec<u8>,
    max_line_bytes: usize,
    at_first_line: bool,
}

impl TcpReader {
    /// A browser opens every connection with an HTTP request line that the page
    /// cannot change, so refusing that first line keeps a web page from sending
    /// commands through a visitor's browser.
    fn line(&mut self) -> io::Result<Input> {
        let line = finish_line(std::mem::take(&mut self.partial), self.max_line_bytes)?;
        if std::mem::take(&mut self.at_first_line) && is_http_request_line(&line) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "HTTP request on the line-mode TCP port",
            ));
        }
        Ok(Input::line(line))
    }
}

impl InputReader for TcpReader {
    async fn next_input(&mut self) -> io::Result<Option<Input>> {
        loop {
            let available = self.reader.fill_buf().await?;
            if available.is_empty() {
                if self.partial.is_empty() {
                    return Ok(None);
                }
                return self.line().map(Some);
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
                return self.line().map(Some);
            }
        }
    }
}

/// `<METHOD> <target> HTTP/<version>`, the first line of every HTTP request.
fn is_http_request_line(line: &str) -> bool {
    let mut words = line.split(' ');
    let (Some(method), Some(_target), Some(version), None) =
        (words.next(), words.next(), words.next(), words.next())
    else {
        return false;
    };
    !method.is_empty()
        && method.bytes().all(|byte| byte.is_ascii_uppercase())
        && version.starts_with("HTTP/")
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

impl MessageWriter for TcpWriter {
    async fn write(&mut self, message: &ServerMsg) -> io::Result<()> {
        let ServerMsg::Event { text, .. } = message else {
            // A line-mode client never sends a typed message, so a structured
            // server message routed here is an upstream bug, not content to render.
            tracing::debug!("dropping a structured message bound for a line-mode connection");
            return Ok(());
        };
        self.0.write_all(text.as_bytes()).await?;
        self.0.write_all(b"\r\n").await?;
        self.0.flush().await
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
            structured_output: false,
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
                at_first_line: true,
            },
            TcpWriter(w),
        )
    }
    async fn close(_reader: &mut Self::Reader, writer: &mut Self::Writer) -> io::Result<()> {
        writer.0.shutdown().await
    }
}

#[cfg(test)]
mod tests {
    use super::is_http_request_line;

    #[test]
    fn http_request_lines_are_recognized() {
        for line in [
            "POST / HTTP/1.1",
            "GET /chat?x=1 HTTP/1.1",
            "OPTIONS * HTTP/1.0",
        ] {
            assert!(is_http_request_line(line), "{line}");
        }
    }

    #[test]
    fn command_lines_are_not_http_request_lines() {
        for line in [
            "",
            "look",
            "say GET / HTTP/1.1",
            "get lamp HTTP",
            "POST / HTTP/1.1 extra",
            "post / HTTP/1.1",
            "@login alice HTTP/1.1",
        ] {
            assert!(!is_http_request_line(line), "{line}");
        }
    }
}
