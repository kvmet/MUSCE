# 4. Reduced planning

> Status: Reviewed. Rust uses D4.9 with [guided search](04-guided-search.md).
> The reduced exhaustive traversal supplies a test reference.

These definitions restrict the search of [bounded planning](04-bounded-planning.md)
(D4.1 through D4.6) and fix the planning entry point. T4.6
([planning proof](04-planning-proof.md)) relates D4.8 to D4.6, and T4.7
([guided search proof](04-guided-search-proof.md)) gives D4.9's answer.

## D4.7 Reduction obligations

The search may use C-D3.7's identity reductions only through what Section 3
proved. Nothing below is used by D4.6 or by T4.1 through T4.5, all of which
hold over the exact unreduced representation of C-D3.6 and C-T3.5.

1. Prefix canonicalization. A relabeling is sound over a completed trace
   (C-T3.4), but a search runs on prefixes, whose Create identities are not yet
   known: renaming a stored result value can make it forever unlive
   (C-T3.4's counterexample). Any prefix-level relabeling owes a
   continuation-preservation proof covering exactly this case.
   Discharged in one restricted form (C-T3.6, reviewed): under
   C-T3.6's two premises, every goal route has a route with the same labels
   and cost whose every step is canonical. Restricting each step's frontier
   and Create values to the canonical choice therefore loses no goal route's
   labels or cost. Non-Create result values keep their full range.
2. Merging. A merge owes a precise congruence form of C-D3.7 condition 2 that
   excludes the merge-onto-named and read-disagreement countermodels, then
   proofs that it preserves formula truth, nominal successors, continuations,
   exclusions, and weights.

Until an obligation is discharged, its reduction stays out of the search.
Merging stays open: Section 3 showed conditions 1 and 3 alone admit
truth-flipping merges. D4.6 is unchanged and still enumerates every frontier
and Create value. D4.8 is the reduced procedure that uses C-T3.6, and T4.6
gives its correspondence to D4.6. D4.9 is the entry point: it runs D4.11 over
D4.8's successors or rejects the query, and T4.7 licenses D4.11's cut and filter.

## D4.8 Canonical successor procedure

> Status: reviewed.

D4.8 is D4.6 with each call `nominal_successors(Q, x, a, meter)` replaced by
`canonical_successors(Q, x, a, meter)`. Its validation is D4.1's. D4.11 runs
over its successors only on a query that meets C-T3.6's two premises: D4.9
decides premise 1 (named below the frontier) before D4.11 runs.

Premise 2 (gate blind) is a declared property of the registry's gates, taken as
given. A gate is an app callback (C-D1.7), so no finite test decides it. Owner:
the app that supplies the gates; conformance is open. A false declaration can
make D4.8 return NoRoute, or a costlier route, where D4.6 returns a cheaper
route (C-T3.6's gate countermodel).

`canonical_successors` tests a label as C-D3.9 does: its mode, its
resolution, its applicability, and its exclusion, each with its D4.5 charge.
Then:

1. Scan the label schema's effect list for `cq`: its Create parameters, each
   once, in the order of their last Create effect (the order of
   `createSlots`). Charge one unit per effect scanned (D4.5). The scan runs
   each time a label passes its tests; `cq` depends only on the schema, so
   every scan of one schema finds the same order.
2. Charge one unit and test `F + |cq| <= M`. If the test fails, the label has
   no successor.
3. The frontier choice is `F' = F + |cq|`. The parameter at position `i` of
   `cq` is bound to `F + i`.
4. Every other declared result slot ranges over `I` as in C-D3.9, with one
   charged choice per value.
5. Each binding is tested and tabulated as in C-D3.9, with the same charges.

No other frontier choice or Create value is built, tested, or charged. The
output, as a set, is exactly the members of C-D3.9's successor set whose step
is canonical (C-T3.6).

## D4.9 Planning entry point

> Status: reviewed.

The specified planning procedure is one entry point. It runs D4.11 with
D4.10.2's estimator on a query that meets C-T3.6's premise 1 and rejects any
other query:

```text
plan(Q, meter):
    validate_entire_query(Q, meter)
    if not decide_named_below(Q, meter): return Error(named above frontier)
    table = build_table(Q, meter)
    run D4.11 from its root, with D4.10.2's estimator over table
```

`validate_entire_query` is D4.1's validation, shared by D4.6, D4.8, and D4.11.
`decide_named_below` is the first step after it: it decides, one charged step
each (D4.5), that each member of `N`, each member of `E`, and the fixed binding
of each goal term lies below `initF`. A failed step returns Error before any
goal truth is read, as a D4.1 validation failure does. `build_table` builds
D4.10.2's table once, with D4.10.2's charges. D4.6 stays the reference procedure (T4.1
through T4.5) and D4.8 its canonical form with the same minimum (T4.6). The
entry returns Route: it gives up the minimum and keeps soundness and
completeness (T4.7).

Rationale: by C-D3.4 every allocated identity lies below `initF`, so premise 1
fails only when the query names an identity that does not exist yet. D4.6
answers such a query by enumerating every frontier choice in `[F, M]`, which
cannot complete when `M` is a machine identity bound. Rejecting the query
costs only goals stated about a future allocation.

Premise 2 stays a declared property of the registry's gates, owned as D4.8
states. D4.9 does not test it.

D4.13 runs D4.11 over travel edges, each a walk then one step, and its
request runs that search once per rung of knowledge ([walks](04-walks.md)).

## Source correspondence

The [planner](../../../musce_agency/src/plan.rs) implements D4.9's entry
(`Query::plan`): D4.1's validation, the premise-1 frontier check, D4.10.2's
table, then D4.11 over D4.2's labels and D4.8's canonical successors. Its
schema set includes only actions with a Create for every result. Rust also
checks every supplied Known value against the frontier, even for schemas
outside that set. Its fixed weight callback is opaque to the frontier check.
The results are `Ok(Some(route))`, `Ok(None)`, and `Abort` for Exhausted and Error,
with no route held at an abort. D4.8's traversal runs only in the test build,
as the reference the guided search is tested against. `Weights` takes C-D3.8's arguments, and
costs are `u64` sums with `checked_add`, so an overflow is an error. The shared
[performer](../../../musce_action/src/perform.rs) checks liveness, gates, and guards
at execution; those checks do not establish planning applicability in advance.
