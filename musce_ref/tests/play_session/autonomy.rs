//! Behavior that runs with no player input: systems, drives, sequences, and reactions.

use super::*;

/// A real system on the tick pipeline, end to end with zero player input: a
/// `@create`d rat wanders out of the hall on its own, and the narration reaches a
/// connection that sent no command. The tick interval is set so a wander step
/// (`WANDER_EVERY` ticks) lands well outside `read_burst`'s 300ms gap, so each
/// step is its own burst rather than one unbroken stream; the bounded poll mirrors
/// `connect`'s retry rather than racing a single wall-clock read.
#[tokio::test]
async fn a_wandering_creature_moves_with_no_input() {
    let addr = free_port().await;
    let store = WorldStore::connect("sqlite::memory:").await.unwrap();

    let shutdown = Arc::new(AtomicBool::new(false));
    let config = test_config(addr, Duration::from_millis(100));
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

    // Create a rat in the hall (where the avatar stands), then send nothing more.
    send(&mut writer, "@create rat").await;
    let _created = read_burst(&mut reader).await;

    // Bounded-poll for the rat's autonomous step; it wanders on its own.
    let mut saw_wander = false;
    for _ in 0..20 {
        if read_burst(&mut reader).await.contains("rat leaves") {
            saw_wander = true;
            break;
        }
    }
    assert!(
        saw_wander,
        "the rat should wander out of the hall with no command driving it"
    );

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}

/// The consume drive on the tick pipeline, end to end with zero player input: a
/// `@create`d hungry mouse finds and eats a `@create`d crust of bread on its own,
/// and the narration reaches a connection that sent no command. This is the
/// planner's mid-search binding running live: the mouse's goal is `fed(actor)`, so
/// the food it eats is bound inside `eat`'s guard, never named in the goal. The
/// mouse is created already peckish, so it acts on its first scheduled consume tick.
#[tokio::test]
async fn a_hungry_creature_finds_and_eats_food_with_no_input() {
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

    // A crust of bread and a hungry mouse in the hall (where the avatar stands), then
    // send nothing more: the mouse plans take -> eat and consumes the bread itself.
    send(&mut writer, "@create bread").await;
    let _bread = read_burst(&mut reader).await;
    send(&mut writer, "@create mouse").await;

    // Bounded-poll for the mouse's autonomous meal, checking every burst (the meal
    // may arrive bundled with the `@create` acknowledgement or in a later burst).
    let mut saw_eat = false;
    for _ in 0..30 {
        if read_burst(&mut reader)
            .await
            .contains("a field mouse eats a crust of bread")
        {
            saw_eat = true;
            break;
        }
    }
    assert!(
        saw_eat,
        "the mouse should find and eat the bread with no command driving it"
    );

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}

/// A game system reacting to a structural fact, end to end: `@create` a goblin in
/// the actor's room, `@destroy` it, and the `death_cry` system narrates its demise
/// in the SAME response burst as the destroy feedback. The destroy is command-
/// driven, so the fact is drained and reacted to on the same tick (no wall-clock
/// racing, unlike the wander e2e which deliberately spaces steps across bursts).
#[tokio::test]
async fn destroying_a_thing_cries_out_in_the_room() {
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

    // Create a goblin in the hall (where the avatar stands), capturing its id.
    send(&mut writer, "@create goblin").await;
    let created = read_burst(&mut reader).await;
    let goblin = first_id(&created);

    // Destroy it; the cry rides the same burst as the destroy feedback.
    send(&mut writer, &format!("@destroy #{goblin}")).await;
    let destroyed = read_burst(&mut reader).await;
    assert!(
        destroyed.contains("Destroyed"),
        "@destroy feedback, got: {destroyed:?}"
    );
    assert!(
        destroyed.contains("goblin crumbles to dust"),
        "death cry in the same burst, got: {destroyed:?}"
    );

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}

/// A seeded sequence drives an entity end to end with zero player input: the
/// clockwork sentry patrols hall <-> garden on its own, and its movement narration
/// reaches a connection that sent only `@play`. The patrol repeats, so a bounded
/// poll catches a pass through the avatar's room whenever the test attaches.
/// Mirrors the wander e2e (a system on the tick pipeline, observed over the wire),
/// but driven by a `Sequences` component rather than a bespoke system.
#[tokio::test]
async fn a_patrolling_sentry_moves_with_no_input() {
    let addr = free_port().await;
    let store = WorldStore::connect("sqlite::memory:").await.unwrap();

    let shutdown = Arc::new(AtomicBool::new(false));
    let config = test_config(addr, Duration::from_millis(10));
    let _log = BootLog::capture();
    let handle = tokio::spawn(run(
        store.clone(),
        config,
        shutdown.clone(),
        musce_ref::app(),
    ));

    let (mut reader, mut writer) = connect(addr).await;
    let _welcome = read_burst(&mut reader).await;
    send(&mut writer, "@play").await;

    // Accumulate everything after @play; the sentry's narration arrives on its own
    // schedule, whenever the patrol next passes through the avatar's room.
    let mut seen = String::new();
    let mut saw = false;
    for _ in 0..30 {
        seen.push_str(&read_burst(&mut reader).await);
        if seen.contains("clockwork sentry") {
            saw = true;
            break;
        }
    }
    assert!(
        saw,
        "the sentry should patrol with no command driving it, got: {seen:?}"
    );

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}

/// A finite sequence ending in self-destruction, converging with the gate-2
/// reaction channel: the seeded torch's terminal beat destroys it, and the
/// `death_cry` system narrates the demise one tick later, reaching the avatar in
/// the same room with no narration code in the sequence layer at all. Observed over
/// the wire: after `@play`, the burn-out cry appears with no command driving it.
#[tokio::test]
async fn a_torch_burns_out_and_cries_in_the_room() {
    let addr = free_port().await;
    let store = WorldStore::connect("sqlite::memory:").await.unwrap();

    let shutdown = Arc::new(AtomicBool::new(false));
    let config = test_config(addr, Duration::from_millis(10));
    let _log = BootLog::capture();
    let handle = tokio::spawn(run(
        store.clone(),
        config,
        shutdown.clone(),
        musce_ref::app(),
    ));

    let (mut reader, mut writer) = connect(addr).await;
    let _welcome = read_burst(&mut reader).await;
    send(&mut writer, "@play").await;

    let mut seen = String::new();
    let mut saw = false;
    for _ in 0..40 {
        seen.push_str(&read_burst(&mut reader).await);
        if seen.contains("guttering torch crumbles to dust") {
            saw = true;
            break;
        }
    }
    assert!(
        saw,
        "the torch should burn out and its death cry reach the room, got: {seen:?}"
    );

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}
