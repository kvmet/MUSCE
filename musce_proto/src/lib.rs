//! The wire vocabulary: the types that cross the net <-> sim thread boundary.
//! Each direction is one envelope: the message a client and server exchange, plus
//! the lifecycle that never crosses the wire. Inbound, an [`Incoming`] carries an
//! [`Input`]: `Connected`, a [`ClientMsg`], or `Disconnected`. Outbound, an
//! [`Outgoing`] carries an [`Output`]: a [`ServerMsg`] or `Close`. Both are
//! addressed to one `ConnectionId`, so net routes on the id alone and never sees
//! a world audience. The semantic, world-addressed authoring vocabulary
//! (`Event`/`Audience`) lives in `musce_action`, which resolves it to connections.
//!
//! Transport-free (no tokio) and world-free (no `musce_core`): an entity id
//! crosses as a [`WireId`]. `ClientMsg` and `ServerMsg` derive serde because the
//! WebSocket transport sends them as JSON; a line transport reads and writes only
//! their text variants. The lifecycle variants and connection facts carry no
//! serde, so a client cannot send them.
//!
//! See `docs/architecture/networking-and-sessions.md` and
//! `docs/architecture/mutations.md`.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;

mod render;
mod web;
pub use render::{RenderError, RenderNode};
pub use web::{
    AffordanceValue, ClientMsg, CredentialKind, CredentialOp, CredentialReply, Entity,
    InputCandidates, Lookup, Offer, OfferStatus, ParameterBinding, ParameterDecl, ParameterMode,
    ParameterSort, Perform, Performed, Secret, ServerMsg, SnapshotData, WireId,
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
/// The sim reads it (handed up on connect); it never lives in the world.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Capabilities {
    /// The client can consume a public render tree alongside event text.
    pub structured_output: bool,
    /// Client can render ANSI color.
    pub color: bool,
    /// Client can only do line-mode (no char/raw keystroke mode). A dumb TCP
    /// client is line-only; WebSocket reports `false` here.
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

/// One message from a connection to the sim. Lifecycle (`Connected`/`Disconnected`)
/// rides the same channel as input so the sim has a single entry point for
/// allocating, driving, and tearing down a session.
#[derive(Debug, Clone)]
pub struct Incoming {
    pub connection: ConnectionId,
    pub input: Input,
}

#[derive(Debug, Clone)]
pub enum Input {
    /// Net opened a connection; carries the advertised capabilities.
    Connected {
        caps: Capabilities,
        security: ConnectionSecurity,
    },
    /// One message from the client.
    Client(ClientMsg),
    /// Net lost the connection (client closed, or net closed it after `Close`).
    Disconnected,
}

impl Input {
    /// One line of text input (the trailing newline already stripped).
    pub fn line(line: impl Into<String>) -> Self {
        Input::Client(ClientMsg::Line { line: line.into() })
    }
}

/// What the sim sends to one connection.
#[derive(Debug, Clone)]
pub struct Outgoing {
    pub to: ConnectionId,
    pub output: Output,
}

#[derive(Debug, Clone)]
pub enum Output {
    /// One message for the client. A line transport renders `ServerMsg::Event`
    /// and drops the structured variants.
    Server(ServerMsg),
    /// Drop the connection (e.g. after `@quit`). Net flushes any already-queued
    /// content for it first, then closes the socket.
    Close,
}

impl Outgoing {
    pub fn server(to: ConnectionId, message: ServerMsg) -> Self {
        Outgoing {
            to,
            output: Output::Server(message),
        }
    }

    pub fn event(to: ConnectionId, kind: EventKind, text: impl Into<String>) -> Self {
        Self::server(
            to,
            ServerMsg::Event {
                kind,
                text: text.into(),
                node: None,
            },
        )
    }

    pub fn close(to: ConnectionId) -> Self {
        Outgoing {
            to,
            output: Output::Close,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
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
        let input = Input::line("@login builder reusable-secret");
        let debug = format!("{input:?}");
        assert!(!debug.contains("builder"), "{debug}");
        assert!(!debug.contains("reusable-secret"), "{debug}");
    }
}
