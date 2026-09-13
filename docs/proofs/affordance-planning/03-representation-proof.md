# 3. Argument and representation proof

> Status: reviewed arguments under stated assumptions. Weighted correspondence
> depends on the agreed D3.8 interface; production correspondence remains open.

These results use [D3.1 through D3.5](03-arguments-and-allocation.md) and
[D3.6 through D3.10](03-finite-representation.md). They retain all Entity values
and quotient only otherwise unobservable Text distinctions.

## T3.1 Typed resolution and stable provenance

**Statement.** A validated planned action following a complete concrete-value prefix store
resolves uniquely to a correctly typed GroundAction. Extending that store with
later results does not change the resolution of an earlier reference.

**Assumptions.** D3.1 and D3.2 hold and the registry is fixed.

**Proof.** Known has its validated sort and exactly its stored value. A ResultRef
names one earlier occurrence and one result parameter of the receiving sort.
Completeness of the store supplies exactly one validated value for that key.
These cases exhaust PlanArgument. Applying them independently to the finite
input tuple gives a unique typed GroundAction. Store extension preserves all
earlier keys, hence all earlier resolutions. Distinct keys need not hold distinct
values; no step of this argument asserts otherwise.

With a partial store, the same argument either resolves an input or identifies
its missing key. Neither success nor failure of resolution determines Entity
liveness. The execution check must still establish that separately.

## T3.2 Substitution across action occurrences

**Statement.** Resolving a planned input and using its value as the corresponding
Input binding preserves every validated guard and effect meaning. After binding
the current outcome, the same holds for Result terms in its effects.

**Assumptions.** T3.1 applies. The compared evaluations use identical observations,
witness domains, typed outcome values, and allocation certificate.

**Proof.** Each replaced term has exactly the same value by T3.1 and T1.1.
T1.2 preserves formula truth, including local scope and aliasing. Every D2.3
clause consequently reads the same subjects, targets, gauges, and before/after
values. Normalization groups the same resolved slots. The native construction
and frame are therefore unchanged. Create names the same result parameter and
resolved identity in the same certificate. This proves effect interpretation
without confusing a producer reference with a fresh identity.

## T3.3 Exact allocation certificates

**Statement.** D3.5 represents exactly the allocator advances and ordered Create
bindings possible for the sequential D3.4 allocator when the only newly allocated
identities live at the final boundary are the declared Create results.

**Assumptions.** The initial frontier is a safe high-water mark. Allocation is
single-writer, and no load or counter reset occurs within the trace. This theorem
concerns allocation and final membership, not arbitrary handler side effects.

**Proof.** Induction on the number `k` of successful allocations gives final
frontier `F+k` and exactly the issued interval `{F, ..., F+k-1}`. The checked
increment permits precisely `0 <= k <= M-F`. Every issued identity is distinct
and was previously unallocated by the high-water premise. Each Create binding
must be one of these identities; distinct Create parameters select different
members. Final membership leaves the remaining interval members nonlive. These
are D3.5's conditions.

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

## T3.4 Exact Text representation

**Statement.** D3.7 represents all and only the Text equality assignments for
at most `N` result positions. It preserves formula truth, declared transitions,
input eligibility, and resolved exclusions. It preserves weights under D3.8.

**Assumptions.** All observable Text constants are pinned as in D3.6. Domains
follow D3.3. Planning uses the closed language, fixed authority context, and
nominal transitions; it adds no callback inspecting anonymous Text contents.
The weight assertion additionally assumes D3.8's app-owned weight contract.

**Proof.** Scan any concrete result assignment in the specified order. A value
either equals a pin, equals an earlier unpinned value, or introduces one new
unpinned value. D3.7 enumerates precisely these cases. At most one class is
introduced per position, so at most `N` classes suffice. Conversely, assign each
anonymous class a different string outside the finite pins. Infinitely many
finite UTF-8 strings exist, so every enumerated assignment has a concrete
realization. This realization can extend an already chosen prefix assignment.

For two assignments with the same representation, all equalities between result
values and pins agree. D3.7's modeled resolver and tagged equality compute these
same comparisons. After T1.4's elimination, Text occurs only in such
Distinct tests. All other atom arguments and witness domains remain unchanged,
so complete formula truth agrees. Effects have only Entity terms; their
interpretation, allocator choices, structural construction, and gauge choices
are unaffected. This compares nominal tables, not app backing-state realizability.

