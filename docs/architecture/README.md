# MUSCE Architecture

MUSCE is an ECS-based MUD engine in Rust, aimed at a deep, emergent simulation
(think "Dwarf Fortress MUD") on a room-based world rather than a continuous
grid. It is a long-term project; this directory records the decisions that shape
it and why, so they survive between bursts of work.

## Cross-cutting principles

These hold across every subsystem:

- **World-as-truth.** The in-memory ECS world is authoritative. The database is
  its persisted form, written and read but never queried at runtime.
- **One authoritative sim thread.** A single thread owns the world and the tick
  loop. Everything else (networking, persistence) runs on other threads and
  communicates by message: incoming messages in, events out.
- **Atomic mutation, no rollback.** An action either passes all its checks and
  commits, or it is refused before changing anything; once it begins mutating it
  cannot fail. The single sim thread gives this for free, so the engine never
  needs transactions, rollback, or two-phase commit within a tick. Do not reach
  for that machinery: the absence of it is a design choice, not a gap. Validation
  is the only refusal point; reactions respond to what happened, they never unwind
  it.
- **Explicit world ownership.** Actions and reads run synchronously within
  one `World`. Stable `EntityId` values preserve identity; cross-shard routing
  and ownership transfer remain unbuilt.
- **Global identity.** Every entity has a stable `EntityId` distinct from its
  local `hecs::Entity` handle, so references survive persistence and shard
  boundaries.
- **Seams, not machinery.** Sharding, scripting, and parallelism are designed
  for but not built. We keep the conventions that preserve the option and
  refuse to build the framework until the need is real.

## Documents

- [glossary.md](glossary.md): one word per meaning for actions, commands, and planning.
- [Affordance planning proof](../proofs/affordance-planning/README.md): the intended
  predicate, planning, and execution specification, with section proofs and open
  obligations. *(Under construction; production correctness is not established.)*
- [ecs-and-relations.md](ecs-and-relations.md): the ECS, identity, the generic
  relation layer, containment, and relation invariants.
- [world-queries-and-mutation.md](world-queries-and-mutation.md): the sealed public
  read boundary, typed mutator contracts, and allocation-free relation traversal.
  *(Built; a sanctioned bulk mutator remains consumer-shaped and deferred.)*
- [persistence.md](persistence.md): World-as-truth, the delta snapshot model, the
  blob schema, and the save/confirm contract.
- [cold-storage.md](cold-storage.md): the cold content store (`KvStore`), its async
  off-thread cold-op path, and why dedup and content-addressing are app concerns.
  *(Built: `KvStore` and the wired book `read`/`inscribe` path.)*
- [concurrency.md](concurrency.md): the threading model, the tick pipeline, and
  why there is no auto-scheduler. *(Built: the sim thread, the tick loop, and the
  system pipeline carrying `App.systems`.)*
- [mutations.md](mutations.md): the `Mutation` vocabulary as the single mutation
  path, the structural-only `apply`, atomicity, and where rules and perception
  live. *(Built: `apply`; the core verbs and seed live in `musce_ref`.)*
- [facts.md](facts.md): the structural-fact/reaction channel: the selection
  principle (a fact recovers only what a reaction cannot reconstruct), the
  `Destroyed`/`Moved`/`LocusChanged` facts, and the carried-subtree boundary.
  *(Built.)*
- [indexes.md](indexes.md): the typed secondary-index crate (`musce_index`), the
  `World` resource store it is homed in, its `ComponentChanged`-driven maintenance,
  and the reference spatial consumer (`Xyz` on rooms, `@nearby`). *(Built.)*
- [command-dispatch.md](command-dispatch.md): the command/action boundary, the
  `CommandTable` dispatch registry with prefix lookup, and the `Event` output
  channel with sim-side audience resolution. *(Built.)*
- [admin-verbs.md](admin-verbs.md): the admin/builder `@`-verbs and the
  type-erased reflection primitives they ride (the full `Mutation` set,
  `SetComponent` granularity, the generic mutators and guards). *(Built.)*
- [accounts.md](accounts.md): the `Account` row, the `Username` and `Credential`
  types that hold its invariants, and the columnar `accounts` table with its
  checked reads and single writer. *(Built.)*
- [authorization.md](authorization.md): authentication vs authorization,
  capabilities and the verdict (with the quell rule), and the async auth flow. *(Built: the account model and store, the
  interner and verdict, the bounded off-thread account task, typed browser
  credentials, local password login and self-service password change, and the
  operator seed with its logged password. Protected remote login, operator recovery,
  resumption, and OpenID Connect are conditional.)*
- [engine-and-app.md](engine-and-app.md): the boundary between the engine
  substrate and an app built on it, the `App` the runtime is parameterized over,
  and the in-repo reference app `musce_ref`. *(Built.)*
- [sequences.md](sequences.md): timed behavior as components, sequences and
  effects on a shared skeleton, and how they differ from systems. *(Built, in
  `musce_ref`: the `Program`/`Sequences` components, the `sequence_sweep` system, and
  a seeded patroller and burning torch.)*
- [affordances.md](affordances.md): the engine-owned canonical affordance
  representation: actor plus typed inputs/results, functional state slots,
  boundary-aware derived locus, input binding, guards, resolution contracts, gates,
  and schema validation. *(Built: canonical identifiers, typed values and
  input/result declarations, formulas/effects, partial bindings, actions,
  results, typed state-reader registration, closed-condition evaluation, finite
  symbol domains, qualitative gauge regions, immutable schema/handler
  registration, structural schema validation, the shared
  performer, its typed execution/observation/narration boundary, and one boot-time
  registry injected into command and system contexts, and the Rust `affordance!`
  authoring macro and reusable `EffectOracle`. Reference text, pointing, systems,
  sequences, and agency are migrated.)*
