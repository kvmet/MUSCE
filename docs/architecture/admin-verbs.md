# Admin verbs and the reflection layer

> Status: **built.** The mutation set and the reflection operation it
> needs exist in `musce_core`/`musce_action` (engine); the admin builder verbs
> (`@tel`/`@goto`/`@summon`/`@create`/`@dig`/`@set`/`@destroy`/`@purge`/`@possess`/`@unpossess`)
> are built in `musce_ref` over the engine's admin frame (a `Gate::Cap`
> `CommandTable` reached through the `@`-namespace).

This is the building half of the action layer: the admin/builder `@`-verbs and the
type-erased reflection primitives they compile to. `apply`, the mutation
vocabulary, command dispatch, and atomicity live in [mutations.md](mutations.md); the
admin verbs are sugar over `apply`, just permission-gated and routed through
the `@`-namespace (see mutations.md's "Dispatch" and "Three buckets" sections).

## The admin verbs

The admin frame is a capability-gated `CommandTable` reached through the
`@`-namespace. Frame selection and the gate are engine mechanism (the floor's
lifecycle verbs vs the admin table vs the embodiment frame; `Gate::Cap` checks the
command's account verdict, and su bypasses it, see
[authorization.md](authorization.md)); the verbs themselves are app content in
`musce_ref`, which gates them on its own `build`/`possess` capabilities. Each compiles
straight to the mutation set, skipping the gameplay rules a player command
runs (see the sugar table in [mutations.md](mutations.md) for the per-verb mutation):

- `@tel #<thing> #<dest>`, `@goto #<thing>`, `@summon #<thing>` move entities.
  `@goto` travels to a thing's enclosing room (refusing a location-less target,
  pointing at `@tel`); `@summon` brings a thing to you regardless of where it is.
- `@create <kind>` spawns from a kind table into your room; `@dig <dir> [name]`
  digs a room, then creates an exit entity each way (wired by `Relate`, hardcoded
  opposites n/s, e/w, u/d). `@dig` checks capacity for all three new identities
  before creating the room. Both report the new entity's id. The `Mutation::Create`
  payload is a tag->value blob; this
  statically-known content builds it with `ComponentBlob`, naming Rust components
  (`Item`, `Description`, `Wander`, ...) so the tags come from `NamedComponent::TAG`
  rather than hand-written strings; a typo is a type error. The raw tag->value path
  is reserved for genuinely runtime input (`@set` from a user).
- `@set #<id>.<component> <json>` overwrites a whole component.
- `@setpos #<room> <x> <y> <z>` sets a room's integer coordinates; `@pos [#<thing>]`
  reports them (defaulting to the room you are in); `@nearby [<radius>]` lists rooms
  within a radius, using the spatial index rather than a full scan. These are the
  reference app's coordinate layer over the generic secondary index (see
  indexes.md), not engine machinery; `@setpos` writes the tracked `xyz` component,
  which is what feeds the index.
- `@destroy #<target>` despawns one entity, spilling its contents up into its own
  container (the safe, recoverable default); `@purge #<target>` is the recursive
  opt-in that takes the contents with it (irreversible). Purge snapshots the full
  original subtree in postorder before mutation. It skips candidates already
  removed by a relation cascade, while errors on remaining live candidates stay
  visible. The snapshot keeps descendants in scope when a cascade reparents them.
- `@possess #<target>` establishes the `Controls` capability edge from you onto a
  target so you may pilot it; `@unpossess #<target>` tears that edge down. Core
  clears focus outside the resulting control chain. Both act only on your own edge:
  `@possess` refuses a target someone else already controls (no silent steal) and
  `@unpossess` refuses one you do not control, so neither can strand another
  controller's cursor. Aiming the control cursor stays with the player `pilot` verb
  (see [networking-and-sessions.md](networking-and-sessions.md)).

Entities are referenced by id, written `#7`; the creation verbs report the new id
so a builder can chain commands. A name-to-id `@find` is worthwhile builder work
and remains unbuilt.

## SetComponent granularity

Typed code changes fields through `World::modify`, which marks the entity dirty
and emits the tracked change. The type-erased `SetComponent` mutation replaces a
whole component through registered deserialization. `World::component_value`
already supplies the JSON read side. Live reflection rejects identity and relation
tags so these writes cannot bypass identity or relation invariants.

