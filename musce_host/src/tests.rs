mod lifecycle;
mod malformed_storage;
mod networking;
mod persistence;

use super::*;
use musce_core::EntityBuilder;
use musce_core::{Description, Locus, World};
use std::sync::atomic::AtomicUsize;
use tracing::span::{Attributes, Id, Record};

static SYSTEM_RUNS: AtomicUsize = AtomicUsize::new(0);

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
        seed: |_, _| Ok(()),
        choose_actor: |_, _| None,
        systems: vec![],
        register: |_| {},
        affordances: |world, _| AffordanceRegistry::empty(world),
        caps: Arc::new(CapRegistry::new()),
        settings: Default::default(),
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

async fn insert_operator(store: &WorldStore) {
    static PASSWORD: std::sync::LazyLock<musce_auth::Credential> =
        std::sync::LazyLock::new(|| musce_auth::Credential::hash("fixture").unwrap());
    let mut operator = musce_auth::Account::new(operator_username());
    operator.su = true;
    operator.credential = Some(PASSWORD.clone());
    store.account_upsert(&operator).await.unwrap();
}

async fn test_store() -> WorldStore {
    WorldStore::connect("sqlite::memory:", "test", 1)
        .await
        .unwrap()
}

async fn store_with_operator() -> WorldStore {
    let store = test_store().await;
    store.accounts_init().await.unwrap();
    insert_operator(&store).await;
    store
}

struct OperatorLog {
    host_info: bool,
    passwords: Arc<AtomicUsize>,
}

impl tracing::Subscriber for OperatorLog {
    // Concurrent tests install different filters on their own runtime threads.
    fn register_callsite(
        &self,
        _: &'static tracing::Metadata<'static>,
    ) -> tracing::subscriber::Interest {
        tracing::subscriber::Interest::sometimes()
    }

    fn enabled(&self, meta: &tracing::Metadata<'_>) -> bool {
        let host_info = meta.is_event()
            && meta.target() == "musce_host"
            && meta.level() == &tracing::Level::INFO
            && meta.fields().field("message").is_some();
        host_info == self.host_info
    }

    fn event(&self, event: &tracing::Event<'_>) {
        event.record(
            &mut |field: &tracing::field::Field, value: &dyn std::fmt::Debug| {
                if field.name() != "message" {
                    return;
                }
                let message = format!("{value:?}");
                if message.contains("@login operator ") {
                    assert!(message.contains("browser"));
                    assert!(message.contains("private"));
                    assert!(message.contains("loopback raw TCP"));
                    self.passwords.fetch_add(1, Ordering::Relaxed);
                }
            },
        );
    }

    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}

pub(crate) fn enable_operator_log() -> tracing::subscriber::DefaultGuard {
    tracing::subscriber::set_default(OperatorLog {
        host_info: true,
        passwords: Arc::default(),
    })
}

struct TestSim {
    inbox_tx: mpsc::Sender<Incoming>,
    event_rx: mpsc::Receiver<Outgoing>,
    cold_rx: mpsc::Receiver<ColdOp>,
    snap_rx: UnboundedReceiver<Snapshot>,
    ack_tx: Sender<Ack>,
    shutdown: Arc<AtomicBool>,
    done_rx: oneshot::Receiver<Result<RunReport, String>>,
    sim: tokio::task::JoinHandle<()>,
    account_rx: mpsc::Receiver<AccountOp>,
    result_tx: Sender<AccountOutcome>,
}

