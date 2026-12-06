//! The runtime: a single sim thread that owns the `World` and ticks at a fixed
//! cadence, with networking, account work, cold content, and persistence on tokio
//! tasks. The world is loaded before the first tick and saved synchronously on
//! shutdown.

mod accounts;
mod dispatch;
mod interaction;
mod session;

pub use accounts::{AccountView, LoginVeto};
pub use interaction::{InteractionCtx, InteractionPolicy};
pub use musce_auth::AccountId;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use crossbeam_channel::{Receiver, Sender, TryRecvError};
use musce_action::{AffordanceRegistry, CapRegistry, ColdOp, CommandTable, RegistryError, System};
use musce_core::{EntityBlob, EntityId, Snapshot, World};
use musce_persistence::{AccountStore, KvStore, Loaded, Persistence, SCHEMA_VERSION, WorldStore};
use musce_proto::{EventKind, Incoming, Outgoing};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;

use crate::accounts::{AccountOp, AccountOutcome, account_task, operator_username, seed_operator};
use crate::dispatch::{Dispatch, HostOp};

pub use musce_net::{NetworkConfig, NetworkLimits, TcpListenerConfig, WebSocketListenerConfig};

/// Base tick period. 100ms = 10 Hz. Change here to retune the heartbeat.
pub const TICK_INTERVAL: Duration = Duration::from_millis(100);
/// Periodic snapshot cadence, in ticks. Tick-count (not wall-clock) so it stays
/// deterministic. ~every 5 s at the default tick rate.
pub const SAVE_EVERY: u32 = 50;
/// Default TCP listen address for the line-mode transport.
pub const LISTEN_ADDR: &str = "127.0.0.1:4000";
/// Default listen address for the WebSocket transport (the web client).
pub const WS_LISTEN_ADDR: &str = "127.0.0.1:4001";

#[derive(Debug, Clone)]
pub struct RuntimeLimits {
    pub inbox_capacity: usize,
    pub event_capacity: usize,
    pub account_capacity: usize,
    pub max_incoming_per_tick: usize,
    /// The most bare commands one connection may have waiting to run.
    pub max_queued_commands: usize,
    pub max_password_bytes: usize,
}

impl Default for RuntimeLimits {
    fn default() -> Self {
        Self {
            inbox_capacity: 1024,
            event_capacity: 1024,
            account_capacity: 64,
            max_incoming_per_tick: 128,
            max_queued_commands: 16,
            max_password_bytes: 1024,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub tick_interval: Duration,
    pub save_every: u32,
    pub network: NetworkConfig,
    pub limits: RuntimeLimits,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            tick_interval: TICK_INTERVAL,
            save_every: SAVE_EVERY,
            network: NetworkConfig {
                tcp: Some(TcpListenerConfig {
                    addr: LISTEN_ADDR.parse().expect("valid default listen addr"),
                    max_line_bytes: 16 * 1024,
                }),
                websocket: Some(WebSocketListenerConfig {
                    addr: WS_LISTEN_ADDR
                        .parse()
                        .expect("valid default ws listen addr"),
                    allowed_origins: vec![
                        "http://localhost:5173".to_string(),
                        "http://127.0.0.1:5173".to_string(),
                    ],
                    allow_missing_origin: true,
                    max_message_bytes: 1024 * 1024,
                    max_frame_bytes: 256 * 1024,
                }),
                limits: NetworkLimits {
                    max_connections: 1024,
                    max_pending_handshakes: 64,
                    outbound_capacity: 256,
                    handshake_timeout: Duration::from_secs(10),
                    write_timeout: Duration::from_secs(10),
                },
            },
            limits: RuntimeLimits::default(),
        }
    }
}

