//! The transport-agnostic core. A transport turns its byte stream into a
//! `Connection` (a pair of line-oriented halves plus capabilities); everything
//! above this line is identical for TCP, WebSocket, or SSH. The sim never sees
//! any of these types: it speaks only `Incoming`/`Outgoing` from `musce_proto`.

use std::collections::HashMap;
use std::io;
use std::net::SocketAddr;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;

use musce_proto::{
    Capabilities, ConnectionId, ConnectionSecurity, Incoming, Input, Outgoing, Output, ServerMsg,
    TransportKind, TransportProtection,
};

/// A reader half: yields the next input already in the sim's `Input` vocabulary.
/// `None` means end of stream. Framing (a WebSocket frame boundary, a telnet
/// newline) and, for a structured transport, parsing the wire envelope are the
/// transport's concern; the layers above only ever see typed `Input`. A telnet
/// transport only ever yields a `ClientMsg::Line`; a WebSocket transport yields
/// every `ClientMsg` from its JSON envelope.
/// Cancelling `next_input` must preserve partially read input.
pub trait InputReader: Send + 'static {
    fn next_input(&mut self)
    -> impl std::future::Future<Output = io::Result<Option<Input>>> + Send;
}

/// A writer half: renders one server message in this transport's wire format. A
/// telnet writer emits `ServerMsg::Event` as a bare text line and drops the
/// structured variants (a line-mode client never asks for one); a WebSocket
/// writer emits every message as a JSON envelope.
pub trait MessageWriter: Send + 'static {
    fn write(
        &mut self,
        message: &ServerMsg,
    ) -> impl std::future::Future<Output = io::Result<()>> + Send;
}

/// A transport-agnostic established connection. A transport implements this to
/// expose its stream as independent read/write halves (so one task can read and
/// write without aliasing) plus the capabilities it advertises.
pub trait Connection: Send + 'static {
    type Reader: InputReader;
    type Writer: MessageWriter;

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

/// Removing a slot drops the only sender, so the writer drains before EOF.
pub(crate) struct ConnectionSlot {
    messages: mpsc::Sender<ServerMsg>,
    abort: oneshot::Sender<()>,
}

pub(crate) type Registry = Arc<Mutex<HashMap<ConnectionId, ConnectionSlot>>>;

#[derive(Clone)]
pub(crate) struct ServeConfig {
    pub inbox: mpsc::Sender<Incoming>,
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
    let (abort, abort_rx) = oneshot::channel();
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

/// Announce the connection, drive both halves, then report disconnection.
pub(crate) async fn serve_connection<C: Connection>(
    id: ConnectionId,
    peer: Option<std::net::SocketAddr>,
    conn: C,
    rx: mpsc::Receiver<ServerMsg>,
    abort: oneshot::Receiver<()>,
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
        .send(Incoming {
            connection: id,
            input: Input::Connected { caps, security },
        })
        .await
        .is_err()
    {
        config.registry.lock().unwrap().remove(&id);
        return;
    }

    // A dropped abort sender or closed inbox disables only that branch.
    // The input future keeps its place in the inbox queue across writes.
    tokio::select! {
        Ok(()) = abort => {}
        Ok(()) = forward_input(id, &mut reader, &config.inbox) => {}
        () = write_messages(id, &mut writer, rx, config.write_timeout) => {}
    }

    match tokio::time::timeout(crate::CLOSE_TIMEOUT, C::close(&mut reader, &mut writer)).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::debug!(?id, %error, "connection close failed"),
        Err(_) => tracing::debug!(?id, "connection close timed out"),
    }
    config.registry.lock().unwrap().remove(&id);
    let _ = config
        .inbox
        .send(Incoming {
            connection: id,
            input: Input::Disconnected,
        })
        .await;
}

