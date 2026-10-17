# 3. Argument and representation proof (Layer 0)

> Status: rewritten to the Entity-only core; review status is in the
> [rework register](rework-register.md). Weighted
> correspondence depends on the C-D3.8 app-owned weight interface; production
> correspondence remains open. These proofs are not machine checked.

These results use [C-D3.1 through C-D3.5](03-arguments-and-allocation.md) and
[C-D3.6 through C-D3.10](03-finite-representation.md). They retain every Entity
value; relabeling may rename anonymous identities only under C-D3.7, over a
completed trace (C-T3.4).

## C-T3.1 Typed resolution and stable provenance

**Statement.** A validated planned action following a complete concrete-value
prefix store resolves to exactly one GroundAction. Extending that store with
later results does not change the resolution of an earlier reference.

**Assumptions.** C-D3.1 and C-D3.2 hold and the registry is fixed.

**Proof.** Known has exactly its stored Entity value. A ResultRef names one
earlier occurrence and one result parameter. Completeness of the store supplies
exactly one validated value for that key. These cases exhaust PlanArgument.
Applying them independently to the finite input tuple gives a unique typed
GroundAction. Store extension preserves all earlier keys, hence all earlier
resolutions. Distinct keys need not hold distinct values; no step of this
argument asserts otherwise.

With a partial store, the same argument either resolves an input or identifies
its missing key. Neither success nor failure of resolution determines Entity
liveness. The execution check must still establish that separately.

## C-T3.2 Substitution across action occurrences

**Statement.** Resolving a planned input and using its value as the corresponding
Input binding preserves every validated guard and effect meaning. After binding
the current outcome, the same holds for Result terms in its effects.

**Assumptions.** C-T3.1 applies. The compared evaluations use identical
observations, witness domains, outcome values, and allocation certificate.

**Proof.** Each replaced term has exactly the same value by C-T3.1 and C-T1.1.
C-T1.2 preserves formula truth, including local scope and aliasing. Every
C-D2.3 clause consequently reads the same subjects and targets and the same
before/after values. Normalization groups the same resolved slots. The native
construction and frame are therefore unchanged. Create names the same result
parameter and resolved identity in the same certificate. This proves effect
interpretation without confusing a producer reference with a fresh identity.

## C-T3.3 Exact allocation certificates

**Statement.** C-D3.5 represents exactly the allocator advances and ordered Create
bindings possible for the sequential C-D3.4 allocator when the only newly
allocated identities live at the final boundary are the declared Create results.

**Assumptions.** The initial frontier is a safe high-water mark. Allocation is
single-writer, and no load or counter reset occurs within the trace. This
theorem concerns allocation and final membership, not arbitrary handler side
effects.

**Proof.** Induction on the number `k` of successful allocations gives final
frontier `F+k` and exactly the issued interval `{F, ..., F+k-1}`. The checked
increment permits precisely `0 <= k <= M-F`. Every issued identity is distinct
and was previously unallocated by the high-water premise. Each Create binding
must be one of these identities; distinct Create parameters select different
members. Final membership leaves the remaining interval members nonlive. These
are C-D3.5's conditions.

Conversely, given a certificate, perform `F'-F` allocations. Bind the selected
members of `B` to their declared result parameters, keep them live, and remove
the other allocated identities. This realizes the certificate's allocator and
membership projection. It permits temporary allocations before, between, or
after Create results. It does not prove that a particular handler or every
Section 2 structural candidate has that trace. Destruction never restores
capacity, so the induction also proves freshness across successive occurrences.

The proof needs no claim that every identity below `F` was issued and no issuance
ledger. It needs the upper bound on prior issuance. Snapshot loading's live-ID
check alone cannot establish that historical premise; preserving the saved
high-water mark is the persistence obligation.

## C-T3.4 Identity relabeling preserves the planning contract

