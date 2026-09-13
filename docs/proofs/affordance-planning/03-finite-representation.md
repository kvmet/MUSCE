# 3. Finite representation

> Status: construction reviewed under stated assumptions, including D3.8's
> agreed app-owned weight interface. Production correspondence remains open.

This is an exact representation of the declared model in Sections 1 and 2,
extended by [allocation and argument binding](03-arguments-and-allocation.md).
Its finite bound is not a practical complexity claim or a proof that an app
handler realizes every modeled successor. No Entity identity is merged.

## D3.6 Retained information

Retain the allocator frontier, every numeric Entity identity, the complete native
primitive state, and every raw optional gauge reading `Q_g(i)` for `i in I`.
Retain Symbol values as their actual registered members. Derived aliases and locus
are computed from the native primitives. This includes gauge readings on dead and
unallocated identities; neither liveness nor knowledge removes those reads.

Retain the labeled plan prefix, result keys, result bindings, and fixed query
data. Do not merge prefixes merely because their world projections agree.
Different producer references can offer different future inputs and weights.

The finite set `P` of pinned Text values contains every Text value in eligible
Known sets, supplied bindings, participating formulas and schemas, and the query's
finite set of excluded GroundActions. Pin distinct values once by exact equality.
Only returned Text values outside `P` are represented anonymously.

## D3.7 Text equality classes

Prediction uses tagged modeled values:

```text
ModelValue ::= Entity(i) | Symbol(d, member) | TextPin(s) | TextClass(k)
```

TextPin and TextClass both have sort Text. The modeled binding store holds these
values. `resolve_model` maps Known Text to its pin, retains other Known values,
and looks up a ResultRef in that store. It constructs a modeled input tuple,
never a concrete GroundAction containing invented strings. Equality compares
the tags and payloads; a TextClass is unequal to every TextPin.

For modeled formula evaluation, first eliminate Text locals by T1.4. Lift Text
constants to TextPin and use modeled equality for Distinct. All other terms and
state atoms retain Section 1's interpretation. Excluded actions are lifted by
the same pin mapping before comparing their full input tuples.

Let `R` bound the number of result parameters per occurrence and `N = H*R`.
There are at most `N` Text result positions. Represent each as either a pinned
value or an anonymous class. Equal results share a class, even when produced by
different occurrences or result parameters. Different anonymous classes denote
different strings outside `P`. A class is a modeled value, not a producer key.

For each new Text result, enumerate every pin, every existing anonymous class,
and one new anonymous class. Number new classes by first occurrence in a fixed
traversal of the result positions. Enumerate multiple results jointly by extending
this assignment one position at a time. This represents their aliases as well as
their possible differences. No class number is an execution value.

Text locals are eliminated by T1.4. Remaining Text atoms compare only result
classes and pins by equality or inequality. Text does not occur in a state-reading
atom or effect position. Thus no unknown string bytes are needed for the declared
predicate and transition meanings.

## D3.8 Weights and exclusions

The app supplies a deterministic, terminating function
`weight(fixed_context, planned_prefix, planned_action)`. Its state access is only
the fixed query snapshot; neither modeled successor state nor result bindings
are arguments. Known values remain concrete. A future input is exposed as
ResultRef, without a
hypothetical value substituted for it. The function returns a nonnegative integer
weight. Preserve these weights within the query; Section 4 owns cost accumulation
and optimality. A new query can use observed values and new app measurements.

The app owns the assignment method, including default weights, learned estimates,
and adjustments. Affordance macros and schemas carry no weight hints; defaults
belong alongside the app's other cost policy. Optimality concerns the weights
supplied for the query.

This interface preserves input-sensitive weights on supplied values and permits
weights based on a result's producer. It does not supply a weight based on an
unknown future string's contents. This boundary preserves the Text quotient
without constraining the app's assignment method. More generally, the proof
works for any weight function proved constant on these represented classes.

Exclusions instead compare resolved actions: affordance, actor, and the complete
typed input tuple. A Known value and a ResultRef that denotes the same value match
the same exclusion. Since every excluded Text value is pinned, the representation
decides this equality exactly. Keep both provenance-labeled choices when they
resolve equally; equal execution values alone do not imply equal weights.

