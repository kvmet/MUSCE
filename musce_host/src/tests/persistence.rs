use super::*;
use musce_core::Json;
use musce_proto::ConnectionId;

#[tokio::test]
async fn failed_seed_leaves_an_empty_world_and_retry_uses_the_same_operator() {
    let _log = enable_operator_log();
    let store = test_store().await;
    let shutdown = Arc::new(AtomicBool::new(true));
    let mut app = test_app();
    app.seed = |world, operator| {
        seed_with_owner(world, operator)?;
        Err("incomplete template".into())
    };
    let error = run(store.clone(), Config::headless(), shutdown.clone(), app)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("incomplete template"), "{error}");
    assert!(store.load().await.unwrap().entities.is_empty());
    let operator = store
        .account_by_username(&operator_username())
        .await
        .unwrap()
        .unwrap();

    let mut retry = test_app();
    retry.seed = seed_with_owner;
    run(store.clone(), Config::headless(), shutdown, retry)
        .await
        .unwrap();
    let saved = store.load().await.unwrap();
    assert_eq!(
        saved.entities[0].data["description"],
        operator.id.to_string()
    );
}

#[tokio::test]
async fn first_save_keeps_the_seed_template_and_its_new_contents() {
    let store = store_with_operator().await;
    let shutdown = Arc::new(AtomicBool::new(true));
    let mut app = test_app();
    app.seed = |world, _| {
        let mut template = World::new();
        let room = template.spawn(EntityBuilder::new()).unwrap();
        let snapshot = template.snapshot();
        world.load(&snapshot.entities, snapshot.next_id).unwrap();
        let child = world.spawn(EntityBuilder::new()).unwrap();
        world.move_entity(child, room).unwrap();
        Ok(())
    };
    let report = run(store.clone(), Config::headless(), shutdown.clone(), app)
        .await
        .unwrap();
    assert_eq!(report.ticks, 0);

    let mut restart = test_app();
    restart.seed = |_, _| panic!("the template should already be saved");
    restart.affordances = |world, _| {
        assert_eq!(world.entity_count(), 2);
        assert_eq!(world.container_of(EntityId(2)), Some(EntityId(1)));
        assert_eq!(world.next_id(), 3);
        AffordanceRegistry::empty(world)
    };
    run(store, Config::headless(), shutdown, restart)
        .await
        .unwrap();
}

#[test]
fn cancellation_during_capture_skips_submission() {
    use musce_core::__private::serde;
    use std::sync::Mutex;

    #[derive(serde::Deserialize)]
    #[serde(crate = "serde")]
    struct Cancel {
        #[serde(skip)]
        receiver: Mutex<Option<oneshot::Receiver<Result<RunReport, String>>>>,
    }
    impl musce_core::NamedComponent for Cancel {
        const TAG: &'static str = "cancel";
    }
    impl serde::Serialize for Cancel {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            drop(self.receiver.lock().unwrap().take());
            serde::ser::SerializeStruct::end(serializer.serialize_struct("Cancel", 0)?)
        }
    }
    let (done_tx, done_rx) = oneshot::channel();
    let mut world = World::new();
    world.register_component::<Cancel>();
    let id = world.spawn(EntityBuilder::new()).unwrap();
    world
        .insert(
            id,
            Cancel {
                receiver: Mutex::new(Some(done_rx)),
            },
        )
        .unwrap();
    let (tx, rx) = mpsc::unbounded_channel();
    let (acks, ack_rx) = crossbeam_channel::unbounded();
    drop(acks);
    let (mut pending, mut saves) = (0, 0);
    let result = save_on_shutdown(&mut world, &tx, &ack_rx, &mut pending, &mut saves, &done_tx);
    assert!(done_tx.is_closed());
    assert!(rx.is_empty());
    assert!(
        result.as_ref().unwrap_err().contains("cancelled"),
        "{result:?}"
    );
    assert_eq!((pending, saves), (0, 0));
}

