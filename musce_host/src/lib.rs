//! The runtime: a single sim thread that owns the `World` and ticks at a fixed
//! cadence, with networking, account work, cold content, and persistence on tokio
//! tasks. The world is loaded before the first tick and saved synchronously on
//! shutdown.

mod accounts;
mod dispatch;
mod interaction;
mod session;

pub use accounts::{AccountView, LoginVeto};
pub use interaction::{Disclosure, InteractionCtx, InteractionPolicy};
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
    /// Maximum observations per tick across all listeners.
    pub observation_capacity: usize,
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
            observation_capacity: musce_action::ObservationQueue::DEFAULT_CAPACITY,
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
    pub settings: Arc<musce_action::SettingRegistry>,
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
        || limits.observation_capacity == 0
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
        config.limits.observation_capacity,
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
        if let Err(reason) = dispatch.check_output() {
            tracing::error!(%reason, "simulation output failed");
            break Err(reason.into());
        }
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
    let snap = world
        .try_snapshot()
        .map_err(|error| format!("world snapshot failed: {error}"))?;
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
mod tests;
