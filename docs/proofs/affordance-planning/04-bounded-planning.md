# 4. Bounded planning

> Status: rewritten over the approved Entity-only core; reviewed and approved,
> except the D4.7 update for C-T3.6 and D4.8 (written, pending review) and
> D4.4's Route result and D4.9 (revised for [guided search](04-guided-search.md),
> pending review). Production diverges at D4.9 ([map](implementation-correspondence.md)).

This section searches the nominal model from Sections 1 through 3 over the exact
unreduced representation of C-D3.6. Its objective
is a route with at least one modeled successful sequence of outcomes. Execution
must observe actual outcomes before relying on its continuation, as Section 5
specifies (D5.2, D5.3).

## D4.1 Query and validation

A query fixes the registry, actor, goal and its binding context, initial
observation and allocator frontier, C-D3.3 input domains and formula witness
domains, finite resolved exclusions, fixed authority context `auth` (C-D1.7),
C-D3.8 weight function,
and a nonnegative integer horizon `H`. Its declared resolution policy selects a subset
of {Deterministic, Contested}. Opaque is execution-only. Within that
policy every planner-admitted schema (Section 1 preamble) participates, including
actions with no direct goal effect. No probability or failure branch is needed for this nominal search.

Before evaluating goal truth, validate the entire goal and context, the
registry's alias admission (C-D1.3), participating schemas, supplied values,
exclusions, domain descriptors, horizon, and policy.
Entity is the only value sort, so a supplied identity carries no sort to check.
Known eligibility is not query validity: C-D3.3 applies the eligible Known sets
when selecting input candidates, not to every supplied identity. An exclusion
tuple, goal constant, or actor binding need not belong to any Known set, and an
excluded action can later resolve through a result reference to a value no role
currently Knows. Exclusions
name valid typed GroundActions but need not have currently live Entity inputs.
Likewise, nonlive Known Entity values are permitted. Satisfiability and liveness
are not structural validation conditions. Validated registry certificates may be
reused only for the same registry. Callback stability and termination are
conformance assumptions, not properties inferred by syntax validation.

Use a coherent fixed observation satisfying C-D1.3 and a safe frontier satisfying
C-D3.4. Reads may be lazy against that fixed snapshot; a value not yet read is
not assumed absent. Query preparation and validation share D4.5's meter. If validation cannot
finish, report exhaustion; if it detects an error, report that error. Neither
case permits a truth-dependent answer from the partially validated query.

## D4.2 Search nodes and edges

A node is `x = (O, F, Bnd, p)`: represented observation, allocator frontier,
modeled result store, and labeled planned prefix. The root has the initial
observation and frontier, empty result store, and empty prefix. Fixed query
bindings are distinct from future occurrence results. Preserve C-D3.6's complete
identity information; nodes carry the exact unreduced representation.

At `x`, an action label `a` has the next occurrence identifier `|p|` and typed
input arguments from C-D3.3. It is applicable exactly when its resolved actor and
Entity inputs are live, `gate(auth, actor, GroundAction)` holds at the query's
fixed `auth`, all guards
hold in `O` with their selected witness domains, and its resolved GroundAction
identity is not excluded. C-D3.8's exclusion comparison decides Entity equality
outright.
Each guard has its own locals. Evaluation failure is an error, not falsehood.

For applicable `a`, `Post_Q(x,a)` consists of every C-D3.9 accepted successor,
with prefix `p` followed by `a` and the extended result store. It includes the
joint modeled result values and allocation certificate. An empty Post has no
edge. True guards with incompatible final effects do not imply a successful
transition or make a malformed query. A missing binding in a supposedly complete
modeled prefix is an error, not an unavailable candidate.

## D4.3 Routes, goal, and cost

Write `G_Q(x)` for evaluation of the original validated goal at `x`, using its
fixed free bindings and current selected witness domains. Recompute live Entity
witnesses in each state; do not test only regressed fragments of the goal.

A route is a trace `x0, a0, x1, ..., a(n-1), xn` with `n <= H`, where each action
is applicable and each next node belongs to its Post. A successful route has
`G_Q(xn) = true`. Length zero is allowed, including when the actor is nonlive but
the goal is already true. Liveness is required to act, not to evaluate a goal.

The route's cost is the exact natural-number sum
`sum(weight(Q.fixed_context, xi.p, ai), i=0,...,n-1)`. Each step's weight is fixed
for that prefix and action, independently of which successor is selected. All
weights are nonnegative. Their estimates and defaults are app-owned.

An optimal route minimizes this supplied sum over all successful routes in the
query scope and horizon. Both the action choice and successor choice are
existential. A route need not work for every declared successor, refusal, or
unexpected mutation. Finding it proves modeled possibility; it does not prove
that the handler can realize its chosen outcome or will eventually succeed.

## D4.4 Results

```text
SearchResult ::= Optimal(route, exact_cost)
               | Route(route, exact_cost)
               | NoRoute
               | Exhausted
               | Error(diagnostic)
```

