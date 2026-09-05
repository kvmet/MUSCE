//! Networking for MUSCE: a transport-agnostic pipe between the outside world and
//! the single sim thread. Net is deliberately dumb. It turns a transport into
//! `Command { connection, input }` for the sim inbox and renders `Outgoing`
//! events back to connections. All routing that needs world state happens
//! sim-side; net holds only per-connection presentation state (capabilities,
//! later input mode). See `docs/architecture/networking-and-sessions.md`.

mod connection;
mod tcp;
mod ws;

use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::time::Duration;

use crossbeam_channel::Sender;
use musce_proto::{Command, Outgoing};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc::UnboundedReceiver, oneshot};
use tokio::task::{JoinHandle, JoinSet};

pub use connection::{Connection, EventWriter, InputReader};

/// The addresses the transports actually bound to. A caller that binds to port 0
/// reads the real port back here (tests do this); `None` for a transport that was
/// not requested.
#[derive(Debug, Clone, Copy, Default)]
pub struct Bound {
    pub tcp: Option<SocketAddr>,
    pub ws: Option<SocketAddr>,
}

const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

/// Owns listeners, handshakes, routing, and live connections. Call `shutdown` to
/// drain output and close peers. Dropping the handle aborts its tasks.
#[must_use = "retain the network handle until shutdown"]
pub struct Network {
    bound: Bound,
    stop: Option<oneshot::Sender<()>>,
    task: JoinHandle<io::Result<()>>,
}

impl Network {
    pub fn bound(&self) -> Bound {
        self.bound
    }

    /// Stop admission, drain queued output, and close connections. A stalled
    /// connection is aborted after five seconds and shutdown returns an error.
    pub async fn shutdown(mut self) -> io::Result<()> {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        (&mut self.task).await.map_err(io::Error::other)?
    }
}

impl Drop for Network {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Bind every requested listener before starting tasks. Closing the outbox also
/// stops networking; the handle can be awaited through `shutdown` afterward.
pub async fn start(
    tcp_addr: Option<SocketAddr>,
    ws_addr: Option<SocketAddr>,
    inbox: Sender<Command>,
    outbox: UnboundedReceiver<Outgoing>,
) -> io::Result<Network> {
    let tcp = bind(tcp_addr).await?;
    let ws = bind(ws_addr).await?;
    let bound = Bound {
        tcp: tcp.as_ref().map(TcpListener::local_addr).transpose()?,
        ws: ws.as_ref().map(TcpListener::local_addr).transpose()?,
    };
    let (stop, stopped) = oneshot::channel();
    let task = tokio::spawn(serve(tcp, ws, inbox, outbox, stopped));
    Ok(Network {
        bound,
        stop: Some(stop),
        task,
    })
}

async fn bind(addr: Option<SocketAddr>) -> io::Result<Option<TcpListener>> {
    match addr {
        Some(addr) => Ok(Some(TcpListener::bind(addr).await?)),
        None => Ok(None),
    }
}

async fn accept(listener: &Option<TcpListener>) -> io::Result<(TcpStream, SocketAddr)> {
    match listener {
        Some(listener) => listener.accept().await,
        None => std::future::pending().await,
    }
}

async fn serve(
    tcp: Option<TcpListener>,
    ws: Option<TcpListener>,
    inbox: Sender<Command>,
    mut outbox: UnboundedReceiver<Outgoing>,
    mut stopped: oneshot::Receiver<()>,
) -> io::Result<()> {
    let registry = connection::Registry::default();
    let ids = Arc::new(AtomicU64::new(0));
    let mut connections = JoinSet::new();
    let mut handshakes = JoinSet::new();
    loop {
        tokio::select! {
            _ = &mut stopped => break,
            out = outbox.recv() => match out {
                Some(out) => connection::route_event(out, &registry),
                None => break,
            },
            accepted = accept(&tcp) => {
                let (stream, peer) = match accepted {
                    Ok(pair) => pair,
                    Err(error) => {
                        tracing::warn!(%error, "accept failed");
                        continue;
                    }
                };
                if let Err(error) = stream.set_nodelay(true) {
                    tracing::debug!(%peer, %error, "cannot configure connection");
                    continue;
                }
                connection::spawn_serve(tcp::TcpConnection(stream), Some(peer), inbox.clone(), registry.clone(), &ids, &mut connections);
            },
            accepted = accept(&ws) => {
                let (stream, peer) = match accepted {
                    Ok(pair) => pair,
                    Err(error) => {
                        tracing::warn!(%error, "accept failed");
                        continue;
                    }
                };
                if let Err(error) = stream.set_nodelay(true) {
                    tracing::debug!(%peer, %error, "cannot configure connection");
                    continue;
                }
                handshakes.spawn(async move {
                    (peer, tokio_tungstenite::accept_async(stream).await)
                });
            },
            completed = handshakes.join_next(), if !handshakes.is_empty() => {
                let (peer, result) = completed.expect("nonempty handshakes").map_err(io::Error::other)?;
                match result {
                    Ok(ws) => connection::spawn_serve(ws::WsConnection(ws), Some(peer), inbox.clone(), registry.clone(), &ids, &mut connections),
                    Err(error) => tracing::debug!(%peer, %error, "ws handshake failed"),
                }
            },
            completed = connections.join_next(), if !connections.is_empty() => {
                completed.expect("nonempty connections").map_err(io::Error::other)?;
            },
        }
    }
    drop(tcp);
    drop(ws);
    handshakes.shutdown().await;
    outbox.close();
    while let Some(out) = outbox.recv().await {
        connection::route_event(out, &registry);
    }
    for (_, sender) in registry.lock().unwrap().drain() {
        let _ = sender.send(connection::ConnMsg::Close);
    }
    match tokio::time::timeout(CLOSE_TIMEOUT, async {
        while let Some(result) = connections.join_next().await {
            result.map_err(io::Error::other)?;
        }
        Ok(())
    })
    .await
    {
        Ok(result) => result,
        Err(_) => {
            connections.shutdown().await;
            Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "network shutdown timed out",
            ))
        }
    }
}
