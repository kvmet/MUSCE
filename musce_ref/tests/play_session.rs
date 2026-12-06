//! End-to-end ground truth for the action slice: a real TCP client drives a real
//! sim through the full path (transport -> dispatcher -> verbs -> audience
//! resolver -> rendered output). connect -> @play -> look -> go north -> take, with
//! the reference game (`musce_ref`) driven through the real engine runtime.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use musce::store::WorldStore;
use musce::{Config, TcpListenerConfig, run};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};

/// Grab a currently-free loopback port by binding and immediately dropping a
/// listener. `run` does not surface its bound address, so the test picks the port
/// and hands it in. The brief gap before the sim rebinds is the standard
/// pick-a-free-port race and is harmless here.
async fn free_port() -> std::net::SocketAddr {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    l.local_addr().unwrap()
}

fn test_config(addr: std::net::SocketAddr, tick_interval: Duration) -> Config {
    let mut config = Config::headless();
    config.tick_interval = tick_interval;
    config.save_every = 10_000;
    config.network.tcp = Some(TcpListenerConfig::new(addr));
    config
}

/// Connect to the sim's listener, retrying briefly to absorb the gap between the
/// free-port probe and the sim rebinding it.
async fn connect(addr: std::net::SocketAddr) -> (OwnedReadHalf, OwnedWriteHalf) {
    let mut attempt = None;
    for _ in 0..50 {
        match TcpStream::connect(addr).await {
            Ok(s) => {
                attempt = Some(s);
                break;
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(20)).await,
        }
    }
    attempt
        .expect("connect to the sim's TCP listener")
        .into_split()
}

/// Extract the first `#<id>` from server output (the id a creation verb reports).
fn first_id(s: &str) -> u64 {
    let after = s.split('#').nth(1).expect("an #id in the output");
    after
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .expect("digits after #")
}

/// The host log, captured for one test. The seeded operator's password reaches an
/// operator only through the boot log, so a test reads it from there too.
struct BootLog {
    buffer: LogBuffer,
    _capturing: tracing::subscriber::DefaultGuard,
}

#[derive(Clone, Default)]
struct LogBuffer(Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for LogBuffer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogBuffer {
    type Writer = LogBuffer;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

impl BootLog {
    /// Capture the log of this thread. Call it before `run` is spawned: the test
    /// runtime is single-threaded, so the boot log lands here.
    fn capture() -> Self {
        let buffer = LogBuffer::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(buffer.clone())
            .with_ansi(false)
            .finish();
        BootLog {
            buffer,
            _capturing: tracing::subscriber::set_default(subscriber),
        }
    }

    /// The login command the boot log tells the operator to run. Call it after a
    /// connection is accepted, which is after the seed.
    fn operator_login(&self) -> String {
        let log = String::from_utf8(self.buffer.0.lock().unwrap().clone()).unwrap();
        let command = "@login operator ";
        let start = log
            .find(command)
            .expect("the boot log names the operator login");
        let password: String = log[start + command.len()..]
            .chars()
            .take_while(char::is_ascii_hexdigit)
            .collect();
        format!("{command}{password}")
    }
}

/// Write one command line (newline-terminated) and flush it.
async fn send(writer: &mut OwnedWriteHalf, line: &str) {
    writer
        .write_all(format!("{line}\n").as_bytes())
        .await
        .unwrap();
    writer.flush().await.unwrap();
}

/// Collect whatever the server sends until a read gap (the response burst ends)
/// or EOF. The server renders one event as one write that may carry embedded
/// newlines (a multi-line room look), so we accumulate raw bytes rather than
/// parse lines.
///
/// The *first* byte gets a generous wait: an auth response waits on the account
/// task, whose argon2 hash/verify is deliberately slow (and slower still in an
/// unoptimized test build). Once bytes are flowing, a short inter-byte gap marks the
/// burst's end, so non-auth commands stay snappy.
async fn read_burst(reader: &mut OwnedReadHalf) -> String {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    loop {
        let gap = if buf.is_empty() {
            Duration::from_millis(2000)
        } else {
            Duration::from_millis(300)
        };
        match tokio::time::timeout(gap, reader.read(&mut chunk)).await {
            Ok(Ok(0)) => break, // EOF
            Ok(Ok(n)) => buf.extend_from_slice(&chunk[..n]),
            Ok(Err(_)) => break,
            Err(_) => break, // gap: burst over (or nothing came at all)
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

#[tokio::test]
async fn connect_play_look_go_take() {
    let addr = free_port().await;

    // Empty in-memory DB: the sim seeds the starter world on first boot. `run`
    // initializes the schema itself.
    let store = WorldStore::connect("sqlite::memory:").await.unwrap();

    let shutdown = Arc::new(AtomicBool::new(false));
    let config = test_config(addr, Duration::from_millis(10));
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

    send(&mut writer, "look").await;
    let looked = read_burst(&mut reader).await;
    assert!(
        looked.contains("stone hall"),
        "look shows the start room, got: {looked:?}"
    );
    assert!(
        looked.contains("north"),
        "look lists the north exit, got: {looked:?}"
    );

    send(&mut writer, "go north").await;
    let moved = read_burst(&mut reader).await;
    assert!(
        moved.contains("walled garden"),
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
        .find("walled garden")
        .expect("the walk reaches the garden");
    let hall = walked
        .rfind("stone hall")
        .expect("the walk returns to the hall");
    assert!(garden < hall, "the walk ends in the hall, got: {walked:?}");

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}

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
        looked.contains("stone hall"),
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
        moved.contains("walled garden"),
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
        back.contains("stone hall"),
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
        moved.contains("walled garden"),
        "the possessed goblin moved north, got: {moved:?}"
    );

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.await.unwrap();
}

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
        arrived.contains("cellar") && arrived.contains("giant rat"),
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

/// Containers end to end: take the seeded coin off the hall floor, stash it in the
/// wooden chest with `put`, then `examine` the chest to see the coin listed inside.
/// This exercises the container-contents view that keeps `put` from being a black
/// hole, rendered over the wire.
#[tokio::test]
async fn put_a_coin_in_the_chest_then_see_it_inside() {
    let addr = free_port().await;
    let store = WorldStore::connect("sqlite::memory:").await.unwrap();
    let shutdown = Arc::new(AtomicBool::new(false));
    let config = test_config(addr, Duration::from_millis(10));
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
