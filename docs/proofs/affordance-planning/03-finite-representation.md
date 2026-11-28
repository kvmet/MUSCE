# 3. Finite representation (Layer 0)

> Status: rewritten to the Entity-only core; review status is in the
> [rework register](rework-register.md). Production
> correspondence remains open. The pre-rewrite Text equality classes (old D3.7,
> git `ebce627`) left with the sort; gauge retention and readings left with
> Section 2 and are Extension 1 obligations.

This is an exact representation of the declared model in Sections 1 and 2,
extended by [allocation and argument binding](03-arguments-and-allocation.md).
Its finite bound is not a practical complexity claim or a proof that an app
handler realizes every modeled successor. C-D3.6 and C-D3.9 are the exact
unreduced baseline; a C-D3.7 relabeling is sound over completed traces, no
other reduction is licensed yet, and no identity is silently merged.

## C-D3.6 Retained information

Retain the allocator frontier, every numeric Entity identity, and the complete
native primitive state. Derived aliases and locus are computed from the native
primitives.

Retain the labeled plan prefix, result keys, result bindings, and fixed query
data. Do not merge prefixes merely because their world projections agree.
Different producer references can offer different future inputs and weights.
Under a C-D3.7 relabeling the `ResultRef` keys are unchanged; an unreferenced
stored result value moves with its identity, as C-D3.2 allows.

## C-D3.7 Identity reduction conditions and the witness floor

Fix a query `Q`: its participating formulas, schemas, and effects, its per-formula
domains (C-D3.3), its exclusion set and fixed weight context, and its horizon.
Define four sets of identities.

- The named set `N` holds the query actor, every Entity constant in a
  participating formula, schema, or effect, every Entity value in an eligible
  Known set, and, under a knowledge-scoped domain policy, the knowledge-set
  members that policy enumerates. These are the identities a formula can name
  directly.
- The fresh set `B` holds the Create-bound identities across the trace. Each is
  fixed because a `ResultRef` names it, and C-D2.2 keeps the members of `B`
  distinct.
- The query-data set `E` holds every Entity value in the query's fixed planning
  data: every exclusion tuple and every Entity value in the fixed weight
  context. A formula never names these, but they decide which planned actions
  are excluded and what weight a step receives, so a reduction that moves one
  changes the planning contract.
- The witness demand `W` is the largest number of locals any single
  participating formula declares. A formula binds at most `W` locals, so no
  formula can require more than `W` mutually distinct domain witnesses; `W` is a
  conservative per-query bound, since locals may alias and a given formula may
  demand fewer.

An identity reduction maps identities to representatives for the representation
and search. Two forms matter, and they have different proof status.

