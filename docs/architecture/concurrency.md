# Concurrency and the Tick

> Status: **built.** The single sim thread, the tick loop, and the system pipeline
> run; `musce_host` carries the app's `App.systems` on the pipeline every tick
> (the reference app's wandering creature is the first), so tick scheduling and
> the dual clocks are exercised. Each system owns its cadence through its clocks.
> This records the threading model, the tick shape, and their rationale.

## One authoritative sim thread

A single thread owns the `World` and runs the tick loop. It is the only thing
that mutates the world. Everything else runs on other threads:

- **Networking** (tokio): accepts connections, one task per connection, parses
  input into incoming messages, routes events back to the right connection.
- **Persistence**: receives snapshots, writes them to the DB off the hot path.

The boundary is a typed message channel: **incoming messages in, events out**, addressed
by `EntityId`. This gives determinism and freedom from data races by
construction, and it is the same boundary that keeps sharding reachable.

At boot, the async host checks [app identity and version](persistence.md#app-identity-and-version)
in the same transaction that reads the world. The sim thread registers app types,
validates the saved world and signals readiness. The host then checks the
operator account, starts networking and launches the workers. The host sends
the optional operator ID as the start signal. The sim waits for that signal
before seeding an empty world or ticking. If the channel closes before the
signal or the seed returns an error, the sim exits without saving.

## The tick

A fixed-order pipeline of phases:

```
loop {
    rotate observations        // make the previous tick readable to all systems
    run waiting commands       // each connection's queue, one action per actor
    drain at most N messages   // the only entry point for external mutation
    run systems in fixed order // App.systems, flush each system's output to outbox
    every N ticks: snapshot    // hand to the persistence thread
}
```

Commands that waited for their actor's next action run before new input, so a
queue keeps its order across ticks (see
[command-dispatch.md](command-dispatch.md#the-command-queue)).

The net-to-sim inbox is bounded. Each tick processes at most
`max_incoming_per_tick` incoming messages before systems run, so continuous
clients cannot starve simulation or snapshot scheduling. While the inbox is
full, an established connection holds at most one pending input. The connection
pauses reads but continues to write replies and handle closure. If the sim
closes the inbox, late input ends reads while writes continue.

The sim applies account changes to remaining sessions even after the requester
disconnects. It skips private replies and direct deliveries to absent sessions
before they reach the bounded outbox. Overflow stops the sim because
dropping output after mutation would hide a delivery failure. Each connection
has a separate bounded mailbox. Mailbox overflow or a write timeout closes
only the affected connection. The sim checks for a closed outbox each tick
so a network failure also stops a silent world. The sim never waits for room
in the [cold queue](cold-storage.md). Each command's requests fit together
or the host refuses the whole batch.

Fixed order means deterministic ticks: reproducible bugs and sane resolution
order. The app injects its systems as `App.systems` (a `fn(&mut SystemCtx)`
list); the runtime runs them in registration order each tick. Order is a contract a
system can rely on: the reference app registers its index maintainer first (see
indexes.md) so a later system in the same tick reads the updated index. A `SystemCtx`
mirrors a verb's `Ctx` for the simulation half: it carries the world the system
mutates through `apply` and an output buffer addressed to bodies or rooms.
The reference app captures witnesses during each action. The runtime uses
the same audience resolver for systems and verbs. Dispatch rotates the
[observation queue](command-dispatch.md#npc-observations) before waiting
commands. All commands and systems publish into the next batch. Staging
or queue overflow stops the sim at the end of the tick.

Before the pipeline, `run_systems` drains structural facts once. Every system sees
that same batch; facts emitted during the pipeline wait for the next tick. Output
flushes after each system returns: a nonempty buffer refreshes the audience map
once from current session embodiment, then resolves all events and exclusions
against that map and the current world. Focus changes and destruction cascades
apply even to output queued earlier in that system. Later systems cannot reroute
already flushed output, and empty buffers do not build an audience map.

`SystemCtx` carries both clocks: `tick` (deterministic sim time, the default for
app logic) and `now` (wall-clock). A system schedules its own cadence off these,
e.g. `tick % N == 0` (the wanderer steps every `WANDER_EVERY` ticks) rather than
running its full body each tick. Per-system gating supplies the cadence policy.

What `SystemCtx` carries versus what lives in the world is a rule, not a habit: it
holds only facts the runtime uniquely owns and must capture once per tick so every
system sees the same value (the two clocks and drained fact batch). Persisted world
state advanced by app logic is a component, not context, and stays out of
`SystemCtx`.

The writer stops at its first failed save, discarding queued later deltas. The sim
stops with an error on a failed acknowledgement or persistence channel closure.
If the login veto or cold decoder panics, the worker closes its queue, refuses
remaining logins or reads and processes accepted writes in order. The sim
detects the closed queue on the next tick. The worker resumes the panic after
draining so the host can report the cause.

On shutdown the sim settles pending saves before submitting and confirming
one [final snapshot](persistence.md). The host waits for the workers, joins
the sim thread and awaits network shutdown. A panic during sim cleanup fails
the run. A network timeout cannot mask a capture error or a worker panic.
A writer error takes precedence.

Dropping the `run` future closes the report receiver. The sim checks for
cancellation before seeding, at tick boundaries, after systems run and before
submitting a snapshot. Cancellation can race a write. To reuse the store,
set the shutdown flag and await `run`.

### Randomness

Ambient simulation wants stochastic behavior, but the sim is deterministic by
design (tick-counted saves, reproducible ticks, no wall-clock or entropy in app
logic). The two reconcile through a **seeded world RNG**: an app keeps its random
state as a persisted component (a seed advanced as it is drawn from), reads and
advances it inside a system, and so gets variety that is still reproducible and
survives a reload, because the seed is world state like any other. This is app
content, not engine mechanism, so the engine provides nothing here by the rule
above (the seed is persisted app state, so it is a component). The one hard rule
an app must hold: ambient randomness goes through that persisted RNG, never
`rand::thread_rng()` or other entropy, which would break determinism and
reproducibility the same way wall-clock reads would. The wanderer sidesteps this
today by choosing deterministically (the lowest-id exit); the first system that
wants a real coin-flip introduces the world RNG.

## Why no auto-scheduler

A bevy-style scheduler that analyzes system component access and runs
non-conflicting systems in parallel is deliberately *not* used.

- Auto-parallelism pays off when a tick is CPU-bound across many systems. A
  room-based MUD's tick is light; the scheduler would optimize work that is not
  slow while costing determinism.
- The real bottlenecks are I/O concurrency and persistence latency, which are
  already parallelized by running networking and persistence on their own
  threads.
- hecs's world is `Sync` with atomic borrow tracking, so when a single system
  ever profiles hot, it can be parallelized with rayon on that one loop. That is
  targeted data-parallelism, available any time, with no scheduler tax on every
  system.
- The real scaling lever for throughput is **sharding** (multiple worlds across
  threads/processes, split by zone), which is coarse-grained parallelism along
  the spatial structure, not splitting one tick across cores.

So: ordered, deterministic systems now; rayon on a hot loop if one appears;
sharding for real scale. (If the design ever shifts toward a heavy per-tick
field simulation in a single zone, that calculus changes; the room-based model is
specifically what keeps it from arising.)

## Network lifetime and framing

`musce_net::start` binds all requested listeners before launching tasks. A bind
failure releases earlier listeners. The waiting sim thread exits before game
seeding or the first tick.
The returned `Network` owns listeners, pending WebSocket handshakes, routing, and
connection tasks; `bound()` exposes the actual addresses.

Startup checks the outbound mailbox capacity against Tokio's channel limit
before binding. Configuration caps live connections and pending handshakes. Each
handshake has a deadline. Raw TCP and WebSocket input have explicit framing limits;
WebSocket also applies its Origin policy before a connection is registered.

The host retains this handle through simulation and background account/cold
writes, then awaits `shutdown()`. Closing the event outbox also starts shutdown.
Shutdown stops accepts and cancels unfinished handshakes. Draining the shared
outbox and closing live connections share one five-second deadline. A sender
holding a reserved outbox slot can delay the drain. If the deadline expires,
net aborts remaining connections and returns `TimedOut`. Dropping the handle
aborts its tasks, including when a shutdown future is cancelled.

One task drives the read and write halves independently. A pending inbox send
keeps its queue position across writes. `InputReader::next_input` must preserve
partial input on cancellation. The TCP reader owns its partial byte buffer
across calls and rejects a line before the buffered content
exceeds the configured byte limit. `Connection::close` implements transport
closure: TCP shuts down its write half; WebSocket sends or flushes Close and waits
for the peer's acknowledgement. Individual close handshakes have a five-second
deadline.