#[tokio::test]
async fn capture_failure_preserves_the_last_save_and_pending_delta() {
    use musce_core::__private::serde;

    #[derive(serde::Serialize, serde::Deserialize)]
    #[serde(crate = "serde")]
    struct Price(f64);
    impl musce_core::NamedComponent for Price {
        const TAG: &'static str = "price";
    }

    let store = test_store().await;
    store.init().await.unwrap();
    let mut world = World::new();
    world.register_component::<Price>();
    let item = world.spawn(EntityBuilder::new()).unwrap();
    let removed = world.spawn(EntityBuilder::new()).unwrap();
    world.insert(item, Price(5.0)).unwrap();
    store.save(&world.snapshot()).await.unwrap();

    let other = world.spawn(EntityBuilder::new()).unwrap();
    world.despawn(removed);
    world.insert(item, Price(f64::NAN)).unwrap();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let (mut pending, mut saves) = (0, 0);
    let (done_tx, _done_rx) = oneshot::channel();
    let error = send_snapshot(&mut world, &tx, &mut pending, &mut saves, &done_tx).unwrap_err();
    assert!(error.contains("price"), "{error}");
    assert!(error.contains(&format!("{item:?}")), "{error}");
    assert_eq!((pending, saves), (0, 0));
    assert!(rx.is_empty());

    let saved = store.load().await.unwrap();
    let mut restored = World::new();
    restored.register_component::<Price>();
    restored.load(&saved.entities, saved.next_id).unwrap();
    assert_eq!(restored.get::<Price>(item).unwrap().0, 5.0);
    assert!(restored.contains(removed));
    assert!(!restored.contains(other));

    world.insert(item, Price(7.0)).unwrap();
    send_snapshot(&mut world, &tx, &mut pending, &mut saves, &done_tx).unwrap();
    let retry = rx.try_recv().unwrap();
    assert_eq!(retry.deletes, [removed]);
    let mut ids: Vec<_> = retry.entities.iter().map(|blob| blob.id).collect();
    ids.sort();
    assert_eq!(ids, [item, other]);
    assert_eq!((pending, saves), (1, 1));
}

#[tokio::test]
async fn failed_parent_stops_queued_dependent_saves() {
    let store = test_store().await;
    store.init().await.unwrap();
    let mut world = World::new();
    let existing = world.spawn(EntityBuilder::new()).unwrap();
    let committed = world.snapshot();
    let mut builder = EntityBuilder::new();
    builder.add(Locus);
    let parent = world.spawn(builder).unwrap();
    let mut failed = world.snapshot();
    failed.entities[0].data = Json::Null;
    let child = world.spawn(EntityBuilder::new()).unwrap();
    world.move_entity(child, parent).unwrap();
    let dependent = world.snapshot();
    assert_eq!(dependent.entities.len(), 1);
    assert_eq!(dependent.entities[0].id, child);

    let (snap_tx, snap_rx) = tokio::sync::mpsc::unbounded_channel();
    let (ack_tx, ack_rx) = crossbeam_channel::unbounded();
    for snapshot in [committed.clone(), failed, dependent] {
        snap_tx.send(snapshot).unwrap();
    }
    drop(snap_tx);
    let error = persistence_task(store.clone(), snap_rx, ack_tx)
        .await
        .unwrap_err();
    assert!(matches!(error, musce_persistence::Error::NotAnObject(id) if id == parent));
    assert!(matches!(ack_rx.try_recv(), Ok(Ack::Saved(_))));
    assert!(matches!(ack_rx.try_recv(), Ok(Ack::Failed { .. })));
    assert!(matches!(
        ack_rx.try_recv(),
        Err(crossbeam_channel::TryRecvError::Disconnected)
    ));

    let loaded = store.load().await.unwrap();
    assert_eq!(loaded.entities.len(), committed.entities.len());
    assert_eq!(loaded.entities[0].id, existing);
    assert_eq!(loaded.entities[0].data, committed.entities[0].data);
    assert_eq!(loaded.next_id, committed.next_id);
    let mut recovered = World::new();
    recovered.load(&loaded.entities, loaded.next_id).unwrap();
    assert!(recovered.contains(existing));
    assert!(!recovered.contains(parent));
    assert!(!recovered.contains(child));
}