`@set #7.description "a torch"` is built. The dotted field form is reserved but
unbuilt. Field editing is worthwhile now because structured components already
exist, including `Health`, `Special`, `Xyz`, and `Readable`.

Implement the field form in the app verb: read the component, replace the selected
existing object field, then pass the full value through `SetComponent`. Reject
missing fields, non-object values, and invalid typed values without mutation.
This consumer needs no generic merge/patch framework. A scalar newtype such as
`Description` remains a whole-value edit.

## The mutation set and reflection primitives

`Mutation` includes the full structural set, the typed reflection of the
`World` mutators: `Create { components }`, `Destroy { entity }`,
`SetComponent { entity, tag, value }`, `RemoveComponent { entity, tag }`. The
payloads are type-erased JSON; `musce_core` re-exports `serde_json`'s `Value` (as `Json`) and `Map`
so the action layer names them without a `serde_json` dependency of its own.

Each mutation is a thin `apply` arm over a `World` method, the way `Move` wraps
`move_entity`: the mutation needs the private registry and ecs, so it lives in
`musce_core`.

- `World::create` validates and builds an entity from a tag->value blob and
  `spawn`s it. It is **location-less**: it makes a root entity and never places it.
  Placement is a separate `Move` the command layer composes only when it makes
  sense; an entity may legitimately stay location-less, or its container may be
  unknown at creation. Prescribing the move in the primitive would be wrong.
- `World::set_component` / `remove_component` deserialize-and-`insert_one` / remove
  one component on a live entity. `remove_component` returns whether the
  component was present; an absent component gets no dirty mark and no fact.
- `World::component_value(id, tag)` returns `Ok(None)` for a missing entity or
  absent component. An unknown tag on a live entity or a failed JSON encoding
  returns a `RegistryError`. Encoding errors identify the entity and tag.
- `ComponentBlob::try_with` adds a typed value to a creation blob or reports
  an encoding error with its tag. `with` panics on an encoding error.

`apply` returns the mutation's **subject** `EntityId` (`Result<EntityId,
ApplyError>`). `Create` allocates its id
inside `spawn`, so returning it is the only way the caller learns the new id;
returning the subject uniformly keeps the other arms consistent.

Guards, enforced structurally (an `ApplyError`, never player-facing):

- **Relation tags are refused** on the live paths (`create`/`set`/`remove`):
  writing a forward-link raw skips the cycle check and the reverse-index
  bookkeeping, so the change must go through `Move`/`Relate`. Load is exempt
  because `rebuild_relations` runs after it; a live mutation has no rebuild pass.
- **The identity tag is refused** on the same live paths (`create`/`set`/`remove`):
  `Id` must track the `EntityIndex`, and `spawn` assigns it.
- Otherwise the usual structural checks: the entity exists, the tag is registered,
  the value deserializes.

`ComponentRegistry` provides, per registered tag, three operations using the
existing `ser_one`/`deser_one` pattern (deserialize-and-`insert_one` into a live
entity, remove-by-tag, serialize-one-to-`Json`) plus an `is_relation_tag`
predicate for the guard above.

## Open questions

- **`@destroy` vs `@purge`.** **Settled as a two-verb split.** `despawn` reparents
  contents up (Reparent cascade in `containment.rs`), so `@destroy bag` spills its
  contents to the floor: the safe, recoverable default, since a fat-fingered
  destroy leaves the contents standing where the container was. `@purge` is the
  recursive opt-in that traverses the containment subtree depth-first and takes
  everything with it, for when a builder genuinely means "and all of it gone." A
  builder reaches for `@purge` only when they mean irreversible, so it refuses the
  actor and refuses a subtree the actor is standing inside.
- **`@dig` opposite-direction convention.** **Decided for the first admin slice:**
  hardcoded opposites n/s, e/w, u/d in `musce_ref`. A per-dig override (`@dig n=s`)
  and a content table remain a later option, added when a builder needs an
  asymmetric link.

Prior art: Bevy/flecs command buffers (the mutator set at the engine layer);
MOO/Diku `@`-commands (the admin-verb bucket). Mirror the Diku surface builders
know, but resolve it to this mutation set over composable components plus the JSON
registry, not Diku's fixed struct fields.
