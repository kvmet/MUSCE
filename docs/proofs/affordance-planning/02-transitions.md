# 2. Successful transition relation (Layer 0)

> Status: rewritten to the Entity-only core; review status is in the
> [rework register](rework-register.md). This relation
> describes predicted success, not arbitrary handler executions. Gauge clauses
> and the gauge frame left with the pre-rewrite language (git `ebce627`) and
> are Extension 1 obligations.

## C-D2.1 Transition boundary

Fix a validated affordance, a concrete actor/input binding, a result binding
`beta` that assigns an identity to each result parameter of the affordance,
and a predecessor observation `O`. C-D2.2 constrains the identities bound to
Create parameters; other results are unconstrained beyond resolving every
effect term. Resolve every effect term using
C-T1.1. This section defines `Nominal(O, beta, O')`. Applicability is an
additional precondition, owned by the planning and execution sections.

Effects constrain the final observation. Their order in the declaration does not
specify a mutation sequence. Unmentioned primitive state is preserved except for
the native consequences defined below. This explicit preservation condition is
the frame. The underlying issue is described by McCarthy and Hayes in
[The Frame Problem](https://www-formal.stanford.edu/jmc/mcchay69/node17.html).

An actual observation may lie outside Nominal, including after a reported commit.
Such an outcome invalidates unsupported continuation and requires replanning
(D5.3, D5.5).
This relation neither requires a handler restoration sequence nor turns every
prediction mismatch into a programming error. Resolution-specific error handling
belongs to Section 5 (D5.6).

## C-D2.2 Primitive state and freshness

Use C-D1.3's live set, native relation targets, and ordinary component presence.
Include every native relation that can affect a cascade, even if no authored
predicate names it. Relation descriptors provide cascade policy, acyclicity, and
native component aliases. Id presence, relation-component presence, and locus
are derived from these primitives.

Let `B` be the identities bound to distinct Create result parameters. They must
be pairwise distinct, fresh allocations of this occurrence, and live in `O'`.
Fresh means not previously allocated, not merely absent from `O.L`. C-D3.4 and
C-D3.5 supply the allocation model and C-D3.9 the result enumeration; this
section conditions its construction on a finite, certified fresh `B`. Concrete
entity constants remain unrestricted by an allocation-frontier rule.

Set `U = O.L union B`. New live identities in the predicted final state must be
in `B`. A new identity starts empty: live, with no relation target and no
ordinary component. Its final state is exactly what the schema's other effects
declare about it, for example `SetComponent(result, c)` or
`SetRelation(result, r, t)`, plus the native consequences. This is the frame
applied to a new subject: its unmentioned state is absent, as an old subject's
unmentioned state is preserved. A handler that attaches undeclared state to a
new identity produces an outcome outside Nominal (C-D2.1). Allocations removed
before observation are not constrained by this live-state rule; C-D3.4 and
C-D3.5 fix their effect on allocator state.

## C-D2.3 Final effect clauses

All clauses hold jointly. In the table, `e` and `t` are resolved identities.

| Effect | Required clause |
| --- | --- |
| SetRelation(e,r,t) | `O'.R_r(e) = Some(t)` |
| ClearRelation(e,r) | `O'.R_r(e) = None` |
| SetComponent(e,c) | `O'.C_c(e) = true` |
| RemoveComponent(e,c) | `O'.C_c(e) = false` |
| SetLocus(e,t) | Every member of `Area(O',e)` has locus `Some(t)` |
| ClearLocus(e) | Every member of `Area(O',e)` has locus None |
| Create(p) | `beta(p)` satisfies C-D2.2 and belongs to `O'.L` |
| Destroy(e) | `e` does not belong to `O'.L` |

`Area(O',e)` contains `e`. Traverse its final containment children recursively,
including each visited child, but do not descend from a Locus-marked entity.
Thus a marked root contributes only itself; a nested marker contributes its
shell but shields its contents. A nonlive root contributes only itself. This
matches the existing [locus effect contract](../../architecture/affordance-contracts.md).

## C-D2.4 Normalization and structural prediction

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
A new subject contributes no choice of its own: its patch starts empty
(C-D2.6), and a relation-presence target is the only free choice on any
subject. Explicit final clauses are checked after all repairs; a repair cannot
silently weaken an advertised effect.

## C-D2.5 Combined relation

`Nominal(O,beta,O')` holds exactly when:

1. The bindings and fresh results satisfy C-D2.1 and C-D2.2.
2. Some structural candidate in C-D2.4 produces `O'`'s structural projection by
   the native construction.
3. Every final effect clause in C-D2.3 holds.

An impossible conjunction has no successor. Malformed bindings supplied to
this relation are validation errors. Bindings that C-D3.9 generates and that
fail the C-D3.5 certificate are rejected choices: each is charged and
enumeration continues. Other operational errors propagate. Failure to finish
successor enumeration is exhaustion. Neither is the
empty-successor result. Every `O'` related by Nominal satisfies C-D1.3's read
assumptions: the construction validates the native invariants and computes every
derived read from validated primitives (C-T2.3), so a rejected candidate yields
no successor rather than an incoherent one. This discharges the account C-D1.3
owes. C-T3.5 supplies complete successor enumeration. The
[transition proof](02-transition-proof.md) establishes properties of this
relation.
