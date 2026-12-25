# Affordance Authoring Language

> Status: **built.** `AffordanceDefinition` fixes the generated adapter boundary:
> typed inputs, results, pre-commit observations, mutation-only execution, result
> encoding, and post-commit narration. The app-facing Rust `affordance!` procedural
> macro implements that boundary and lowers directly into the canonical
> representation in [affordances.md](affordances.md). The reference `take`,
> `take_from`, `drop`, `put`, `eat`, `give`, `go`, `say`, and `attack` affordances exercise generated
> registration, binding, execution, and narration.

## Declaration shape

```rust
affordance! {
    hang(
        item: Entity,
        support: Entity,
        fastener: Entity,
    ) {
        discover "hang {item} on {support} with {fastener}";
        requires {
            item.has_component(Picture) => "That is not a picture.";
            support.has_component(HangingSurface)
                => "That cannot support a hanging.";
            item.relation_is(ControlledBy, Actor)
                => "You do not control that item.";
            fastener.relation_is(ControlledBy, Actor)
                => "You do not control that fastener.";

            exists(locus: Entity) {
                Actor.at_locus(locus);
                support.at_locus(locus);
            } => "You cannot reach that support.";
        }

        guarantees {
            item.set_relation(MountedOn, support);
        }

        gate Open;
        resolution Deterministic;
        observe HangObservations via musce_ref::act::observe_hang;
        execute musce_ref::act::hang;
        narrate musce_ref::act::narrate_hang;
    }
}
```

The signature declares parameters and their sorts. The execution context
supplies `Actor`. Parameters and locals reserve `Actor` and the `__musce_`
prefix, including raw spellings. Lowercase `actor` is an ordinary input name.
The macro strips the raw prefix from IDs. For example, `r#move` gives the ID
`move`, type `Move` and constructor `move_action`. Generated names must be valid Rust identifiers.

The optional `discover` line comes first. Use one line with matched braces.
Each placeholder names an input. Include every `Text` and `Symbol` input and
at least one entity. Each entity placeholder gives the selected object a
possible role in [discovery](offers.md). Omit only entities determined by
guards. In `discover "go {exit}";`, the guard
`exit.relation_is(LeadsTo, destination)` supplies the destination.

Write guards as `condition => refusal_reason` under `requires`. Each reason
must contain visible text and no control characters. Perform reports the
first failed guard in declaration order.

Only `gate`, `resolution` and `execute` are required. Omitted guards, guarantees,
intent and outcomes are empty. Guarantees apply to every commit. Planner-eligible
affordances declare every resulting containment and `Locus` marker change, including changes made through helpers. Effects describe final
state. Reference `go` declares both `Actor.set_relation(Containment, destination)`
and `Actor.set_locus(destination)`; the derived locus guarantee alone does not
identify the immediate container. `gate` is either `Open` or `Cap(name)`. The latter adds an app-minted
`CapId` named `name` to the generated registration function; capability names are
still interned by the app, never string-resolved by a handler. `resolution`
declares whether true guards guarantee a commit, permit a contested failure, or
leave the affordance opaque and non-plannable. `execute` names the ordinary Rust function
that runs the action and returns its results. The optional `narrate` callback
runs synchronously after a commit and must return `()`.

`observe ObservationType via function` optionally names a typed pre-commit
capture. The generated adapter calls
`function(&World, EntityId, &Inputs) -> ObservationType` after shared checks pass
but before mutation. If the clause is absent, the observation type is `()` and
capture is a no-op. This makes departure-state narration explicit without lending
mutation access to observation code.

For `Deterministic`, the macro adapter and runtime enforce this contract:

```text
bound inputs + live entity inputs + admitting gate + true guards
    => successful commit
```

The handler cannot add an ordinary gameplay refusal. An `ApplyError` or
refusal after the antecedent holds is contract drift and fails executable-oracle
tests. A handler whose commit hits a structural error returns
`TypedHandlerOutcome::failed(diagnostic)`; the performer reports it as an error,
never as a refusal. `Contested` explicitly permits a valid attempt to fail without committing;
`Opaque` can be performed but never plans.

