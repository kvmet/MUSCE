# Offers: Partial Actions for Pointing Clients

> Status: **built.** Canonical partial-action validation and classification,
> app-owned exposure policy, the generic host path, typed wire bindings, and the
> pointing client are integrated. Offers expose an affordance signature plus a
> partial typed input substitution; a committed action may return typed results.

A text parser starts with a verb and maps noun phrases onto affordance parameters.
A pointing client starts with an entity and asks which affordances can accept it.
Both are partial-action front ends over the same affordance schema.

## A pure read

Offer enumeration is a private lookup. It performs no mutation, emits no
narration, and triggers no in-world reactions. Active `examine` remains a gameplay
verb; passively asking what may be done with an entity does not run it.

The same boundary applies to entity details and containment trees. They are
private projections of world state, distinct from narrated actions that may be
observed or reacted to.

## Parameter-aware offers

An offer carries:

- the affordance id and display name;
- its typed inputs and the result declarations public to this actor;
- the partial input substitution already supplied;
- the inputs still requiring values;
- the result of evaluating every guard that is bound enough to test.

The selected entity does not implicitly mean `object` or `target`. The app's
offer rule binds it to a declared parameter:

```text
selected chest:
    put.container = chest

selected coin:
    take.item = coin
    put.item = coin

selected exit:
    go.exit = exit
```

Those parameter names are affordance-local labels carried in-band. A generic client
does not need app-specific knowledge of argument positions.

## Classification

Offer status is:

```text
Available
Needs(inputs)
Refused(reason)
```

- `Available` means every input is bound and every declarative guard holds.
- `Needs` lists the unbound inputs the client must ask the user or solver to
  fill.
- `Refused` means the caller's verdict fails the gate, or at least one fully
  bound guard is false. A guard refusal's reason comes from the earliest
  declared guard currently proven false; an earlier unbound guard may later
  replace that reason.

`Available` means the attempt is applicable. It guarantees a commit for a
deterministic affordance; a contested affordance may still resolve as failure.
Opaque affordances use the same offer classification for their declared guards,
then check their additional rule when the handler runs.

An unbound input is not a false predicate. A guard is evaluated only when every
term used by that guard is bound. This prevents "choose an item" from being
misreported as "you aren't carrying that."

The client fills the named inputs from the app's candidates. A complete input
substitution becomes the same `Action` used by text commands, scripts, and
routes; the host revalidates the whole substitution immediately before it
performs the action.

## Types and candidate choices

Each missing input includes its sort and a presentation label. Entity
inputs may additionally carry candidate ids selected by the app's
knowledge/perception and reachability policy. Non-enumerable text is supplied through text
input; it is never enumerated.

Types prevent invalid wire values, but they do not replace guards. Two inputs
may both be `Entity` while requiring different facts:

```text
hang.item      requires RelationTarget(item, ControlledBy) == Actor
hang.support   requires ComponentPresent(support, HangingSurface)
hang.fastener requires ComponentPresent(fastener, Fastener)
```

The app may narrow a picker from these structural conditions. The perform still
evaluates the full guards on the final action.

## Perception is not control

An entity being visible or co-located does not make it usable. Offer enumeration
uses the same structural distinctions as the affordance:

- perception determines whether an entity may be named or selected;
- reachability determines whether physical interaction can be attempted;
- possession and control are explicit relations;
- component and gauge conditions express categorical and ordered requirements.

No generic `available(actor, entity)` predicate collapses these meanings.

## What the host discloses

The host checks each entity ID for liveness and calls the app's
`InteractionPolicy::can_reference` for live IDs. A hidden click and a missing
click both return an empty offer list with the ID the client supplied.
Before classification the host skips proposals with inaccessible bindings
and removes inaccessible entity candidates. A stale candidate is logged and
cannot cause the other choices to disappear.

When a `Perform` reaches the front of the queue, the host checks every entity
input again. Missing and hidden inputs get the same refusal before binding
diagnostics or app validation. A previous offer grants no access.

Result fields are private by default. The app opts a field into both offer
declarations and replies through `public_result`. After a commit the host checks
the field policy again and includes entity values only if the actor can still
reference them. A public declaration can therefore have no value in the reply.

The app must choose safe snapshots, offer names, labels, text, symbols and
refusal messages. The host cannot infer what a string reveals about the world.

## Wire shape

The wire representation mirrors the canonical signature rather than fixing an
arity:

```text
Offer {
    affordance,
    parameters: [ParameterDecl], // includes Input/Result mode
    bindings: [ParameterBinding],
    candidates: [InputCandidates],
    status,
}

Perform {
    affordance,
    inputs: [ParameterBinding],
}

Performed {
    affordance,
    results: [ParameterBinding],
}
```

Bindings name parameters by their stable schema id and carry a typed wire value.
The client supplies only input bindings; results come only from a committed
perform. The server validates ids, modes, sorts, completeness, liveness,
authority, and guards. The app independently validates its interaction exposure
policy on every complete `Perform` message, so candidates are hints rather than authority.

The actor is derived from the authenticated session's live embodiment. It is
never a wire field or caller-supplied parameter binding.

This shape supports any fixed affordance arity, non-entity values, and produced
results without changing the envelope for each new verb. Results appear in an
offer for presentation but never under `Needs`.

## Where policy lives

The engine owns generic schema validation and partial-substitution mechanics. The
app owns:

- which affordances are exposed for a selected entity;
- which parameter receives that entity;
- perception and candidate enumeration;
- concrete guards, refusal prose, and handlers.

The division keeps the wire generic without teaching the engine what a chest,
exit, picture, or fastener means.

`AffordanceRegistry::classify_offer` validates named
bindings and app-supplied candidates against the registered signature, caller
authority, value sorts, entity liveness, and symbol domains. It evaluates each
guard as soon as every input that guard references is bound, reports the earliest
currently provable refusal, and otherwise distinguishes `Needs` from `Available`.
The app's `InteractionPolicy` validates each complete client action before
the host invokes the canonical performer.

## Relation to the other docs

- [affordances.md](affordances.md): typed inputs/results, input binding, and
  guard evaluation.
- [agency/preconditions.md](agency/preconditions.md): substitution and candidate
  binding.
- [networking-and-sessions.md](networking-and-sessions.md): transport of lookups,
  replies, and `Perform` messages.