impl Config {
    pub fn headless() -> Self {
        let mut config = Self::default();
        config.network.tcp = None;
        config.network.websocket = None;
        config
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RunReport {
    pub ticks: u64,
    pub saves: u64,
}

/// Builds the starting world when the database loads empty; a loaded world is
/// left untouched.
pub type Seed = fn(&mut World);

/// The `@play` policy: which actor a connection comes to drive for the authenticated
/// account, or for a guest when the account is `None`. Pure selection; the floor
/// records the attachment as session state. Returns `None` if the app has no
/// character to give that principal.
pub type ChooseActor = fn(&World, Option<AccountId>) -> Option<EntityId>;

/// World-type registration the runtime runs against a fresh `World` before it
/// loads or seeds, so an app's own component types are known to the deserializer
/// (registration must precede deserialization) and persist thereafter. Engine
/// components register themselves in `World::new`; this is where an app adds its.
pub type Register = fn(&mut World);

/// Build the app's immutable canonical affordance registry after all world types
/// have been registered. Capability ids come from the same frozen vocabulary as
/// command gates, so an affordance gate and an account grant cannot drift.
pub type BuildAffordances = fn(&World, &CapRegistry) -> Result<AffordanceRegistry, RegistryError>;

/// The whole of what the runtime needs from an app: its bare and admin verb
/// registries, its world seed, and its `@play` actor-choice policy. A plain struct
/// of values plus fn pointers; the runtime never depends on a particular app,
/// only on this. The account floor (`@quit`/`@who`/`@help`) stays engine; only
/// `@play`'s choice of actor is app policy, which is why `choose_actor` is the
/// one floor concern the app injects. `CommandTable`, `Gate`, and dispatch are
/// engine mechanism; the app owns which verbs each table holds and their prose.
/// See `docs/architecture/engine-and-app.md`.
pub struct App {
    /// Bare in-app verbs, driven through the embodiment frame.
    pub commands: CommandTable,
    /// `@`-namespace admin/builder verbs, capability-gated, driven through the admin
    /// frame. Empty for an app with no builder surface.
    pub admin: CommandTable,
    pub seed: Seed,
    pub choose_actor: ChooseActor,
    /// Tick-loop systems, run in order every tick through the phase pipeline. A
    /// `Vec` so the runtime runs N by construction; empty for an app with no
    /// simulation.
    pub systems: Vec<System>,
    /// Registers the app's own component/relation types on a fresh world, before
    /// load or seed. The runtime calls this so a wanderer (or any app type)
    /// deserializes and persists. No-op for an app that adds no types.
    pub register: Register,
    /// Builds and activates the canonical affordance vocabulary once at boot,
    /// after app world-type registration. The runtime injects the resulting
    /// immutable registry into every command and system context.
    pub affordances: BuildAffordances,
    /// The app's capability vocabulary, interned to `CapId`s while it wired its
    /// gates. Shared (`Arc`) so the off-thread account task resolves an account's
    /// grant names against the same registry the gates use, so a gate's id and a
    /// grant's id denote the same capability. Immutable once the app is built (all
    /// registration happens during construction). Empty for an app with no
    /// capability-gated verbs. See `docs/architecture/authorization.md`.
    pub caps: Arc<CapRegistry>,
    /// The app's login veto, run off-thread after a connection's account passes the
    /// engine's hard gate (`Disabled` refused): `Ok(())` admits, `Err(reason)`
    /// refuses with a shown reason. It can only further restrict, never lift a hard
    /// refusal. An app that does not gate logins uses `|_| Ok(())`. See
    /// `docs/architecture/authorization.md`.
    pub login_veto: LoginVeto,
    /// Turns a cold-store value's opaque bytes into the text delivered to a reader.
    /// Injected because decoding is app knowledge (the app encoded the bytes on
    /// write), so the engine's cold task never interprets a cold value: it calls
    /// this. `Ok` is the body to deliver, `Err` a line shown when the bytes will not
    /// decode. The reference app reads UTF-8; an app with a different cold encoding
    /// supplies its own. See `docs/architecture/persistence.md`.
    pub decode_cold: fn(&[u8]) -> Result<String, String>,
    /// Project the world into a pointing client's containment snapshot for an
    /// actor: the perceivable tree rooted at its room, with each entity's name and
    /// kinds. App policy, because names and kinds are app vocabulary; the engine
    /// only routes the lookup to it. Returns the wire snapshot the reply
    /// carries. See `docs/architecture/networking-and-sessions.md`.
    pub snapshot: fn(&World, EntityId) -> musce_proto::SnapshotData,
    /// App policy for the pointing front end. Concrete affordances and their handlers
    /// live only in `affordances`; this chooses exposed partial actions and
    /// candidates and validates untrusted client bindings.
    pub interactions: InteractionPolicy,
}

/// Per-tick context handed to systems. Carries both clocks: `tick` (deterministic
/// sim time, the default for app logic) and `now` (wall-clock, for real-world
/// scheduling). Captured once per tick so every system sees the same instant.
pub struct TickCtx {
    pub tick: u64,
    pub now: SystemTime,
}

/// A completed save confirms deletes. A failed save restores dirty ids and stops
/// the sim, because later queued deltas may depend on that save.
enum Ack {
    Saved(Vec<EntityId>),
    Failed { dirty: Vec<EntityId>, error: String },
}

/// Boot, run the tick loop until `shutdown` is set, then save and stop. The
/// `World` is built and owned entirely by the sim thread. Both stores load here,
/// in the async context, before the sim thread exists; the sim receives plain
/// data and never holds a store.
pub async fn run(
    store: WorldStore,
    config: Config,
    shutdown: Arc<AtomicBool>,
    app: App,
) -> Result<RunReport, Box<dyn std::error::Error + Send + Sync>> {
    validate_config(&config)?;
    store.init().await?;
    store.kv_init().await?; // the cold content table shares the world's store
    store.accounts_init().await?; // accounts share the world's store, own table
    let loaded = store.load().await?; // boot load, before any tick

    // Checked after a successful load, so a store that failed to read never mints
    // an operator over unread accounts. This log line is the one place the
    // generated password is shown.
    if let Some(password) = seed_operator(&store).await? {
        let (username, password) = (operator_username(), password.expose());
        tracing::info!(
            "Created superuser account \"{username}\" with password {password}. Log in \
             with \"@login {username} {password}\", then set a new password with \
             \"@password {password} <new password>\"."
        );
    }

    let (snap_tx, snap_rx) = tokio::sync::mpsc::unbounded_channel::<Snapshot>();
    let (ack_tx, ack_rx) = crossbeam_channel::unbounded::<Ack>();
    let (done_tx, done_rx) = oneshot::channel::<Result<RunReport, String>>();

    // The net <-> sim boundary: bounded incoming messages in, bounded events out.
    let (inbox_tx, inbox_rx) = mpsc::channel::<Incoming>(config.limits.inbox_capacity);
    let (event_tx, event_rx) = mpsc::channel::<Outgoing>(config.limits.event_capacity);

    // The cold-store boundary: cold requests out (tokio mpsc, drained by the cold
    // task, which holds the store the sim never does). Its results ride the same
    // event outbox straight to the reader, so the sim never sees the completion.
    let (cold_tx, cold_rx) = tokio::sync::mpsc::unbounded_channel::<ColdOp>();
    let cold_event_tx = event_tx.clone();
    // A fn pointer, copied out before `app` moves into the sim thread.
    let decode_cold = app.decode_cold;

    // The account boundary: ops out to the off-thread account task, outcomes back to
    // the *sim* (unlike cold results, which go straight to the reader) because they
    // mutate sim-owned session state. Copied out before `app` moves into the sim.
    let (account_op_tx, account_op_rx) = mpsc::channel::<AccountOp>(config.limits.account_capacity);
    let (account_result_tx, account_result_rx) = crossbeam_channel::unbounded::<AccountOutcome>();
    let account_caps = app.caps.clone();
    let login_veto = app.login_veto;

    let network = musce_net::start(config.network.clone(), inbox_tx, event_rx).await?;
    tracing::info!(bound = ?network.bound(), "networking started");

    let persist = tokio::spawn(persistence_task(store.clone(), snap_rx, ack_tx));
    let cold = tokio::spawn(cold_task(
        store.clone(),
        cold_rx,
        cold_event_tx,
        decode_cold,
    ));
    let account = tokio::spawn(account_task(
        store.clone(),
        account_caps,
        login_veto,
        account_op_rx,
        account_result_tx,
    ));

    let sim = std::thread::Builder::new()
        .name("musce-sim".into())
        .spawn(move || {
            sim_loop(
                loaded,
                snap_tx,
                ack_rx,
                inbox_rx,
                event_tx,
                cold_tx,
                account_op_tx,
                account_result_rx,
                shutdown,
                config,
                app,
                done_tx,
            )
        })
        .expect("spawn sim thread");

    // Drain background work even when boot or the final save fails.
    let report = done_rx.await;
    let persisted = persist.await; // ends once the sim thread drops snap_tx
    // The cold and account tasks end when the sim drops their op senders; awaiting
    // drains any buffered work (a final `inscribe`'s bytes, an in-flight account
    // upsert) to durability, the same reason the snapshot writer is awaited.
    let cold_ended = cold.await;
    let account_ended = account.await;
    let _ = sim.join();
    let network_result = network.shutdown().await;
    // The writer retains the save cause even if the sim saw a closed snapshot
    // channel before it could receive the failure acknowledgement.
    persisted??;
    network_result?;
    // A join error holds the panic that ended the task, which the sim cannot see.
    if let Err(error) = account_ended {
        return Err(format!("{ACCOUNT_TASK_STOPPED}: {error}").into());
    }
    if let Err(error) = cold_ended {
        return Err(format!("{COLD_TASK_STOPPED}: {error}").into());
    }
    report?.map_err(Box::<dyn std::error::Error + Send + Sync>::from)
}

const ACCOUNT_TASK_STOPPED: &str = "account task stopped";
const COLD_TASK_STOPPED: &str = "cold task stopped";

fn validate_config(config: &Config) -> Result<(), std::io::Error> {
    let limits = &config.limits;
    if config.save_every == 0
        || config.tick_interval.is_zero()
        || limits.inbox_capacity == 0
        || limits.event_capacity == 0
        || limits.account_capacity == 0
        || limits.max_incoming_per_tick == 0
        || limits.max_queued_commands == 0
        || limits.max_password_bytes == 0
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "host intervals and limits must be greater than zero",
        ));
    }
    Ok(())
}

