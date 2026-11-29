# 3. Planning arguments and allocation (Layer 0)

> Status: rewritten to the Entity-only core; review status is in the
> [rework register](rework-register.md). Weighted
> representation and production correspondence have separate obligations. The
> pre-rewrite Text/Symbol result machinery (git `ebce627`) left with the sorts
> and is an execution-layer concern, not an Extension 1 obligation.

These definitions extend Sections 1 and 2 with result provenance and allocator
state. They describe a single-actor query with a finite horizon `H` and a fixed
registry. A query does not execute handlers speculatively.

## C-D3.1 Occurrences and planned arguments

A plan prefix is an ordered sequence of action occurrences. Its occurrence
identifiers are `0, ..., n-1`, where `n <= H`. Two occurrences of the same
affordance have different identifiers. A planned action contains its occurrence
identifier, affordance identifier, fixed query actor, and one argument for each
declared input parameter. Entity is the only value sort (C-D1.1), so the wrapper
C-D1.2 introduces is complete:

```text
PlanArgument ::= Known(Entity)
               | ResultRef(producer: StepId, result: ParameterId)
```

For an input at occurrence `j`, Known holds an Entity value and ResultRef names
a declared result at occurrence `i < j`. The registry supplies the mapping from
stable ParameterId to result slot. Validate all references before resolution.
Labels, array positions, and reuse of the same affordance do not identify a
producer. A changed prefix or registry must be revalidated; an occurrence
identifier has meaning only within its query.

## C-D3.2 Binding store and resolution

The binding store `Bnd` maps `(StepId, ParameterId)` to Entity values. A
complete prefix store contains exactly the declared results of its completed
occurrences. Each occurrence's result tuple is checked for exact arity before
extending the store; every slot holds an Entity, which needs no domain test.
This Entity-only store is the admission rule of the Section 1 preamble: an
affordance declaring a non-Entity result has no slot to bind it and is not
planner-eligible, so only Entity results ever reach `Bnd`.
Extension adds new keys; it never changes an earlier binding. A malformed
outcome is an error, not a partially bound tuple.

```text
resolve(Known(v), Bnd) = v
resolve(ResultRef(i,p), Bnd) = Bnd(i,p), if present
                            = Missing(i,p), otherwise
```

Resolve every planned input to construct the ordinary GroundAction. Missing
producer results prevent dispatch. An Entity value can resolve successfully
while its identity is nonlive. Applicability separately requires a live actor
and live Entity inputs, then checks authority and guards. A stored result does
not prove current liveness or authority. Section 5 defines continuation
invalidation.

Ordinary results range over identities. They may equal inputs, constants,
earlier results, or each other. An Entity result can name a live, dead, or
unallocated identity. Keep bindings after death: later equality tests still
refer to the same value. Only a result named by Create has the additional
freshness and final-liveness clauses in C-D2.2.

This defines concrete-value semantics. A C-D3.7 relabeling may relabel
anonymous identities without changing any formula's truth on a completed trace
(C-T3.4), but the
resolver above uses actual values. Matching actual results to a modeled
successor also requires the observed state; the result tuple alone does not
identify that successor.

## C-D3.3 Query domains

The query supplies finite sets of eligible Known Entity values for each input
role. An Entity set expresses input knowledge; it can contain numeric identities
that are currently nonlive. Eligible Known values are supplied per role; a
schema or goal constant does not automatically become an eligible action input.

At occurrence `j`, the candidates for each input are its eligible Known values
and every result reference to an earlier occurrence. Filter Entity candidates
by liveness only after resolution in that modeled state. Returning a value makes
its result reference available, without exposing other unknown entities as input
candidates. A new query may supply observed results as Known values. Within one
query, reference provenance remains intact even when its modeled value equals an
eligible Known value.

Separately, each formula uses C-D1.5's canonical Entity domain `L` or a supplied
knowledge mask `L intersect K`, represented by an explicit set or a terminating
membership test. Its live domain is recomputed in every modeled state.
Knowledge masks and Known sets are fixed query data; returned results extend the
input-reference choices above. Changes to app perception can start a new query.
Completeness is relative to these declared domains, not to every possible input
selection or to unobserved changes in app knowledge. This definition owns which
domains each query uses and how candidates evolve, discharging the account
C-D1.5 owes.

## C-D3.4 Numeric identity and frontier

For the current single-writer allocation contract, specialize C-D1.1's identity
domain to `I = {0, ..., M}`, where `M = 2^64 - 1`. Every value remains a valid
Entity reference. The allocator frontier satisfies `1 <= F <= M`, every live
identity is below `F`, and no identity at or above `F` has previously been
allocated in this allocation history. Values below `F` are reserved against
reuse; the frontier does not prove that each was issued.

The allocation operation is:

```text
allocate(F):
    if F == M: return IdSpaceExhausted
    return (identity = F, next_frontier = F + 1)
```

Thus `M-1` is the last allocatable identity; `M` can still appear in a constant
or an ordinary result. Destruction never decreases `F`. Persistence must
preserve the high-water mark. Loading a different world or introducing multiple
allocators is outside this one-query transition relation. This owns the
allocator state C-D2.2 leaves open.

## C-D3.5 Allocation certificate for a transition

Extend a modeled state with `F`. For a candidate successor choose `F'` with
`F <= F' <= M`. The identities allocated during that occurrence are exactly
`A = {F, ..., F'-1}`. Let `B` be the distinct identities bound to its Create
parameters as in C-D2.2. Require `B` to be a subset of `A` and apply Section 2's
construction with `U = O.L union B`.

All identities in `A` outside `B` are absent at the final observation. These are
permitted temporary allocations; no extra Create declaration is required for
them. They consume capacity and may be returned as ordinary nonlive results.
Their intermediate structural effects are not added to Nominal. As with other
handler traces, an actual final state outside Nominal requires replanning.

This certificate imposes neither an order on Create parameter declarations nor
inequality against a constant naming a future identity. Different Create results
are distinct; an ordinary result or constant may equal any one of them. With no
Create, `F' > F` still permits allocate-and-remove behavior. With `F = M`, only
`F' = F` is possible and a nonempty Create set has no certified successor.
Allocator exhaustion during execution is an explicit error. Exhausting the
planner's work budget is a different result, never proof that no certificate
exists.

## Source correspondence

[schema.rs](../../../musce_action/src/schema.rs) defines tagged Value, stable
ParameterId, concrete GroundAction, and concrete ActionOutcome.
[perform.rs](../../../musce_action/src/perform.rs), `validate_grounding` and
`validate_results`, distinguishes live Entity inputs from ordinary typed results.
The [driver](../../../musce_agency/src/driver.rs) keeps a route's
`PlannedAction`s and an occurrence-keyed `Bindings` store, and resolves each
`ResultRef` to a GroundAction before dispatch.

[World](../../../musce_core/src/world.rs), `alloc_id`, supplies C-D3.4's checked
increment. [Snapshot loading](../../../musce_core/src/snapshot.rs), `load`,
floors the restored frontier above live identities. The single-writer high-water
contract is recorded in [sharding](../../architecture/sharding.md). The
[EffectOracle](../../../musce_action/src/contract.rs) checks Create liveness,
distinctness, and the initial frontier; it does not establish the complete C-D3.5
certificate or the Section 2 frame for arbitrary handlers.
