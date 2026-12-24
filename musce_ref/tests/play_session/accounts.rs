//! Accounts and the admin frame: building, capabilities, durability, and passwords.

use super::*;

/// The admin frame end to end: the connection logs in as the seeded operator, so
/// `@create`/`@set`/`@dig` reach the admin table
/// (su bypasses their capability gates) and mutate the world. Verified by chaining on
/// the id `@create` reports and reading the result back through a bare `look`.
#[tokio::test]
async fn admin_verbs_build_the_world() {
    let addr = free_port().await;
    let store = WorldStore::connect("sqlite::memory:").await.unwrap();

    let shutdown = Arc::new(AtomicBool::new(false));
    let config = test_config(addr, Duration::from_millis(10));
    let log = BootLog::capture();
    let handle = tokio::spawn(run(
        store.clone(),
        config,
        shutdown.clone(),
        musce_ref::app(),
    ));

    let (mut reader, mut writer) = connect(addr).await;
    let _welcome = read_burst(&mut reader).await;
    send(&mut writer, &log.operator_login()).await;
    let _op = read_burst(&mut reader).await;
    send(&mut writer, "@play").await;
    let _played = read_burst(&mut reader).await;

    // Create a thing; the verb reports its new id so we can reference it.
    send(&mut writer, "@create torch").await;
    let created = read_burst(&mut reader).await;
    assert!(
        created.contains("Created") && created.contains('#'),
        "@create reports the new id, got: {created:?}"
    );
    let torch = first_id(&created);

    // Reference it by that id: retune its description (whole-component @set).
    send(
        &mut writer,
        &format!("@set #{torch}.description \"a magic torch\""),
    )
    .await;
    let setted = read_burst(&mut reader).await;
    assert!(
        setted.contains("Set description"),
        "@set confirmation, got: {setted:?}"
    );

    // Dig a new room in a free direction (the hall already has north/down).
    send(&mut writer, "@dig east a hidden vault").await;
    let dug = read_burst(&mut reader).await;
    assert!(dug.contains("Dug east"), "@dig confirmation, got: {dug:?}");

    // A bare look proves all three landed in the world: the new east exit and the
    // created-then-renamed torch are both in the room.
    send(&mut writer, "look").await;
    let looked = read_burst(&mut reader).await;
    assert!(
        looked.contains("east"),
        "look shows the dug exit, got: {looked:?}"
    );
    assert!(
        looked.contains("a magic torch"),
        "look shows the created, renamed torch, got: {looked:?}"
    );

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}

/// Authorization end to end: the operator mints a builder account, grants it the
/// `build` capability, and logs in as it; the granted `@create` works, `@quell`
/// drops the builder to its character (setting aside every cap) so `@create` is
/// refused, and un-quelling restores it. This is the falsifying flow the
/// authorization model could not exercise until a non-su account with a granted
/// cap and a login existed.
#[tokio::test]
async fn a_granted_builder_creates_until_quelled() {
    let addr = free_port().await;
    let store = WorldStore::connect("sqlite::memory:").await.unwrap();
    let shutdown = Arc::new(AtomicBool::new(false));
    let config = test_config(addr, Duration::from_millis(10));
    let log = BootLog::capture();
    let handle = tokio::spawn(run(
        store.clone(),
        config,
        shutdown.clone(),
        musce_ref::app(),
    ));

    let (mut reader, mut writer) = connect(addr).await;
    let _welcome = read_burst(&mut reader).await;

    // As the operator, mint a builder account and grant it the build cap.
    send(&mut writer, &log.operator_login()).await;
    let _ = read_burst(&mut reader).await;
    send(&mut writer, "@account new builder hunter2").await;
    let acct = read_burst(&mut reader).await;
    assert!(
        acct.contains("Created account \"builder\""),
        "account creation feedback, got: {acct:?}"
    );
    send(&mut writer, "@grant builder build").await;
    let granted = read_burst(&mut reader).await;
    assert!(
        granted.contains("Granted \"build\" to builder"),
        "grant feedback, got: {granted:?}"
    );

    // Log in as the builder (non-su) and take a body.
    send(&mut writer, "@login builder hunter2").await;
    let logged = read_burst(&mut reader).await;
    assert!(
        logged.contains("logged in as builder"),
        "login feedback, got: {logged:?}"
    );
    send(&mut writer, "@play").await;
    let _ = read_burst(&mut reader).await;

    // The build cap admits @create. Create an inert torch, not a `rat`: a rat
    // carries `Wander` and would flood the hall with movement narration every few
    // ticks, so `read_burst` would never see its inter-burst gap.
    send(&mut writer, "@create torch").await;
    let built = read_burst(&mut reader).await;
    assert!(
        built.contains("Created"),
        "the granted builder can create, got: {built:?}"
    );

    // Quell drops the builder to its character (no caps): @create is now refused.
    send(&mut writer, "@quell").await;
    let _ = read_burst(&mut reader).await;
    send(&mut writer, "@create torch").await;
    let refused = read_burst(&mut reader).await;
    assert!(
        refused.contains("aren't allowed"),
        "quelled, the build cap is set aside, got: {refused:?}"
    );

    // Un-quell restores it.
    send(&mut writer, "@quell").await;
    let _ = read_burst(&mut reader).await;
    send(&mut writer, "@create torch").await;
    let again = read_burst(&mut reader).await;
    assert!(
        again.contains("Created"),
        "un-quelled, the build cap is back, got: {again:?}"
    );

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}

