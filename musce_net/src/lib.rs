//! Networking for MUSCE: a transport-agnostic pipe between the outside world and
//! the single sim thread. Net is deliberately dumb. It turns a transport into
//! `Incoming { connection, input }` for the sim inbox and renders `Outgoing`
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

use musce_proto::{Incoming, Outgoing};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};
use tokio::task::{JoinHandle, JoinSet};
use tokio_tungstenite::tungstenite::handshake::server::{
    Callback, ErrorResponse, Request, Response,
};
use tokio_tungstenite::tungstenite::http::header::ORIGIN;
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode};

pub use connection::{Connection, InputReader, MessageWriter};

#[derive(Debug, Clone)]
pub struct TcpListenerConfig {
    pub addr: SocketAddr,
    pub max_line_bytes: usize,
}

impl TcpListenerConfig {
    pub fn new(addr: SocketAddr) -> Self {
        Self {
            addr,
            max_line_bytes: 16 * 1024,
        }
    }
}

#[derive(Debug, Clone)]
pub struct WebSocketListenerConfig {
    pub addr: SocketAddr,
    pub allowed_origins: Vec<String>,
    pub allow_missing_origin: bool,
    pub max_message_bytes: usize,
    pub max_frame_bytes: usize,
}

impl WebSocketListenerConfig {
    pub fn new(addr: SocketAddr, allowed_origins: Vec<String>) -> Self {
        Self {
            addr,
            allowed_origins,
            allow_missing_origin: true,
            max_message_bytes: 1024 * 1024,
            max_frame_bytes: 256 * 1024,
        }
    }
}

#[derive(Debug, Clone)]
pub struct NetworkLimits {
    pub max_connections: usize,
    pub max_pending_handshakes: usize,
    pub outbound_capacity: usize,
    pub handshake_timeout: Duration,
    pub write_timeout: Duration,
}

impl Default for NetworkLimits {
    fn default() -> Self {
        Self {
            max_connections: 1024,
            max_pending_handshakes: 64,
            outbound_capacity: 256,
            handshake_timeout: Duration::from_secs(10),
            write_timeout: Duration::from_secs(10),
        }
    }
}

#[derive(Debug, Clone)]
pub struct NetworkConfig {
    pub tcp: Option<TcpListenerConfig>,
    pub websocket: Option<WebSocketListenerConfig>,
    pub limits: NetworkLimits,
}

impl NetworkConfig {
    pub fn new(tcp: Option<TcpListenerConfig>, websocket: Option<WebSocketListenerConfig>) -> Self {
        Self {
            tcp,
            websocket,
            limits: NetworkLimits::default(),
        }
    }
}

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

    /// Stop admission, drain queued output, and close connections. Draining and
    /// closing share five seconds before shutdown aborts peers and returns `TimedOut`.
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
    config: NetworkConfig,
    inbox: mpsc::Sender<Incoming>,
    outbox: mpsc::Receiver<Outgoing>,
) -> io::Result<Network> {
    validate(&config)?;
    let origin_policy = OriginPolicy::from_config(config.websocket.as_ref())?;
    let tcp = bind(config.tcp.as_ref().map(|listener| listener.addr)).await?;
    let ws = bind(config.websocket.as_ref().map(|listener| listener.addr)).await?;
    let bound = Bound {
        tcp: tcp.as_ref().map(TcpListener::local_addr).transpose()?,
        ws: ws.as_ref().map(TcpListener::local_addr).transpose()?,
    };
    let (stop, stopped) = oneshot::channel();
    let task = tokio::spawn(serve(
        tcp,
        ws,
        config,
        origin_policy,
        inbox,
        outbox,
        stopped,
    ));
    Ok(Network {
        bound,
        stop: Some(stop),
        task,
    })
}

fn validate(config: &NetworkConfig) -> io::Result<()> {
    if config.limits.outbound_capacity > tokio::sync::Semaphore::MAX_PERMITS {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "outbound_capacity exceeds the channel limit",
        ));
    }
    let positive = [
        config.limits.max_connections,
        config.limits.max_pending_handshakes,
        config.limits.outbound_capacity,
    ];
    if positive.contains(&0)
        || config.limits.handshake_timeout.is_zero()
        || config.limits.write_timeout.is_zero()
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "network limits must be greater than zero",
        ));
    }
    if let Some(tcp) = &config.tcp
        && tcp.max_line_bytes == 0
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "TCP line limit must be greater than zero",
        ));
    }
    if let Some(ws) = &config.websocket
        && (ws.max_message_bytes == 0 || ws.max_frame_bytes == 0)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "WebSocket message limits must be greater than zero",
        ));
    }
    Ok(())
}

