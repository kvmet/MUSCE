# 2. Successful transition relation

> Status: specification and proof reviewed under stated assumptions.
> This relation describes predicted success, not arbitrary handler executions.

## D2.1 Transition boundary

Fix a validated affordance, a concrete actor/input binding, a typed result binding
`beta`, and a predecessor observation `O`. Resolve every effect term using T1.1.
This section defines `Nominal(O, beta, O')`. Applicability is an additional
precondition, owned by the planning and execution sections.

Effects constrain the final observation. Their order in the declaration does not
specify a mutation sequence. Unmentioned primitive state is preserved except for
the native consequences defined below. This explicit preservation condition is
the frame. The underlying issue is described by McCarthy and Hayes in
[The Frame Problem](https://www-formal.stanford.edu/jmc/mcchay69/node17.html).

An actual observation may lie outside Nominal, including after a reported commit.
Such an outcome invalidates unsupported continuation and requires replanning.
This relation neither requires a handler restoration sequence nor turns every
prediction mismatch into a programming error. Resolution-specific error handling
belongs to Section 5.

## D2.2 Primitive state and freshness

Use D1.3's live set, native relation targets, ordinary component presence, and
optional gauge readings. Include every native relation that can affect a cascade,
even if no authored predicate names it. Relation descriptors provide cascade
policy, acyclicity, and native component aliases. Id presence, relation-component
presence, and locus are derived from these primitives.

Let `B` be the identities bound to distinct Create result parameters. They must
be pairwise distinct, fresh allocations of this occurrence, and live in `O'`.
Fresh means not previously allocated, not merely absent from `O.L`. Section 3
must provide the allocation model and result enumeration; this section conditions
its construction on a finite, certified fresh `B`. Concrete entity constants
remain unrestricted by an allocation-frontier rule.

Set `U = O.L union B`. New live identities in the predicted final state must be
in `B`. New identities' ordinary properties are unconstrained except by declared
effects and native invariants. Create does not specify their component bundle,
relation targets, or gauge availability. Allocations removed before observation
are not constrained by this live-state rule; their effect on allocator state
remains Section 3's obligation.

## D2.3 Final effect clauses

All clauses hold jointly. In the table, `e` and `t` are resolved identities,
`q = O.Q_g(e)`, and `q' = O'.Q_g(e)`.

| Effect | Required clause |
| --- | --- |
| SetRelation(e,r,t) | `O'.R_r(e) = Some(t)` |
| ClearRelation(e,r) | `O'.R_r(e) = None` |
| SetComponent(e,c) | `O'.C_c(e) = true` |
| RemoveComponent(e,c) | `O'.C_c(e) = false` |
| SetLocus(e,t) | Every member of `Area(O',e)` has locus `Some(t)` |
| ClearLocus(e) | Every member of `Area(O',e)` has locus None |
| ShiftGauge(e,g,Up) | `q` and `q'` are readable and `q < q'` |
| ShiftGauge(e,g,Down) | `q` and `q'` are readable and `q > q'` |
| GaugeEndpoint(e,g,Min) | `q' = 0` |
| GaugeEndpoint(e,g,Max) | `q' = 255` |
| GaugeAvailability(e,g,b) | `(q' != None) = b` |
| Create(p) | `beta(p)` satisfies D2.2 and belongs to `O'.L` |
| Destroy(e) | `e` does not belong to `O'.L` |

`Area(O',e)` contains `e`. Traverse its final containment children recursively,
including each visited child, but do not descend from a Locus-marked entity.
Thus a marked root contributes only itself; a nested marker contributes its
shell but shields its contents. A nonlive root contributes only itself. This
matches the existing [locus effect contract](../../architecture/affordance-contracts.md).

## D2.4 Normalization and structural prediction

Normalize effects by resolved identity and underlying native slot, not by term
spelling. Set/RemoveComponent on a relation forward-component constrain that
relation to be set/unset. A set constraint chooses any target in `U`, subject to
the final clauses and invariants. SetComponent(Id) requires final liveness;
RemoveComponent(Id) requires final absence. Id is never an independent component.

The [native construction](02-native-closure.md) applies a simultaneous relation
and ordinary-component patch, closes declared destruction roots under native
cascades, repairs targets, and derives locus. For this predictor, Destroy and
RemoveComponent(Id) contribute roots. This root choice is part of the predictor;
it does not follow from the final absence clause alone.

SetComponent(Id) cannot create an identity without Create. Locus effects constrain
the derived state and do not grant an unspecified containment write. Without a
permitted change to containment, markers, or liveness, an unsatisfied locus clause
has no successor; an already satisfied clause allows unchanged structural state.
New objects' properties are chosen jointly with the patch. Explicit final clauses
are checked after all repairs; a repair cannot silently weaken an advertised effect.

## D2.5 Gauge relation and frame

For every identity `e` and registered gauge `g`, let `E(e,g)` be the D2.3 gauge
clauses whose resolved subject is `e` and gauge is `g`.
For a mentioned pair, the allowed transition is the intersection of all those
clauses. With `E(e,g)` empty, preserve `Q_g(e)` unless `e` is a new identity in
`B`; new properties follow D2.2. Equal readable values are unchanged; None is
preserved as None. Up and Down are strict and permit every qualifying jump.

This frame also covers old identities that die and identities already nonlive.
Death alone does not imply gauge absence: D1.3 permits readers that remain defined
there. A declared availability change can express the disappearance. No automatic
dependency from component removal to gauge change is assumed.

The relation checks all gauge clauses and frame equalities in the same pair of
observations. Distinct gauge names do not prove physical independence. The model
contains only declared constraints; it can permit combinations an app's backing
state or handler never produces. A nonempty local intersection is therefore not
a proof of concrete realizability. No additional app transition declaration is
required for recovery from a mismatching observation.

These are finite ordinal action transitions. Kuipers's
[QSIM theorem](https://web.eecs.umich.edu/~kuipers/research/pubs/Kuipers-aij-86.html)
concerns abstractions of differential equations. It does not supply a proof of
this transition system; the arguments here establish its own guarantees.

## D2.6 Combined relation

`Nominal(O,beta,O')` holds exactly when:

1. The bindings and fresh results satisfy D2.1 and D2.2.
2. Some structural candidate in D2.4 produces `O'`'s structural projection by
   the native construction.
3. Every final effect clause in D2.3 and every gauge condition in D2.5 holds.

An impossible conjunction has no successor. Malformed bindings are validation
errors; failure to finish successor enumeration is exhaustion. Neither is the
empty-successor result. The [transition proof](02-transition-proof.md) establishes
properties of this relation. Complete successor enumeration remains Section 3's
obligation.
