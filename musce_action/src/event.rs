//! The semantic, world-addressed output vocabulary verbs and handlers author against. An
//! `Event` names *what* to say and *who* should perceive it (an `Audience`); the
//! resolver turns that into per-connection [`Delivery`]s. This lives in
//! the action layer, not `musce_proto`, because `Audience::Entity`/`Locus` address
//! world entities and never cross to net: they are resolved to connections here,
//! before output leaves the sim.

use std::sync::Arc;

use crate::{Present, RenderError, Settings};
use musce_core::EntityId;
use musce_proto::EventKind;

#[derive(Clone)]
pub enum Body {
    Text(String),
    View(Arc<dyn Present>),
}

impl std::fmt::Debug for Body {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text(text) => text.fmt(f),
            Self::View(_) => f.write_str("View"),
        }
    }
}

impl Body {
    pub fn text(&self, settings: &Settings) -> Result<String, RenderError> {
        match self {
            Self::Text(text) => Ok(text.clone()),
            Self::View(view) => view.render(settings).text(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Event {
    pub to: Audience,
    pub kind: EventKind,
    pub body: Body,
}

impl Event {
    pub fn present(to: Audience, kind: EventKind, view: impl Present) -> Self {
        Self {
            to,
            kind,
            body: Body::View(Arc::new(view)),
        }
    }

    /// Convenience for the common case: text aimed at one connection.
    pub fn to_connection(
        id: musce_proto::ConnectionId,
        kind: EventKind,
        text: impl Into<String>,
    ) -> Self {
        Event {
            to: Audience::Connection(id),
            kind,
            body: Body::Text(text.into()),
        }
    }

    /// Text aimed at everyone directly within a locus (a scope boundary; the
    /// reference app's rooms are loci). The audience resolver expands this into
    /// per-connection deliveries; net never sees it.
    pub fn to_locus(locus: EntityId, kind: EventKind, text: impl Into<String>) -> Self {
        Event {
            to: Audience::Locus(locus),
            kind,
            body: Body::Text(text.into()),
        }
    }

    /// Text aimed at one entity, resolved to the connection(s) driving it. The
    /// resolver expands this like `to_locus`; if the entity drives no connection it
    /// reaches no one. Net never sees it.
    pub fn to_entity(entity: EntityId, kind: EventKind, text: impl Into<String>) -> Self {
        Event {
            to: Audience::Entity(entity),
            kind,
            body: Body::Text(text.into()),
        }
    }
}

/// An event resolved to one connection: the only output the action layer hands
/// the host. It has no form for closing a connection or answering a typed
/// client message, so a verb or handler cannot do either.
#[derive(Debug, Clone)]
pub struct Delivery {
    pub to: musce_proto::ConnectionId,
    pub kind: EventKind,
    pub body: Body,
}

/// Who an event is for. `Entity`/`Locus` are resolved to `Connection`s by the
/// audience resolver (it needs world state and the connection-to-entity map)
/// before output reaches net, which only ever routes an already-resolved
/// `Delivery`. A `Locus` is a scope boundary: the event reaches every connection
/// whose actor stands directly within it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Audience {
    Connection(musce_proto::ConnectionId),
    Entity(EntityId),
    Locus(EntityId),
}