Relabeling (sufficient, always sound). A relabeling is a bijection `pi` of `I`
that is the identity on `N union B union E` and on every trace free-term value,
keeps the frontier fixed, and maps every trace state to a well-formed state:
each transported live set stays below the frontier. A permutation that sends a
live identity to the frontier or above is not a relabeling; C-D3.4's allocator
cannot produce such a state. The bijection acts on an observation by C-T1.4's
covariant transport. It changes identity names and nothing else: the primitive
reads among the identities formulas use, liveness, and each domain's
live-witness count are all unchanged, so every participating formula, every
nominal transition, result provenance, exclusion decisions, and step weights are
preserved (C-T3.4). This is a completed-trace claim: `B` lists the future Create
identities only once the trace ends. Applying `pi` to a prefix mid-search is a
different transform: a later Create can allocate the identity a prefix rename
moved out of a stored result value, leaving that value forever unlive
(C-T3.4's obligation, `checks/multiplicity.py`).

Quotient (required conditions; sufficiency is open). A merge that identifies
distinct identities must at least:

1. act as the identity on `N union B union E` and on every trace free-term
   value; an anonymous identity may still be identified with a fixed one, which
   this condition alone does not forbid;
2. keep every participating atom's truth, so merged identities agree on
   liveness, relation targets, components, locus, and equality to the
   surviving identities, and equality to a surviving identity is part of that
   agreement; and
3. leave each formula domain `D` at least the number of distinct live witnesses
   each formula actually demands there. A criterion that ensures this without
   inspecting each formula must respect the count floor `min(|D|, W)`, because
   for any `W` a `Distinct`-chain formula of demand `W` exists that a
   below-floor merge refutes; a per-query criterion can demand less, since
   three locals over one live witness already satisfy `exists x, y, z . true`.

Conditions 1 and 3 alone do not stop a truth-flipping merge, and the gap is in
condition 2. The count floor and condition 1 do not stop
merging an anonymous witness onto a named identity: the domain keeps its floor
count, yet `exists x . Distinct(x, named)` flips (`checks/multiplicity.py`).
Merging two identities that two locals read differently likewise flips truth.
Both are blocked only by condition 2's agreement, and that agreement is stated
modulo the reduction's own identifications, so it needs a precise congruence
formulation before any quotient is admitted. The floor is stated per formula
domain `D`, so a witness masked out of `D` by a knowledge policy does not
count.

Until Section 4 proves continuation preservation for prefix transforms, and for
merges additionally the congruence criterion above and preservation of the full
planning contract (formula truth, nominal successors, continuations, exclusions,
and weights),
C-D3.9's enumeration and C-T3.5 stay on the exact unreduced representation:
neither relabeling nor merge participates in the enumeration.

## C-D3.8 Weights and exclusions

The app supplies a deterministic, terminating function
`weight(fixed_context, planned_prefix, planned_action)`. Its state access is only
the fixed query snapshot; neither modeled successor state nor result bindings
are arguments. Known values remain concrete. A future input is exposed as
ResultRef, without a hypothetical value substituted for it. The function returns
a nonnegative integer weight. Preserve these weights within the query; Section 4
owns cost accumulation and optimality. A new query can use observed values and
new app measurements.

The app owns the assignment method, including default weights, learned estimates,
and adjustments. Affordance macros and schemas carry no weight hints; defaults
belong alongside the app's other cost policy. Optimality concerns the weights
supplied for the query.

A step's weight is a function of its arguments, so a reduction preserves it by
leaving those arguments untouched. Under this signature a C-D3.7 relabeling
does exactly that: it acts as the identity on the fixed context because that
context's Entity values lie in `E`, and the planned prefix and planned action
are unchanged because a relabeling maps result bindings to themselves (they
are `ResultRef` keys, not identities) and fixes every Entity constant in
`N`. The callback then returns the same value for the same step. Weights are
not constant per query: they vary with the prefix and the action. The fixed
context may also hold anonymous identities a formula never names; `E` fixes
them for exactly this reason. A richer interface that hands raw identity
numbers or successor values to `weight` makes value-sensitive weights
expressible, and those would owe their own congruence argument.

Exclusions instead compare resolved actions: affordance, actor, and the complete
Entity input tuple. A Known value and a ResultRef that denotes the same value
match the same exclusion; Entity equality is decided outright. The Entity values
in exclusion tuples belong to the query-data set `E` of C-D3.7, so a relabeling
fixes them and preserves every exclusion decision. Keep both
provenance-labeled choices when they resolve equally; equal execution values
alone do not imply equal weights.

## C-D3.9 Candidate enumeration

Given a represented prefix, enumerate its next transition as follows.

Participating affordances are every registered schema admitted by the query's
declared planning policy for resolution modes. This includes schemas without a
direct effect on the goal. An effect-index filter requires its own completeness
proof and is not part of this enumeration.

```text
for each participating affordance:
    for each typed input tuple from C-D3.3:
        resolve inputs in the binding store
        check modeled applicability and resolved exclusions
        for each F' in {F, ..., M}:
            for each joint Entity result binding:
                require the Create certificate C-D3.5
                start each Create identity empty (C-D2.2)
                enumerate targets for normalized relation-presence choices
                apply C-D2.6 through C-D2.10 and validate structural clauses
                emit accepted successors
```

A relation-presence choice is an identity in `U`; constraints and final
invariants reject invalid choices. No component slot and no other relation slot
is a choice: an old subject's unmentioned slot keeps its value and a new
subject's unmentioned slot is absent. Resolve effect aliases before applying
these choices. Extend the result store with the
whole accepted result tuple. The enumeration draws Entity results from `I` over
the exact unreduced representation. No identity reduction participates in this
enumeration: a relabeling is proved only over completed traces (C-T3.4), a
prefix transform owes a continuation-preservation proof, and a merge owes its
criterion first.

An empty result tuple has one assignment at every frontier choice. With no
Create, every `F' >= F` still occurs: all allocated identities are temporary.
C-D3.5 excludes their intermediate properties from the final-state construction;
only the declared Create identities enter `U`, each with the empty start of
C-D2.2.

This is a specification of exhaustive enumeration, not an efficient search
algorithm. Errors propagate. Every enumeration and observation consumes work;
stopping before completion reports exhaustion. A partial list is not the complete
successor set. Section 4 supplies the search procedure and its result types.

## C-D3.10 Finiteness boundary

Write `J = |I| = 2^64`, and let `c` and `r` be the finite numbers of ordinary
components and native relations. The number of primitive state tables with
frontier is bounded by

```text
M * 2^J * 2^(c*J) * (J+1)^(r*J).
```

Native invariants reduce this bound. There are finitely many schemas, Known
choices, result slots, and occurrences. Every input has finitely many earlier
references, and Entity result bindings have the finite domain `I`. Therefore
represented prefixes and successor choices within `H` form a finite set.

The set is effectively enumerable: numeric identities and finite tables have
finite loops, and C-D1.3 supplies total initial reads. Nothing here supplies a
useful runtime bound. A reader invocation may itself take arbitrarily long;
counting invocations does not impose a wall-clock limit on app code.

The frontier cannot generally be bounded by `F + H*R`. For example, let `F=2`,
`H=1`, and `R=1`, with actor 1 live and goal `Exists(Entity(4), true)`. An
applicable action with one Create can allocate 2, 3, and 4, remove 2 and 3, and
retain 4, giving `F'=5`. Restricting the frontier to 3 removes this nominal route.
Concrete identity constants prevent replacing 4 by an earlier birth. Any C-D3.7
reduction must preserve such observations as well as labels and costs.

## Correspondence obligations

The current [CostModel](../../../musce_agency/src/lib.rs) accepts a concrete
GroundAction. C-D3.8 needs a planned-argument interface before that callback can
price unresolved results. The current [planner](../../../musce_agency/src/planner.rs)
also lacks this successor enumeration and reports bounds through logging rather
than an explicit exhaustion result. These are production gaps, not removed cases.

The representation proves the closed declarative model only. Additional state
atoms, value-sensitive future costs, or new knowledge policies must preserve its
equivalence or extend the representation. Reader and handler correlations do not
become realizability theorems through finite enumeration.