/// Durability end to end: accounts survive a full sim restart. The first sim's
/// operator mints a builder and grants it `build`; the same store then feeds a
/// second sim, where the builder logs straight in and the granted cap still
/// admits `@create`. Accounts live in the world store now, so one shared store
/// spans both sims. That one flow falsifies the whole durable path: the account
/// task persisted the account and the grant with per-row
/// upserts; and the second boot loaded them rather than re-bootstrapping (a
/// re-bootstrap would hold only the operator, so `@login builder` would fail).
#[tokio::test]
async fn accounts_survive_a_restart() {
    // Accounts live in the world store, so one shared store spans both sims; the
    // shared pool keeps the in-memory database alive between them.
    let store = WorldStore::connect("sqlite::memory:").await.unwrap();
    let config = |addr| test_config(addr, Duration::from_millis(10));

    // Sim 1: mint the builder and grant it build.
    let addr = free_port().await;
    let shutdown = Arc::new(AtomicBool::new(false));
    let log = BootLog::capture();
    let handle = tokio::spawn(run(
        store.clone(),
        config(addr),
        shutdown.clone(),
        musce_ref::app(),
    ));

    let (mut reader, mut writer) = connect(addr).await;
    let _welcome = read_burst(&mut reader).await;
    send(&mut writer, &log.operator_login()).await;
    let _ = read_burst(&mut reader).await;
    send(&mut writer, "@account new builder hunter2").await;
    let _ = read_burst(&mut reader).await;
    send(&mut writer, "@grant builder build").await;
    let granted = read_burst(&mut reader).await;
    assert!(
        granted.contains("Granted \"build\" to builder"),
        "grant feedback, got: {granted:?}"
    );

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();

    // Sim 2: the same store, so the builder and its grant are already there.
    let addr = free_port().await;
    let shutdown = Arc::new(AtomicBool::new(false));
    let handle = tokio::spawn(run(
        store.clone(),
        config(addr),
        shutdown.clone(),
        musce_ref::app(),
    ));

    let (mut reader, mut writer) = connect(addr).await;
    let _welcome = read_burst(&mut reader).await;
    send(&mut writer, "@login builder hunter2").await;
    let logged = read_burst(&mut reader).await;
    assert!(
        logged.contains("logged in as builder"),
        "the account survived the restart, got: {logged:?}"
    );
    send(&mut writer, "@play").await;
    let _ = read_burst(&mut reader).await;
    // An inert torch, not a rat: a `Wander` kind would starve read_burst's gap.
    send(&mut writer, "@create torch").await;
    let built = read_burst(&mut reader).await;
    assert!(
        built.contains("Created"),
        "the grant survived the restart, got: {built:?}"
    );

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}

/// Real credential verification over the wire: the operator mints a password
/// account, then a fresh connection is refused with the wrong password and admitted
/// with the right one. The falsifying test for the argon2 verify path.
#[tokio::test]
async fn login_rejects_a_wrong_password() {
    let addr = free_port().await;
    let store = WorldStore::connect("sqlite::memory:").await.unwrap();
    let shutdown = Arc::new(AtomicBool::new(false));
    let config = test_config(addr, Duration::from_millis(10));
    let log = BootLog::capture();
    let handle = tokio::spawn(run(
        store.clone(),
        config,
        shutdown.clone(),
        musce_ref::app(),
    ));

    // The operator mints a password account.
    let (mut reader, mut writer) = connect(addr).await;
    let _ = read_burst(&mut reader).await;
    send(&mut writer, &log.operator_login()).await;
    let _ = read_burst(&mut reader).await;
    send(&mut writer, "@account new mage abracadabra").await;
    let created = read_burst(&mut reader).await;
    assert!(
        created.contains("Created account \"mage\""),
        "account created, got: {created:?}"
    );

    // A second connection: the wrong password is refused, the right one admitted.
    let (mut reader2, mut writer2) = connect(addr).await;
    let _ = read_burst(&mut reader2).await;
    send(&mut writer2, "@login mage wrong").await;
    let refused = read_burst(&mut reader2).await;
    assert!(
        refused.contains("Incorrect password"),
        "the wrong password is refused, got: {refused:?}"
    );
    send(&mut writer2, "@login mage abracadabra").await;
    let ok = read_burst(&mut reader2).await;
    assert!(
        ok.contains("logged in as mage"),
        "the right password admits, got: {ok:?}"
    );

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}