/// Saves in order and stops on the first error, before any dependent delta writes.
async fn persistence_task(
    store: WorldStore,
    mut snap_rx: UnboundedReceiver<Snapshot>,
    ack_tx: Sender<Ack>,
) -> musce_persistence::Result<()> {
    while let Some(snap) = snap_rx.recv().await {
        match store.save(&snap).await {
            Ok(()) => {
                let _ = ack_tx.send(Ack::Saved(snap.deletes));
            }
            Err(e) => {
                tracing::error!(error = %e, "snapshot save failed; stopping persistence writer");
                let dirty = snap.entities.iter().map(|b| b.id).collect();
                let _ = ack_tx.send(Ack::Failed {
                    dirty,
                    error: e.to_string(),
                });
                return Err(e);
            }
        }
    }
    Ok(())
}

/// Serves cold-store requests off the sim thread: this task is the only holder of
/// the store on the async side. A `Read` fetches the key, hands the bytes to the
/// app's `decode` (the engine interprets nothing), and delivers the result to the
/// reader's connection through the shared event outbox; a `Write` overwrites the
/// key and acks. Output waits for bounded outbox capacity. The task ends when the
/// sim drops the request sender.
///
/// Ordering invariant: cold ops for the same key are applied in issue order, so a
/// read observes a preceding write (read-your-writes) and two writes cannot reorder
/// into a lost update. Today this is free: one task draining one channel is a total
/// order. If the cold path is ever parallelized for throughput (several workers, or a
/// store read-pool once `SqliteStore` leaves `max_connections(1)`), it must preserve
/// *per-key* order, e.g. route by `hash(key)` so one key stays on one worker while
/// distinct keys run concurrently. This is independent of world sharding: a parallel
/// cold path needs it even unsharded, and a zone-sharded world without a parallel
/// cold path does not.
async fn cold_task(
    store: WorldStore,
    mut cold_rx: UnboundedReceiver<ColdOp>,
    event_tx: mpsc::Sender<Outgoing>,
    decode: fn(&[u8]) -> Result<String, String>,
) {
    while let Some(op) = cold_rx.recv().await {
        let outgoing = match op {
            ColdOp::Read { key, conn, kind } => {
                let (kind, body) = match store.kv_get(&key).await {
                    // The value is opaque bytes; only the app knows how to read
                    // them, so decoding is the injected app fn, never done here.
                    Ok(Some(bytes)) => match decode(&bytes) {
                        Ok(text) => (kind, text),
                        Err(line) => (EventKind::Feedback, line),
                    },
                    Ok(None) => (
                        EventKind::Feedback,
                        "There is nothing written here.".to_string(),
                    ),
                    Err(e) => {
                        tracing::error!(%key, error = %e, "cold read failed");
                        (
                            EventKind::Feedback,
                            "The words swim and refuse to resolve.".to_string(),
                        )
                    }
                };
                Outgoing::event(conn, kind, body)
            }
            ColdOp::Write { key, bytes, conn } => {
                let line = match store.kv_put(&key, &bytes).await {
                    Ok(()) => "You finish writing.",
                    Err(e) => {
                        tracing::error!(%key, error = %e, "cold write failed");
                        "The ink will not take."
                    }
                };
                Outgoing::event(conn, EventKind::Feedback, line)
            }
        };
        let _ = event_tx.send(outgoing).await;
    }
}