#[tokio::test]
async fn writer_retains_save_cause_after_snapshot_channel_closes() {
    for close_ack in [false, true] {
        let store = test_store().await;
        store.init().await.unwrap();
        let mut world = World::new();
        let id = world.spawn(EntityBuilder::new()).unwrap();
        let mut failed = world.snapshot();
        failed.entities[0].data = Json::Null;
        let (snap_tx, snap_rx) = tokio::sync::mpsc::unbounded_channel();
        let (ack_tx, ack_rx) = crossbeam_channel::unbounded();
        assert!(matches!(ack_rx.try_recv(), Err(TryRecvError::Empty)));
        let ack_rx = if close_ack { None } else { Some(ack_rx) };
        snap_tx.send(failed).unwrap();

        // Complete the failure between the sim's acknowledgement poll and send.
        let writer = tokio::spawn(persistence_task(store, snap_rx, ack_tx));
        let result = writer.await.unwrap();
        let mut pending = 1;
        let mut saves = 1;
        let (done_tx, _done_rx) = oneshot::channel();
        let send_error =
            send_snapshot(&mut world, &snap_tx, &mut pending, &mut saves, &done_tx).unwrap_err();
        assert!(send_error.contains("persistence channel closed"));
        assert_eq!(pending, 1);
        assert_eq!(saves, 1);
        assert!(
            matches!(result, Err(musce_persistence::Error::NotAnObject(entity)) if entity == id)
        );
        if let Some(ack_rx) = ack_rx {
            assert!(matches!(ack_rx.try_recv(), Ok(Ack::Failed { .. })));
            assert!(matches!(ack_rx.try_recv(), Err(TryRecvError::Disconnected)));
        }
    }
}

#[tokio::test]
async fn writer_drains_accepted_saves_when_ack_receiver_closes() {
    let store = test_store().await;
    store.init().await.unwrap();
    let mut world = World::new();
    let (snap_tx, snap_rx) = tokio::sync::mpsc::unbounded_channel();
    let (ack_tx, ack_rx) = crossbeam_channel::unbounded();
    for _ in 0..3 {
        world.spawn(EntityBuilder::new()).unwrap();
        snap_tx.send(world.snapshot()).unwrap();
    }
    drop(snap_tx);
    drop(ack_rx);
    persistence_task(store.clone(), snap_rx, ack_tx)
        .await
        .unwrap();
    let loaded = store.load().await.unwrap();
    assert_eq!(loaded.entities.len(), 3);
    World::new().load(&loaded.entities, loaded.next_id).unwrap();
}

#[tokio::test]
async fn tick_loop_stops_on_failed_or_disconnected_ack() {
    for failed in [false, true] {
        let (snap_tx, mut snap_rx) = tokio::sync::mpsc::unbounded_channel();
        let (ack_tx, ack_rx) = crossbeam_channel::unbounded();
        if failed {
            ack_tx
                .send(Ack::Failed {
                    dirty: vec![],
                    error: "injected periodic failure".into(),
                })
                .unwrap();
        }
        drop(ack_tx);
        let (_inbox_tx, inbox_rx) = tokio::sync::mpsc::channel(8);
        let (event_tx, _event_rx) = tokio::sync::mpsc::channel(8);
        let (cold_tx, _cold_rx) = mpsc::channel(8);
        let (account_tx, _account_rx) = tokio::sync::mpsc::channel(8);
        let (_result_tx, result_rx) = crossbeam_channel::unbounded();
        let (done_tx, done_rx) = oneshot::channel();
        let mut app = test_app();
        app.systems = vec![|_| panic!("sim ran a system after terminal persistence failure")];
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
                Arc::new(AtomicBool::new(false)),
                Config::headless(),
                app,
                done_tx,
            );
        });
        sim.await.unwrap();
        let error = done_rx.await.unwrap().unwrap_err();
        if failed {
            assert_eq!(error, "injected periodic failure");
        } else {
            assert!(error.contains("acknowledgement channel closed"), "{error}");
        }
        assert!(snap_rx.recv().await.is_none());
    }
}