## Generated Rust interface

The macro expands to ordinary Rust containing:

- a definition structure such as `Hang` whose `register` function registers its
  typed state dependencies and takes any runtime capability handle, and whose
  `schema` function builds the canonical affordance value;
- typed input and result structures such as `HangInputs` and `HangResults`;
- an action constructor such as `hang_action`;
- an adapter that sort-checks canonical values and invokes the typed handler;
- an adapter that invokes the typed narrator with the same values;
- registration metadata used by commands, offers, scripts, and planning.

The actor is separate from the typed inputs: the handler reads it from
`PerformCtx::actor()` and the narrator from `NarrationCtx::actor()`. Conceptually the implementation has this shape:

```rust
struct HangInputs {
    item: EntityId,
    support: EntityId,
    fastener: EntityId,
}

struct HangResults {}

fn hang(
    ctx: &mut PerformCtx,
    inputs: &HangInputs,
) -> TypedHandlerOutcome<HangResults>;

fn narrate_hang(
    ctx: &mut NarrationCtx,
    inputs: &HangInputs,
    results: &HangResults,
    observations: &HangObservations,
);
```

This boundary is implemented through `AffordanceDefinition`. App code receives
typed fields instead of indexed raw value arrays. The canonical `Action`
carries inputs beneath the adapter; `ActionResults` carries encoded results.
`observe` captures typed app data before mutation. `PerformCtx` can mutate but
cannot emit; `NarrationCtx` can read the post-commit world and emit but cannot
mutate. The narrator receives the captured observations separately, so movement
can address both the vanished departure locus and the resulting arrival locus.
The macro generates decoding, encoding, typed state-dependency registration, and
the trait implementation. Relation and component readers are derivable from their
Rust types and are registered idempotently. Gauge readers and regions remain
explicit app registry setup because their evaluator behavior cannot be derived
from a gauge's symbolic id.

## Result roles and outcomes