Optimal includes the planned labels and a witnessing sequence of modeled results
and successor states. These annotations justify the route; no identity reduction
is part of one. Route carries the same annotations and an exact cost but no
claim that the cost is minimal; D4.11 returns it. NoRoute means no successful
nominal route in this query's domains and horizon. It makes no claim about a
larger horizon.

Exhausted means the allowed work ended before this procedure established a
complete result. The procedure discards any internal best route on exhaustion;
it does not label a partial search optimum as Optimal. Error reports an encountered
validation, read, callback, arithmetic, or construction failure. Neither outcome
is evidence for NoRoute.

## D4.5 Work and arithmetic

The reference procedure can run without a work cutoff. Its metered version has
`B >= 0` units and a shared counter:

```text
charge():
    if remaining == 0: abort Exhausted
    remaining = remaining - 1
```

Charge before each query-validation step, engine-controlled loop iteration,
candidate choice or rejection, iterator advancement, observation/read, local
witness attempt, atom evaluation, native closure/repair operation, weight call,
cost addition, and best-route comparison. All dependent evaluators and generators
share the meter. In particular, requesting a generator's next result does not
allow it to scan unmetered rejected candidates or materialize an unmetered product.
An explicit traversal stack may implement recursion with the same charged work.

The meter bounds charged work, not seconds, bytes, or time inside an app callback.
All invoked readers, membership tests, evaluators, successor-construction
operations, and weights must terminate or return an error. If charge fails before
an operation, that operation has not run; an error
it might have produced is unknown. With zero work even an invalid query can
therefore return Exhausted before its invalidity is discovered.

Costs use exact addition and comparison. An implementation may use a sufficiently
wide integer with a proved bound, arbitrary-precision integers, or checked
arithmetic that reports overflow as Error. Saturation or wrapping changes the
objective and is not valid. The completeness theorem assumes exact arithmetic;
an implementation returning overflow has not completed that query.

## D4.6 Reference procedure

All operations below use D4.5's meter internally. Exhaustion and errors abort the
whole search, including if a candidate route was already found.

```text
search(Q, meter):
    validate_entire_query(Q, meter)
    root = initial_node(Q, meter)
    best = None

    visit(x, cost, trace):
        if evaluate_goal(Q, x, meter):
            charge()
            if best is None or cost < best.cost:
                best = (trace, cost)
            return
        if length(x.p) == Q.H:
            return
        for a in applicable_labels(Q, x, meter):
            w = validated_weight(Q, x.p, a, meter)
            for x_next in nominal_successors(Q, x, a, meter):
                next_cost = exact_add(cost, w, meter)
                visit(x_next, next_cost, trace followed by (a, x_next))

    visit(root, 0, empty_trace)
    if best is None: return NoRoute
    return Optimal(best.trace, best.cost)
```

The horizon is a semantic bound on action occurrences; reaching it is not work
exhaustion. The goal is tested there before expansion stops. Stopping at a goal
preserves a minimum route because removing its suffix cannot increase cost or
change earlier prefix-based weights. Zero-cost steps are allowed. Ties may return
any minimizer. Enumeration order must be exhaustive; deterministic tie choice is
not part of this theorem.

This procedure preserves distinct prefixes, even when their observations agree.
It performs no state-based deduplication, heuristic pruning, or effect-index
filtering. Such reductions need separate preservation arguments. The
[planning proof](04-planning-proof.md) establishes the reference procedure's
guarantees; efficient implementation is a separate obligation.

## D4.7 Reduction obligations

The search may use C-D3.7's identity reductions only through what Section 3
proved. Nothing below is used by D4.6 or by T4.1 through T4.5, all of which
hold over the exact unreduced representation of C-D3.6 and C-T3.5.

1. Prefix canonicalization. A relabeling is sound over a completed trace
   (C-T3.4), but a search runs on prefixes, whose Create identities are not yet
   known: renaming a stored result value can make it forever unlive
   (C-T3.4's counterexample). Any prefix-level relabeling owes a
   continuation-preservation proof covering exactly this case.
   Discharged in one restricted form (C-T3.6, written, pending review): under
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

> Status: written, pending review.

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

> Status: revised, pending review.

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

## Source correspondence

The [planner](../../../musce_agency/src/plan.rs) implements D4.9's entry
(`Query::plan`) up to its last step: D4.1's validation and the premise-1
frontier check, then D4.8's traversal over D4.2's labels and canonical
successors, with no reduction, where D4.9 specifies D4.11. Its results are
`Ok(Some(route))`, `Ok(None)`, and `Abort` for Exhausted and Error, with no
route kept after exhaustion. `Weights` takes C-D3.8's arguments, and
costs are `u64` sums with `checked_add`, so an overflow is an error. The shared
[performer](../../../musce_action/src/perform.rs) checks liveness, gates, and guards
at execution; those checks do not establish planning applicability in advance.