#[tokio::test]
async fn shutdown_settles_successes_then_saves_final_delta() {
    let store = test_store().await;
    store.init().await.unwrap();
    let mut world = World::new();
    let removed = world.spawn(EntityBuilder::new()).unwrap();
    let changed = world.spawn(EntityBuilder::new()).unwrap();
    store.save(&world.snapshot()).await.unwrap();
    world.despawn(removed);
    let earlier = world.snapshot();
    world
        .insert(changed, Description("final value".into()))
        .unwrap();
    let (snap_tx, mut snap_rx) = tokio::sync::mpsc::unbounded_channel();
    let (ack_tx, ack_rx) = crossbeam_channel::unbounded();
    store.save(&earlier).await.unwrap();
    ack_tx.send(Ack::Saved(earlier.deletes)).unwrap();
    let sim = tokio::task::spawn_blocking(move || {
        let mut pending = 1;
        let mut saves = 1;
        let (done_tx, _done_rx) = oneshot::channel();
        save_on_shutdown(
            &mut world,
            &snap_tx,
            &ack_rx,
            &mut pending,
            &mut saves,
            &done_tx,
        )
        .unwrap();
        assert_eq!(pending, 0);
        assert_eq!(saves, 2);
        let remaining = world.snapshot();
        assert!(remaining.entities.is_empty());
        assert!(remaining.deletes.is_empty());
    });
    let final_delta = snap_rx.recv().await.unwrap();
    assert!(
        final_delta.deletes.is_empty(),
        "earlier delete was confirmed"
    );
    assert_eq!(final_delta.entities.len(), 1);
    assert_eq!(final_delta.entities[0].id, changed);
    store.save(&final_delta).await.unwrap();
    ack_tx.send(Ack::Saved(final_delta.deletes)).unwrap();
    sim.await.unwrap();
    assert!(snap_rx.recv().await.is_none(), "exactly one final delta");
    let loaded = store.load().await.unwrap();
    let mut recovered = World::new();
    recovered.load(&loaded.entities, loaded.next_id).unwrap();
    assert!(!recovered.contains(removed));
    assert_eq!(
        recovered.get::<Description>(changed).unwrap().0,
        "final value"
    );
}

#[tokio::test]
async fn cold_task_drains_writes_after_events_close() {
    let store = test_store().await;
    store.kv_init().await.unwrap();
    let (cold_tx, cold_rx) = mpsc::channel(3);
    let (event_tx, event_rx) = tokio::sync::mpsc::channel(8);
    for (key, value) in [("first", "one"), ("second", "two"), ("first", "three")] {
        cold_tx
            .try_send(ColdOp::Write {
                key: key.into(),
                bytes: value.as_bytes().to_vec(),
                conn: ConnectionId(1),
            })
            .unwrap();
    }
    drop(cold_tx);
    drop(event_rx);
    cold_task(store.clone(), cold_rx, event_tx, |_| Ok(String::new())).await;
    assert_eq!(store.kv_get("first").await.unwrap().unwrap(), b"three");
    assert_eq!(store.kv_get("second").await.unwrap().unwrap(), b"two");
}