Input labels are the same Known values and producer references. Their Text
eligibility uses the declared labels, not anonymous bytes. Exclusion equality
agrees because every concrete excluded Text is pinned. Producer keys are
retained even when values alias, so D3.8 supplies the same weight. Applying
these arguments at each position preserves both directions of a complete
nominal trace, including its labeled choices and weights under that contract.

## T3.5 Finite, sound, exhaustive successor enumeration

**Statement.** With complete input and result choices, D3.9 terminates and emits
exactly the represented successors of the allocation-extended nominal model
whose planned action labels lie in D3.3's query domains and whose resolution
modes are admitted by the query's planning policy. Within that same scope and
a finite horizon, every nominal trace has a represented trace and every
represented trace has a concrete-value nominal trace.

**Assumptions.** D1.3's reads terminate. The registry, horizon, query data, and
Known sets are finite. All query-domain operations, including knowledge-mask
membership tests, terminate. Modeled applicability uses the fixed authority context,
input liveness, and validated guards. D3.3 through D3.7 hold. There is no work
cutoff; an actual cutoff must report exhaustion. The weighted version also
assumes D3.8.

**Proof.** Every loop domain is finite by D3.10. Formula evaluation terminates by
T1.3 and T1.4; closure and repair terminate by T2.1 and T2.2. Each callback used
by the model terminates by assumption. Thus the finite nested enumeration ends.

An emitted successor has typed bindings, the exact allocation certificate,
accepted structural choices, and all final clauses and frames. It is nominal
by T2.6. Conversely, take any nominal successor in the stated query scope with
its witnessing choices.
D3.3 enumerates its input labels. Entity and Symbol enumeration contains its
result values, T3.4 contains its Text assignment, and T3.3 proves that its D3.5
allocator certificate is enumerated. All primitive choices have their full finite domains; validation
accepts the witness by T2.6. Hence its representation is emitted.

For a trace, induct on its length. The initial representation retains every
required table and pin. The one-step correspondence extends either trace while
preserving existing bindings; T3.4 supplies fresh Text representatives when
needed. This proves both directions up to `H`. D3.8 additionally preserves the
weight of every labeled step. [Section 4](04-planning-proof.md) establishes
search selection, optimality, and work-budget semantics using this correspondence.

## Boundary: arbitrary future-content weights

A total exact optimizer over a richer interface that prices arbitrary concrete
future Text results cannot rely only on termination of each callback call.
Consider a two-action route: the first returns any Text `s`;
the second consumes that reference and establishes the goal. Give the first
weight zero. Give the second weight zero exactly when a fixed machine prints
`0` within `length(s)` steps, and one otherwise. Every callback call terminates.
The minimum route weight is zero exactly when that machine ever prints `0`.
A total exact optimizer for these callbacks would therefore decide the printing
problem, contradicting [Turing's Section 8 result](https://theory.stanford.edu/~trevisan/cs172-07/turing36.pdf#page=7).
D3.8 avoids this obstruction by pricing the unresolved reference. A richer
interface must supply its own effective representation argument.

## Evidence

Run `python3 docs/proofs/affordance-planning/checks/arguments.py` from the repository
root. The [check](checks/arguments.py) passed these bounded cases:

| Check | Domain | Result |
| --- | --- | --- |
| Argument validation and resolution | Known and earlier references, missing or ill-typed bindings/declarations, aliased Entity results | 13 cases passed |
| Allocation certificates against sequential traces | `M=5`, every `F` in `1..5`, 0 through 3 Create slots, all advances and ordered bindings | 20 set comparisons passed; 74 certificates include temporaries and 60 alias the future constant `F` |
| Abstract Text extensions against concrete tuples | 0 through 3 results, two pins, concrete pools with `n+2` anonymous strings | 51 abstract observations agree with 385 concrete tuples |

Allocation assertions include a frontier advance without Create and D3.10's
counterexample to bounding the frontier by `F + H*R`.

Text observations include equality classes, exclusions for both pinned strings,
and provenance-specific weights for Known and returned values, including aliases.
Four mutations are rejected by the same differential checks: omitting the initial
frontier identity, omitting an earlier Text class, losing an exclusion pin, and
merging equal-value origins with different weights.

These checks do not exhaust Symbol validation, all guard/effect compositions,
the `u64` universe, or app callbacks. They support the stated local arguments;
they do not establish Rust correspondence or the combined planning theorem.