- [affordance-authoring.md](affordance-authoring.md): the Rust `affordance!`
  description language, generated typed handler interface, closed-vocabulary
  boundary, and path to future non-Rust front ends. *(Built and used by all seven
  reference gameplay affordances.)*
- [affordance-contracts.md](affordance-contracts.md): ordered applicability
  guards, deterministic/contested/opaque resolution, unconditional effects, and
  executable-oracle obligations. *(Built: structural registration checks, shared
  binding/gate/guard checks, resolution enforcement, result validation, and
  post-commit typed narration, plus result-aware gauge and locus verification used
  by every reference affordance.)*
- [gauges.md](gauges.md): the split between stored components and derived gauges,
  raw normalized readings, registered qualitative regions, strict directional
  effects, and the gauge planning design. *(Built through evaluation, strict
  directional effect verification, and the reference health / attack vertical;
  gauge planning waits on Extension 1.)*
- [offers.md](offers.md): parameter-aware affordance enumeration for pointing
  clients, partial typed input substitutions, result declarations,
  missing-input picks, and the generic perform wire shape. *(Built.)*
- [agency/](agency/README.md): autonomous behavior on the shared affordance layer:
  drives, goal arbitration, bounded forward planning over declared effects,
  knowledge-scoped input binding, and performing routes with replanning.
  *(Categorical planner, arbiter, pursuit driver, planning manager, travel
  across rooms, belief roots, routes through created results, and the
  reference app's memory and search built; gauge planning deferred; player commands paced through the command queue built, goal commands proposed.)*
- [networking-and-sessions.md](networking-and-sessions.md): transports behind one
  `Connection`, input modes, and the session/control model (embodiment vs modal
  overlay, the account floor, staff multi-puppet). *(Built: bounded raw TCP and
  WebSocket, Origin policy, acceptor security facts, session floor, and durable
  `Controls`/`Focus` embodiment; the rest conditional.)*
- [production-hardening.md](production-hardening.md): built local transport,
  credential, and ordered-save hardening, plus conditional remote auth, resumption,
  recovery, and crash-durability contracts.
- [sharding.md](sharding.md): the deferred sharding plan and the seams kept now
  to make it possible.
- [benchmarks.md](benchmarks.md): the criterion benchmark set, where micro vs
  macro benches live and why, how to run and read them, and the named-baseline
  workflow for measuring a change's gain. *(Built.)*

## Status

Built:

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
  holding the auth layer's records in the same store (see authorization.md).
- `musce_host`: the runtime as a library, parameterized by an injected `App`
  (`run(store, config, shutdown, app)`): the tick loop (fixed cadence, `TickCtx`
  carrying both clocks), boot load, periodic + graceful-shutdown persistence, the
  session floor (`@quit`/`@who`/`@help`/`@play`, the actor choice app-injected, plus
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
  security facts, and the typed message payloads. The world-addressed authoring form
  (`Event`/`Audience`) lives in `musce_action`, since it never crosses to net.
- `musce_action`: the engine's action layer, free of app content. The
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
  output, with both clocks and no actor), the conn->actor audience index
  (`Actors`, derived from the floor's session attachments resolved through
  `Focus`), and the sim-side audience resolver.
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
  unified
  name resolver (a typed noun matches a thing's `Name` exact-then-word-prefix, then
  its app-side `Aliases`, then a `Description` substring; movement resolves an exit
  through the same path), its own kind markers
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
  guard and fixed narration shared by commands, agency, wanderers, and sequences), the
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

Current independent work:

- Field-level `@set` for existing structured components and builder `@find`.
  Whole-component reflection is built. See [admin verbs](admin-verbs.md).

Deferred with consumer or measurement triggers:

- Destruction-cascade planning with a consumer that needs structural requirements.
- Unbound symbol enumeration with a symbolic planning input. Persisted pursuit
  continuity is a separate decision. See [agency](agency/README.md).
- Runtime sequence attach/detach with builder authorship; repeat counts with a
  bounded-repeat effect; branching and state waits with a concrete script. Seeded
  world RNG comes with the first stochastic system. See [sequences](sequences.md).
- Protected remote login and verifier abuse controls with the first authenticated
  nonloopback deployment. Choose native TLS or a trusted proxy from that deployment.
  Resumption needs a reconnect client, recovery needs
  operated accounts, and SSH/OpenID Connect need a client or identity requirement.
  See [production hardening](production-hardening.md).
- Crash-window measurement needs a concrete loss objective, backend, and workload.
  A journal remains conditional on those results. See
  [world durability](production-hardening-durability.md).
- Gameplay possession, multi-puppet slots, and modal input with the corresponding
  gameplay/client consumer. See [networking and sessions](networking-and-sessions.md).
- Shared `Portal`/`Through` state with a two-sided door; richer locks with actual
  content. Exit aliases and the canonical `Locked` movement guard are built. See
  [ECS and relations](ecs-and-relations.md).
- Locator, subset loading, allocation, and handoff with paging or a concrete
  multi-shard deployment. See [sharding](sharding.md).
- Non-Rust affordance authoring with an author or hot-reload requirement. See
  [affordance authoring](affordance-authoring.md).
- Relation traversal acceleration and gauge batch/index work with measured hot
  reads; ordered secondary indexes with sparse/range queries. See
  [indexes](indexes.md) and [gauges](gauges.md).
- Sound, smell, and light as timed exit-graph propagation with corresponding
  hearing, scent, or visibility gameplay. A different perception scope needs a
  non-containment app. See [engine and app](engine-and-app.md).
