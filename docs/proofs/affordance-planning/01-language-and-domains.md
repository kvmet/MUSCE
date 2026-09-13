# 1. Language and domains

> Status: definitions reviewed with the evaluation proof. Production
> correspondence and the complete planning theorem remain open.

This section defines truth in one observed state. It proves interpretation and
evaluation independently of transition generation or search. The formula language
is a typed existential conjunction with the atomic tests below. The theorem
ranges over every finite formula and vocabulary, without a fixed limit on their
size. It makes no claim about unrestricted first-order logic.

## D1.1 Values and vocabulary

A sort is a value type. Let `I` be the set of entity identities, `Text` the set of finite UTF-8
strings, and `S(d)` the finite set of members of a registered symbol domain `d`.
Entity values denote identities independently of whether those identities are
live, dead, or unallocated. No allocation-frontier restriction is assumed here.

```text
Sort  ::= Entity | Text | Symbol(d)
Value ::= Entity(i) | Text(s) | Symbol(d, member)
```

Values retain their sort tags. Symbol values belong to their declared domain;
different domains are different sorts. Text equality is exact string equality.
No Unicode normalization, identity ordering, or numeric entity arithmetic is a
predicate operation in this language.

A registry supplies finite sets of relation, component, gauge, affordance, and
symbol-domain identifiers. Their number is arbitrary. A registered symbol domain
is nonempty. A formula or schema is a finite syntax tree. Names identify declarations;
labels and storage positions do not contribute to meaning.

