//! The wire vocabulary: the types that actually cross the net <-> sim thread
//! boundary. Commands in (`Command`/`Input`), events out (`Outgoing`, whose
//! `Delivery` payload is already resolved to a single `ConnectionId`), plus the
//! per-connection presentation state net owns (`Capabilities`). Transport-free (no
//! tokio) and dependency-free: `musce_net` and `musce_host` speak it, and it
//! references no world identity, because by the time output reaches this layer the
//! audience has been resolved to a connection. The semantic, world-addressed
//! authoring vocabulary (`Event`/`Audience`) lives in `musce_action`, which owns
//! resolution; net never sees it.
//!
//! The crate-root types are **ephemeral**: they ride an in-process channel and are
//! never persisted, so they carry no serde. A connection is a live socket, not a
//! saved record. The one deliberate exception is the [`web`] submodule's JSON
//! envelope (`ClientMsg`/`ServerMsg` and their payloads): those *do* cross the wire
//! to a browser, so they derive serde as a front-end contract. `EventKind` derives
//! `Serialize` because that envelope carries it.
//!
//! See `docs/architecture/networking-and-sessions.md` and
//! `docs/architecture/actions.md`.

use std::fmt;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;

mod web;
pub use web::{
    AffordanceValue, ClientMsg, CredentialKind, CredentialReply, CredentialRequest, Entity,
    InputCandidates, Offer, OfferStatus, ParameterBinding, ParameterDecl, ParameterMode,
    ParameterSort, Perform, Performed, Query, Secret, ServerMsg, SnapshotData,
};

/// Net-local identity for one live connection. Monotonic and never reused, so a
/// stale reference can never resolve to a different connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConnectionId(pub u64);

impl ConnectionId {
    /// Allocate the next id, or return `None` when the counter is exhausted.
    pub fn next(counter: &AtomicU64) -> Option<Self> {
        counter
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .ok()
            .map(ConnectionId)
    }
}

/// A terminal's size in character cells, as advertised by the transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalSize {
    pub cols: u16,
    pub rows: u16,
}

/// Per-connection presentation state net holds locally because it owns framing.
/// The sim reads it (handed up on connect) and later updates it via outbound
/// directives; it never lives in the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    /// Client can render ANSI color.
    pub color: bool,
    /// Client can only do line-mode (no char/raw keystroke mode). A dumb TCP
    /// client is line-only; SSH/WebSocket will report `false` here.
    pub line_mode_only: bool,
    /// Terminal size, if known.
    pub size: Option<TerminalSize>,
}

/// The transport that established a connection. This is an acceptor-owned
/// security fact, separate from client-advertised presentation capabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportKind {
    RawTcp,
    WebSocket,
}

/// Protection established by the configured acceptor. Client input cannot
/// promote a connection to `Protected`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportProtection {
    Plaintext,
    Protected,
}

/// Immutable connection facts established before the sim sees a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectionSecurity {
    pub peer: Option<SocketAddr>,
    pub transport: TransportKind,
    pub protection: TransportProtection,
}

impl ConnectionSecurity {
    pub fn plaintext(peer: Option<SocketAddr>, transport: TransportKind) -> Self {
        Self {
            peer,
            transport,
            protection: TransportProtection::Plaintext,
        }
    }

    pub fn is_loopback(self) -> bool {
        self.peer.is_some_and(|peer| peer.ip().is_loopback())
    }
}

/// A request from a connection to the sim. Lifecycle (`Connected`/`Disconnected`)
/// rides the same channel as input so the sim has a single entry point for
/// allocating, driving, and tearing down a session.
#[derive(Debug, Clone)]
pub struct Command {
    pub connection: ConnectionId,
    pub input: Input,
}

#[derive(Clone)]
pub enum Input {
    /// Net opened a connection; carries the advertised capabilities.
    Connected {
        caps: Capabilities,
        security: ConnectionSecurity,
    },
    /// One line of input (the trailing newline already stripped).
    Line(String),
    /// A structured read query from a pointing client (parsed from the WebSocket
    /// JSON envelope by the transport). Answered by an `Outgoing::Reply`; the sim
    /// runs it as a pure read, never through the verb/action path.
    Query(Query),
    /// A credential operation from a transport with a private typed input path.
    Credentials(CredentialRequest),
    /// A canonical act from a structured client: app-defined affordance id plus
    /// complete typed, named inputs. Enters the action path (it mutates and
    /// narrates), unlike a `Query`.
    Perform(Perform),
    /// Net lost the connection (client closed, or net closed it after `Close`).
    Disconnected,
}

impl fmt::Debug for Input {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connected { caps, security } => f
                .debug_struct("Connected")
                .field("caps", caps)
                .field("security", security)
                .finish(),
            Self::Line(_) => f.debug_tuple("Line").field(&"[TEXT]").finish(),
            Self::Query(query) => f.debug_tuple("Query").field(query).finish(),
            Self::Credentials(request) => f.debug_tuple("Credentials").field(request).finish(),
            Self::Perform(perform) => f.debug_tuple("Perform").field(perform).finish(),
            Self::Disconnected => f.write_str("Disconnected"),
        }
    }
}

/// What the sim sends toward connections: content to render, or a presentation
/// directive net executes locally. (Input-mode switching and modal hints will
/// extend this when those land.)
#[derive(Debug, Clone)]
pub enum Outgoing {
    Event(Delivery),
    /// A structured reply to a read query, bound for one connection. Only a
    /// pointing client (WebSocket) provokes one; the transport serializes it to the
    /// JSON envelope, and a telnet connection never receives one.
    Reply(ConnectionId, ServerMsg),
    /// Drop a connection (e.g. after `@quit`). Net flushes any already-queued
    /// content for it first, then closes the socket.
    Close(ConnectionId),
}

/// A fully-resolved event bound for one connection: what actually crosses to net.
/// Audience resolution (and the session floor's direct-to-connection emits)
/// produce these, so an unresolved `Entity`/`Locus` audience can never reach net,
/// it is unrepresentable here. Kept semantic (not pre-rendered) so a richer client
/// can render `text` its own way later; net turns it into wire bytes.
#[derive(Debug, Clone)]
pub struct Delivery {
    pub to: ConnectionId,
    pub kind: EventKind,
    pub text: String,
}

impl Delivery {
    pub fn new(to: ConnectionId, kind: EventKind, text: impl Into<String>) -> Self {
        Delivery {
            to,
            kind,
            text: text.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "lowercase")]
pub enum EventKind {
    /// Server-originated notice (connect banner, shutdown warning).
    System,
    /// Direct response to a command.
    Feedback,
    /// World description (room look, arrivals, things others do).
    Narration,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_ids_stop_before_wrapping() {
        let counter = AtomicU64::new(u64::MAX - 1);
        assert_eq!(
            ConnectionId::next(&counter),
            Some(ConnectionId(u64::MAX - 1))
        );
        for _ in 0..2 {
            assert_eq!(ConnectionId::next(&counter), None);
            assert_eq!(counter.load(Ordering::Relaxed), u64::MAX);
        }
    }

    #[test]
    fn line_input_debug_never_exposes_inline_credentials() {
        let input = Input::Line("@login builder reusable-secret".to_string());
        let debug = format!("{input:?}");
        assert!(!debug.contains("builder"), "{debug}");
        assert!(!debug.contains("reusable-secret"), "{debug}");
    }
}
