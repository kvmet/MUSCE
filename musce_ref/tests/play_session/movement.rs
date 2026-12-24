//! Moving through the world: walking, speedwalking, and driving another body.

use super::*;

#[tokio::test]
async fn connect_play_look_go_take() {
    let addr = free_port().await;

    // Empty in-memory DB: the sim seeds the starter world on first boot. `run`
    // initializes the schema itself.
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

    // Banner on connect.
    let welcome = read_burst(&mut reader).await;
    assert!(
        welcome.contains("Welcome to MUSCE"),
        "welcome banner, got: {welcome:?}"
    );

    send(&mut writer, "@play").await;
    let played = read_burst(&mut reader).await;
    assert!(
        played.contains("You are now"),
        "@play confirmation, got: {played:?}"
    );

    send(&mut writer, "l").await;
    let looked = read_burst(&mut reader).await;
    assert!(
        looked.contains("Stone Hall\nThe flagstones are worn smooth by centuries of travel."),
        "l shows the start room, got: {looked:?}"
    );
    assert!(
        looked.contains("north"),
        "look lists the north exit, got: {looked:?}"
    );

    send(&mut writer, "go north").await;
    let moved = read_burst(&mut reader).await;
    assert!(
        moved.contains("Walled Garden\nWeeds grow between the paving stones"),
        "arrival auto-look shows the garden, got: {moved:?}"
    );

    send(&mut writer, "take key").await;
    let took = read_burst(&mut reader).await;
    assert!(
        took.contains("You take a brass key"),
        "take feedback, got: {took:?}"
    );

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}

/// A speedwalk sent in one write: each step resolves its exit in the room the
/// step before it left, so `south` finds the garden's exit, not the hall's.
#[tokio::test]
async fn a_speedwalk_resolves_each_step_where_the_last_one_ended() {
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
    let _played = read_burst(&mut reader).await;

    send(&mut writer, "north\nsouth\nlook").await;
    let walked = read_burst(&mut reader).await;
    assert!(
        !walked.contains("can't go"),
        "every step finds its exit, got: {walked:?}"
    );
    let garden = walked
        .find("Walled Garden")
        .expect("the walk reaches the garden");
    let hall = walked
        .rfind("Stone Hall")
        .expect("the walk returns to the hall");
    assert!(garden < hall, "the walk ends in the hall, got: {walked:?}");

    send(&mut writer, "go n s\ngo down up").await;
    let appended = read_burst(&mut reader).await;
    let rooms: Vec<_> = appended
        .lines()
        .filter(|line| matches!(*line, "Walled Garden" | "Stone Hall" | "Cellar"))
        .collect();
    assert_eq!(
        rooms,
        ["Walled Garden", "Stone Hall", "Cellar", "Stone Hall"],
        "{appended:?}"
    );

    send(&mut writer, "go north west south").await;
    let refused = read_burst(&mut reader).await;
    assert!(refused.contains("Walled Garden"), "{refused:?}");
    assert!(refused.contains("You can't go that way."), "{refused:?}");
    assert!(
        refused.contains("Dropped 1 waiting command."),
        "{refused:?}"
    );
    assert!(!refused.contains("Stone Hall"), "{refused:?}");

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}

/// `pilot` redirects bare commands to the controlled puppet, and `release` brings
/// them back to the character. Observed over the wire: after piloting the seeded
/// drone, `go north` moves the *drone* (the arrival look shows the garden), while
/// the character never left the hall, so a `release` + `look` lands back in the
/// hall.
#[tokio::test]
async fn pilot_redirects_bare_commands_then_release_returns() {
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
    let _played = read_burst(&mut reader).await;

    // Before piloting, bare commands drive the character, in the hall.
    send(&mut writer, "look").await;
    let looked = read_burst(&mut reader).await;
    assert!(
        looked.contains("Stone Hall"),
        "self look shows the hall, got: {looked:?}"
    );

    send(&mut writer, "pilot drone").await;
    let piloted = read_burst(&mut reader).await;
    assert!(
        piloted.contains("take control"),
        "pilot confirmation, got: {piloted:?}"
    );

    // Now bare commands drive the drone: moving north shows the drone's arrival.
    send(&mut writer, "go north").await;
    let moved = read_burst(&mut reader).await;
    assert!(
        moved.contains("Walled Garden"),
        "the drone moved north, got: {moved:?}"
    );

    // The character itself never left the hall: release returns control to it.
    send(&mut writer, "release").await;
    let released = read_burst(&mut reader).await;
    assert!(
        released.contains("return to yourself"),
        "release confirmation, got: {released:?}"
    );

    send(&mut writer, "look").await;
    let back = read_burst(&mut reader).await;
    assert!(
        back.contains("Stone Hall"),
        "back to self in the hall, got: {back:?}"
    );

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}

/// `@possess` establishes control over a thing created at runtime, which `pilot`
/// can then aim at. Observed over the wire: `@create` a goblin, `@possess` it by
/// the reported id, `pilot` it, then a bare `go north` moves the *goblin* (the
/// arrival look shows the garden), proving the runtime-possession path.
#[tokio::test]
async fn possess_then_pilot_drives_a_created_thing() {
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

    // Create a goblin in the hall and capture the id the verb reports.
    send(&mut writer, "@create goblin").await;
    let created = read_burst(&mut reader).await;
    let goblin = first_id(&created);

    // Possess it by that id, then pilot it.
    send(&mut writer, &format!("@possess #{goblin}")).await;
    let possessed = read_burst(&mut reader).await;
    assert!(
        possessed.contains("possess"),
        "@possess confirmation, got: {possessed:?}"
    );

    send(&mut writer, "pilot goblin").await;
    let piloted = read_burst(&mut reader).await;
    assert!(
        piloted.contains("take control"),
        "pilot confirmation, got: {piloted:?}"
    );

    // Bare commands now drive the goblin: moving north shows its arrival.
    send(&mut writer, "go north").await;
    let moved = read_burst(&mut reader).await;
    assert!(
        moved.contains("Walled Garden"),
        "the possessed goblin moved north, got: {moved:?}"
    );

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}

/// `go home` over the wire: the trip walks from the cellar to the garden home
/// with a `look` along the way, and a typed step mid-route stops it.
#[tokio::test]
async fn go_home_walks_home_and_a_typed_step_stops_it() {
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
    let _played = read_burst(&mut reader).await;

    send(&mut writer, "north\nsethome\nsouth\ndown").await;
    let homed = read_burst(&mut reader).await;
    assert!(
        homed.contains("This is your home now."),
        "sethome confirmation, got: {homed:?}"
    );

    send(&mut writer, "go home\nlook").await;
    let trip = read_burst(&mut reader).await;
    assert!(trip.contains("You set off for home."), "got: {trip:?}");
    let garden = trip
        .rfind("Walled Garden")
        .expect("the trip reaches the garden");
    let home = trip.find("You are home.").expect("the trip ends at home");
    assert!(garden < home, "arrival before the trip ends, got: {trip:?}");

    send(&mut writer, "south\ndown").await;
    let _back_down = read_burst(&mut reader).await;
    send(&mut writer, "go home\nup").await;
    let stopped = read_burst(&mut reader).await;
    assert!(
        stopped.contains("You stop heading home."),
        "a typed step stops the trip, got: {stopped:?}"
    );
    assert!(!stopped.contains("Walled Garden"), "got: {stopped:?}");

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}
