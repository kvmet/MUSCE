//! The transport-agnostic core. A transport turns its byte stream into a
//! `Connection` (a pair of line-oriented halves plus capabilities); everything
//! above this line is identical for TCP, WebSocket, or SSH. The sim never sees
//! any of these types: it speaks only `Command`/`Outgoing` from `musce_proto`.

use std::collections::HashMap;
use std::io;
use std::net::SocketAddr;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

use musce_proto::{
    Capabilities, Command, ConnectionId, ConnectionSecurity, Delivery, Input, Outgoing, ServerMsg,
    TransportKind, TransportProtection,
};

/// A reader half: yields the next input already in the sim's `Input` vocabulary.
/// `None` means end of stream. Framing (a WebSocket frame boundary, a telnet
/// newline) and, for a structured transport, parsing the wire envelope are the
/// transport's concern; the layers above only ever see typed `Input`. A telnet
/// transport only ever yields `Input::Line`; a WebSocket transport also yields
/// `Input::Query` from its JSON envelope.
/// Cancelling `next_input` must preserve partially read input.
pub trait InputReader: Send + 'static {
    fn next_input(&mut self)
    -> impl std::future::Future<Output = io::Result<Option<Input>>> + Send;
}

/// A writer half: renders the sim's output to this transport's wire format. Two
/// kinds cross it: streamed events and structured replies. A telnet writer emits
/// bare text lines for events and drops replies (a line-mode client never asks for
/// one); a WebSocket writer emits a JSON envelope for both. Transport-specific
/// framing lives in the impl.
pub trait EventWriter: Send + 'static {
    fn write_event(
        &mut self,
        ev: &Delivery,
    ) -> impl std::future::Future<Output = io::Result<()>> + Send;

    fn write_reply(
        &mut self,
        reply: &ServerMsg,
    ) -> impl std::future::Future<Output = io::Result<()>> + Send;
}

/// A transport-agnostic established connection. A transport implements this to
/// expose its stream as independent read/write halves (so one task can read and
/// write without aliasing) plus the capabilities it advertises.
pub trait Connection: Send + 'static {
    type Reader: InputReader;
    type Writer: EventWriter;

    fn capabilities(&self) -> Capabilities;
    fn transport_kind(&self) -> TransportKind;
    fn protection(&self) -> TransportProtection;
    fn split(self) -> (Self::Reader, Self::Writer);

    /// Complete transport closure, including any peer acknowledgement.
    fn close(
        reader: &mut Self::Reader,
        writer: &mut Self::Writer,
    ) -> impl std::future::Future<Output = io::Result<()>> + Send;
}

/// What the router pushes into a single connection's mailbox.
#[derive(Debug, Clone)]
pub enum ConnMsg {
    Event(Delivery),
    /// A structured reply to a read query. Only a structured transport can render
    /// it; a line-mode writer drops it.
    Reply(ServerMsg),
    /// Close after the already-queued messages ahead of this drain.
    Close,
}

/// `ConnectionId -> mailbox` for every live connection. The accept loop inserts,
/// the router looks up and removes, the per-connection task removes itself on
/// exit. Locks are held only for the map op, never across an await.
#[derive(Clone)]
pub(crate) struct ConnectionSlot {
    messages: mpsc::Sender<ConnMsg>,
    abort: watch::Sender<bool>,
}

pub(crate) type Registry = Arc<Mutex<HashMap<ConnectionId, ConnectionSlot>>>;

#[derive(Clone)]
pub(crate) struct ServeConfig {
    pub inbox: mpsc::Sender<Command>,
    pub registry: Registry,
    pub outbound_capacity: usize,
    pub write_timeout: Duration,
}

/// Allocate an id for an established connection, register its mailbox, and spawn
/// its `serve_connection` task. Shared by every transport's accept loop: the id
/// comes from one shared counter (`ids`), so two transports running at once
/// never mint the same `ConnectionId` (which is the registry key). A transport
/// calls this once its handshake, if any, has produced a live `Connection`.
pub(crate) fn spawn_serve<C: Connection>(
    conn: C,
    peer: Option<SocketAddr>,
    config: &ServeConfig,
    ids: &Arc<AtomicU64>,
    tasks: &mut JoinSet<()>,
) {
    let Some(id) = ConnectionId::next(ids) else {
        tracing::error!("connection ID space exhausted; refusing connection");
        return;
    };
    let (messages, rx) = mpsc::channel(config.outbound_capacity);
    let (abort, abort_rx) = watch::channel(false);
    config
        .registry
        .lock()
        .unwrap()
        .insert(id, ConnectionSlot { messages, abort });
    tracing::info!(?id, ?peer, "connection opened");
    tasks.spawn(serve_connection(
        id,
        peer,
        conn,
        rx,
        abort_rx,
        config.clone(),
    ));
}

