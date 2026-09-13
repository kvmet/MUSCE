# 4. Bounded planning

> Status: specification reviewed under stated assumptions. Production
> correspondence remains open.

This section searches the nominal model from Sections 1 through 3. Its objective
is a route with at least one modeled successful sequence of outcomes. Execution
must observe actual outcomes before relying on its continuation, as Section 5
will specify.

## D4.1 Query and validation

A query fixes the registry, actor, goal and its binding context, initial
observation and allocator frontier, D3.3 input domains and formula witness masks,
finite resolved exclusions, authority context, D3.8 weight function, and a
nonnegative integer horizon `H`. Its declared resolution policy selects a subset
of {Deterministic, Contested}. Opaque is execution-only. Within that
policy every registered schema participates, including actions with no direct
goal effect. No probability or failure branch is needed for this nominal search.

Before evaluating goal truth, validate the entire goal and context, participating
schemas, supplied values, exclusions, domain descriptors, horizon, and policy.
Check sorts and Symbol membership even in unused supplied values. Exclusions
name valid typed GroundActions but need not have currently live Entity inputs.
Likewise, nonlive Known Entity values are permitted. Satisfiability and liveness
are not structural validation conditions. Validated registry certificates may be
reused only for the same registry. Callback stability and termination are
conformance assumptions, not properties inferred by syntax validation.

Use a coherent fixed observation satisfying D1.3 and a safe frontier satisfying
D3.4. Reads may be lazy against that fixed snapshot; unread gauges are not assumed
absent. Query preparation and validation share D4.5's meter. If validation cannot
finish, report exhaustion; if it detects an error, report that error. Neither
case permits a truth-dependent answer from the partially validated query.

## D4.2 Search nodes and edges

A node is `x = (O, F, Bnd, p)`: represented observation, allocator frontier,
modeled result store, and labeled planned prefix. The root has the initial
observation and frontier, empty result store, and empty prefix. Fixed query
bindings are distinct from future occurrence results. Preserve D3.6's complete
identity and gauge information and D3.7's Text classes.

At `x`, an action label `a` has the next occurrence identifier `|p|` and typed
input arguments from D3.3. It is applicable exactly when its resolved actor and
Entity inputs are live, its gate permits the fixed authority context, all guards
hold in `O` with their selected witness domains, and its resolved GroundAction
identity is not excluded. Modeled Text equality supplies exclusion comparison.
Each guard has its own locals. Evaluation failure is an error, not falsehood.

For applicable `a`, `Post_Q(x,a)` consists of every D3.9 accepted successor,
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
               | NoRoute
               | Exhausted
               | Error(diagnostic)
```

Optimal includes the planned labels and a witnessing sequence of modeled results
and successor states. These annotations justify the route; anonymous classes are
never concrete execution inputs. NoRoute means no successful nominal route in
this query's domains and horizon. It makes no claim about a larger horizon.

Exhausted means the allowed work ended before this procedure established either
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

## Source correspondence

The current [planner](../../../musce_agency/src/planner.rs) uses backward regression,
an effect index, concrete Step values, and condition-vector dominance. It does
not enumerate D4.2's edges. It lacks whole-query validation and authority context,
converts some evaluation errors to false, and reports depth/work cutoffs through
logging while returning `Option<Plan>`. It can return an incumbent after a cutoff.

[CostModel](../../../musce_agency/src/lib.rs) accepts a concrete GroundAction;
the planner accumulates its `u32` weights with saturation. Production must supply
D3.8's planned-argument interface and D4.5's exact arithmetic. The shared
[performer](../../../musce_action/src/perform.rs) checks liveness, gates, and guards
at execution; those checks do not establish planning applicability in advance.
