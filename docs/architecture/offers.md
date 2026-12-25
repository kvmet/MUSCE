# Offers for examination and pointing

> Status: **built.** The reference game uses opt-in discovery for `examine`
> and pointing. Both reads use the same app policy and guard checks.

## Discovery

An affordance opts in with a usage template such as
`discover "give {item} to {recipient}";`. The macro requires placeholders
for every text and symbol input and at least one entity input.
`AffordanceRegistry::discover(selected)` proposes one
partial action per distinct entity input in the template. Selecting a coin can
bind `give.item`. Selecting another player can bind `give.recipient`. Text
and symbol placeholders remain choices. The template does not parse commands.

The app's `offers` callback can filter these proposals and add candidates.
The lower-level API also accepts explicit proposals for schemas without a
template. All inputs on such proposals are public. The reference game skips
unmarked schemas and rejects pointed attempts to run them.

For a marked schema, inputs absent from the template are private. During
classification and again at execution, the registry calls `bind_by_guards`
with the actor at the current node. Only `Binding::Determined` supplies an
entity. A single candidate still requires a choice. The registry retries
pending inputs as new values become known. If any private input remains
undetermined, the offer is omitted and a perform request fails.

For `go {exit}` the exit's `LeadsTo` relation supplies the destination. For
`drop {item}` the actor's locus supplies it. The destination participates in
guard checks but stays out of parameter declarations, bindings and candidates.
The registry rejects a client binding for a private input.

For `put`, selecting a held item offers visible storage containers carried by
the actor or on the floor. Rooms, beings and the item itself are excluded.
Selecting a container offers other directly held items.

For `take_from`, selecting an item inside a reachable container binds the
source from direct containment. Selecting the container offers a choice of
its visible, takeable contents. The app hides retrieval when there are no
eligible choices. The performer rechecks the source before moving the item.

## Classification

Offer enumeration and `examine` are private reads. Neither changes the world,
narrates to witnesses, nor triggers reactions.

Each offer carries the affordance ID and display name, public input and result
declarations, values already supplied, candidate choices and a status. The
client identifies each role by parameter ID. For example, a held coin binds
`put.item` and a chest on the floor binds `put.container`.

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

The client fills the remaining public inputs. The server completes the
`Action` from live state and validates it immediately before execution.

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

For pointing offers, the host checks each entity ID for liveness and calls
the app's `InteractionPolicy::can_reference` for live IDs. A hidden click and
a missing click both return an empty offer list with the ID the client supplied.
Before classification the host skips proposals with inaccessible bindings
and removes inaccessible entity candidates. A stale candidate is logged and
cannot cause the other choices to disappear.

`InteractionPolicy::classified_offers` runs the visibility checks and
classification, then calls the app's `disclose` callback. The app can show
the offer, hide it or supply a refusal with safe prose. The reference game
hides irrelevant actions, explains a locked exit and tells the player when a
picker has no visible choices.

When a `Perform` reaches the front of the queue, the host checks every supplied
entity input again. Missing and hidden inputs get the same refusal before binding
diagnostics or app validation. A previous offer grants no access.

Result fields are private by default. The app opts a field into both offer
declarations and replies through `public_result`. If a commit destroys the actor,
the host skips the disclosure callbacks and sends `Performed` with no results.
For a surviving actor, the host checks the field policy again and includes
entity values only if the actor can still reference them.

The host forwards [app snapshots](engine-and-app.md#the-app-injection)
unchanged. Every field must be safe for all sessions driving the actor,
including after `@quell`. The app also controls what offer names, labels,
text, symbols and refusal messages reveal.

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
The client supplies only public input bindings; results come only from a committed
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
- which inputs the usage template exposes and which roles are in reach;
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
