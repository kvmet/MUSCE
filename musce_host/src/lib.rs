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
pub use musce_auth::{AccountId, AccountStatus};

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
    /// Number of cold reads and writes waiting for the store.
    pub cold_capacity: usize,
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
            cold_capacity: 1024,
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

/// Builds the starting world when the store has no live entities.
/// The ID belongs to the active superuser named `operator`, if present.
/// An error stops boot without saving the world. On success the first save
/// includes every seeded entity, including loaded templates.
pub type Seed = fn(&mut World, Option<AccountId>) -> Result<(), String>;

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
    /// Systems run in registration order every tick.
    pub systems: Vec<System>,
    /// Register app components and relations before loading or seeding a world.
    pub register: Register,
    /// Builds and activates the canonical affordance vocabulary once at boot,
    /// after app world-type registration. The runtime injects the resulting
    /// immutable registry into every command and system context.
    pub affordances: BuildAffordances,
    /// Account grants and command gates must resolve names to the same capability IDs.
    pub caps: Arc<CapRegistry>,
    pub settings: Arc<musce_action::SettingRegistry>,
    /// Refuse an otherwise valid login with a reason to show the player.
    /// A panic stops the host after the account worker drains accepted mutations.
    pub login_veto: LoginVeto,
    /// Decode cold bytes into text or an error to show the reader.
    /// A panic stops the host after the cold worker drains accepted writes.
    pub decode_cold: fn(&[u8]) -> Result<String, String>,
    /// Project a tree safe for every session driving this actor. The host
    /// sends the snapshot unchanged and supplies no session verdict here.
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

fn operator_log_enabled() -> bool {
    tracing::event_enabled!(tracing::Level::INFO, message)
}

/// Boot, run the tick loop until `shutdown` is set, then save and stop.
/// The sim thread validates and owns the world. The async host owns the stores
/// and waits for validation before creating the operator.
/// Enable info events for `musce_host` to receive a fresh operator's password.
/// Set `shutdown` and await this future before reusing the store. Cancelling
/// the future can leave already accepted writes in flight.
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

    let (snap_tx, snap_rx) = tokio::sync::mpsc::unbounded_channel::<Snapshot>();
    let (ack_tx, ack_rx) = crossbeam_channel::unbounded::<Ack>();
    let (done_tx, done_rx) = oneshot::channel::<Result<RunReport, String>>();

    let (inbox_tx, inbox_rx) = mpsc::channel::<Incoming>(config.limits.inbox_capacity);
    let (event_tx, event_rx) = mpsc::channel::<Outgoing>(config.limits.event_capacity);

    // Cold replies go straight to the reader through the shared outbox.
    let (cold_tx, cold_rx) = mpsc::channel::<ColdOp>(config.limits.cold_capacity);
    let cold_event_tx = event_tx.clone();
    let decode_cold = app.decode_cold;

    // Account outcomes return to the sim because they change sessions.
    let (account_op_tx, account_op_rx) = mpsc::channel::<AccountOp>(config.limits.account_capacity);
    let (account_result_tx, account_result_rx) = crossbeam_channel::unbounded::<AccountOutcome>();
    let account_caps = app.caps.clone();
    let login_veto = app.login_veto;

    let network_config = config.network.clone();
    let max_password_bytes = config.limits.max_password_bytes;
    let (validated_tx, validated_rx) = oneshot::channel();
    let (start_tx, start_rx) = oneshot::channel();
    let sim = std::thread::Builder::new()
        .name("musce-sim".into())
        .spawn(move || {
            let world = match load_world(loaded, app.register) {
                Ok(world) => world,
                Err(error) => {
                    let _ = validated_tx.send(Err(error));
                    return;
                }
            };
            // A failed bootstrap drops start_tx before the game can seed or save.
            if validated_tx.send(Ok(())).is_err() {
                return;
            }
            let Ok(operator_id) = start_rx.blocking_recv() else {
                return;
            };
            sim_loop(
                world,
                operator_id,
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
        })?;

    let startup = async {
        validated_rx.await??;
        let (operator_id, password) = seed_operator(&store, max_password_bytes).await?;
        if let Some(password) = password {
            let (username, password) = (operator_username(), password.expose());
            tracing::info!(
                "Created superuser account \"{username}\" with password {password}. \
                 In a browser, use the private controls to log in and change the password. \
                 On loopback raw TCP, use \"@login {username} {password}\", then \
                 \"@password {password} <new password>\"."
            );
        }
        musce_net::start(network_config, inbox_tx, event_rx)
            .await
            .map(|network| (network, operator_id))
            .map_err(Into::into)
    };
    let (network, operator_id) = match startup.await {
        Ok(ready) => ready,
        Err(error) => {
            drop(start_tx);
            sim.join().map_err(sim_panic)?;
            return Err(error);
        }
    };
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
    start_tx
        .send(operator_id)
        .map_err(|_| "sim stopped before startup")?;

    // All workers must finish their accepted writes even if the sim failed.
    let report = done_rx.await;
    let persisted = persist.await;
    let cold_ended = cold.await;
    let account_ended = account.await;
    let sim_ended = sim.join();
    let network_result = network.shutdown().await;
    // The writer retains the save cause even if the sim saw a closed snapshot
    // channel before it could receive the failure acknowledgement.
    persisted??;
    let outcome = if let Err(panic) = sim_ended {
        Err(sim_panic(panic))
    } else if let Err(error) = account_ended {
        Err(format!("{ACCOUNT_TASK_STOPPED}: {error}"))
    } else if let Err(error) = cold_ended {
        Err(format!("{COLD_TASK_STOPPED}: {error}"))
    } else {
        report?
    };
    finish_run(outcome, network_result)
}