Replacing an anonymous class by an arbitrary concrete string before calling a
value-sensitive callback is unsound. Such a callback may distinguish that string
from another member of the same class. A finite horizon alone does not establish
cost congruence for the infinite Text domain.

## D3.9 Candidate enumeration

Given a represented prefix, enumerate its next transition as follows:

Participating affordances are every registered schema admitted by the query's
declared planning policy for resolution modes. This includes schemas without a
direct effect on the goal. An effect-index filter requires its own completeness
proof and is not part of this enumeration.

```text
for each participating affordance:
    for each typed input tuple from D3.3:
        resolve_model inputs in the modeled binding store
        check modeled applicability and resolved exclusions
        for each F' in {F, ..., M}:
            for each joint result binding:
                use I for Entity and the registered domain for Symbol
                extend Text classes by D3.7
                require the Create certificate D3.5
                enumerate new-subject component and relation properties
                enumerate targets for normalized relation-presence choices
                apply D2.7 through D2.10 and validate structural clauses
                enumerate readings for mentioned gauge pairs and births
                preserve every other gauge pair by D2.5
                validate every gauge clause and emit accepted successors
```

Each finite component choice is Boolean. A relation choice is None or an identity
in `U`; constraints and final invariants reject invalid choices. Every gauge choice
comes from `{None,0,...,255}`. Existing gauge readings on future birth identities
are retained for before/after comparisons. Resolve effect aliases before applying
these choices. Extend the result store with the whole accepted result tuple.

An empty result tuple has one assignment at every frontier choice. With no
Create, every `F' >= F` still occurs: all allocated identities are temporary.
D3.5 excludes their intermediate properties from the final-state construction;
only the declared Create identities receive new-subject properties.

This is a specification of exhaustive enumeration, not an efficient search
algorithm. Errors propagate. Every enumeration and observation consumes work;
stopping before completion reports exhaustion. A partial list is not the complete
successor set. Section 4 supplies the search procedure and its result types.

## D3.10 Finiteness boundary

Write `J = |I| = 2^64`, and let `c`, `r`, and `g` be the finite numbers of ordinary
components, native relations, and gauges. The number of primitive state tables
with frontier is bounded by

```text
M * 2^J * 2^(c*J) * (J+1)^(r*J) * 257^(g*J).
```

Native invariants reduce this bound. There are finitely many schemas, Known
choices, result slots, and occurrences. Every input has finitely many earlier
references. For each fixed prefix, Text assignments have at most `(|P|+N)^N`
encodings when `N > 0`;
with `N = 0` there is exactly the empty assignment. Entity and Symbol bindings
also have finite domains. Therefore represented prefixes and successor choices
within `H` form a finite set.

The set is effectively enumerable: numeric identities and finite tables have
finite loops, and D1.3 supplies total initial reads. Nothing here supplies a
useful runtime bound. A reader invocation may itself take arbitrarily long;
counting invocations does not impose a wall-clock limit on app code.

The frontier cannot generally be bounded by `F + H*R`. For example, let `F=2`,
`H=1`, and `R=1`, with actor 1 live and goal `Exists(Entity(4), true)`. An
applicable action with one Create can allocate 2, 3, and 4, remove 2 and 3, and
retain 4, giving `F'=5`. Restricting the frontier to 3 removes this nominal route.
Concrete identity constants prevent replacing 4 by an earlier birth. Any future
reduction must preserve such observations as well as labels and costs.

## Correspondence obligations

The current [CostModel](../../../musce_agency/src/lib.rs) accepts a concrete
GroundAction. D3.8 needs a planned-argument interface before that callback can
price unresolved results. The current [planner](../../../musce_agency/src/planner.rs)
also lacks this successor enumeration and reports bounds through logging rather
than an explicit exhaustion result. These are production gaps, not removed cases.

The representation proves the closed declarative model only. Additional state
atoms reading Text, value-sensitive future costs, or new knowledge policies must
preserve its equivalence or extend the representation. Reader and handler
correlations do not become realizability theorems through finite enumeration.