async fn forward_input(
    id: ConnectionId,
    reader: &mut impl InputReader,
    inbox: &mpsc::Sender<Incoming>,
) -> Result<(), mpsc::error::SendError<Incoming>> {
    loop {
        let input = match reader.next_input().await {
            Ok(Some(input)) => input,
            Ok(None) => return Ok(()),
            Err(e) => {
                tracing::debug!(?id, error = %e, "read error; closing connection");
                return Ok(());
            }
        };
        let incoming = Incoming {
            connection: id,
            input,
        };
        inbox.send(incoming).await?;
    }
}

async fn write_messages(
    id: ConnectionId,
    writer: &mut impl MessageWriter,
    mut rx: mpsc::Receiver<ServerMsg>,
    write_timeout: Duration,
) {
    while let Some(message) = rx.recv().await {
        match tokio::time::timeout(write_timeout, writer.write(&message)).await {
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
}

/// Route one sim message into the destination connection mailbox.
pub(crate) fn route_event(out: Outgoing, registry: &Registry) {
    let id = out.to;
    let mut slots = registry.lock().unwrap();
    let message = match out.output {
        Output::Server(message) => message,
        Output::Close => {
            slots.remove(&id);
            return;
        }
    };

    let Some(slot) = slots.get(&id) else {
        return;
    };
    match slot.messages.try_send(message) {
        Ok(()) => {}
        Err(mpsc::error::TrySendError::Closed(_)) => {
            slots.remove(&id);
        }
        Err(mpsc::error::TrySendError::Full(_)) => {
            let slot = slots.remove(&id).unwrap();
            drop(slots);
            let _ = slot.abort.send(());
            tracing::warn!(
                ?id,
                "connection output limit reached; closing slow consumer"
            );
        }
    }
}

pub(crate) fn close_all(registry: &Registry) {
    registry.lock().unwrap().clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use musce_proto::EventKind;

    const ID: ConnectionId = ConnectionId(9);

    fn full_mailbox() -> (Registry, mpsc::Receiver<ServerMsg>, oneshot::Receiver<()>) {
        let (messages, rx) = mpsc::channel(1);
        let (abort, abort_rx) = oneshot::channel();
        let registry = Registry::default();
        registry
            .lock()
            .unwrap()
            .insert(ID, ConnectionSlot { messages, abort });
        route_event(
            Outgoing::event(ID, EventKind::Feedback, "goodbye"),
            &registry,
        );
        (registry, rx, abort_rx)
    }

    #[test]
    fn close_drains_a_full_mailbox_and_stops_routing() {
        let (registry, mut rx, mut abort) = full_mailbox();
        route_event(Outgoing::close(ID), &registry);
        route_event(Outgoing::event(ID, EventKind::Feedback, "late"), &registry);
        route_event(Outgoing::close(ID), &registry);

        assert_eq!(abort.try_recv(), Err(oneshot::error::TryRecvError::Closed));
        assert!(matches!(rx.try_recv(), Ok(ServerMsg::Event { text, .. }) if text == "goodbye"));
        assert!(matches!(
            rx.try_recv(),
            Err(mpsc::error::TryRecvError::Disconnected)
        ));
    }

    #[test]
    fn shutdown_drains_a_full_mailbox() {
        let (registry, mut rx, mut abort) = full_mailbox();
        close_all(&registry);

        assert_eq!(abort.try_recv(), Err(oneshot::error::TryRecvError::Closed));
        assert!(matches!(rx.try_recv(), Ok(ServerMsg::Event { text, .. }) if text == "goodbye"));
        assert!(matches!(
            rx.try_recv(),
            Err(mpsc::error::TryRecvError::Disconnected)
        ));
    }

    #[test]
    fn excess_data_removes_and_aborts_connection() {
        let (registry, _rx, mut abort) = full_mailbox();
        route_event(
            Outgoing::event(ID, EventKind::Feedback, "excess"),
            &registry,
        );

        assert!(!registry.lock().unwrap().contains_key(&ID));
        abort.try_recv().unwrap();
    }
}
