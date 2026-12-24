//! Gameplay verbs over the wire: cold storage, combat, and containers.

use super::*;

/// The cold content store, end to end: a seeded journal ships unwritten, so a first
/// `read` reads blank; `inscribe` writes its text cold (`kv_put`), and a second
/// `read` fetches it back (`kv_get`) and the game decodes it for delivery. Exercises
/// the whole async cold path (verb -> cold channel -> cold task -> store -> event
/// outbox) over the wire.
#[tokio::test]
async fn inscribe_then_read_a_book_round_trips_cold_storage() {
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

    // The seeded journal has no text yet: a read finds the key absent.
    send(&mut writer, "read journal").await;
    let blank = read_burst(&mut reader).await;
    assert!(
        blank.contains("nothing written"),
        "an unwritten book reads blank, got: {blank:?}"
    );

    // Write the text cold, then read it back through the store.
    send(
        &mut writer,
        "inscribe journal The moon was full that night.",
    )
    .await;
    let wrote = read_burst(&mut reader).await;
    assert!(
        wrote.contains("You finish writing"),
        "inscribe acks the write, got: {wrote:?}"
    );

    send(&mut writer, "read journal").await;
    let text = read_burst(&mut reader).await;
    assert!(
        text.contains("The moon was full that night."),
        "read returns the inscribed text, got: {text:?}"
    );

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}

/// Combat end to end: descend to the cellar's giant rat, land a non-lethal blow
/// (its Health drops but it lives), then a second blow that kills it. The killing
/// blow's own feedback and the `death_cry` reaction (`Fact::Destroyed` -> "crumbles
/// to dust") both reach the client in the same tick's burst.
#[tokio::test]
async fn attack_wears_a_foe_down_then_kills_it() {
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

    // Down to the cellar, where the rat stands.
    send(&mut writer, "go down").await;
    let arrived = read_burst(&mut reader).await;
    assert!(
        arrived.contains("Cellar") && arrived.contains("A giant rat stands here."),
        "arrival shows the cellar and the rat, got: {arrived:?}"
    );

    // First blow: Strength 5 off 8 HP, so the rat survives.
    send(&mut writer, "attack rat").await;
    let hit = read_burst(&mut reader).await;
    assert!(
        hit.contains("You hit a giant rat for 5 damage"),
        "the first blow lands but does not kill, got: {hit:?}"
    );

    // Second blow empties its Health (via the `kill` alias): the kill line and the
    // death cry arrive together, the reaction converging on the same fact channel
    // gate 2 built.
    send(&mut writer, "kill rat").await;
    let kill = read_burst(&mut reader).await;
    assert!(
        kill.contains("You strike a giant rat down"),
        "the killing blow's feedback, got: {kill:?}"
    );
    assert!(
        kill.contains("giant rat crumbles to dust"),
        "the death cry reacts to the kill in the same burst, got: {kill:?}"
    );

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}

#[tokio::test]
async fn put_examine_and_get_a_coin_from_the_chest() {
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

    // The hall shows both the chest and the loose coin.
    send(&mut writer, "look").await;
    let looked = read_burst(&mut reader).await;
    assert!(
        looked.contains("wooden chest") && looked.contains("copper coin"),
        "the hall holds the chest and the coin, got: {looked:?}"
    );

    send(&mut writer, "take coin").await;
    let took = read_burst(&mut reader).await;
    assert!(
        took.contains("You take a copper coin"),
        "take feedback, got: {took:?}"
    );

    send(&mut writer, "put coin in chest").await;
    let stashed = read_burst(&mut reader).await;
    assert!(
        stashed.contains("You put a copper coin in a wooden chest"),
        "put feedback, got: {stashed:?}"
    );

    // Examining the chest now lists the coin inside it.
    send(&mut writer, "examine chest").await;
    let inside = read_burst(&mut reader).await;
    assert!(
        inside.contains("It contains: a copper coin"),
        "the chest reveals its contents, got: {inside:?}"
    );
    assert!(inside.contains("take <item> from chest"), "{inside:?}");

    send(&mut writer, "get copper coin from wooden chest").await;
    let retrieved = read_burst(&mut reader).await;
    assert!(
        retrieved.contains("You take a copper coin from a wooden chest."),
        "{retrieved:?}"
    );
    send(&mut writer, "i").await;
    let inventory = read_burst(&mut reader).await;
    assert!(inventory.contains("a copper coin"), "{inventory:?}");

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}

/// `give` end to end: hand the seeded coin to the patrol drone (a `Creature`, a
/// valid recipient) standing in the hall, exercising the three-party emit through
/// real audience resolution over the wire.
#[tokio::test]
async fn give_a_coin_to_the_drone() {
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

    send(&mut writer, "take coin").await;
    let took = read_burst(&mut reader).await;
    assert!(
        took.contains("You take a copper coin"),
        "take feedback, got: {took:?}"
    );

    send(&mut writer, "give coin to drone").await;
    let gave = read_burst(&mut reader).await;
    assert!(
        gave.contains("You give a copper coin to a patrol drone"),
        "give feedback, got: {gave:?}"
    );

    // The coin left the actor's hands, so it is no longer in inventory.
    send(&mut writer, "inventory").await;
    let inv = read_burst(&mut reader).await;
    assert!(
        !inv.contains("copper coin"),
        "the coin is no longer carried, got: {inv:?}"
    );

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}
