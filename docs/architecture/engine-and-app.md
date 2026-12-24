# Engine and App

> Status: **built, including generic canonical pointing.** The
> runtime (`musce_host`) is a library parameterized by an
> injected `App`; the engine crates carry no app content; the reference app
> `musce_ref` owns the verbs, the seed world, name resolution, the `@play` actor
> policy, `main`, and the end-to-end test. This records the boundary between the
> engine substrate and an app built on it, the `App` the runtime is
> parameterized over, and the role of `musce_ref`.

## The substrate is not an app

MUSCE is an engine, not an app. The crates built so far (`musce_core`,
`musce_proto`, `musce_action`, `musce_macros`, `musce_net`, `musce_host`,
`musce_persistence`) are substrate: they own world state, the mutation and
authoring paths, the transport, and the runtime, and they stay free of any
particular app's content. An app supplies the content: its verbs and how they
parse, what exists at boot, how things read in prose, and what the rules are.

The first action slice put a handful of verbs, a seed world, and name resolution
inside `musce_action` to prove the plumbing end to end. That was scaffolding: app
content living in an engine crate. It now lives in `musce_ref`.

## musce_ref: the reference app

`musce_ref` is the minimal reference app that ships in this repo. It exists for
three reasons:

- **The end-to-end fixture.** Integration tests drive a real app through the real
  engine; that app is `musce_ref`. The engine crates stay content-free while
  still being exercised whole.
- **The worked example.** It is the canonical demonstration of standing an app up
  on the engine: build a command table, seed a world, choose an actor, call the
  runtime.
- **The fork point.** A real app forks `musce_ref` and replaces its content. Real
  games do not live in this repo.

It is deliberately small and opinionated: English-first parsing, plain prose, a
few rooms. Where it has to choose a convention it picks one rather than
generalizing; if you need a different choice, you fork this piece, not the engine.

## Topology: the runtime is a library, the app is the binary

`musce_host` is a runtime *library*. Its `run` owns the sim thread, the tick loop,
boot load, persistence, and networking, and it holds no app knowledge. It takes the app as
an injected value:

```
musce_host::run(store, config, shutdown, app) -> RunReport
```