/// Own one connection end to end: announce it, pump input up as `Command`s and
/// rendered events down to the wire, and tear it down. One `select!` loop over
/// the two independent halves, so a `Close` (or EOF) ends the task and drops the
/// socket cleanly. The mailbox `rx` is this connection's slot in the `Registry`.
pub(crate) async fn serve_connection<C: Connection>(
    id: ConnectionId,
    peer: Option<std::net::SocketAddr>,
    conn: C,
    mut rx: mpsc::Receiver<ConnMsg>,
    mut abort: watch::Receiver<bool>,
    config: ServeConfig,
) {
    let caps = conn.capabilities();
    let security = ConnectionSecurity {
        peer,
        transport: conn.transport_kind(),
        protection: conn.protection(),
    };
    let (mut reader, mut writer) = conn.split();

    // The sim allocates a session off this; it is the first thing it hears.
    if config
        .inbox
        .send(Command {
            connection: id,
            input: Input::Connected { caps, security },
        })
        .await
        .is_err()
    {
        config.registry.lock().unwrap().remove(&id);
        return;
    }

    loop {
        tokio::select! {
            changed = abort.changed() => {
                if changed.is_err() || *abort.borrow() {
                    break;
                }
            }
            input = reader.next_input() => match input {
                Ok(Some(input)) => {
                    if config.inbox.send(Command { connection: id, input }).await.is_err() {
                        break; // sim gone
                    }
                }
                Ok(None) => break,                 // client closed
                Err(e) => {
                    tracing::debug!(?id, error = %e, "read error; closing connection");
                    break;
                }
            },
            msg = rx.recv() => match msg {
                Some(ConnMsg::Event(ev)) => {
                    match tokio::time::timeout(config.write_timeout, writer.write_event(&ev)).await {
                        Ok(Ok(())) => {}
                        Ok(Err(e)) => {
                            tracing::debug!(?id, error = %e, "write error; closing connection");
                            break;
                        }
                        Err(_) => {
                            tracing::debug!(?id, "write timed out; closing connection");
                            break;
                        }
                    }
                }
                Some(ConnMsg::Reply(reply)) => {
                    match tokio::time::timeout(config.write_timeout, writer.write_reply(&reply)).await {
                        Ok(Ok(())) => {}
                        Ok(Err(e)) => {
                            tracing::debug!(?id, error = %e, "write error; closing connection");
                            break;
                        }
                        Err(_) => {
                            tracing::debug!(?id, "write timed out; closing connection");
                            break;
                        }
                    }
                }
                Some(ConnMsg::Close) | None => break, // sim asked to close, or router dropped us
            },
        }
    }

    match tokio::time::timeout(crate::CLOSE_TIMEOUT, C::close(&mut reader, &mut writer)).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::debug!(?id, %error, "connection close failed"),
        Err(_) => tracing::debug!(?id, "connection close timed out"),
    }
    config.registry.lock().unwrap().remove(&id);
    let _ = config
        .inbox
        .send(Command {
            connection: id,
            input: Input::Disconnected,
        })
        .await;
}

/// Route one sim message into the destination connection mailbox.
/// Net is a pure pipe: a `Delivery` is already bound to a connection (the action
/// layer's audience resolver expanded `Entity`/`Locus` sim-side), so there is no
/// audience left to route on and an unresolved one cannot reach here by
/// construction.
pub(crate) fn route_event(out: Outgoing, registry: &Registry) {
    match out {
        Outgoing::Event(ev) => send_to(registry, ev.to, ConnMsg::Event(ev)),
        Outgoing::Reply(to, reply) => send_to(registry, to, ConnMsg::Reply(reply)),
        Outgoing::Close(id) => send_to(registry, id, ConnMsg::Close),
    }
}

/// Look up a mailbox (cloning the sender so the lock drops before sending) and
/// deliver. A missing id just means the connection already went away.
fn send_to(registry: &Registry, id: ConnectionId, msg: ConnMsg) {
    let slot = registry.lock().unwrap().get(&id).cloned();
    if let Some(slot) = slot {
        match slot.messages.try_send(msg) {
            Ok(()) => {}
            Err(mpsc::error::TrySendError::Closed(_)) => {
                registry.lock().unwrap().remove(&id);
            }
            Err(mpsc::error::TrySendError::Full(_)) => {
                tracing::warn!(
                    ?id,
                    "connection output limit reached; closing slow consumer"
                );
                registry.lock().unwrap().remove(&id);
                let _ = slot.abort.send(true);
            }
        }
    }
}

pub(crate) fn close_all(registry: &Registry) {
    let slots = registry
        .lock()
        .unwrap()
        .iter()
        .map(|(id, slot)| (*id, slot.clone()))
        .collect::<Vec<_>>();
    for (id, slot) in slots {
        if slot.messages.try_send(ConnMsg::Close).is_err() {
            tracing::debug!(?id, "closing connection without draining a full mailbox");
            registry.lock().unwrap().remove(&id);
            let _ = slot.abort.send(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_output_mailbox_removes_and_aborts_connection() {
        let id = ConnectionId(9);
        let (messages, _rx) = mpsc::channel(1);
        let (abort, abort_rx) = watch::channel(false);
        let registry = Registry::default();
        registry.lock().unwrap().insert(
            id,
            ConnectionSlot {
                messages: messages.clone(),
                abort,
            },
        );
        messages.try_send(ConnMsg::Close).unwrap();

        send_to(
            &registry,
            id,
            ConnMsg::Reply(ServerMsg::Credentials(musce_proto::CredentialReply {
                operation: musce_proto::CredentialKind::Login,
                accepted: false,
                message: "busy".to_string(),
            })),
        );

        assert!(!registry.lock().unwrap().contains_key(&id));
        assert!(*abort_rx.borrow());
    }
}
