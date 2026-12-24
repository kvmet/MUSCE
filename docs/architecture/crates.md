# Crates

> Status: built. What each crate in the workspace holds today. Each subsystem's
> design lives in its own document, linked from the [index](README.md).

- `musce_core`: world, identity, relation layer, containment and control (the
  `Controls` and `Focus` relations behind durable embodiment), general `Name`,
  relation cascade policies used by app-owned exit connectivity, the structural-fact channel
  (`Fact::Destroyed`/`Moved`/`LocusChanged`, emitted at the mutator layer; see
  facts.md), compile-time acyclic ancestor/descendant traversal with caller-controlled
  pruning, JSON snapshot, and a transient `World` resource store for derived,
  non-persisted singletons (type-keyed, snapshot-excluded; see indexes.md).
  (Permissions are
  no longer a core marker: authorization is account-scoped, see authorization.md.)
- `musce_persistence`: World-as-truth save/load behind one `WorldStore` handle
  chosen by URL scheme, with SQLite and Postgres backends sharing one schema (the
  per-component-row layout, `data` as JSON text), plus the cold content store
  (`KvStore`: `kv_get`/`kv_put` over a `key -> BLOB`/`BYTEA` table) for large,
  rarely-read payloads kept off-heap, plus the `accounts` table (`AccountStore`:
  columnar per-account rows, `account_by_username`/`account_upsert`/`any_superuser`)
  and the keyed `account_preferences` table (see accounts.md).
- `musce_host`: the runtime as a library, parameterized by an injected `App`
  (`run(store, config, shutdown, app)`): the tick loop (fixed cadence, `TickCtx`
  carrying both clocks), boot load, periodic + graceful-shutdown persistence, the
  session floor (`@quit`/`@who`/`@help`/`@settings`/`@play`, the actor choice app-injected, plus
  the account-auth verbs `@login`/`@password`/`@account`/`@grant`/`@revoke`/`@quell`,
  whose store-touching work runs off-thread on an account task), and a single
  dispatcher draining the inbox each
  tick:
  lifecycle `@`-verbs to the floor, other `@`-verbs to the app's capability-gated
  admin table, bare commands to the embodiment frame. Authorization is resolved to a
  `Verdict` at the dispatch seam from each connection's session-cached account
  authorization, filled by the off-thread account task that owns account-store
  access and runs the app's login veto; the account record, its store, and the
  verdict primitive live in `musce_auth`/`musce_persistence`/`musce_action` (see
  authorization.md). It also runs a cold-content task that
  owns the `KvStore` and serves the app's cold reads/writes (`ColdOp`) off the sim
  thread, delivering results back through the event outbox, with an app-injected
  `decode_cold` turning opaque cold bytes into deliverable text. After draining the inbox it runs the app's
  injected systems (`App.systems`) on the phase pipeline, resolving their output
  through the same audience resolver, and runs `App.register` against a fresh
  world before load so an app's own component types deserialize and persist. Holds
  no app content; library-only (no binary).
- `musce_auth`: a pure domain leaf for account identity and authentication: the
  `Account` row (v7-UUID id, `Username`, optional `Credential`, a set of capability
  names, the `su` and `status` axes, opaque `app_data`), whose field types hold
  every invariant; `Username` (1 to 32 bytes of `a-z`, `0-9`, `_`, `-`, ASCII case
  folded); and `Credential` (an argon2id PHC string validated at construction,
  `Credential::hash`/`verify` run off the sim thread). Holds no storage (that lives in `musce_persistence`) and no
  capability vocabulary or verdict (that lives in `musce_action`). See
  accounts.md.
- `musce_net`: bounded raw TCP and WebSocket transports behind one `Connection`,
  plus the messages-in/events-out pipe and event router. An owned `Network`
  provides atomic listener startup, acceptor-owned security facts, Origin policy,
  connection and framing limits, bounded output mailboxes, and bounded shutdown.
  The authenticated session floor lives above it in `musce_host`.
- `musce_proto`: the wire vocabulary, a world-free leaf shared by net and host.
  Each direction is one envelope: `Incoming`/`Input` carries a `ClientMsg` or
  connection lifecycle, and `Outgoing`/`Output` carries a `ServerMsg` or a close.
  It also holds `EventKind`, `ConnectionId`, `WireId`, `Capabilities`, connection
  security facts, public `RenderNode` trees, their bounded text conversion and
  the typed message payloads. The world-addressed authoring form
  (`Event`/`Audience`) lives in `musce_action`, since it never crosses to net.
