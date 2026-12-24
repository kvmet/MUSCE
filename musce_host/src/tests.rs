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
            World::new(),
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
    let (snap_tx, _snap_rx) = tokio::sync::mpsc::unbounded_channel::<Snapshot>();
    let (_ack_tx, ack_rx) = crossbeam_channel::unbounded();
    let (inbox_tx, inbox_rx) = tokio::sync::mpsc::channel(8);
    let (event_tx, _event_rx) = tokio::sync::mpsc::channel(1);
    let (cold_tx, _cold_rx) = tokio::sync::mpsc::unbounded_channel();
    let (account_tx, _account_rx) = tokio::sync::mpsc::channel(8);
    let (_result_tx, result_rx) = crossbeam_channel::unbounded();
    let (done_tx, done_rx) = oneshot::channel();
    for connection in 1..=connections {
        inbox_tx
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
    drop(inbox_tx);
    let sim = tokio::task::spawn_blocking(move || {
        sim_loop(
            World::new(),
            snap_tx,
            ack_rx,
            inbox_rx,
            event_tx,
            cold_tx,
            account_tx,
            result_rx,
            Arc::new(AtomicBool::new(false)),
            config,
            app,
            done_tx,
        );
    });

    let result = tokio::time::timeout(Duration::from_secs(2), done_rx)
        .await
        .unwrap()
        .unwrap();
    sim.await.unwrap();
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
        let error =
            save_on_shutdown(&mut world, &snap_tx, &ack_rx, &mut pending, &mut saves).unwrap_err();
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
        let error =
            save_on_shutdown(&mut world, &snap_tx, &ack_rx, &mut pending, &mut saves).unwrap_err();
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
async fn fresh_boot_seeds_operator_and_game() {
    let store = WorldStore::connect("sqlite::memory:").await.unwrap();
    let mut app = test_app();
    app.seed = |world| {
        world.spawn(EntityBuilder::new()).unwrap();
    };
    run(
        store.clone(),
        Config::headless(),
        Arc::new(AtomicBool::new(true)),
        app,
    )
    .await
    .unwrap();
    let operator = store
        .account_by_username(&operator_username())
        .await
        .unwrap()
        .unwrap();
    assert!(operator.su && operator.credential.is_some());
    assert_eq!(store.load().await.unwrap().entities.len(), 1);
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
