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
  blob schema, and the save/confirm contract. Both stores require an app ID
  and a saved data version.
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
  `CommandTable` registry, shorthand, queued steps and cancellation. The `Event`
  channel supports per-witness narration, room speech with independent hearing,
  typed NPC observations and per-connection render nodes. *(Built.)*
- [admin-verbs.md](admin-verbs.md): the admin/builder `@`-verbs and the
  type-erased reflection primitives they ride (the full `Mutation` set,
  `SetComponent` granularity, the generic mutators and guards). *(Built.)*
- [accounts.md](accounts.md): the `Account` row, the `Username` and `Credential`
  types that hold its invariants, account preferences, and the shared account
  task that serializes writes. *(Built.)*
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
  input declarations, role bindings, guarantees, intent, outcome tables,
  [creation templates](affordances.md#creation-templates) for live and modeled births,
  [ordinary result binding](affordance-contracts.md#modeled-state) for direct predictions,
  typed state-reader registration, closed-condition evaluation, finite
  symbol domains, qualitative gauge regions, immutable schema/handler
  registration, structural schema validation, the shared
  performer, its typed execution/observation/narration boundary, and one boot-time
  registry injected into command and system contexts, and the Rust `affordance!`
  authoring macro and reusable `EffectOracle`. Reference text, pointing, systems,
  sequences, and agency are migrated.)*
- [affordance-authoring.md](affordance-authoring.md): the Rust `affordance!`
  description language, generated typed handler interface, closed-vocabulary
  boundary, and path to future non-Rust front ends. *(Built and used by all
  reference gameplay affordances.)*
- [affordance-contracts.md](affordance-contracts.md): ordered applicability
  guards, resolution modes, guarantees, selected outcome promises and
  executable-oracle obligations. *(Built: structural registration checks, shared
  binding/gate/guard checks, resolution enforcement, result validation, and
  post-commit typed narration, plus result-aware gauge and locus verification used
  by every reference affordance.)*
- [gauges.md](gauges.md) covers measures, attributes, fixed fields and
  reader dependencies. Direct successors model opaque and derived changes.
  Reference Health and inventory Load are built. The X1 query supports gauge search.
- [offers.md](offers.md): opt-in discovery for examination and pointing,
  private inputs derived from guards, candidate choices, entity visibility,
  public result fields and the generic perform wire shape. *(Built.)*
- [agency/](agency/README.md): autonomous behavior on the shared affordance layer:
  drives, goal arbitration, bounded forward planning over declared effects,
  knowledge-scoped input binding, and performing routes with replanning.
  *(Categorical planner, arbiter, pursuit driver, planning manager, travel
  across rooms, belief roots, routes through created results, and the
  reference app's memory and search built. The X1 driver supports gauge and action goals, active promise checks and bounded replay.
  The command queue and `go home` are built.)*
- [networking-and-sessions.md](networking-and-sessions.md): transports behind one
  `Connection`, input modes, and the session/control model (embodiment vs modal
  overlay, the account floor, staff multi-puppet). *(Built: bounded raw TCP and
  WebSocket with structured events, Origin policy, acceptor security facts,
  session floor, and durable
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

Built: what each crate holds is in [crates.md](crates.md).

Current independent work:

- Field-level `@set` for existing structured components and builder `@find`.
  Whole-component reflection is built. See [admin verbs](admin-verbs.md).

Deferred with consumer or measurement triggers:

- [App migrations](../tech-debt.md#app-migrations) with the first incompatible
  format change that must keep saved worlds.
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
