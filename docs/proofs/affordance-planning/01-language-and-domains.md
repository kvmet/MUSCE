# 1. Language and domains (Layer 0)

> Status: Reviewed Layer 0 language and admission rules. The production
> subset is defined below.

Layer 0 is the planning logic with one value sort. It plans over entities,
relations, components, containment, and existence. The theorems range over
every finite formula and vocabulary, without a fixed limit on their size, and
make no claim about unrestricted first-order logic.

An affordance signature and the wire may carry non-Entity values, such as
narration text for execution and presentation. No formula term reads them and no
candidate domain generates them, and the binding store C-D3.2 records every
declared result as an Entity, so it has no slot for a non-Entity result.
Planning therefore admits an affordance only when every declared input and every
declared result has sort Entity. A required non-Entity input or a declared
non-Entity result leaves the affordance with no planner grounding even when its
effects are Entity: `say(text)` is the input case and `annotate(item) -> Text`
the result case; both execute, neither plans. A `Text` result the planner cannot
bind does not become plan-visible; only an Entity-result projection would, and
no such projection is defined here.

The Rust planner further restricts this vocabulary to schemas that bind
every result with `Create`. The performer accepts ordinary typed results.
C-D3.5 and the reference search retain their full result domains. To apply
the model to production, supply just the admitted schemas to the query.
The policy then selects resolution modes within that set.

Until Extension 1 is specified, planning likewise admits an affordance only when
every guard and effect of its schema uses Layer 0 vocabulary. A schema with a
gauge guard or a gauge effect executes but does not plan: the reference game's
`attack(target)`, whose guard reads a health gauge and whose effect shifts it,
is the case. Such a schema does not participate in D4.1, so registering it does
not make a query invalid. A goal or context that reads a gauge is outside
Layer 0 and fails D4.1 validation as an error.