Types and bindings use standard sorted-logic concepts; see Barrett et al.,
[SMT-LIB 2.6, Sections 5.2 and 5.3](https://smt-lib.org/papers/smt-lib-reference-v2.6-r2021-04-02.pdf#page=72).

## D1.2 Terms and contexts

```text
Term ::= Actor | Input(p) | Result(p) | Local(x) | Constant(v)
Formula ::= exists x1:T1, ..., xn:Tn . (a1 and ... and am)
```

A context `Gamma` declares the input and result parameters by stable identifier,
their sorts and modes, and which modes are available. `Actor` has sort Entity.
Each formula declares unique local identifiers in its own namespace. Reusing a
local name in a different formula creates no shared binding. Parameter identifiers
are unique within an affordance.

Guards may use Actor, inputs, constants, and their own locals. They cannot read
their action's future results. Effects may use Actor, inputs, results, and
constants; locals cannot escape a formula into an effect. A root goal uses Actor,
constants, and its locals. Supplying other goal bindings requires an explicit
context and validation, rather than an implicit empty action signature.

`Result(p)` denotes a result of the current action occurrence. A cross-step input
instead uses the agreed planning wrapper:

```text
PlanArgument ::= Known(Value) | ResultRef(producer: StepId, result: ParameterId)
```

The reference names a result of an earlier occurrence with the receiving input's
sort. It is resolved before concrete execution. Section 3 will prove this rule
and define the binding store. Repeated references preserve identity; different
references may resolve to equal values. Create is the constructor that specifies
freshness; Section 2 owes its transition rule.

## D1.3 Observed state

An observation `O` supplies the following reads. `Option(X)` means a value in
`X` or None:

- A finite live set `L` contained in `I`.
- For each relation `r`, a function `R_r : I -> Option(L)`. A nonlive source
  has no target. Native relation invariants constrain the live graph.
- For each component `c`, a Boolean read `C_c(i)`. A nonlive subject has no
  component. `C_Id(i)` equals membership in `L`; a relation forward-component
  read equals whether its corresponding `R_r(i)` is set.
- `Loc : I -> Option(L)`, the first marked strict containment ancestor of a live
  subject, or None. For a nonlive subject, `Loc(i) = None`. Containment is acyclic.
  A subject's own marker does not make it its own locus.
- For each gauge `g`, a function `Q_g : I -> Option({0,...,255})`.

`O` denotes successful reads of a fixed state. Failure to obtain a needed read is
an error. Native component aliases and locus are derived reads. Gauge readers may
depend on multiple entities. Evaluation adds no liveness filter to gauge reads,
so a reader may return a value for a dead subject. No gauge independence or
identity-renaming invariance is assumed.

The evaluation proofs assume all needed reads terminate and remain stable during
the call. The World owns native coherence; the app owns gauge-reader conformance.
An invalid world or callback that changes its answer for the same snapshot does
not meet these assumptions. Section 2 must establish how modeled states satisfy
them. This definition does not assume that every abstract gauge assignment is
realizable by an app's concrete backing state.

## D1.4 Atomic predicates

Let `e`, `t`, `u`, and `v` below denote resolved term values. Every term in an
atom other than Distinct has sort Entity. `b` is a Boolean. `k` is Min or Max with
value 0 or 255 respectively. The names in this table are specification notation,
not prescribed Rust variants. In an Entity position, write the tagged value
`Entity(i)` as `i`.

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
| `Distinct(u,v)` | `u != v`, with both terms of the same sort |
| `Readable(e,g,b)` | `(Q_g(e) != None) = b` |
| `Endpoint(e,g,k,b)` | `(Q_g(e) = Some(value(k))) = b` |

Optional equality is ordinary tagged equality. In particular, IsNot(t) includes
an unset slot. It does not mean that some different target must exist.

| Reading | Readable | Min | Max | not Min | not Max |
| --- | --- | --- | --- | --- | --- |
| None | false | false | false | true | true |
| 0 | true | true | false | false | true |
| 1 through 254 | true | false | false | true | true |
| 255 | true | false | true | true | false |

An Up guard that requires room for progress is Readable and not Max. A Down guard
is Readable and not Min. A bare endpoint negation does not assert availability.
Negative component, locus, relation, and existence tests on constants also do not
imply liveness. Entity witness domains add liveness separately.

There is no general formula negation, disjunction, or universal constructor in
this grammar. Atomic negative cases have exactly the meanings listed above.
Adding a syntax constructor requires extending both its meaning and the proof;
the theorem already quantifies over arbitrary compositions of this grammar.

## D1.5 Bindings and witness domains

A well-typed binding map `eta` gives values to every available free term in
`Gamma`. A local assignment `rho` gives values to the declared locals. Term
resolution `value(term, eta, rho)` selects the corresponding binding or constant.
The actor need not be live merely to evaluate a formula. Action
applicability adds actor and Entity-input liveness in the execution section.

Canonical local domains in `O` are:

```text
D(Entity, O)   = L
D(Symbol(d), O) = S(d)
D(Text, O)     = Text
```

The Text case defines the semantic envelope, including a case rejected by current
validation. T1.4 shows that Text locals can be eliminated, so they add no
expressive power to this grammar. Exposing them in the public authoring API
remains a separate decision; their current rejection is not used to bound this
semantic analysis.

An explicit witness-domain policy can substitute `L intersect K` for a formula's
Entity local domain, where `K` is a supplied knowledge set. All other
domains and atomic meanings remain the same. Knowledge used to choose action
inputs is a separate policy; it does not restrict observation or every guard's
witnesses. This is a parameter of interpretation, not a new syntax constructor.
Section 3 must specify which domains each query uses and how candidates evolve.

Conjunction requires every atom; existential quantification requires a satisfying
assignment. See [forall x: Calgary, Chapter 31](https://forallx.openlogicproject.org/html/Ch31.html).
Here the Entity witness domain may be empty. With domains selected explicitly:

```text
O, eta |= exists x1:T1, ..., xn:Tn . (a1 and ... and am)
iff
there is rho in D(T1,O) x ... x D(Tn,O)
such that every aj is true under (O, eta, rho).
```

Locals may alias each other or free values. Distinct excludes only its named
equality. An unused local still requires a witness. No locals and no atoms means
true; an empty local domain makes the formula false even with no atoms.

## D1.6 Validation boundary

Before evaluation, check the entire formula and its context. Check unique
declarations, registered sorts and vocabulary, Symbol membership in constants
and supplied values, permitted term modes, all required bindings, Entity sorts
in state positions, and equal sorts for Distinct. Check local scope without
evaluating the body. These checks do not depend on the current truth of any atom
or on whether an existential domain is empty.

Structural validation does not reject a formula merely because it is false or
contradictory. Authoring policy may diagnose redundant guards separately. In
particular, the current rejection of positive Exists on Entity inputs is an
authoring restriction, not a requirement for interpretation.

Invalid syntax, missing bindings, and reader failures are errors. They are not
false formulas and cannot support a negative search result. This section proves
evaluation only after successful validation and under D1.3's read assumptions.

## D1.7 Affordance and effect syntax

An affordance has a typed input/result signature, ordered guards with refusal
reasons, a finite effect list, an authority gate, and a resolution mode in
`{Deterministic, Contested, Opaque}`. Costs are supplied separately by the app.

```text
Effect ::= SetRelation(e,r,t) | ClearRelation(e,r)
         | SetComponent(e,c) | RemoveComponent(e,c)
         | SetLocus(e,t) | ClearLocus(e)
         | ShiftGauge(e,g,Up) | ShiftGauge(e,g,Down)
         | GaugeEndpoint(e,g,Min) | GaugeEndpoint(e,g,Max)
         | GaugeAvailability(e,g,b)
         | Create(p) | Destroy(e)
```

Here `e` and `t` are Entity terms in effect scope; `r`, `c`, and `g` are registered
identifiers of the corresponding kind; `b` is Boolean; and `p` declares an Entity
result. These are specification names. Endpoint and availability effects are the
target additions to the current directional gauge syntax. There is no explicit
Stay clause: preservation is part of the transition relation.

Effect typing follows D1.2 and the positions above. It does not prove that the
effects can hold jointly: different terms may alias after grounding. Section 2
must define and validate their joint transition meaning, including native
consequences, result freshness, and preservation.

The [evaluation proof](01-evaluation-proof.md) establishes T1.1 through T1.5 for
formulas. Effect and affordance behavior are later proof obligations.