#[tokio::test]
async fn cold_admission_refuses_whole_commands_and_keeps_ticking() {
    use musce_proto::{ConnectionSecurity, Input, Output, ServerMsg, TransportKind};

    let mut app = test_app();
    app.seed = |world, _| {
        world.spawn(EntityBuilder::new()).unwrap();
        Ok(())
    };
    app.choose_actor = |world, _| {
        world
            .query::<&musce_core::Id>()
            .iter()
            .next()
            .map(|id| id.0)
    };
    app.commands.register_sequence(
        "write",
        musce_action::Gate::Open,
        |args| Ok(args.split_whitespace().map(str::to_owned).collect()),
        |ctx, step| {
            for byte in step.bytes() {
                ctx.cold_write("page", vec![byte]);
            }
        },
    );
    let mut config = headless_config(Duration::from_millis(1), 10_000);
    config.limits.max_incoming_per_tick = 1;
    config.limits.cold_capacity = 3;
    let mut sim = start_sim(config, app);
    let connection = ConnectionId(1);
    for input in [
        Input::Connected {
            caps: Default::default(),
            security: ConnectionSecurity::plaintext(None, TransportKind::RawTcp),
        },
        Input::line("@play"),
        Input::line("write ab xy c"),
        Input::line("write z"),
    ] {
        sim.inbox_tx
            .try_send(Incoming { connection, input })
            .unwrap();
    }

    // Leave the cold worker idle. Only one slot remains for xy, then none for z.
    for _ in 0..2 {
        loop {
            let event = tokio::time::timeout(Duration::from_secs(2), sim.event_rx.recv())
                .await
                .unwrap()
                .unwrap();
            if let Output::Server(ServerMsg::Event {
                kind: EventKind::Feedback,
                text,
                ..
            }) = event.output
                && text.contains("busy")
            {
                assert_eq!(event.to, connection);
                break;
            }
        }
    }
    sim.shutdown.store(true, Ordering::Relaxed);
    let snapshot = sim.snap_rx.recv().await.unwrap();
    sim.ack_tx.send(Ack::Saved(snapshot.deletes)).unwrap();
    let report = sim.done_rx.await.unwrap().unwrap();
    sim.sim.await.unwrap();
    assert!(report.ticks >= 4);
    for byte in b"abc" {
        let ColdOp::Write { bytes, .. } = sim.cold_rx.try_recv().unwrap() else {
            panic!("expected a write");
        };
        assert_eq!(bytes, [*byte]);
    }
    assert!(sim.cold_rx.is_empty());
    assert!(sim.event_rx.is_empty());
}

#[tokio::test]
async fn decoder_panic_closes_admission_and_drains_accepted_writes_in_order() {
    use musce_proto::{Output, ServerMsg};

    static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let store = test_store().await;
    store.kv_init().await.unwrap();
    store.kv_put("page", b"initial").await.unwrap();
    let (cold_tx, cold_rx) = mpsc::channel(4);
    let (event_tx, mut event_rx) = mpsc::channel(1);
    let read = |id| ColdOp::Read {
        key: "page".into(),
        conn: ConnectionId(id),
        kind: EventKind::Narration,
    };
    let write = |id| ColdOp::Write {
        key: "page".into(),
        conn: ConnectionId(id),
        bytes: vec![id as u8],
    };
    for op in [read(1), write(2), read(3), write(4)] {
        cold_tx.try_send(op).unwrap();
    }
    let worker = tokio::spawn(cold_task(store.clone(), cold_rx, event_tx, |_| {
        CALLS.fetch_add(1, Ordering::Relaxed);
        panic!("decoder fault")
    }));
    tokio::time::timeout(Duration::from_secs(2), cold_tx.closed())
        .await
        .unwrap();
    assert!(matches!(
        cold_tx.try_send(write(5)),
        Err(mpsc::error::TrySendError::Closed(_))
    ));
    for id in 1..=4 {
        let event = event_rx.recv().await.unwrap();
        assert_eq!(event.to, ConnectionId(id));
        let Output::Server(ServerMsg::Event {
            kind: EventKind::Feedback,
            text,
            ..
        }) = event.output
        else {
            panic!("expected feedback");
        };
        if id == 2 || id == 4 {
            assert_eq!(text, "You finish writing.");
        } else {
            assert!(text.contains("unavailable"), "{text}");
        }
    }
    let panic = worker.await.unwrap_err().into_panic();
    assert_eq!(panic.downcast_ref::<&str>(), Some(&"decoder fault"));
    assert_eq!(CALLS.load(Ordering::Relaxed), 1);
    assert_eq!(store.kv_get("page").await.unwrap().unwrap(), [4]);
}