#[allow(clippy::too_many_arguments)]
fn sim_loop(
    loaded: Loaded,
    snap_tx: UnboundedSender<Snapshot>,
    ack_rx: Receiver<Ack>,
    mut inbox_rx: mpsc::Receiver<Incoming>,
    event_tx: mpsc::Sender<Outgoing>,
    cold_tx: UnboundedSender<ColdOp>,
    account_op_tx: mpsc::Sender<AccountOp>,
    account_result_rx: Receiver<AccountOutcome>,
    shutdown: Arc<AtomicBool>,
    config: Config,
    app: App,
    done_tx: oneshot::Sender<Result<RunReport, String>>,
) {
    let mut world = World::new();
    // The app's own component types must be registered before the deserializer
    // can read them, so this runs before load (and before seed).
    (app.register)(&mut world);

    // Bring persisted blobs up to the current schema before deserializing them.
    let mut entities = loaded.entities;
    if let Err(msg) = migrate_blobs(loaded.schema_version, &mut entities) {
        tracing::error!(
            from = loaded.schema_version,
            to = SCHEMA_VERSION,
            "no persisted-world migration path; refusing to boot"
        );
        let _ = done_tx.send(Err(msg));
        return;
    }

    if let Err(e) = world.load(&entities, loaded.next_id) {
        // Blobs the current schema cannot read (a removed or renamed component
        // with no migration). Refuse to boot rather than run an empty world and
        // reissue ids from 1, which the next save would write over the persisted
        // entities. Failing here leaves the stored world untouched.
        let msg = format!("failed to load persisted world: {e}; refusing to boot");
        tracing::error!(error = %e, "failed to load persisted world; refusing to boot");
        let _ = done_tx.send(Err(msg));
        return;
    }
    // A load leaves the world clean (the store already matches it), so a delta
    // snapshot writes nothing until something mutates. The exception is a migration:
    // if the stored schema differed, the in-memory world holds the migrated form but
    // the store still holds the old rows, so mark every entity dirty to re-persist
    // the migration on the next save.
    if loaded.schema_version != SCHEMA_VERSION {
        world.mark_all_dirty();
    }

    // First boot against an empty database: lay down the app's starter world so
    // there is ground truth to play. A loaded world is left untouched.
    if entities.is_empty() {
        (app.seed)(&mut world);
        tracing::info!("seeded starter world");
    }

    let credential_limits = session::CredentialLimits {
        password_bytes: config.limits.max_password_bytes,
    };
    let mut dispatch = match Dispatch::with_limits(
        app,
        &world,
        credential_limits,
        config.limits.max_queued_commands,
    ) {
        Ok(dispatch) => dispatch,
        Err(e) => {
            let msg = format!("failed to build affordance registry: {e}; refusing to boot");
            tracing::error!(error = %e, "failed to build affordance registry; refusing to boot");
            let _ = done_tx.send(Err(msg));
            return;
        }
    };
    let mut tick: u64 = 0;
    let mut since_save: u32 = 0;
    let mut pending_saves: u32 = 0;
    let mut saves: u64 = 0;

    let result = 'ticks: loop {
        // Apply any saves that completed since last tick.
        loop {
            match ack_rx.try_recv() {
                Ok(ack) => {
                    if let Err(error) = apply_ack(&mut world, ack, &mut pending_saves) {
                        break 'ticks Err(error);
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    break 'ticks Err("persistence acknowledgement channel closed".into());
                }
            }
        }

        // Each task ends only after the sim drops its sender, so a closed channel
        // here means the task failed and its requests would go unanswered.
        if account_op_tx.is_closed() {
            break Err(ACCOUNT_TASK_STOPPED.into());
        }
        if cold_tx.is_closed() {
            break Err(COLD_TASK_STOPPED.into());
        }

        if shutdown.load(Ordering::Relaxed) {
            break save_on_shutdown(
                &mut world,
                &snap_tx,
                &ack_rx,
                &mut pending_saves,
                &mut saves,
            );
        }

        let start = Instant::now();
        let ctx = TickCtx {
            tick,
            now: SystemTime::now(),
        };

        // One emit sink for the whole tick, shared by the dispatcher and the
        // system pipeline: both route semantic output to the same outbox.
        let mut output_error = None;
        let mut emit = |out| {
            if let Err(error) = event_tx.try_send(out) {
                let reason = match error {
                    mpsc::error::TrySendError::Full(_) => "event outbox reached its limit",
                    mpsc::error::TrySendError::Closed(_) => "event outbox closed",
                };
                if output_error.is_none() {
                    tracing::error!(%reason, "cannot deliver output; stopping sim");
                    output_error = Some(reason.to_string());
                }
            }
        };

        // Apply account outcomes from the off-thread task: each feeds a line back
        // and may bind or refresh a session. Applied before draining the inbox so a
        // login that completed last tick is in force for this tick's messages.
        while let Ok(outcome) = account_result_rx.try_recv() {
            dispatch.apply_account_outcome(outcome, &mut emit);
        }

        // Commands that waited for their actor's next action run before new input.
        let ops = dispatch.start_tick(&mut world, &mut emit);
        route_host_ops(ops, &mut dispatch, &cold_tx, &account_op_tx, &mut emit);

        // Drain the inbox: the only entry point for external mutation. The loop
        // holds no command knowledge; it hands each incoming message to the dispatcher
        // and routes the host ops that come back.
        for _ in 0..config.limits.max_incoming_per_tick {
            let Ok(incoming) = inbox_rx.try_recv() else {
                break;
            };
            let ops = dispatch.handle(incoming, &mut world, &mut emit);
            route_host_ops(ops, &mut dispatch, &cold_tx, &account_op_tx, &mut emit);
        }

        dispatch.run_systems(&mut world, &ctx, &mut emit);
        if let Some(error) = output_error {
            break Err(error);
        }

        since_save += 1;
        if since_save >= config.save_every {
            if let Err(error) = send_snapshot(&mut world, &snap_tx, &mut pending_saves, &mut saves)
            {
                break Err(error);
            }
            since_save = 0;
        }

        tick += 1;

        if let Some(remaining) = config.tick_interval.checked_sub(start.elapsed()) {
            std::thread::sleep(remaining);
        }
    };

    let _ = done_tx.send(result.map(|()| RunReport { ticks: tick, saves }));
}