/// Self-service password change end to end: an account logs in, changes its own
/// password with `@password`, and a fresh connection then admits the new password
/// and rejects the old. The falsifying test for the change path: verify the old,
/// hash the new, persist it.
#[tokio::test]
async fn password_change_takes_effect_for_the_next_login() {
    let addr = free_port().await;
    let store = WorldStore::connect("sqlite::memory:").await.unwrap();
    let shutdown = Arc::new(AtomicBool::new(false));
    let config = test_config(addr, Duration::from_millis(10));
    let log = BootLog::capture();
    let handle = tokio::spawn(run(
        store.clone(),
        config,
        shutdown.clone(),
        musce_ref::app(),
    ));

    // The operator mints an account, which then logs in and changes its password.
    let (mut reader, mut writer) = connect(addr).await;
    let _ = read_burst(&mut reader).await;
    send(&mut writer, &log.operator_login()).await;
    let _ = read_burst(&mut reader).await;
    send(&mut writer, "@account new sam first-pw").await;
    let _ = read_burst(&mut reader).await;

    let (mut sam_reader, mut sam_writer) = connect(addr).await;
    let _ = read_burst(&mut sam_reader).await;
    send(&mut sam_writer, "@login sam first-pw").await;
    let _ = read_burst(&mut sam_reader).await;
    send(&mut sam_writer, "@password first-pw second-pw").await;
    let changed = read_burst(&mut sam_reader).await;
    assert!(
        changed.contains("Password changed"),
        "the change is confirmed, got: {changed:?}"
    );

    // A fresh connection: the old password is dead, the new one admits.
    let (mut reader3, mut writer3) = connect(addr).await;
    let _ = read_burst(&mut reader3).await;
    send(&mut writer3, "@login sam first-pw").await;
    let stale = read_burst(&mut reader3).await;
    assert!(
        stale.contains("Incorrect password"),
        "the old password no longer works, got: {stale:?}"
    );
    send(&mut writer3, "@login sam second-pw").await;
    let fresh = read_burst(&mut reader3).await;
    assert!(
        fresh.contains("logged in as sam"),
        "the new password admits, got: {fresh:?}"
    );

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}

#[tokio::test]
async fn shared_avatar_receives_individual_layouts_and_login_restores_them() {
    let store = WorldStore::connect("sqlite::memory:").await.unwrap();
    let log = BootLog::capture();
    for first_boot in [true, false] {
        let addr = free_port().await;
        let shutdown = Arc::new(AtomicBool::new(false));
        let mut app = musce_ref::app();
        app.systems.clear();
        let handle = tokio::spawn(run(
            store.clone(),
            test_config(addr, Duration::from_millis(10)),
            shutdown.clone(),
            app,
        ));
        let (mut reader, mut writer) = connect(addr).await;
        read_burst(&mut reader).await;
        if first_boot {
            send(&mut writer, &log.operator_login()).await;
            assert!(read_burst(&mut reader).await.contains("logged in"));
            send(&mut writer, "@account new reader hunter2").await;
            assert!(read_burst(&mut reader).await.contains("Created"));
        }
        send(&mut writer, "@login reader hunter2").await;
        assert!(read_burst(&mut reader).await.contains("logged in"));
        if first_boot {
            send(&mut writer, "@settings screenreader on").await;
            assert!(
                read_burst(&mut reader)
                    .await
                    .contains("Saved screenreader: on")
            );
        }
        send(&mut writer, "@play").await;
        assert!(read_burst(&mut reader).await.contains("You are now"));
        if first_boot {
            let (mut other, mut commands) = connect(addr).await;
            read_burst(&mut other).await;
            send(&mut commands, &log.operator_login()).await;
            assert!(read_burst(&mut other).await.contains("logged in"));
            send(&mut commands, "@play").await;
            assert!(read_burst(&mut other).await.contains("You are now"));
            send(&mut writer, "l").await;
            assert!(
                read_burst(&mut reader)
                    .await
                    .contains("Exits: north and down.")
            );
            send(&mut commands, "down").await;
            let normal = read_burst(&mut other).await;
            let spoken = read_burst(&mut reader).await;
            assert!(!normal.contains("Stone Hall"));
            assert!(normal.contains("Cellar\nMoisture beads on the low stone ceiling.\n\nA giant rat stands here.\n\nExits: up"), "{normal:?}");
            assert!(spoken.contains("Cellar.\nMoisture beads on the low stone ceiling.\nPresent: a giant rat.\nExits: up."), "{spoken:?}");
        } else {
            send(&mut writer, "look").await;
            assert!(
                read_burst(&mut reader)
                    .await
                    .contains("Present: a giant rat.")
            );
            send(&mut writer, "@settings reset screenreader").await;
            assert!(read_burst(&mut reader).await.contains("Reset screenreader"));
            send(&mut writer, "look").await;
            assert!(
                read_burst(&mut reader)
                    .await
                    .contains("A giant rat stands here.")
            );
        }
        shutdown.store(true, Ordering::Relaxed);
        handle.await.unwrap().unwrap();
    }
}