`musce_ref` is the binary. Its `main` builds the reference `App` and calls `run`.
The host validates the world before binding listeners. A bind failure precedes
`App.seed` and the first tick. Even headless apps must enable `musce_host` info
events to [create an operator](authorization.md#the-operator-seed). Set the
shutdown flag and await `run` to drain writes and release listeners before
reusing the store. Dropping the future can leave writes in flight.

An external app does the same from its own repo: depend on the `musce` facade,
build its own `App`, call `run`. The runtime is reused; only the content differs.
The single in-repo consequence is that `main` moves from `musce_host` into
`musce_ref`.

The dependency arrows stay acyclic and the runtime never depends on the app. An
app binds only to the facade, which re-exports the engine layers below it (see
[The `musce` facade](#the-musce-facade)):

```
musce_ref -> musce -> musce_macros
                   -> musce_host -> musce_action -> musce_core
                                                -> musce_proto   (a dependency-free leaf)
```

`musce_proto` is the wire vocabulary and references no world identity, so it sits
below the action layer as a leaf rather than in a line above `musce_core`.

## The App injection

`App` is the whole of what the runtime needs from an app, and it is small:

- **`settings: Arc<SettingRegistry>`** supplies the vocabulary for `@settings`.
  The default registry includes `SCREENREADER` (off). Register additional static
  `Setting<T>` values before sharing the registry. Each declares a stable key,
  default, help, parser and canonical encoder. Keys use up to 64 lowercase ASCII
  letters, digits or underscores. The word `reset` is reserved. Values are single
  words up to 256 bytes. Duplicate keys and invalid defaults fail at registration.
  Verbs read `ctx.settings().get(&SETTING)`. A view reads its recipient's settings
  in `Present::render`. Every field of the returned `RenderNode` is public to
  that recipient. Keep private data out of the tree. The host chooses the
  transport representation.
- **`commands: CommandTable`** the in-app verb registry the embodiment frame
  dispatches against.
- **`admin: CommandTable`** the `@`-namespace builder verbs, capability-gated and
  rule-bypassing, dispatched through the admin frame. Same `CommandTable`
  mechanism as `commands`; the gate (`Gate::Cap`) carries the difference. Empty
  for an app with no builder surface.
- **`seed: fn(&mut World)`** builds the starting world when the database loads
  empty; a loaded world is left untouched.
- **`choose_actor`** the `@play` policy: which actor a connection comes to drive.
  It receives the authenticated `AccountId`, or `None` for a guest, so an app can
  select only that principal's characters. The reference stub still returns its
  single seeded avatar. Persisted `Controls`/`Focus` then resolves which body that
  selected character drives (see
  [networking-and-sessions.md](networking-and-sessions.md)).
- **`systems: Vec<fn(&mut SystemCtx)>`** the tick-loop systems the runtime carries
  on the phase pipeline, run in order every tick (see
  [concurrency.md](concurrency.md)). A `Vec`, so the runtime runs N by
  construction; empty for an app with no simulation.
- **`register: fn(&mut World)`** registers the app's own component (and relation)
  types on a fresh world, run before load and seed, since registration must
  precede deserialization. Engine types register themselves in `World::new`; this
  is where an app adds its own, so they round-trip through persistence like any
  built-in. The reference app registers its kind markers (`item`, `creature`,
  `container`, a player avatar, a gift recipient, an exit), its exit-connectivity relations
  (`LeadsFrom`/`LeadsTo`), and its behavior components (`Wander`, `Locked`,
  `Aliases`, the sequence types) here. Every component an app writes must be
  registered here: `World` rejects an unregistered type on `insert` and `spawn`
  with `MutateError::UnregisteredComponent`. An app-defined relation must be
  registered before any world that uses it is built or loaded, since registration
  is what wires its serialization and cascade. Transient per-world state that must
  not persist belongs in a `World` resource, not a component.
- **`affordances: fn(&World, &CapRegistry) -> Result<AffordanceRegistry, _>`**
  builds and activates the app's immutable canonical affordance vocabulary after
  world-type registration. Boot fails if its schemas or typed state readers do
  not match the registered world. The host owns the result and injects the same
  registry into every `Ctx` and `SystemCtx`, so verbs, clicks, scripts, and
  autonomous systems cannot accidentally perform against different vocabularies.
- **`caps: CapRegistry`** the app's capability vocabulary, interned to `CapId`s as
  it wires its `Gate::Cap` gates. The runtime resolves account grant strings against
  this same registry (see [authorization.md](authorization.md)); opaque ids carry
  registry provenance so accidentally mixing registries fails closed. Empty for an
  app with no capability-gated verbs.
- **`snapshot: fn(&World, EntityId) -> web::SnapshotData`** is the pointing web
  client's world projection: the perceivable containment tree for an actor, rooted
  at its locus and including that locus's relation-backed exits as clickable nodes.
  A nested locus appears as a visible shell, but its contents, exits, and references
  to them stay behind that perception boundary. Every projected child passes the
  same ID disclosure check as pointing offers. The app can let a player name a
  stranger in text while withholding the stranger's ID. The actor is the root
  outside a locus. Each node carries the observer's name and details for it. This
  is app policy because names, kinds, and detail projection are app vocabulary; the
  engine only routes the read and serializes the result (see
  [networking-and-sessions.md](networking-and-sessions.md) and
  [offers.md](offers.md)). An app with no pointing client returns empty projections.
- **`interactions: InteractionPolicy`** controls what the pointing client can
  learn and attempt. `can_reference` permits entity IDs and `public_result`
  permits result fields. Both deny by default in `InteractionPolicy::none()`.
  The app can use registry discovery in `offers` and filter classified actions
  through `disclose` for both text and pointing. The host checks [visibility](offers.md),
  derives private inputs and calls `validate` on the complete action before
  the shared performer checks authority and guards.

### The component boundary

The engine defines a component only when engine code reads it. Apps register
their own kinds, components and relations through `App.register`. For example,
`musce_ref` owns `Item`, `Creature`, `Container`, `Player` and `Exit`. The app
decides what a player can take or fill. Its `LeadsFrom` and `LeadsTo` relations
connect rooms and use the engine's generic cascade rules.

Each app component needs a stable tag and a JSON representation that preserves
its meaning on reload. Test custom encodings with representative values.
[Snapshot capture](persistence.md#snapshot-model) detects encoding and decoding
errors, but only the app can tell whether a decoded value means the same thing.
Use `World` mutators for every change to persisted or indexed state.

One kind stays in core, and not by accident: it *is* the engine's model.

- **`Locus`** is the perception boundary: a scope in the containment tree that the
  engine finds (`enclosing_locus`) and snapshots at destruction (the `Fact`
  channel's `last_locus`). It is neutral. The engine assigns it no further meaning;
  the reference app tags its rooms with it, so co-located things in a room share a
  scope, but a non-MUD application (a data store with logic) could make its loci
  anything. This is the one world-model commitment the engine makes, and it is
  load-bearing: `enclosing_locus` and the audience resolver read it. "Room" is not
  an engine word.

Permissions are *not* such a kind: authorization is account-scoped, resolved to a
verdict at dispatch, not a marker the engine reads off the actor (see
[authorization.md](authorization.md)). An app whose perception is not
containment-hierarchical (a coordinate grid, a radius) would need the engine to
grow an app-supplied scope function. Defer that seam until a concrete app requires
it. The containment-scoped `Locus` is the one deliberate
model assumption the "an app never modifies the engine" rule is scoped within.

`App` is a plain struct of values and function pointers, matching the command
and component registries. World state belongs in components or resources.

The runtime owns the account floor. The app chooses the actor for `@play`
and declares the preferences available through `@settings`.

## The engine's app-facing API

For an app to live in its own crate the engine must expose the surface an app
programs against. This is the real design work the split forces; the rest is
moving files.

- **`CommandTable` registration.** A public way to register a verb: a name, a
  permission `Gate` (`Open` for in-app verbs, `Cap` for capability-gated verbs), the
  verb's function. The lookup (exact name, then first registered prefix), the gate check,
  and `dispatch_command` (which both the embodiment and admin frames run through)
  stay engine mechanism; the verbs and their parsing are the app's. Registration
  asserts that each startup declaration is a nonempty lowercase parser word and is
  not an exact duplicate. Apps can register a sequence parser for one verb
  and an immediate cancellation callback through the same table. The host owns
  [queue limits, pacing and cancellation](command-dispatch.md#the-command-queue).
- **`Ctx` and a public emit API.** The command context takes one `Caller` bundle
  (actor, connection, settings and account-scoped `Verdict`) beside `&mut World` and the
  host-owned affordance registry, preventing
  those inputs from drifting. It exposes read-only `verdict`/`permits`/`is_su`
  authority queries plus a small public emit surface: a first-person line to the
  actor, a third-person line to the room excluding a set of parties (the actor, or
  the actor and a directed target both), and a directed line to a specific entity
  (resolved to its driving connections). Verbs are
  `fn(&mut Ctx, &str)` (`VerbFn`). The exact method names are an open detail; the shape is
  fixed. `Ctx::perform` always uses that injected registry. `SystemCtx::perform`
  does the same for autonomous callers, with an explicit verdict.
- **`apply` / `Mutation` / `ApplyError`.** Already public: the structural mutation
  path an app's affordance handlers commit through.
- **The canonical affordance types and `affordance!` surface.** The engine-owned
  schema, state registry, immutable affordance registry, shared performer, and
  reusable post-commit `EffectOracle`, plus the app-facing procedural macro, are
  built. The description language declares
  typed inputs/results, logical requirements and effects, a resolution contract,
  and the Rust observer, handler, and narrator that implement the affordance. It generates
  typed values, adapters, and registration metadata, then lowers to the canonical AST; see
  [affordance-authoring.md](affordance-authoring.md).
- **The audience resolver, `StagedEvent`, and `Actors`.** The app chooses the
  witness bodies, what each can perceive and which views to queue for systems.
  The engine publishes each selected view once per listener, resolves live
  bodies to connections and renders each view with account settings.

Name resolution leaves the engine entirely. Matching a typed noun against
descriptions is opinionated, English-leaning policy, so it lives in `musce_ref`
over the world queries the engine already exposes (`contents`, `container_of`,
`enclosing_locus`, component access). The engine owns no naming.

## The `musce` facade

An app depends on one crate: `musce`. It re-exports the engine's app-facing
surface, grouped by concept rather than by originating crate: `musce::world`
(identity, components, relations, queries), `musce::action` (verbs, dispatch, the
mutation path, the emit channel), `musce::store`, `musce::wire`, `musce::auth`,
the composition root (`App`, `run`, `Config`) at the crate root, and a curated
`musce::prelude`. An app never names `musce_core`, `musce_host`, or the rest
directly, and `hecs` is not re-exported: entities are built with
`musce::world::EntityBuilder` and kind markers declared with
`musce::world::marker!`.

Grouping by concept decouples a public path from the crate that currently holds
the type: moving `Ctx` between crates, or merging two, does not move
`musce::action::Ctx`. The facade is the only stability contract an app binds to;
the internal split churns freely behind it.

`musce_ref` depends on `musce` alone, so the surface is self-testing: a gap is a
compile error in this repo, not a downstream app's discovery.

Optional subsystems attach as cargo features on the facade, not as dependencies an
app wires itself. The first is `musce_index` (a generic component index, reached
at `musce::index`; see indexes.md), taken with `features = ["musce_index"]`; a
plugin thus costs one feature flag on the crate an app already depends on, and stays
invisible to games that do not enable it.

## What moves where

| Concern | Lands in |
|---------|----------|
| `Mutation`, `apply`, `ApplyError` | `musce_action` (engine) |
| `CommandTable` lookup + `register`, `Gate` | `musce_action` (engine) |
| `Ctx` + public emit API, the verb type (`VerbFn`) | `musce_action` (engine) |
| audience resolver, `EventBatch`, `ObservationQueue`, `Actors` | `musce_action` (engine) |
| `Locus` (perception boundary), `enclosing_locus`, containment, the relation layer | `musce_core` (engine) |
| the runtime, `run`, the `App` type, the floor | `musce_host` (engine) |
| exit connectivity (`LeadsFrom`/`LeadsTo`, `exits_of`) | `musce_ref` (app) |
| verbs (`look`/`go`/`take`/`drop`/`say`) + parsing | `musce_ref` (app) |
| admin/builder verbs (`@tel`/`@goto`/`@summon`/`@create`/`@dig`/`@set`) | `musce_ref` (app) |
| `Gate` tiers, `dispatch_command`, the admin frame | `musce_action`/`musce_host` (engine) |
| name resolution | `musce_ref` (app) |
| the seed world | `musce_ref` (app) |
| narration prose, the takeable rule | `musce_ref` (app) |
| `@play` actor-choice policy | `musce_ref` (app) |
| `main` and the end-to-end test | `musce_ref` (app) |

## Build order

1. Make the engine surface public: `CommandTable::register` and the `Ctx` emit
   API, so a verb can be defined outside `musce_action`.
2. Add the `App` type to `musce_host` and parameterize `run` over it: seed via the
   injected `seed`, and route `@play` through the injected actor policy.
3. Create `musce_ref`: move the verbs, name resolution, seed, narration, and the
   `@play` policy into it; give it `main` and the end-to-end test.
4. `musce_action` and `musce_host` now carry zero app content. Update the docs
   that described those verbs as living there to point here.

The crate and binary-target wiring is settled: `musce_ref` is a workspace member
with both a library and a binary (its `main`); `musce_host` is library-only (its
`main` moved to `musce_ref`), and the end-to-end test lives in `musce_ref` too.