/// Send each host op to the task that owns its resource: a cold read/write to the
/// cold task, an account op to the account task, exactly as snapshots flow to the
/// persistence task.
fn route_host_ops(
    ops: Vec<HostOp>,
    dispatch: &mut Dispatch,
    cold_tx: &UnboundedSender<ColdOp>,
    account_op_tx: &mpsc::Sender<AccountOp>,
    emit: &mut impl FnMut(Outgoing),
) {
    for op in ops {
        match op {
            HostOp::Cold(c) => {
                if cold_tx.send(c).is_err() {
                    tracing::error!("cold request channel closed; dropping request");
                }
            }
            HostOp::Account(a) => {
                if let Err(error) = account_op_tx.try_send(a) {
                    let outcome = match error {
                        mpsc::error::TrySendError::Full(op) => {
                            op.refused("Authentication service is busy.")
                        }
                        mpsc::error::TrySendError::Closed(op) => {
                            op.refused("Authentication service is unavailable.")
                        }
                    };
                    dispatch.apply_account_outcome(outcome, emit);
                }
            }
        }
    }
}

/// Bring loaded blobs from their stored schema version up to the current one, in
/// place, before they are deserialized. This is the seam where schema evolution
/// lives: renaming or reshaping a persisted component means bumping
/// `SCHEMA_VERSION` and adding a transform here, keyed by the version it migrates
/// from. No transforms exist yet (the schema has only ever been at version 1), so
/// a current-version world is a no-op and every other version is a hard boot
/// failure. Loading unknown blobs unchanged could succeed and let the next save
/// falsely stamp them as current. See `docs/architecture/persistence.md`.
fn migrate_blobs(from: u32, _entities: &mut Vec<EntityBlob>) -> Result<(), String> {
    if from == SCHEMA_VERSION {
        return Ok(());
    }
    Err(format!(
        "no persisted-world migration from schema {from} to {SCHEMA_VERSION}; refusing to boot"
    ))
}

fn apply_ack(world: &mut World, ack: Ack, pending: &mut u32) -> Result<(), String> {
    *pending = pending.saturating_sub(1);
    match ack {
        Ack::Saved(deletes) => {
            world.confirm_saved(&deletes);
            Ok(())
        }
        Ack::Failed { dirty, error } => {
            world.remark_dirty(&dirty);
            Err(error)
        }
    }
}

fn send_snapshot(
    world: &mut World,
    snap_tx: &UnboundedSender<Snapshot>,
    pending: &mut u32,
    saves: &mut u64,
) -> Result<(), String> {
    let snap = world.snapshot();
    if let Err(error) = snap_tx.send(snap) {
        let dirty: Vec<_> = error.0.entities.iter().map(|entity| entity.id).collect();
        world.remark_dirty(&dirty);
        return Err("persistence channel closed; world was not saved".into());
    }
    *pending += 1;
    *saves += 1;
    Ok(())
}