fn start_sim(config: Config, app: App) -> TestSim {
    let (snap_tx, snap_rx) = mpsc::unbounded_channel();
    let (ack_tx, ack_rx) = crossbeam_channel::unbounded();
    let (inbox_tx, inbox_rx) = mpsc::channel(config.limits.inbox_capacity);
    let (event_tx, event_rx) = mpsc::channel(config.limits.event_capacity);
    let (cold_tx, cold_rx) = mpsc::channel(config.limits.cold_capacity);
    let (account_tx, account_rx) = mpsc::channel(config.limits.account_capacity);
    let (result_tx, result_rx) = crossbeam_channel::unbounded();
    let (done_tx, done_rx) = oneshot::channel();
    let shutdown = Arc::new(AtomicBool::new(false));
    let sim_shutdown = shutdown.clone();
    let sim = tokio::task::spawn_blocking(move || {
        sim_loop(
            World::new(),
            None,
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
    TestSim {
        inbox_tx,
        event_rx,
        cold_rx,
        snap_rx,
        ack_tx,
        shutdown,
        done_rx,
        sim,
        account_rx,
        result_tx,
    }
}

#[tokio::test]
async fn continuous_input_cannot_starve_tick_systems() {
    SYSTEM_RUNS.store(0, Ordering::Relaxed);
    let mut app = test_app();
    app.systems = vec![count_system];
    let mut config = headless_config(Duration::from_millis(1), 10_000);
    config.limits.max_incoming_per_tick = 1;
    config.limits.inbox_capacity = 8;
    let mut host = start_sim(config, app);
    let persistence = tokio::spawn(async move {
        while let Some(snapshot) = host.snap_rx.recv().await {
            if host.ack_tx.send(Ack::Saved(snapshot.deletes)).is_err() {
                break;
            }
        }
    });

    let producer = tokio::spawn(async move {
        while host
            .inbox_tx
            .send(Incoming {
                connection: musce_proto::ConnectionId(1),
                input: musce_proto::Input::Disconnected,
            })
            .await
            .is_ok()
        {}
    });
    tokio::time::sleep(Duration::from_millis(30)).await;
    host.shutdown.store(true, Ordering::Relaxed);
    host.done_rx.await.unwrap().unwrap();
    host.sim.await.unwrap();
    producer.await.unwrap();
    persistence.await.unwrap();
    assert!(SYSTEM_RUNS.load(Ordering::Relaxed) >= 2);
}

#[tokio::test]
async fn aborting_a_quiet_host_releases_the_sim_and_account_task() {
    static TICKED: tokio::sync::Notify = tokio::sync::Notify::const_new();
    let mut app = test_app();
    app.systems.push(|_| TICKED.notify_one());
    let caps = Arc::downgrade(&app.caps);
    let shutdown = Arc::new(AtomicBool::new(false));
    let running = tokio::spawn(run(
        store_with_operator().await,
        headless_config(Duration::from_millis(5), 10_000),
        shutdown.clone(),
        app,
    ));
    tokio::time::timeout(Duration::from_secs(5), TICKED.notified())
        .await
        .expect("host never ticked");
    running.abort();
    assert!(running.await.unwrap_err().is_cancelled());
    // The sim and the account task each hold the app's capability registry.
    let released = tokio::time::timeout(Duration::from_secs(2), async {
        while caps.strong_count() > 0 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await;
    shutdown.store(true, Ordering::Relaxed);
    released.expect("aborting the host left workers running");
}

#[tokio::test]
async fn cancellation_during_a_system_skips_the_periodic_save_and_next_tick() {
    static ENTERED: tokio::sync::Notify = tokio::sync::Notify::const_new();
    static RELEASE: std::sync::OnceLock<Receiver<()>> = std::sync::OnceLock::new();
    let (release, wait) = crossbeam_channel::bounded(1);
    RELEASE.set(wait).unwrap();
    let mut app = test_app();
    app.systems.push(|ctx| {
        assert_eq!(ctx.tick, 0, "cancelled sim ran another tick");
        ctx.world.spawn(EntityBuilder::new()).unwrap();
        ENTERED.notify_one();
        RELEASE
            .get()
            .unwrap()
            .recv_timeout(Duration::from_secs(5))
            .unwrap();
    });
    let host = start_sim(headless_config(Duration::from_millis(1), 1), app);
    tokio::time::timeout(Duration::from_secs(2), ENTERED.notified())
        .await
        .unwrap();
    drop(host.done_rx);
    release.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(2), host.sim)
        .await
        .unwrap()
        .unwrap();
    assert!(
        host.snap_rx.is_empty(),
        "cancelled tick submitted a periodic save"
    );
    assert!(host.cold_rx.is_closed());
    assert!(host.account_rx.is_closed());
}

#[tokio::test]
async fn a_quiet_sim_detects_network_loss() {
    let mut host = start_sim(headless_config(Duration::from_millis(1), 1), test_app());
    tokio::time::timeout(Duration::from_secs(2), host.snap_rx.recv())
        .await
        .unwrap()
        .unwrap();
    drop(host.event_rx);
    let error = tokio::time::timeout(Duration::from_secs(2), host.done_rx)
        .await
        .expect("network loss did not stop the sim")
        .unwrap()
        .unwrap_err();
    host.sim.await.unwrap();
    assert!(error.contains("event outbox closed"), "{error}");
}

#[tokio::test]
async fn output_overflow_stops_the_sim_instead_of_hiding_loss() {
    assert_eq!(
        overflow(test_app(), 2).await,
        "event outbox reached its limit"
    );
}

#[tokio::test]
async fn observation_overflow_stops_the_sim_without_connections() {
    struct Noise;
    impl musce_action::Present for Noise {
        fn render(&self, _: &musce_action::Settings) -> musce_action::RenderNode {
            panic!("no connections")
        }
    }
    let mut app = test_app();
    app.systems.push(|ctx| {
        let listener = ctx.world.spawn(EntityBuilder::new()).unwrap();
        for _ in 0..2 {
            ctx.observe_entity(listener, musce_proto::EventKind::Narration, Noise);
        }
    });
    assert_eq!(
        overflow(app, 0).await,
        "observation queue reached its limit"
    );
}

async fn overflow(app: App, connections: u64) -> String {
    let mut config = headless_config(Duration::from_millis(1), 10_000);
    config.limits.observation_capacity = 1;
    config.limits.event_capacity = 1;
    let host = start_sim(config, app);
    for connection in 1..=connections {
        host.inbox_tx
            .send(Incoming {
                connection: musce_proto::ConnectionId(connection),
                input: musce_proto::Input::Connected {
                    caps: musce_proto::Capabilities {
                        structured_output: false,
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
    drop(host.inbox_tx);
    let result = tokio::time::timeout(Duration::from_secs(2), host.done_rx)
        .await
        .unwrap()
        .unwrap();
    host.sim.await.unwrap();
    result.unwrap_err()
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
    let store = WorldStore::connect(&format!("sqlite://{}", path.display()), "test", 1)
        .await
        .unwrap();
    store.init().await.unwrap();
    store.kv_init().await.unwrap();
    store.accounts_init().await.unwrap();
    store.save(&World::new().snapshot()).await.unwrap();
    insert_operator(&store).await;
    let readonly = WorldStore::connect(&format!("sqlite://{}?mode=ro", path.display()), "test", 1)
        .await
        .unwrap();
    assert!(
        readonly.save(&World::new().snapshot()).await.is_err(),
        "fault injection must reject writes"
    );
    let mut app = test_app();
    app.seed = |world, _| {
        let mut b = EntityBuilder::new();
        b.add(Description("unsaved entity".into()));
        world.spawn(b).unwrap();
        Ok(())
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
        let (done_tx, _done_rx) = oneshot::channel();
        let mut pending = pending;
        let mut saves = 0;
        let error = save_on_shutdown(
            &mut world,
            &snap_tx,
            &ack_rx,
            &mut pending,
            &mut saves,
            &done_tx,
        )
        .unwrap_err();
        assert!(error.contains("channel closed"), "{error}");
        if close_snapshot {
            assert_eq!(saves, 0);
            assert_eq!(pending, 0);
            assert_eq!(world.snapshot().entities[0].id, id);
        }
    }
}

#[test]
fn cancellation_while_settling_a_save_skips_the_final_delta() {
    let (snap_tx, snap_rx) = mpsc::unbounded_channel();
    let (ack_tx, ack_rx) = crossbeam_channel::unbounded();
    let (done_tx, done_rx) = oneshot::channel();
    drop(done_rx);
    ack_tx.send(Ack::Saved(vec![])).unwrap();
    drop(ack_tx);
    let mut pending = 1;
    let mut saves = 1;
    let result = save_on_shutdown(
        &mut World::new(),
        &snap_tx,
        &ack_rx,
        &mut pending,
        &mut saves,
        &done_tx,
    );
    assert!(result.unwrap_err().contains("cancelled"));
    assert_eq!(pending, 0);
    assert_eq!(saves, 1);
    assert!(snap_rx.is_empty());
}

#[tokio::test]
async fn shutdown_stops_on_pending_failure() {
    let store = test_store().await;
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
        let (done_tx, _done_rx) = oneshot::channel();
        let mut pending = 2;
        let mut saves = 2;
        let error = save_on_shutdown(
            &mut world,
            &snap_tx,
            &ack_rx,
            &mut pending,
            &mut saves,
            &done_tx,
        )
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
async fn fresh_boot_refuses_to_store_a_password_without_the_host_info_event() {
    for filtered in [false, true] {
        let _log = if filtered {
            tracing::subscriber::set_default(OperatorLog {
                host_info: false,
                passwords: Arc::default(),
            })
        } else {
            tracing::subscriber::set_default(tracing::subscriber::NoSubscriber::new())
        };
        let store = test_store().await;
        let error = run(
            store.clone(),
            Config::headless(),
            Arc::new(AtomicBool::new(true)),
            test_app(),
        )
        .await
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("musce_host") && error.to_lowercase().contains("info"),
            "{error}"
        );
        assert!(!store.any_superuser().await.unwrap());
    }
}

fn seed_with_owner(world: &mut World, operator: Option<AccountId>) -> Result<(), String> {
    let owner = operator.ok_or("missing operator")?;
    let mut entity = EntityBuilder::new();
    entity.add(Description(owner.to_string()));
    world.spawn(entity).unwrap();
    Ok(())
}

#[tokio::test]
async fn fresh_boot_seeds_operator_and_game() {
    let passwords = Arc::new(AtomicUsize::new(0));
    let _log = tracing::subscriber::set_default(OperatorLog {
        host_info: true,
        passwords: passwords.clone(),
    });
    let store = test_store().await;
    let mut app = test_app();
    app.seed = seed_with_owner;
    let mut config = Config::default();
    config.network.tcp = None;
    config.network.websocket.as_mut().unwrap().addr.set_port(0);
    run(store.clone(), config, Arc::new(AtomicBool::new(true)), app)
        .await
        .unwrap();
    let operator = store
        .account_by_username(&operator_username())
        .await
        .unwrap()
        .unwrap();
    assert!(operator.su && operator.credential.is_some());
    assert_eq!(passwords.load(Ordering::Relaxed), 1);
    let saved = store.load().await.unwrap();
    assert_eq!(saved.entities.len(), 1);
    assert_eq!(
        saved.entities[0].data["description"],
        operator.id.to_string()
    );
}

#[tokio::test]
async fn only_an_active_operator_superuser_can_own_the_seed() {
    let store = store_with_operator().await;
    let mut other = store
        .account_by_username(&operator_username())
        .await
        .unwrap()
        .unwrap();
    other.username = "other".parse().unwrap();
    store.account_upsert(&other).await.unwrap();
    let mut operator = musce_auth::Account::new(operator_username());
    operator.credential = other.credential;

    for account in [
        None,
        Some((false, AccountStatus::Active)),
        Some((true, AccountStatus::Disabled)),
    ] {
        if let Some((su, status)) = account {
            operator.su = su;
            operator.status = status;
            store.account_upsert(&operator).await.unwrap();
        }
        let mut app = test_app();
        app.seed = seed_with_owner;
        let error = run(
            store.clone(),
            Config::headless(),
            Arc::new(AtomicBool::new(true)),
            app,
        )
        .await
        .unwrap_err();
        assert!(error.to_string().contains("missing operator"), "{error}");
        assert!(store.load().await.unwrap().entities.is_empty());
    }
}

#[tokio::test]
async fn boot_tick_save_shutdown_lifecycle() {
    let store = store_with_operator().await;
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

    let store = test_store().await;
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

    let shutdown = Arc::new(AtomicBool::new(true));
    let config = headless_config(Duration::from_millis(10), 1000);
    let error = run(store.clone(), config, shutdown, test_app())
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("nonexistent_component"),
        "{error}"
    );
    assert!(!store.any_superuser().await.unwrap());
    assert_eq!(store.load().await.unwrap().entities.len(), 1);
}