const ACCOUNT_TASK_STOPPED: &str = "account task stopped";
const COLD_TASK_STOPPED: &str = "cold task stopped";
const OUTBOX_CLOSED: &str = "event outbox closed";

fn sim_panic(payload: Box<dyn std::any::Any + Send>) -> String {
    let cause = payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied())
        .unwrap_or("non-string panic");
    format!("sim thread panicked: {cause}")
}

fn finish_run(
    outcome: Result<RunReport, String>,
    network: std::io::Result<()>,
) -> Result<RunReport, Box<dyn std::error::Error + Send + Sync>> {
    match (outcome, network) {
        (Err(reason), Err(error)) if reason != OUTBOX_CLOSED => {
            Err(format!("{reason}. Network shutdown also failed: {error}").into())
        }
        (_, Err(error)) => Err(error.into()),
        (result, Ok(())) => result.map_err(Into::into),
    }
}

fn validate_config(config: &Config) -> Result<(), std::io::Error> {
    let limits = &config.limits;
    for (name, capacity) in [
        ("inbox_capacity", limits.inbox_capacity),
        ("event_capacity", limits.event_capacity),
        ("account_capacity", limits.account_capacity),
        ("cold_capacity", limits.cold_capacity),
    ] {
        if !(1..=tokio::sync::Semaphore::MAX_PERMITS).contains(&capacity) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("{name} must be positive and within the channel limit"),
            ));
        }
    }
    if config.save_every == 0
        || config.tick_interval.is_zero()
        || limits.observation_capacity == 0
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