**Statement.** Over a completed trace, let `pi` be a bijection of `I` that is
the identity on `N union B union E` and on every
trace free-term value, leaves the frontier
fixed, and maps each trace state to a well-formed state (every transported live
identity below the frontier). Applied by covariant transport, `pi` preserves, at
every position: the truth of every participating formula; `Nominal(O,beta,O')`
exactly when `Nominal(pi O, pi beta, pi O')` holds; result provenance; every
exclusion decision; and every step weight. Separately, a merge must at least act
as the identity on `N union B union E`, keep every participating atom's truth,
and leave each formula domain the witnesses its formulas demand; the floor
`min(|D|, W)` bounds those demands uniformly across formula sets, not per query.
Conditions 1 and 3 alone admit truth-flipping merges (merge-onto-named,
read-disagreement), so condition 2's atom agreement is load-bearing; whether a
precise congruence form of it is sufficient is open, and no merge participates
in any theorem until then.

**Assumptions.** The query `Q` is fixed, giving `N`, `B`, `E`, and witness
demand `W` from C-D3.7.

**Proof.** A relabeling is a bijection, so C-T1.4 applies to each participating
formula at each position: with the free terms fixed, the formula's truth agrees in
`O` and `pi O`. For the transition, every C-D2.3 clause and every step of the
C-D2.6 to C-D2.10 construction reads only liveness, relation targets, components,
locus, and identity equality over `U = O.L union B`; C-T1.4's atom covariance
lifts to each, so the construction on `pi O` is `pi` of the construction on `O`
with the same result slots. `Nominal` (C-D2.5) never reads the frontier; the
frontier clause of this theorem makes every transported state one the C-D3.4
allocator can reach, so no live identity is transported above it. C-D2.2's
freshness survives because `pi` fixes `B`, leaving the transported binding's
fresh set unchanged. `ResultRef` keys are `(StepId, ParameterId)`, not
identities, so provenance is `pi`-invariant. By C-T2.4 the construction is
exactly Nominal, so both directions hold.

For exclusions, an excluded action is a fixed tuple whose Entity values lie in
`E`. Transport maps a planned action resolving to `(a, actor, v)` to
`(a, actor, pi v)`; `pi` is the identity on `E` and injective, so the image
tuple lies in the exclusion set exactly when the original does. For weights, the
C-D3.8 callback takes the fixed context, the planned prefix, and the planned
action. A relabeling acts as the identity on the context (its Entity values lie
in `E`), on the prefix's known values (in `N`), on Create-bound result identities
(in `B`), and on future inputs (exposed as identity-free `ResultRef` keys), and
it leaves the schema and its constants (in `N`) alone. The callback therefore
receives identical arguments and, being deterministic, returns the same weight.

For the floor, take the observation whose only live identities are twins `a` and
`b` with no read distinguishing them. Over the canonical domain `D = {a, b}`, the
formula `exists x, y . Distinct(x, y)` is true; merging `a` and `b` leaves one
live witness, so it is false. The same construction raises the demand to any
`W`, so any uniform criterion must respect `min(|D|, W)`. A fixed query can
demand less: three locals over one live witness satisfy
`exists x, y, z . true`, so the floor is a worst-case bound over formula sets,
not a necessity for every query. Two further merges that a sound quotient must
forbid are not caught by any count: merging an anonymous live witness onto a
named identity (the map is the identity on `N union B` and the domain keeps its
floor count, yet `exists x . Distinct(x, named)` fails in the image), and merging
two identities whose reads disagree (two locals then lack two distinct read
targets). Both violate C-D3.7 condition 2's atom agreement, so condition 2 is
load-bearing and no count-based criterion replaces it; whether a precise
congruence reading of it suffices is open.

**Implementation obligation.** This theorem applies to a completed trace, whose
`B` already holds every future Create identity. A search running on a prefix
does not know that set, so the theorem licenses no prefix canonicalization: with
`F = 2`, live `{1}`, and an earlier ordinary result holding the unallocated
identity 2, swapping 2 and the allocator maximum `M` fixes every currently named
identity, preserves the live reads, and keeps every state well-formed, yet the
original prefix can later Create 2 and use that earlier `ResultRef` as a live
input while the renamed prefix cannot, because allocation never issues `M`. A
prefix transform therefore requires its own continuation-preservation proof
(`checks/multiplicity.py` reproduces the counterexample); C-T3.6 gives one for
canonical allocation over whole routes. A merge additionally
requires a precise congruence form of C-D3.7 condition 2 that excludes the two
countermodel forms, then proofs that it preserves formula truth, the nominal
set, continuations, exclusions, and weights. A merge that drops a demanded
witness, moves an identity in `N union B union E`, merges read-disagreeing
identities, or rewires a read relation is unsound.

