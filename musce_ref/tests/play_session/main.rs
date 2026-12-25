//! End-to-end ground truth for the action slice: a real TCP client drives a real
//! sim through the full path (transport -> dispatcher -> verbs -> audience
//! resolver -> rendered output). connect -> @play -> look -> go north -> take, with
//! the reference game (`musce_ref`) driven through the real engine runtime.

mod accounts;
mod autonomy;
mod movement;
mod verbs;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use musce::store::WorldStore;
use musce::{Config, TcpListenerConfig, run};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};

async fn test_store() -> WorldStore {
    WorldStore::connect("sqlite::memory:", "musce_ref", 1)
        .await
        .unwrap()
}

/// Grab a currently-free loopback port by binding and immediately dropping a
/// listener. `run` does not surface its bound address, so the test picks the port
/// and hands it in. The brief gap before the sim rebinds is the standard
/// pick-a-free-port race and is harmless here.
async fn free_port() -> std::net::SocketAddr {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    l.local_addr().unwrap()
}

fn test_config(addr: std::net::SocketAddr, tick_interval: Duration) -> Config {
    let mut config = Config::headless();
    config.tick_interval = tick_interval;
    config.save_every = 10_000;
    config.network.tcp = Some(TcpListenerConfig::new(addr));
    config
}

/// Connect to the sim's listener, retrying briefly to absorb the gap between the
/// free-port probe and the sim rebinding it.
async fn connect(addr: std::net::SocketAddr) -> (OwnedReadHalf, OwnedWriteHalf) {
    let mut attempt = None;
    for _ in 0..50 {
        match TcpStream::connect(addr).await {
            Ok(s) => {
                attempt = Some(s);
                break;
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(20)).await,
        }
    }
    attempt
        .expect("connect to the sim's TCP listener")
        .into_split()
}

/// Extract the first `#<id>` from server output (the id a creation verb reports).
fn first_id(s: &str) -> u64 {
    let after = s.split('#').nth(1).expect("an #id in the output");
    after
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .expect("digits after #")
}

/// The host log, captured for one test. The seeded operator's password reaches an
/// operator only through the boot log, so a test reads it from there too.
struct BootLog {
    buffer: LogBuffer,
    _capturing: tracing::subscriber::DefaultGuard,
}

#[derive(Clone, Default)]
struct LogBuffer(Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for LogBuffer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogBuffer {
    type Writer = LogBuffer;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

impl BootLog {
    /// Capture the log of this thread. Call it before `run` is spawned: the test
    /// runtime is single-threaded, so the boot log lands here.
    fn capture() -> Self {
        let buffer = LogBuffer::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(buffer.clone())
            .with_ansi(false)
            .finish();
        BootLog {
            buffer,
            _capturing: tracing::subscriber::set_default(subscriber),
        }
    }

    /// The login command the boot log tells the operator to run. Call it after a
    /// connection is accepted, which is after the seed.
    fn operator_login(&self) -> String {
        let log = String::from_utf8(self.buffer.0.lock().unwrap().clone()).unwrap();
        let command = "@login operator ";
        let start = log
            .find(command)
            .expect("the boot log names the operator login");
        let password: String = log[start + command.len()..]
            .chars()
            .take_while(char::is_ascii_hexdigit)
            .collect();
        format!("{command}{password}")
    }
}

/// Write one command line (newline-terminated) and flush it.
async fn send(writer: &mut OwnedWriteHalf, line: &str) {
    writer
        .write_all(format!("{line}\n").as_bytes())
        .await
        .unwrap();
    writer.flush().await.unwrap();
}

/// Collect whatever the server sends until a read gap (the response burst ends)
/// or EOF. The server renders one event as one write that may carry embedded
/// newlines (a multi-line room look), so we accumulate raw bytes rather than
/// parse lines.
///
/// The *first* byte gets a generous wait: an auth response waits on the account
/// task, whose argon2 hash/verify is deliberately slow (and slower still in an
/// unoptimized test build). Once bytes are flowing, a short inter-byte gap marks the
/// burst's end, so non-auth commands stay snappy.
async fn read_burst(reader: &mut OwnedReadHalf) -> String {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    loop {
        let gap = if buf.is_empty() {
            Duration::from_millis(2000)
        } else {
            Duration::from_millis(300)
        };
        match tokio::time::timeout(gap, reader.read(&mut chunk)).await {
            Ok(Ok(0)) => break, // EOF
            Ok(Ok(n)) => buf.extend_from_slice(&chunk[..n]),
            Ok(Err(_)) => break,
            Err(_) => break, // gap: burst over (or nothing came at all)
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}