fn save_on_shutdown(
    world: &mut World,
    snap_tx: &UnboundedSender<Snapshot>,
    ack_rx: &Receiver<Ack>,
    pending: &mut u32,
    saves: &mut u64,
) -> Result<(), String> {
    // A failed prior save makes the final delta unsafe to commit.
    while *pending > 0 {
        let ack = ack_rx
            .recv()
            .map_err(|_| "persistence acknowledgement channel closed")?;
        apply_ack(world, ack, pending)?;
    }
    send_snapshot(world, snap_tx, pending, saves)?;
    let ack = ack_rx
        .recv()
        .map_err(|_| "final save acknowledgement channel closed")?;
    apply_ack(world, ack, pending).map_err(|error| format!("final world save failed: {error}"))
}

#[cfg(test)]
mod tests {
    mod malformed_storage;
    mod networking;
    mod persistence;

    use super::*;
    use musce_core::EntityBuilder;
    use musce_core::{Description, Locus, World};

    static SYSTEM_RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    fn count_system(_: &mut musce_action::SystemCtx<'_>) {
        SYSTEM_RUNS.fetch_add(1, Ordering::Relaxed);
    }

    /// An engine-only `App`: no verbs, a no-op seed, a `choose_actor` that picks
    /// nothing, no systems, and a no-op `register`. The runtime, not app content,
    /// is what this crate tests, so the lifecycle test needs only a `App`-shaped
    /// value to hand `run`.
    fn test_app() -> App {
        App {
            commands: CommandTable::new(),
            admin: CommandTable::new(),
            seed: |_| {},
            choose_actor: |_, _| None,
            systems: vec![],
            register: |_| {},
            affordances: |world, _| AffordanceRegistry::empty(world),
            caps: Arc::new(CapRegistry::new()),
            login_veto: |_| Ok(()),
            decode_cold: |_| Ok(String::new()),
            snapshot: |_, _| musce_proto::SnapshotData {
                root: musce_proto::WireId(0),
                actor: musce_proto::WireId(0),
                entities: Vec::new(),
            },
            interactions: InteractionPolicy::none(),
        }
    }

    fn headless_config(tick_interval: Duration, save_every: u32) -> Config {
        let mut config = Config::headless();
        config.tick_interval = tick_interval;
        config.save_every = save_every;
        config
    }

    #[tokio::test]
    async fn continuous_input_cannot_starve_tick_systems() {
        SYSTEM_RUNS.store(0, Ordering::Relaxed);
        let (snap_tx, mut snap_rx) = tokio::sync::mpsc::unbounded_channel::<Snapshot>();
        let (ack_tx, ack_rx) = crossbeam_channel::unbounded();
        let (inbox_tx, inbox_rx) = tokio::sync::mpsc::channel(8);
        let (event_tx, _event_rx) = tokio::sync::mpsc::channel(32);
        let (cold_tx, _cold_rx) = tokio::sync::mpsc::unbounded_channel();
        let (account_tx, _account_rx) = tokio::sync::mpsc::channel(8);
        let (_result_tx, result_rx) = crossbeam_channel::unbounded();
        let (done_tx, done_rx) = oneshot::channel();
        let shutdown = Arc::new(AtomicBool::new(false));
        let mut app = test_app();
        app.systems = vec![count_system];
        let mut config = headless_config(Duration::from_millis(1), 10_000);
        config.limits.max_incoming_per_tick = 1;
        let persistence = tokio::spawn(async move {
            while let Some(snapshot) = snap_rx.recv().await {
                if ack_tx.send(Ack::Saved(snapshot.deletes)).is_err() {
                    break;
                }
            }
        });

        let producer = tokio::spawn(async move {
            while inbox_tx
                .send(Incoming {
                    connection: musce_proto::ConnectionId(1),
                    input: musce_proto::Input::Disconnected,
                })
                .await
                .is_ok()
            {}
        });
        let sim_shutdown = shutdown.clone();
        let sim = tokio::task::spawn_blocking(move || {
            sim_loop(
                Loaded {
                    entities: Vec::new(),
                    next_id: 1,
                    schema_version: SCHEMA_VERSION,
                },
                snap_tx,
                ack_rx,
                inbox_rx,
                event_tx,
                cold_tx,
                account_tx,
                result_rx,
                sim_shutdown,
                config,
                app,
                done_tx,
            );
        });
        tokio::time::sleep(Duration::from_millis(30)).await;
        shutdown.store(true, Ordering::Relaxed);
        let _ = done_rx.await;
        sim.await.unwrap();
        producer.await.unwrap();
        persistence.await.unwrap();
        assert!(SYSTEM_RUNS.load(Ordering::Relaxed) >= 2);
    }

    #[tokio::test]
    async fn output_overflow_stops_the_sim_instead_of_hiding_loss() {
        let (snap_tx, _snap_rx) = tokio::sync::mpsc::unbounded_channel::<Snapshot>();
        let (_ack_tx, ack_rx) = crossbeam_channel::unbounded();
        let (inbox_tx, inbox_rx) = tokio::sync::mpsc::channel(8);
        let (event_tx, _event_rx) = tokio::sync::mpsc::channel(1);
        let (cold_tx, _cold_rx) = tokio::sync::mpsc::unbounded_channel();
        let (account_tx, _account_rx) = tokio::sync::mpsc::channel(8);
        let (_result_tx, result_rx) = crossbeam_channel::unbounded();
        let (done_tx, done_rx) = oneshot::channel();
        for connection in [1, 2] {
            inbox_tx
                .send(Incoming {
                    connection: musce_proto::ConnectionId(connection),
                    input: musce_proto::Input::Connected {
                        caps: musce_proto::Capabilities {
                            color: false,
                            line_mode_only: true,
                            size: None,
                        },
                        security: musce_proto::ConnectionSecurity::plaintext(
                            Some("127.0.0.1:4000".parse().unwrap()),
                            musce_proto::TransportKind::RawTcp,
                        ),
                    },
                })
                .await
                .unwrap();
        }
        drop(inbox_tx);
        let sim = tokio::task::spawn_blocking(move || {
            sim_loop(
                Loaded {
                    entities: Vec::new(),
                    next_id: 1,
                    schema_version: SCHEMA_VERSION,
                },
                snap_tx,
                ack_rx,
                inbox_rx,
                event_tx,
                cold_tx,
                account_tx,
                result_rx,
                Arc::new(AtomicBool::new(false)),
                headless_config(Duration::from_millis(1), 10_000),
                test_app(),
                done_tx,
            );
        });

        let result = tokio::time::timeout(Duration::from_secs(2), done_rx)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(result.unwrap_err(), "event outbox reached its limit");
        sim.await.unwrap();
    }