## C-T3.5 Finite, sound, exhaustive successor enumeration

**Statement.** With complete input and result choices, C-D3.9 terminates over
the exact unreduced representation of C-D3.6 and emits exactly the represented
successors of the allocation-extended nominal model whose planned action labels
lie in C-D3.3's query domains and whose resolution modes are admitted by the
query's planning policy. Within that same scope, every nominal trace has a
represented trace and every represented trace has a concrete-value nominal
trace; this correspondence is proved for all finite traces. The query's length
bound `H` is the scope condition that fixes which traces the query-level
completeness statement covers, and Section 4 enforces it as the action-count
limit during search; the bound `H` in the candidate-argument construction is
separate, a reference window that confines result references. No identity reduction is part of this claim: a
relabeling is proved over completed traces, whose `B` holds the future Create
identities a prefix has not yet seen, so canonicalization stays out of the
enumeration until a prefix transform proves continuation preservation (C-T3.4's
obligation), and a merge stays out until its criterion exists.

**Assumptions.** C-D1.3's reads terminate. The registry, horizon, query data, and
Known sets are finite. All query-domain operations, including knowledge-mask
membership tests, terminate. Modeled applicability uses the fixed authority
context, input liveness, and validated guards. C-D3.3 through C-D3.6 hold.
There is no work cutoff; an actual cutoff must report exhaustion. The weighted
version also assumes C-D3.8.

**Proof.** Every loop domain is finite by C-D3.10. Formula evaluation terminates
by C-T1.3, and closure and repair terminate by C-T2.1 and C-T2.2. Each callback
used by the model terminates by assumption. Thus the finite nested enumeration
ends.

An emitted successor has typed bindings, the exact allocation certificate,
accepted structural choices, and all final clauses and frames. It is nominal by
C-T2.4. Conversely, take any nominal successor in the stated query scope with its
witnessing choices. C-D3.3 enumerates its input labels. Identity enumeration
contains its result values, and C-T3.3 proves that its C-D3.5 allocator
certificate is enumerated. All primitive choices have their full finite domains;
validation accepts the witness by C-T2.4. Hence its representation is emitted.

For a trace, induct on its length. The initial representation retains every
required table. The one-step correspondence extends either trace while
preserving existing bindings. This proves both directions up to `H`. C-D3.8
additionally preserves the weight of every labeled step.
[Section 4](04-planning-proof.md) establishes search selection, optimality, and
work-budget semantics using this correspondence.

## C-T3.6 Allocation canonicalization

> Status: written, pending review.

A step is *canonical* when it allocates no temporary and gives its Create
results the next identities: `F' = F + |B|`, and its Create values, each taken
once in the order of its last Create effect, are `F, F+1, ..., F'-1`. Without a
repeated Create parameter these values are `createVals es β` itself; a repeated
parameter binds one identity (C-D2.2), so the list itself cannot be canonical.

**Premises.** (1) *Named below the frontier*: every identity of `N` and `E`
(C-D3.7) and every fixed binding of the goal lies below `initF`. (2) *Gate
blind*: for every bijection that fixes each identity below `initF` and each
identity at or above `M`, every participating gate gives the same verdict at
the moved actor and inputs.

**Statement.** Over a valid query that meets both premises, every route of the
D4.2 model from the root that reaches the goal within `H` has a route with the
same length, labels, and cost whose every step is canonical and which reaches
the goal. Only Create values move to canonical slots; a non-Create result value
keeps its full range `I`.