/// A single consumer keeps reads and writes to each key in issue order.
/// After a decoder panic, finish accepted writes before resuming the panic.
async fn cold_task(
    store: WorldStore,
    mut cold_rx: mpsc::Receiver<ColdOp>,
    event_tx: mpsc::Sender<Outgoing>,
    decode: fn(&[u8]) -> Result<String, String>,
) {
    const READ_UNAVAILABLE: &str = "Reading is unavailable.";
    let mut decoder_panic = None;
    while let Some(op) = cold_rx.recv().await {
        let outgoing = match op {
            ColdOp::Read { conn, .. } if decoder_panic.is_some() => {
                Outgoing::event(conn, EventKind::Feedback, READ_UNAVAILABLE)
            }
            ColdOp::Read { key, conn, kind } => {
                let (kind, body) = match store.kv_get(&key).await {
                    Ok(Some(bytes)) => match std::panic::catch_unwind(|| decode(&bytes)) {
                        Ok(Ok(text)) => (kind, text),
                        Ok(Err(line)) => (EventKind::Feedback, line),
                        Err(panic) => {
                            cold_rx.close();
                            decoder_panic = Some(panic);
                            (EventKind::Feedback, READ_UNAVAILABLE.into())
                        }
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
    if let Some(panic) = decoder_panic {
        std::panic::resume_unwind(panic);
    }
}

fn load_world(mut loaded: Loaded, register: Register) -> Result<World, String> {
    let mut world = World::new();
    register(&mut world);
    if let Err(msg) = migrate_blobs(loaded.schema_version, &mut loaded.entities) {
        tracing::error!(
            from = loaded.schema_version,
            to = SCHEMA_VERSION,
            "no persisted-world migration path; refusing to boot"
        );
        return Err(msg);
    }

    if let Err(e) = world.load(&loaded.entities, loaded.next_id) {
        tracing::error!(error = %e, "failed to load persisted world; refusing to boot");
        return Err(format!(
            "failed to load persisted world: {e}; refusing to boot"
        ));
    }
    // Migrated entities must reach the store even without gameplay changes.
    if loaded.schema_version != SCHEMA_VERSION {
        world.mark_all_dirty();
    }
    Ok(world)
}

#[allow(
    clippy::too_many_arguments,
    reason = "Each channel endpoint moves into the sim once"
)]
fn sim_loop(
    mut world: World,
    operator_id: Option<AccountId>,
    snap_tx: UnboundedSender<Snapshot>,
    ack_rx: Receiver<Ack>,
    mut inbox_rx: mpsc::Receiver<Incoming>,
    event_tx: mpsc::Sender<Outgoing>,
    cold_tx: mpsc::Sender<ColdOp>,
    account_op_tx: mpsc::Sender<AccountOp>,
    account_result_rx: Receiver<AccountOutcome>,
    shutdown: Arc<AtomicBool>,
    config: Config,
    app: App,
    done_tx: oneshot::Sender<Result<RunReport, String>>,
) {
    if done_tx.is_closed() {
        return;
    }
    if world.entity_count() == 0 {
        if let Err(error) = (app.seed)(&mut world, operator_id) {
            let _ = done_tx.send(Err(format!("failed to seed world: {error}")));
            return;
        }
        // A seed can load a template whose rows start clean.
        world.mark_all_dirty();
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
        if done_tx.is_closed() {
            return;
        }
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

        // Quiet ticks can lose a worker or networking without sending anything.
        if account_op_tx.is_closed() {
            break Err(ACCOUNT_TASK_STOPPED.into());
        }
        if cold_tx.is_closed() {
            break Err(COLD_TASK_STOPPED.into());
        }
        if event_tx.is_closed() {
            break Err(OUTBOX_CLOSED.into());
        }

        if shutdown.load(Ordering::Relaxed) {
            break save_on_shutdown(
                &mut world,
                &snap_tx,
                &ack_rx,
                &mut pending_saves,
                &mut saves,
                &done_tx,
            );
        }

        let start = Instant::now();
        let ctx = TickCtx {
            tick,
            now: SystemTime::now(),
        };

        let mut output_error = None;
        let mut emit = |out| {
            if let Err(error) = event_tx.try_send(out) {
                let reason = match error {
                    mpsc::error::TrySendError::Full(_) => "event outbox reached its limit",
                    mpsc::error::TrySendError::Closed(_) => OUTBOX_CLOSED,
                };
                if output_error.is_none() {
                    tracing::error!(%reason, "cannot deliver output; stopping sim");
                    output_error = Some(reason.to_string());
                }
            }
        };

        // Apply completed logins before processing this tick's commands.
        while let Ok(outcome) = account_result_rx.try_recv() {
            dispatch.apply_account_outcome(outcome, &mut emit);
        }

        // Commands that waited for their actor's next action run before new input.
        let ops = dispatch.start_tick(&mut world, &mut emit);
        route_host_ops(ops, &mut dispatch, &cold_tx, &account_op_tx, &mut emit);

        for _ in 0..config.limits.max_incoming_per_tick {
            let Ok(incoming) = inbox_rx.try_recv() else {
                break;
            };
            let ops = dispatch.handle(incoming, &mut world, &mut emit);
            route_host_ops(ops, &mut dispatch, &cold_tx, &account_op_tx, &mut emit);
        }

        dispatch.run_systems(&mut world, &ctx, &mut emit);
        if done_tx.is_closed() {
            return;
        }
        if let Err(reason) = dispatch.check_output() {
            tracing::error!(%reason, "simulation output failed");
            break Err(reason.into());
        }
        if let Some(error) = output_error {
            break Err(error);
        }

        since_save += 1;
        if since_save >= config.save_every {
            if let Err(error) = send_snapshot(
                &mut world,
                &snap_tx,
                &mut pending_saves,
                &mut saves,
                &done_tx,
            ) {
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

/// Commands have already run. A refusal applies only to the queued work.
fn route_host_ops(
    ops: Vec<HostOp>,
    dispatch: &mut Dispatch,
    cold_tx: &mpsc::Sender<ColdOp>,
    account_op_tx: &mpsc::Sender<AccountOp>,
    emit: &mut impl FnMut(Outgoing),
) {
    for op in ops {
        match op {
            HostOp::Cold(conn, requests) => match cold_tx.try_reserve_many(requests.len()) {
                Ok(permits) => {
                    for (permit, request) in permits.zip(requests) {
                        permit.send(request);
                    }
                }
                Err(error) => {
                    let line = match error {
                        mpsc::error::TrySendError::Full(_) => {
                            "Storage is busy. No reads or writes were queued for this command."
                        }
                        mpsc::error::TrySendError::Closed(_) => "Storage is unavailable.",
                    };
                    emit(Outgoing::event(conn, EventKind::Feedback, line));
                }
            },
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

/// Accept only the current schema until a transform can commit converted rows
/// and advance the version together. Ordinary saves require the current version.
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
    done_tx: &oneshot::Sender<Result<RunReport, String>>,
) -> Result<(), String> {
    let snap = world
        .try_snapshot()
        .map_err(|error| format!("world snapshot failed: {error}"))?;
    // App serializers can run past cancellation.
    if done_tx.is_closed() {
        return Err("host cancelled during snapshot capture".into());
    }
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
    done_tx: &oneshot::Sender<Result<RunReport, String>>,
) -> Result<(), String> {
    // A failed prior save makes the final delta unsafe to commit.
    while *pending > 0 {
        let ack = ack_rx
            .recv()
            .map_err(|_| "persistence acknowledgement channel closed")?;
        apply_ack(world, ack, pending)?;
    }
    if done_tx.is_closed() {
        return Err("host cancelled before final save".into());
    }
    send_snapshot(world, snap_tx, pending, saves, done_tx)?;
    let ack = ack_rx
        .recv()
        .map_err(|_| "final save acknowledgement channel closed")?;
    apply_ack(world, ack, pending).map_err(|error| format!("final world save failed: {error}"))
}

#[cfg(test)]
mod tests;
