# Affordance Authoring Language

> Status: **built.** `AffordanceDefinition` fixes the generated adapter boundary:
> typed inputs, results, pre-commit observations, mutation-only execution, result
> encoding, and post-commit narration. The app-facing Rust `affordance!` procedural
> macro implements that boundary and lowers directly into the canonical
> representation in [affordances.md](affordances.md). The reference `take`,
> `take_from`, `drop`, `put`, `eat`, `give`, `go`, and `attack` affordances exercise generated
> registration, binding, execution, and narration.

The authoring language resembles a typed function signature with a logical
contract around an ordinary Rust implementation. It removes parameter-id and
type-erasure bookkeeping without creating another semantic model.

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

        effects {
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

The signature declares affordance-local parameters and their sorts. `Actor` is
privileged, supplied by the context that performs the action, and therefore absent from the
parameter list. A formula refers to it explicitly as `Actor`. The name `Actor`
and names beginning with `__musce_`, including raw spellings, cannot name
parameters or existential locals. Lowercase `actor` is an ordinary input name.

The optional `discover` line comes first. Each placeholder names an input.
At least one must be an entity. Each entity placeholder gives the selected
object a possible role in [discovery](offers.md). Include every player choice
in the template. Omit only entities determined by the guards, as in
`discover "go {exit}";` where `exit.relation_is(LeadsTo, destination)`
supplies the destination. A usage must fit on one line with matched braces.

Each `requires` entry is an ordered guard written as
`condition => refusal_reason`. Together the conditions form the affordance's
conjunctive precondition. Perform reports the first failed guard in declaration
order; the planner reads only the conditions, and the refusal prose never
affects planning.

`effects` contains unconditional planner-visible promises of every successful
commit. Planner-eligible affordances declare every resulting containment and `Locus`
marker change, including changes made through helpers. Effects describe final
state. Reference `go` declares both `Actor.set_relation(Containment, destination)`
and `Actor.set_locus(destination)`; the derived locus guarantee alone does not
identify the immediate container. `gate` is either `Open` or `Cap(name)`. The latter adds an app-minted
`CapId` named `name` to the generated registration function; capability names are
still interned by the app, never string-resolved by a handler. `resolution`
declares whether true guards guarantee a commit, permit a contested failure, or
leave the affordance opaque and non-plannable. `execute` names the ordinary Rust function
that runs the action and returns its results. `narrate` optionally names the
shared typed narrator invoked after a commit.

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

## Result parameters

Results use function-return syntax:

```rust
affordance! {
    craft(material: Entity) -> (product: Entity) {
        requires {
            material.relation_is(ControlledBy, Actor)
                => "You do not control that material.";
        }

        effects {
            product.create();
            product.set_component(CraftedItem);
            product.set_relation(ControlledBy, Actor);
        }

        gate Open;
        resolution Deterministic;
        execute musce_ref::act::craft;
        narrate musce_ref::act::narrate_craft;
    }
}
```

Inputs must be bound before perform. Results cannot appear in `requires`, are
absent from `Perform` messages and `Needs`, and must be returned on every successful
path. Effects and narration may reference them. The planner models `product` as
a fresh entity at the frontier, and the schema, generated types, perform
contract, and wire distinguish and verify the result.

Non-entity sorts use the same signature form:

```rust
affordance! {
    say(text: Text) {
        requires {
            Actor.has_component(Voice) => "You cannot speak.";
            not(Actor.has_component(Muted)) => "You are muted.";
        }

        effects {}

        gate Open;
        resolution Deterministic;
        execute musce_ref::act::say;
        narrate musce_ref::act::narrate_say;
    }
}
```

The generated `SayInputs::text` is a typed text value. Its canonical input is
still subject to the binding rule that non-enumerable text must be supplied
rather than invented by the planner.

Input sorts also control planner binding: entities use knowledge-scoped Known
values, finite symbols require an explicit registered domain, and text is never
invented. The planner admits only Entity parameters. An affordance with no
persistent effect never moves the planner toward a world-state goal.

## Closed logical vocabulary

The macro accepts only constructs that lower into the canonical condition and
effect algebra. It cannot declare an arbitrary predicate callback. Relation,
component, and gauge names select registered app vocabulary; they do not add new
logical operators.

Gauge conditions use only registered qualitative regions through
`entity.gauge_at_least("gauge", "region")` or
`entity.gauge_at_most("gauge", "region")`. Raw singleton and band `GaugeTarget`s are
not authorable in `requires`, `effects`, or planner goals. They remain imperative
handler-query values and cannot decide whether an otherwise applicable
deterministic handler commits.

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