**Proof.** The route's represented trace has a nominal witness (T4.1, C-T3.5).
Its Create values are pairwise distinct and lie in `[initF, M)` (C-T3.3). One
bijection `σ` maps them in trace order onto `initF, initF+1, ...` and fixes
every other identity outside both lists. Move each step's effects, binding, and
states by `σ`, and set its frontiers to the canonical ones. Each moved step is
certified: the nominal relation is covariant under `σ` with moved effects
(C-T3.4's components), and the moved state lies below the new frontier. `σ`
fixes `N`, so labels, guards (C-T1.4), and the goal agree; premise 2 keeps each
gate verdict; `σ` fixes `E`, so exclusions agree; weights read only labels.
Transporting the whole trace moves a stored result value together with each
later use; a prefix rename cannot do this (C-T3.4's prefix counterexample).

**Countermodels.** From live `{1}` at `initF = 2`, `make` Creates one result
and `use` takes one input. In the route where `make` allocates the temporary 2
and gives its result 3, `use` can take 3; a canonical `make` gives its result 2.
A gate that admits only input 3 violates premise 2, and a `Known` input 3
violates premise 1. In each case the route has no canonical counterpart with
the same labels.

## Boundary: value-sensitive weights under reduction

With Text retired, planning values are identities from the finite domain `I`, so
pricing does not range over an unbounded string domain and the pre-rewrite
undecidability obstruction for future Text results (git `ebce627`) does not arise
in the core. A step's weight is a function of its fixed context, planned prefix,
and planned action, and a C-D3.7 relabeling leaves all three arguments
untouched, so the deterministic callback returns the same value (C-T3.4). The
fixed context may hold anonymous identities a formula never names; C-D3.7's
query-data set `E` fixes them for this reason. The obstruction becomes
expressible only if a richer weight interface prices raw identity numbers or
successor values, and such an interface must supply its own congruence argument;
the finite identity domain alone does not provide one.

## Evidence

Run `python3 docs/proofs/affordance-planning/checks/arguments.py` and
`python3 docs/proofs/affordance-planning/checks/multiplicity.py` from the
repository root. These bounded checks passed:

| Check | Domain | Result |
| --- | --- | --- |
| Argument validation and resolution | Known values, earlier references, forward and missing references, aliased and dead Entity results | 13 cases passed |
| Allocation certificates against sequential traces | `M=5`, every `F` in `1..5`, 0 through 3 Create slots, all advances and Create bindings | 20 set comparisons passed; 74 certificates include temporaries and 60 alias the future constant `F` |
| Sound relabeling fixes the named identities | automorphisms of small observations fixing the actor and constant, three formula shapes | 288 triples, 0 mismatches |
| Witness floor, per query domain | twin domains of demand 1 through 3 under `L` and `L intersect K` | exactly-demand merges flip; floor-respecting and off-domain drops preserve |
| Structure condition | equal live counts, one relation read rewired at a named identity | rewired case falsifies the formula |
| Prefix counterexample | `F=2`, live `{1}`, stored result `2`, swap `2` and `M` over the allocator interval `[F, M)` | renamed prefix loses the create-and-use-live continuation |
| Merge countermodels | merge-onto-named over the canonical live domain under a `Distinct` demand; merge of two differently read targets; conditions 1 and 3 asserted before the flip | both flip truth; condition 2 is the only listed condition that blocks them |
| Deliberate mutants | a relabeling that drops a read relation target, a merge that fails to remove a witness, a no-op merge, an allocator interval widened to include `M` | 4 detected |

These checks cover formula-truth preservation, C-T3.4's floor and structure
conditions, the prefix counterexample, and the two C-D3.7 merge countermodels
over identities of size at
most four, relation reads, and formulas of at most two locals; they do not
exercise the transition covariance, the frontier clause, exclusions, weights,
the `u64` universe, all guard/effect compositions, or app callbacks. They
support the stated local arguments and show conditions 1 and 3 alone admit
truth-flipping merges; they do not decide whether a precise condition 2
suffices, and they do not establish Rust
correspondence or the combined planning theorem.