    /// The delta is drained at snapshot time, so a failed save must re-dirty it or
    /// the change is lost. `apply_ack` restores it: the next
    /// snapshot re-serializes the entity.
    #[test]
    fn a_failed_ack_re_dirties_the_delta() {
        let mut world = World::new();
        let mut b = EntityBuilder::new();
        b.add(Description("a thing".into()));
        let id = world.spawn(b).unwrap();

        let snap = world.snapshot(); // drains {id}
        assert!(world.snapshot().entities.is_empty(), "delta drained");

        let dirty: Vec<_> = snap.entities.iter().map(|e| e.id).collect();
        let mut pending = 1;
        assert!(
            apply_ack(
                &mut world,
                Ack::Failed {
                    dirty,
                    error: "write failed".into()
                },
                &mut pending
            )
            .is_err()
        );
        assert_eq!(pending, 0);

        let retry: Vec<_> = world.snapshot().entities.iter().map(|e| e.id).collect();
        assert_eq!(
            retry,
            vec![id],
            "a failed delta re-enters the next snapshot"
        );
    }

    #[tokio::test]
    async fn failed_final_save_must_not_report_success() {
        runtime_save_failure(true).await;
    }

    #[tokio::test]
    async fn failed_periodic_save_stops_without_shutdown_signal() {
        runtime_save_failure(false).await;
    }

    async fn runtime_save_failure(shutdown_requested: bool) {
        let path = std::env::temp_dir().join(format!(
            "musce-host-shutdown-{}-{shutdown_requested}.sqlite",
            std::process::id()
        ));
        let store = WorldStore::connect(&format!("sqlite://{}", path.display()))
            .await
            .unwrap();
        store.init().await.unwrap();
        store.kv_init().await.unwrap();
        store.accounts_init().await.unwrap();
        store.save(&World::new().snapshot()).await.unwrap();
        assert!(seed_operator(&store).await.unwrap().is_some());
        let readonly = WorldStore::connect(&format!("sqlite://{}?mode=ro", path.display()))
            .await
            .unwrap();
        assert!(
            readonly.save(&World::new().snapshot()).await.is_err(),
            "fault injection must reject writes"
        );
        let mut app = test_app();
        app.seed = |world| {
            let mut b = EntityBuilder::new();
            b.add(Description("unsaved entity".into()));
            world.spawn(b).unwrap();
        };
        let config = headless_config(Duration::from_millis(1), 1);
        let shutdown = Arc::new(AtomicBool::new(shutdown_requested));
        let mut running = Box::pin(run(readonly, config, shutdown.clone(), app));
        let result = tokio::time::timeout(Duration::from_secs(5), running.as_mut()).await;
        if result.is_err() {
            shutdown.store(true, Ordering::Relaxed);
            let _ = running.await;
        }
        let error = result
            .expect("runtime must stop after save failure")
            .unwrap_err();
        assert!(
            store.load().await.unwrap().entities.is_empty(),
            "failed save must leave the database empty"
        );
        std::fs::remove_file(&path).unwrap();
        assert!(
            error.downcast_ref::<musce_persistence::Error>().is_some(),
            "original save error was replaced: {error}"
        );
        assert!(error.to_string().contains("readonly"), "{error}");
    }

    #[test]
    fn shutdown_rejects_closed_persistence_channels() {
        for (close_snapshot, pending) in [(true, 0), (false, 0), (false, 1)] {
            let mut world = World::new();
            let mut builder = EntityBuilder::new();
            builder.add(Description("unsaved".into()));
            let id = world.spawn(builder).unwrap();
            let (snap_tx, snap_rx) = tokio::sync::mpsc::unbounded_channel();
            let (ack_tx, ack_rx) = crossbeam_channel::unbounded();
            drop(ack_tx);
            if close_snapshot {
                drop(snap_rx);
            }
            let mut pending = pending;
            let mut saves = 0;
            let error = save_on_shutdown(&mut world, &snap_tx, &ack_rx, &mut pending, &mut saves)
                .unwrap_err();
            assert!(error.contains("channel closed"), "{error}");
            if close_snapshot {
                assert_eq!(saves, 0);
                assert_eq!(pending, 0);
                assert_eq!(world.snapshot().entities[0].id, id);
            }
        }
    }