- `musce_action` owns the action layer, typed settings and `Present`. It reexports
  `RenderNode` and `RenderError` for apps. The
  mutation path (`apply` over the full `Mutation` set:
  `Move`/`Relate`/`Unrelate`/`Create`/`Destroy`/`SetComponent`/`RemoveComponent`,
  returning the mutation's subject), the `CommandTable` lookup and public `register`,
  the `Gate` variants (`Open`/`Cap(CapId)`) with the account-scoped capability check
  (`CapId`/`CapSet`/`Verdict`/`permits`, the `CapRegistry` name->id interner, and
  `Verdict::resolved` carrying the quell rule, plus the verdict carried read-only on
  `Ctx`), the foundational gauge value algebra (`GaugeId`/`GaugeLevel`/
  `GaugeDirection`/`GaugeTarget`), and the additive canonical affordance schema
  substrate (`schema::{AffordanceId, Parameter, Value, Formula, Effect,
  Action, ActionResults, ...}`) with typed state readers and qualitative
  gauge evaluation (`state::StateRegistry`), plus immutable canonical
  registration and the shared performer (`AffordanceRegistryBuilder`/`AffordanceRegistry`,
  `Ctx::perform`, `SystemCtx::perform`) and the reusable post-commit
  `EffectOracle`,
  and `dispatch_command` (run by both the embodiment and
  admin frames), `Ctx` and its public emit API (the surface an app's verbs
  program against), `SystemCtx` and the `System` type (the tick-loop analogue of
  `Ctx`/`VerbFn`: a system mutates through `apply` and emits room-addressed
  output, with both clocks and no actor), `SessionView` (the session floor a
  system reads: who acted this tick and each open connection's verdict), the
  conn->actor audience index
  (`Actors`, derived from the floor's session attachments resolved through
  `Focus`), bounded event staging, typed observation queues and audience resolution.
  The host rotates the queue once per tick.
- `musce_macros`: the dependency-light procedural authoring front end. It parses
  app `affordance!` declarations, rejects declaration-local errors at compile
  time, and emits only the typed adapters and canonical `musce` affordance types.
- `musce_ref`: the reference app and the worked example of standing an app up on
  the engine. Owns the bare verbs (`look`, `examine`/`x`, `read`, `inscribe`,
  `inventory`/`i`, `go`/bare direction, `take`, `drop`, `put`, `eat`, `give`,
  `pilot`, `release`, `say`, `tell`, `wave`, `attack`/`kill`, `help`) and the
  admin/builder verbs
  (`@tel`/`@goto`/`@summon`/`@create`/`@dig`/`@set`/`@destroy`/`@purge`/`@possess`/`@unpossess`)
  and their parsing (gated on the app's own `build`/`possess` capabilities), the
  observer's `Sight` for direct reads, pointing and local knowledge, and the
  name resolver (a typed noun matches the observer's names and aliases by exact
  match, then prefix, then a description substring, including for exits),
  its own kind markers
  (`item`/`creature`/`container`/`exit`/the player avatar, all app vocabulary the
  engine never interprets, with `container` its first consumers: `put` stashes a
  held thing in it, `give` hands one to a being, and `examine` reveals its
  contents), the combat stat components (`Special`, the seven-stat
  block, and `Health`) plus the registered qualitative `health` gauge and canonical
  `attack` consumer (Strength guarantees a downward health-region crossing; the
  `reap_depleted` threshold reaction destroys a depleted foe, converging on
  `death_cry`),
  the `Readable` book (the first cold-content consumer: a resident entity holds only
  the cold key, `read` fetches its text and `inscribe` overwrites it through the
  engine's async cold-op path, decoded by a UTF-8 `decode_cold`),
  the takeable rule, the control rule, and the app-owned canonical `take`, `drop`,
  `put`, `eat`, `give`, `go`, and `attack` affordances (including the `Locked`-exit
  guard and per-witness narration shared by commands, agency, wanderers, and sequences), the
  code-seeded starter world (with a controllable drone), the `@play` actor policy,
  and its own tick-loop systems (a `Wander` marker plus the `wander` system that
  drifts uncontrolled wanderers between rooms, the `reap_depleted` health-threshold
  reaction, the `death_cry` reaction that narrates a destroyed thing's demise from
  the `Fact` channel, and the sequence
  layer: the `Program`/`Sequences` components, the `sequence_sweep` system, and a
  seeded patrolling sentry and burning torch); the `offers` affordance-enumeration
  lookup (the renderer-side "what can I do to this?" read over the refusal model, with a
  three-way `OfferStatus`; see offers.md); builds the `App`
  and has `main` plus the end-to-end test. A real app forks this crate.
- `musce_index`: a typed secondary index over one component (`Index<C, K>`: one
  `build` that tracks and scans, exact `get`), maintained incrementally off the
  `ComponentChanged` trigger and `Destroyed`. The app holds its indexes as typed
  fields of a struct stored in a `World` resource (transient, never persisted). Its
  reference consumer is `musce_ref`'s coordinate layer: an integer `Xyz` on rooms,
  the `Spatial` resource with its `cell` index, `near` range queries, and the
  `@setpos`/`@pos`/`@nearby` verbs. See indexes.md.