Planning also admits an affordance only when each of its relation-presence
constraints (`SetComponent` of a relation's forward component, C-D2.4) has a
`SetRelation` effect on the same source term and relation in the same schema.
An unpinned constraint executes but does not plan: its target ranges over `U`,
so each such slot multiplies the action's successors by the live count. Like
the gauge rule, this excludes a schema from participation and does not make a
query invalid. The check compares source terms as written, so a schema that
pins the slot only under some groundings is excluded.

## C-D1.1 Values and vocabulary

Let `I` be the set of entity identities. An Entity value denotes an identity
independently of whether that identity is live, dead, or unallocated. Entity
is the only value sort, so a value needs no sort tag.

```text
Value ::= Entity(i)
```

A registry supplies finite sets of relation and component identifiers. Their
number is arbitrary. A formula or schema is a finite syntax tree. Names
identify declarations; labels and storage positions contribute no meaning. No
Unicode normalization, identity ordering, or numeric identity arithmetic is a
predicate operation.

## C-D1.2 Terms and contexts

```text
Term     ::= Actor | Input(p) | Result(p) | Local(x) | Constant(i)
Formula  ::= exists x1, ..., xn . (a1 and ... and am)
```

Every term has sort Entity. A context `Gamma` declares the input and result
parameters by stable identifier and mode. `Actor` and `Constant(i)` denote
identities; `Constant` carries one chosen at authoring time. Each formula
declares unique local identifiers in its own namespace; reusing a local name in
a different formula creates no shared binding. Parameter identifiers are unique
within an affordance.

Guards may use Actor, inputs, constants, and their own locals; they cannot
read their action's future results. Effects may use Actor, inputs, results,
and constants; locals cannot escape a formula into an effect. A root goal uses
Actor, constants, and its locals. Supplying other goal bindings requires an
explicit context and validation.

A free term is available at a formula position when it is `Actor` or a
parameter that `Gamma` declares in a mode that position admits; the guard and
root-goal rules above are the admission rules, and the effect rules govern
effect scope. No current formula position admits `Result` mode: `Result` terms
occur in effect scope only, and a formula position that reads results requires
a context extension and a proof extension.

`Result(p)` denotes a result of the current action occurrence. A cross-step
input uses the planning wrapper:

```text
PlanArgument ::= Known(Entity) | ResultRef(producer: StepId, result: ParameterId)
```

The reference names a result of an earlier occurrence and resolves before
concrete execution; C-D3.1 and C-D3.2 supply the binding store and C-T3.1 the
proof. Repeated references preserve identity; different references may resolve to
equal values. `Create` is the constructor specifying freshness; C-D2.2 gives
its transition rule.

## C-D1.3 Observed state

An observation `O` supplies the following reads. `Option(X)` means a value in
`X` or None:

- A finite live set `L` contained in `I`.
- For each relation `r`, a function `R_r : I -> Option(L)`. A nonlive source
  has no target. The native invariants below constrain the live graph.
- For each component `c`, a Boolean read `C_c(i)`. A nonlive subject has no
  component. `C_Id(i)` equals membership in `L`; a relation forward-component
  read equals whether its corresponding `R_r(i)` is set.
- `Loc : I -> Option(L)`, the first marked strict containment ancestor of a
  live subject, or None. For a nonlive subject, `Loc(i) = None`. Containment
  is acyclic. A subject's own marker does not make it its own locus.

`O` denotes successful reads of a fixed state. Failure to obtain a needed read
is an error, not a false formula. Containment is a native functional relation
among the `R_r` reads and the locus marker a component among the `C_c` reads;
`Loc`, the native component aliases, and relation forward-components are
derived reads computed from the primitive reads, not independent slots.

The native invariants of a coherent observation are exactly these:

1. Live endpoints: every set target `R_r(i)` is live.
2. Absent dead reads: a nonlive identity has no target, no component, and no
   locus.
3. Derived-read coherence: `C_Id`, each relation forward-component, and `Loc`
   equal their derivations from the primitive reads.
4. Registered acyclicity: every relation the registry declares acyclic,
   containment included, has no cycle among its targets.
5. Focus validity: every set `Focus(s) = Some(t)` makes `t` a proper Controls
   descendant of `s`, as C-D2.9 defines.

D4.1 requires them of the initial observation, and C-T2.3 proves them of every
nominal successor. Registry admission requires that no relation
forward-component be `Id` and that distinct relations have distinct
forward-components. Otherwise invariant 3 asks one component read to equal two
derivations: an alias of `Id` at a live identity whose relation is unset, or a
component shared by two relations of which a successor sets one and clears the
other. A registry failing this check is rejected, not repaired. The
proofs assume all needed reads terminate and remain stable during evaluation;
the World owns native coherence (O1), including containment acyclicity. An
invalid world does not meet these assumptions; C-D2.5 discharges the account
of how modeled states satisfy them.

## C-D1.4 Atomic predicates

Let `e`, `t`, `u`, and `v` below denote resolved term values; all have sort
Entity. `b` is a Boolean. The names are specification notation, not
prescribed Rust variants. Write `Entity(i)` as `i` in an Entity position.

| Atom | Truth condition |
| --- | --- |
| `Relation(e,r,Is(t))` | `R_r(e) = Some(t)` |
| `Relation(e,r,IsUnset)` | `R_r(e) = None` |
| `Relation(e,r,IsNot(t))` | `R_r(e) != Some(t)` |
| `Component(e,c,b)` | `C_c(e) = b` |
| `Locus(e,Is(t))` | `Loc(e) = Some(t)` |
| `Locus(e,IsUnset)` | `Loc(e) = None` |
| `Locus(e,IsNot(t))` | `Loc(e) != Some(t)` |
| `Exists(e,b)` | `(e in L) = b` |
| `Distinct(u,v)` | `u != v` |

Optional equality is ordinary equality of identities. `IsNot(t)` includes an
unset slot; it does not mean that some different target must exist. There is
no general formula negation, disjunction, or universal constructor in this
grammar; the negative atoms have exactly the meanings listed. Adding a syntax
constructor requires extending both its meaning and the proof.

Negative component, locus, relation, and existence tests on constants do not
imply liveness. Entity witness domains add liveness separately.

## C-D1.5 Bindings and witness domains

A well-typed binding map `eta` gives values to the actor and to every
available non-constant free term; a `Constant` term resolves to its own
identity. A local assignment `rho` gives identities to the declared locals.
Term resolution selects the corresponding binding or constant. The actor need
not be live merely to evaluate a formula; action applicability adds actor and
Entity-input liveness in the execution section.

The canonical domain of a formula in `O` is `D = L`. An explicit witness-domain
policy can substitute `L intersect K` for a formula's domain `D`, where `K` is
a supplied knowledge set; the policy supplies a terminating enumeration of
exactly `L intersect K`, which decidable membership in `K` provides since `L`
is finite. The domain is one value per formula, shared by all of its locals.
All other meanings remain the same. Knowledge used to choose action inputs is
a separate policy; it does not restrict observation or every guard's domain.
This is a parameter of interpretation, not a syntax constructor. C-D3.3 owns
which domains each query uses and how candidates evolve.

```text
O, eta |= exists x1, ..., xn . (a1 and ... and am)
iff
there is rho in D x ... x D   (n factors, D the formula's domain)
such that every aj is true under (O, eta, rho).
```

Locals may alias each other or free values; `Distinct` excludes only its named
equality. An unused local still requires a witness. With no locals and no
atoms the formula is true. With at least one declared local and an empty
domain the formula is false even with no atoms.

Conjunction requires every atom; existential quantification requires a
satisfying assignment. See [forall x: Calgary, Chapter 31](https://forallx.openlogicproject.org/html/Ch31.html).

## C-D1.6 Validation boundary

Before evaluation, check the entire formula and its context: unique
declarations, registered relation and component identifiers, permitted term
modes, all required bindings, and local scope without evaluating the body.
These checks do not depend on the current state.

Structural validation does not reject a formula merely because it is false or
contradictory. The current rejection of positive `Exists` on Entity inputs is
an authoring restriction, not a requirement for interpretation.

Invalid syntax, missing bindings, and reader failures are errors. They are not
false formulas and cannot support a negative search result. Evaluation is
proven only after successful validation and under C-D1.3's read assumptions.

## C-D1.7 Affordances and effects

An affordance has a typed input/result signature, ordered guards with refusal
reasons, a finite effect list, an authority gate, and a resolution mode in
`{Deterministic, Contested, Opaque}`. Costs are supplied separately by the
app. A guard's refusal reason is reported by D5.1 and read by nothing else;
planning reads only guard truth.

The authority context is an opaque value of a type `Auth` that the app supplies.
The gate is a function `gate(auth, actor, Action) -> Bool`. It is stable,
so equal arguments give equal answers, and it terminates. It reads no
observation, store, or other state. Planning evaluates it at the query's fixed
context (D4.1); dispatch evaluates it at the current context (D5.1). The Entity-only signature rule in the preamble of this document governs
planner grounding: every declared input and every declared result must have sort
Entity.

```text
Effect ::= SetRelation(e,r,t) | ClearRelation(e,r)
         | SetComponent(e,c) | RemoveComponent(e,c)
         | SetLocus(e,t) | ClearLocus(e)
         | Create(p) | Destroy(e)
```

Here `e` and `t` are Entity terms in effect scope, `r` and `c` are registered
identifiers, and `p` declares an Entity result. There is no explicit Stay
clause: preservation is part of the transition relation. This is the complete
effect vocabulary: adding an effect constructor, as in C-D1.4, requires
extending both its meaning and its transition proof.

Effect typing follows C-D1.2 and the positions above; it does not prove that
effects hold jointly, since different terms may alias after grounding. The
[transition relation](02-transitions.md) defines their joint transition
meaning, including native consequences, result freshness, and preservation.

The [evaluation proof](01-evaluation-proof.md) establishes C-T1.1 through
C-T1.5. Effect and affordance behavior are later proof obligations.