    #[tokio::test]
    async fn shutdown_stops_on_pending_failure() {
        let store = WorldStore::connect("sqlite::memory:").await.unwrap();
        store.init().await.unwrap();
        let mut world = World::new();
        let mut builder = EntityBuilder::new();
        builder.add(Description("unchanged since failed save".into()));
        let unchanged = world.spawn(builder).unwrap();
        let mut builder = EntityBuilder::new();
        builder.add(Description("old value".into()));
        let changed = world.spawn(builder).unwrap();
        let removed = world.spawn(EntityBuilder::new()).unwrap();
        store.save(&world.snapshot()).await.unwrap();
        world
            .modify::<Description>(unchanged, |value| value.0 = "pending value".into())
            .unwrap();
        world
            .modify::<Description>(changed, |value| value.0 = "intermediate".into())
            .unwrap();
        world.despawn(removed);
        let failed = world.snapshot();
        world
            .modify::<Description>(changed, |value| value.0 = "latest".into())
            .unwrap();

        let (snap_tx, mut snap_rx) = tokio::sync::mpsc::unbounded_channel();
        let (ack_tx, ack_rx) = crossbeam_channel::unbounded();
        let sim = tokio::task::spawn_blocking(move || {
            let mut pending = 2;
            let mut saves = 2;
            let error = save_on_shutdown(&mut world, &snap_tx, &ack_rx, &mut pending, &mut saves)
                .unwrap_err();
            assert_eq!(error, "injected periodic failure");
            assert_eq!(pending, 1);
            assert_eq!(saves, 2);
        });
        ack_tx
            .send(Ack::Failed {
                dirty: failed.entities.iter().map(|entity| entity.id).collect(),
                error: "injected periodic failure".into(),
            })
            .unwrap();
        drop(ack_tx);
        sim.await.unwrap();
        assert!(
            snap_rx.recv().await.is_none(),
            "no final delta after failure"
        );

        let loaded = store.load().await.unwrap();
        let mut recovered = World::new();
        recovered.load(&loaded.entities, loaded.next_id).unwrap();
        assert_eq!(
            recovered.get::<Description>(unchanged).unwrap().0,
            "unchanged since failed save"
        );
        assert_eq!(
            recovered.get::<Description>(changed).unwrap().0,
            "old value"
        );
        assert!(recovered.contains(removed));
    }

    #[test]
    fn unknown_schema_version_has_no_implicit_migration() {
        let mut entities = Vec::new();
        assert!(migrate_blobs(SCHEMA_VERSION, &mut entities).is_ok());
        assert!(migrate_blobs(SCHEMA_VERSION + 1, &mut entities).is_err());
        assert!(migrate_blobs(SCHEMA_VERSION.saturating_sub(1), &mut entities).is_err());
    }

    #[tokio::test]
    async fn boot_tick_save_shutdown_lifecycle() {
        let store = WorldStore::connect("sqlite::memory:").await.unwrap();
        store.init().await.unwrap();

        // Seed a world (hall containing a thing) into the store.
        {
            let mut w = World::new();
            let mut b = EntityBuilder::new();
            b.add(Locus);
            let hall = w.spawn(b).unwrap();
            let mut b = EntityBuilder::new();
            b.add(Description("a thing".into()));
            let thing = w.spawn(b).unwrap();
            w.move_entity(thing, hall).unwrap();
            store.save(&w.snapshot()).await.unwrap();
        }

        let shutdown = Arc::new(AtomicBool::new(false));
        {
            let shutdown = shutdown.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(80)).await;
                shutdown.store(true, Ordering::Relaxed);
            });
        }

        let config = headless_config(Duration::from_millis(10), 2);
        let report = run(store.clone(), config, shutdown, test_app())
            .await
            .unwrap();

        // Shutdown always saves at least once, regardless of timing.
        assert!(report.saves >= 1);

        // The world survived boot-load + shutdown-save through the DB.
        let loaded = store.load().await.unwrap();
        assert_eq!(loaded.entities.len(), 2);
    }

    /// A persisted world the current schema cannot read makes the runtime refuse
    /// to boot (returns an error) rather than run empty and reissue ids that the
    /// next save would write over the stored entities. The stored world is left
    /// intact.
    #[tokio::test]
    async fn refuses_to_boot_on_an_unreadable_world() {
        use musce_core::{EntityBlob, EntityId, Json, Map};

        let store = WorldStore::connect("sqlite::memory:").await.unwrap();
        store.init().await.unwrap();

        // Persist an otherwise-valid entity carrying a component tag no app
        // registers, so load fails on the unknown tag. A hand-built snapshot writes
        // it (the normal save path only emits known tags); save does not interpret
        // component tags. The `id` component keeps it structurally valid so
        // it is the *unknown tag*, not a missing Id, that refuses the boot.
        let mut data = Map::new();
        data.insert("id".into(), Json::from(1u64));
        data.insert("nonexistent_component".into(), Json::Null);
        let snap = Snapshot {
            entities: vec![EntityBlob {
                id: EntityId(1),
                zone: None,
                data: Json::Object(data),
            }],
            deletes: vec![],
            next_id: 2,
        };
        store.save(&snap).await.unwrap();

        let shutdown = Arc::new(AtomicBool::new(false));
        let config = headless_config(Duration::from_millis(10), 1000);
        let result = run(store.clone(), config, shutdown, test_app()).await;
        assert!(
            result.is_err(),
            "boot should fail on an unreadable world, got: {result:?}"
        );

        // Refused before any save, so the stored entity is untouched.
        assert_eq!(store.load().await.unwrap().entities.len(), 1);
    }
}