#[derive(Clone)]
struct OriginPolicy {
    allowed: Arc<[HeaderValue]>,
    allow_missing: bool,
}

impl OriginPolicy {
    fn from_config(config: Option<&WebSocketListenerConfig>) -> io::Result<Self> {
        let Some(config) = config else {
            return Ok(Self {
                allowed: Arc::from([]),
                allow_missing: false,
            });
        };
        let allowed = config
            .allowed_origins
            .iter()
            .map(|origin| {
                HeaderValue::from_str(origin).map_err(|error| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("invalid WebSocket origin {origin:?}: {error}"),
                    )
                })
            })
            .collect::<io::Result<Vec<_>>>()?;
        Ok(Self {
            allowed: allowed.into(),
            allow_missing: config.allow_missing_origin,
        })
    }

    fn allows(&self, request: &Request) -> bool {
        let mut origins = request.headers().get_all(ORIGIN).iter();
        let first = origins.next();
        let unique = origins.next().is_none();
        match first {
            Some(origin) => unique && self.allowed.iter().any(|allowed| allowed == origin),
            None => self.allow_missing,
        }
    }
}

struct OriginCallback(OriginPolicy);

impl Callback for OriginCallback {
    fn on_request(self, request: &Request, response: Response) -> Result<Response, ErrorResponse> {
        if self.0.allows(request) {
            Ok(response)
        } else {
            let mut response =
                ErrorResponse::new(Some("WebSocket origin is not allowed".to_string()));
            *response.status_mut() = StatusCode::FORBIDDEN;
            Err(response)
        }
    }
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
    config: NetworkConfig,
    origin_policy: OriginPolicy,
    inbox: mpsc::Sender<Incoming>,
    mut outbox: mpsc::Receiver<Outgoing>,
    mut stopped: oneshot::Receiver<()>,
) -> io::Result<()> {
    let registry = connection::Registry::default();
    let connection_config = connection::ServeConfig {
        inbox,
        registry: registry.clone(),
        outbound_capacity: config.limits.outbound_capacity,
        write_timeout: config.limits.write_timeout,
    };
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
                if connections.len() + handshakes.len() >= config.limits.max_connections {
                    tracing::warn!(%peer, "connection limit reached; refusing TCP connection");
                    continue;
                }
                let max_line_bytes = config.tcp.as_ref().expect("TCP listener has config").max_line_bytes;
                connection::spawn_serve(
                    tcp::TcpConnection::new(stream, max_line_bytes),
                    Some(peer),
                    &connection_config,
                    &ids,
                    &mut connections,
                );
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
                if connections.len() + handshakes.len() >= config.limits.max_connections {
                    tracing::warn!(%peer, "connection limit reached; refusing WebSocket connection");
                    continue;
                }
                if handshakes.len() >= config.limits.max_pending_handshakes {
                    tracing::warn!(%peer, "handshake limit reached; refusing WebSocket connection");
                    continue;
                }
                let policy = origin_policy.clone();
                let timeout = config.limits.handshake_timeout;
                let ws_config = config.websocket.as_ref().expect("WebSocket listener has config");
                let protocol = tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
                    .read_buffer_size(16 * 1024)
                    .write_buffer_size(16 * 1024)
                    .max_write_buffer_size(2 * 1024 * 1024)
                    .max_message_size(Some(ws_config.max_message_bytes))
                    .max_frame_size(Some(ws_config.max_frame_bytes));
                handshakes.spawn(async move {
                    let handshake = tokio_tungstenite::accept_hdr_async_with_config(
                        stream,
                        OriginCallback(policy),
                        Some(protocol),
                    );
                    (peer, tokio::time::timeout(timeout, handshake).await)
                });
            },
            completed = handshakes.join_next(), if !handshakes.is_empty() => {
                let (peer, result) = completed.expect("nonempty handshakes").map_err(io::Error::other)?;
                match result {
                    Ok(Ok(ws)) => connection::spawn_serve(
                        ws::WsConnection(ws),
                        Some(peer),
                        &connection_config,
                        &ids,
                        &mut connections,
                    ),
                    Ok(Err(error)) => tracing::debug!(%peer, %error, "ws handshake failed"),
                    Err(_) => tracing::debug!(%peer, "ws handshake timed out"),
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
    match tokio::time::timeout(CLOSE_TIMEOUT, async {
        while let Some(out) = outbox.recv().await {
            connection::route_event(out, &registry);
        }
        connection::close_all(&registry);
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