Declare each role where it applies. The macro assigns one `ParameterId` to
each name and checks that repeated declarations agree on the sort.
Put `predict_when` after guarantees and intent, before outcomes. The filter
requires at least one Entity result declared in guarantees or intent that
neither part creates. For example, `guarantees -> (found: Entity) {}` can use
`predict_when found.relation_is(Containment, chest);`. The filter can read
all predicted roles and only affects [prediction](affordance-contracts.md#modeled-state).

```rust
affordance! {
    craft(material: Entity) {
        guarantees { material.destroy(); }
        intent -> (product: Entity) {
            product.create("sword");
            product.set_component(Sword);
        }
        outcomes {
            success = intent;
            inferior = intent { product.set_component(Damaged); }
            failure -> (scrap: Entity) { scrap.create(); }
            spoiled {}
        }
        gate Open;
        resolution Deterministic;
        execute craft;
    }
}
```

Prediction combines guarantees with intent. A commit combines guarantees
with the selected row. Both shorthand forms copy intent roles and explicit
effects before validation. The block adds constraints. Changes to intent
therefore change the promises of inherited rows. The [template](affordances.md#creation-templates)
supplies defaults for prediction. Inherited rows promise creation and the
explicit `Sword` component. A handler can call `ctx.spawn_result("product")`
to spawn the registered sword. Use plain `create()` in outcome blocks.

With named outcomes the macro generates a result enum. Each variant carries
the guaranteed roles plus its own roles, each once. Here `Success` and
`Inferior` carry `product`, `Failure` carries `scrap`, and `Spoiled` is a unit
variant. An open table adds `Other { outcome: Option<OutcomeId>, ... }`
with the guaranteed roles. Use `None` for an unnamed commit. A listed ID in
`Other` fails encoding before narration. Use the named variant instead. Open tables
with named rows reserve `Other` and the guaranteed field name `outcome`.
`exhaustive outcomes` omits `Other` and requires a listed row.
Without named outcomes the result is a struct of guaranteed fields.
Results stay out of guards, `Perform` requests and `Needs`.

Non-entity sorts use the same signature form:

```rust
affordance! {
    say(text: Text) {
        requires {
            exists(room: Entity) {
                Actor.at_locus(room);
            } => "There is no one to hear you.";
        }

        gate Open;
        resolution Opaque;
        execute execute_say;
        narrate narrate_say;
    }
}
```

The caller supplies `SayInputs::text`. Symbols require a registered finite
domain. Layer 0 admits only Entity parameters and binds inputs from Known.
[X1](agency/planner.md#layer-1-query) accepts caller-supplied Text and Symbol
inputs only on the final step matching a `Perform` goal. X1 excludes an
affordance if a guard uses `distinct` on Text or Symbol values. An affordance
without persistent effects cannot advance a world-state goal.

## Closed logical vocabulary

Conditions and effects use a closed vocabulary. Relation, component and gauge
names select registered app vocabulary. The macro rejects expression attributes
and generic arguments on methods.

`distinct(a, b)` compares two Entity values, two Text inputs or two Symbols
from the same domain. Guards can bind Entity or Symbol locals. In a prediction
filter or any formula that reads a gauge, all locals and both operands of
every `distinct` must be Entity values.

[Gauge conditions](gauges.md#authoring) test a named value, presence,
a one-sided bound or the same gauge on another subject. Register the
gauge before registering the affordance.

Conveniences are permitted as syntax-level expansions. For example:

```rust
same_locus(Actor, item) => "You cannot reach that.";
```

is valid only if schema construction expands it into canonical conditions and an
existential local, such as:

```rust
exists(locus: Entity) {
    Actor.at_locus(locus);
    item.at_locus(locus);
} => "You cannot reach that.";
```

The registered schema and planner retain the expansion, never the helper name.
Single-entity state operations use receiver syntax: the receiver owns the state
slot, followed by its registered kind and then its value. Thus
`item.relation_is(ControlledBy, Actor)` and
`item.set_relation(ControlledBy, Actor)` retain the same argument order. Component,
locus, gauge, existence, and relation reads and writes follow this rule. Formula
binders and combinators such as `exists`, `all`, `not`, and the multi-slot
`same_locus` convenience remain free forms. `all { ... }` groups several
conditions under one ordered refusal reason without introducing a new AST node.

`entity.at_locus(locus)`, `entity.has_no_locus()`, and
`entity.not_at_locus(locus)` constrain the engine's derived `LocusOf` slot through
`enclosing_locus`; `entity.set_locus(locus)` and `entity.clear_locus()` assign it.
Relation syntax lowers to equality over the source-functional
`RelationTarget(source, kind)` slot. This boundary keeps effects and conditions
statically comparable.

## Validation boundary

The procedural macro reports errors knowable from one declaration during Rust
compilation, including duplicate parameter names, undeclared names, illegal local
or result use, reserved authored names, positive existence tests on entity inputs,
operations incompatible with a parameter sort, unsupported negations, malformed
symbol domain ids, and malformed declaration syntax.
Registration validates facts that depend on the assembled app vocabulary,
including unknown relation/component/gauge ids, duplicate affordance ids,
contradictory slot assignments, and registry-wide constraints. A missing
`execute`, `observe`, or `narrate` function is an ordinary Rust compile error.
`validate_action` checks supplied input values against the already-registered
signature. Behavioral oracle tests enforce deterministic commits and advertised
effects; a macro cannot prove arbitrary Rust behavior.

## Other authoring languages

The canonical AST is independent of macro syntax and remains directly
constructible by engine internals and tests. A future data format, Lua surface, or
Lisp-like language may target the same AST when hot reload or non-Rust content
authors justify a separate parser and runtime.

Such a language must preserve the same sorts, closed algebra, guard ordering,
effect binding rules, and registration validation. It is another authoring
front end, not a second perform runtime or planner model.
