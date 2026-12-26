# X1 Section 2. Action goals and bounded planning

> Status: Reviewed on paper, in Lean and in Rust through X1-T2.4, including guard binding and E2 prefix cuts.
> The post-action frontier check and its transport premise await review.

Use the [predictions](x1-02-transitions.md) over [X1 state](x1-01-state-and-evaluation.md).
The reference objective remains a cheapest modeled route within the horizon.
Guided search returns a witnessed route at its predicted cost.

## X1-D2.5 Queries, edges and goals

Use [D4.1 and D4.2](04-bounded-planning.md) with X1-D2.1 through X1-D2.4.
Replace C-D3.8 pricing with X1-D2.6. [X1-D2.8](x1-02-continuation.md) adds
conditional rules alongside exact exclusions. X1-T2.5 proves the search
properties for the extended case.
Use the exact node `(X,F,Bnd,p)` with all fixed inputs. Keep the horizon
in action occurrences. Validate the whole query before testing any goal.
Select one goal form.

- A state goal tests the original formula under its bindings and current
  witness domain at the node. The empty route may succeed.
- `Perform(schema, supplied, constraint)` requires a matching final edge.
  Validate the partial input tuple and a formula in guard scope with its
  own locals and witness policy. Match the schema and supplied values on
  the resolved action. Evaluate the constraint on the **predecessor** with
  the same resolved inputs as the guards. Require an accepted successor.
  The empty route always fails. Mark the child with the result of this
  edge test or retain the trace to recover it.

Use C-D3.3 Known sets and earlier references to active predicted roles.
Check liveness, authority, exact exclusions, guards and conditional rules
in the order specified by X1-D2.8.
A specific Entity input must match its supplied ID. A reference resolving
to that ID can match. Supplying an ID does not widen the input domain.
An open input can select any eligible value that meets the constraint.
`Distinct(item, favourite)` can constrain a requested drop without changing
the schema or restricting earlier steps. Resolve Carl once when constructing
a specific request. A different Carl requires a new request.

Keep ordinary search labels Entity-only. For a requested terminal action
with Text or Symbol inputs, require the caller to supply every such input
with the correct type. Attach these fixed values to the label and concrete
action, including for gates and exclusion equality. Generate this variant
only for the matching terminal edge. No formula reads the payload, no
search generates strings and all result roles remain Entity. Other
admission rules still apply. A valid but policy-excluded action contributes
no edge. A matching `Perform(smoke())` step can leave the state unchanged.
[Section 3](x1-03-execution.md) defines completion on an actual attempt.

## X1-D2.6 Costs and plan identity

For each accepted successor the app supplies a deterministic, terminating
natural-number weight `w(snapshot, prefix, label, before, after)`. The
snapshot stays fixed. The label retains Known values and producer references.
The two modeled nodes expose observations, frontiers and bindings.
Sum exactly along that trace. The reference minimum ranges over all
successful traces through the horizon. In D4.6 use X1 goals and edges
and call the weight function **inside** the successor loop. The same
heal can cost more reaching Sound than Hurt.

A plan key is the sequence of planned labels, including arguments as written
and any payload. Preserve order and provenance. Omit modeled outcomes, fresh
identities behind references, states and costs. Count each successful key
once, including the first. Every completed witness competes on price even
when its key has already counted. Keep the first witness on a tie.
Never merge search nodes by plan key.

## X1-D2.7 Guided procedure

Use finite nonnegative search and improvement budgets chosen by the app
per actor, a shared engine work limit and an optional positive integer
`max_plans` per request. Use D4.5's charges and checked arithmetic, including
validation, enumeration, dependency reads, queue operations, key comparisons,
counting, estimating and pricing. Charge before work. Both phases consume
the engine allowance. A failed charge does no work. This bounds operations,
not time spent inside callbacks.

Order the frontier by `(cost + steps_remaining * default_step_cost, serial)`.
The app supplies the nonnegative integer default. Use a terminating,
deterministic natural-number estimate, with zero allowed everywhere.
Use an increasing filing serial and fixed enumeration order for ties.
The estimate decides order only. There is no dead-end or label filter here.

```text
start the search meter with no best and an empty seen set
validate the query and file the root trace at cost zero
while the frontier is nonempty:
    if best exists and every frontier cost >= best.cost: return (best, bound)
    pop the least ranked trace t
    if t meets the goal:
        prepare the cheaper of best and t, keeping best on ties
        if capped, prepare insertion of t's key in seen
        publish both updates together
        on first publication replace the search meter by the improvement meter
        if the cap is reached: return (best, cap)
        if configured improvement budget is zero: return (best, improvement)
        continue
    if length(t) == H: continue
    for each applicable label and each predicted successor:
        price that edge and file the extended trace at its exact summed cost
return (best if present else NoRoute, empty)
```

A plan counts at publication. Report the reason for stopping alongside
the result. On a failed charge return the last published route or
`Exhausted` if none. Identify the exhausted allowance as engine, search
or improvement, testing the engine first. An encountered error always
returns `Error` with its diagnostic, even during improvement.
Discard unused search work at the switch. `max_plans = 1` returns the
first plan. Omit the seen set for uncapped search.

## X1-T2.3 Search guarantees

**Claim.** Under X1-T2.1, successful callbacks, exact arithmetic and full
validation, every returned route satisfies the goal within the horizon at
its stated predicted cost. It is cheapest among published witnesses.
With sufficient work, search terminates and returns NoRoute exactly when
no such route exists. With no cap and enough work for both phases it
attains the reference minimum. A limited run promises no global minimum.

**Proof.** C-D3.3 enumerates finite inputs. A fixed payload gives one
choice. X1-T1.2 checks applicability and the extra constraint on the same
assignment of inputs. X1-T2.1 supplies exactly the successors. Thus the
root and each extension have a witnessing trace, and X1-D2.6 adds exactly
its last edge cost. Testing the incoming edge distinguishes two traces
ending at the same observation after different actions. Publication
retains the least cost by induction and inserts exactly the successful
key, so a second witness can improve the price without advancing the cap.
A cutoff cannot expose an unfinished update.

Finite branching and finite depth give a finite tree. Each trace enters
the queue once per enumeration path and is popped at most once. Each
operation terminates. Truncating at the first goal preserves existence
and cannot increase cost. Each retained edge keeps both endpoints and
its prefix, hence its weight. All discarded weights are nonnegative.
At each loop head every unexplored first-goal trace extends a queued
prefix. Expanding a prefix replaces it by all children unless the horizon
ends it. Thus an empty queue without a witness proves absence. A cap or
improvement stop requires a witness. When every queued **accumulated**
cost is at least the best cost, no continuation can improve it. This
proves completeness and the unrestricted minimum. A rank of 101 can
hide a cost-1 prefix with a free finish. The rank cannot justify that stop.
Each charge consumes the active phase and engine allowances together,
so the work cannot exceed either the phase sum or the engine limit.

## X1-T2.4 Canonical allocation is conditional

**Claim.** [C-T3.6](03-representation-proof.md#c-t36-allocation-canonicalization)
extends to successful X1 traces under the following premises. It preserves
plan keys and predicted costs. It need not preserve order or work to cutoff.

1. Retain both core premises. Include identities named by requests,
   providers, result filters, templates, fixed data, readers, exclusions
   and callback context in the initial frontier check. Keep payloads fixed.
2. Under the core permutations and frontier compaction, renaming must
   preserve membership after the frontier cutoff and both result filters.
   Template expansion, fixed fields, membership and readers commute with renaming.
   Transport Entity fields as identities. Keep gauge and value IDs fixed.
3. The weight on corresponding modeled pairs is invariant under that
   transport and frontier change, with the snapshot held fixed.

**Proof.** Use C-T3.6's single permutation of the complete trace. It maps
all births to the successive canonical slots in Create order. Earlier
ordinary results move with their later uses. The initial node is fixed.
At each step the certificate follows by the same capacity argument.
Active role keys and labels stay fixed. Premise 2 preserves domain membership
and the truth of both result filters. C-T2.1 through C-T2.3 commute
with transport because normalized assignments and every repair use
identity equality and the transported graph. Fixed values move by premise
2. Optional opaque choices satisfy identical clauses at the transported
subjects. Induction over the dependency graph gives X1-T1.3's reading
premise. Hence guards, state goals, action constraints and final clauses
agree. The gate premise and fixed exclusions preserve applicability.
Premise 3 preserves every summand. Conversely a canonical trace is already
an exact trace. The two searches therefore admit the same successful
keys and costs. This does not license arbitrary prefix renaming.

With frontier 2, a temporary allocation can put a new sword at 3.
Canonicalization moves it to 2. ID parity can change a reader's answer.
Frontier advance can change a price even with constant readings.
Enumerating every advance is impractical at 64 bits. Production needs
these premises or a separately proved reduction.

## Lean coverage

[Query](../../../proofs/Planning/Query.lean) and [Goals](../../../proofs/Planning/Goals.lean)
check the query over a registered vocabulary. Exact exclusions retain the actor,
resolved arguments and payload. Registration certifies native kinds,
prediction scope, disjoint parameters, declaration filters and template
assignments.
Query validation checks request filters against the same active roles.
`resolves` covers Known inputs and active references. `allowed_iff`,
`reached_iff` and `request_iff` connect guards and both goal forms to X1-T1.2.
[GuardBinding](../../../proofs/Planning/GuardBinding.lean) uses leading gauge-free guards.
Each satisfying witness agrees with locals fixed by relation or locus reads.
Binding filters Known inputs by forward reads and keeps all references.
[Prefix](../../../proofs/Planning/Prefix.lean) checks structural conditions in the
same guards when all terms first resolve, including references. Every completion
agrees on these terms. A failed check rules out all completions (`Prefix.e2`).
For validated queries, `GuardBinding.applicable_eq` and `Prefix.applicable_eq` preserve
ordered labels and actions with duplicates, first under binding alone and then
with both filters. Neither proof compares charges or errors.
[Edges](../../../proofs/Planning/Edges.lean) uses X1-T2.1 with the supplied
finite domains. [Frontier](../../../proofs/Planning/Frontier.lean) restricts each
ordinary domain before taking products. Work counts every raw provider pull.
Each point retains evidence of coherence and a safe frontier.
After query validation, provider bounds apply only to admitted actions
at such points. `pinTable_iff` justifies a single pin lookup per applicable
action from the registered schema.
`edges_exact` compares observable states. The incoming bit
records the predecessor test. Only the planned labels enter the plan key.

[Routes](../../../proofs/Planning/Routes.lean) defines success and the
reference minimum. [Agreement](../../../proofs/Planning/Agreement.lean)
uses the X1-T2.2 embedding, the original state goal and prefix prices.
`price_iff` preserves every attainable price. `existence_iff` and
`minimum_iff` compare the two objectives under that embedding.

[Guided](../../../proofs/Planning/Guided.lean) orders queued traces by
stable rank, with new entries after existing ties. The termination measure
counts remaining subtrees. [Coverage](../../../proofs/Planning/Coverage.lean)
proves that every successful trace either extends a queued prefix or costs
at least the published best. Only accumulated costs justify the bound.

`validation` returns the result and the work through the first failure.
`invalid_detected` proves that paying for those checks without a fault
returns the validation error, independent of later faults.
[Work](../../../proofs/Planning/Work.lean) counts dependency reads,
witness attempts, candidates, Create scans, bindings, native repairs,
fixed field reads and gauge choices. The meter charges one search for
each birth's template before reusing the result for subsequent reads.
`opaqueChecks_exact` relates the charged tests for each attempted value
to the joint clause test. Rejection stops the checks for that value.
[Meter](../../../proofs/Planning/Meter.lean) interprets the
operation sequence one charge at a time. A diagnostic is indexed by the
charged operation and its position. `run_cap` bounds distinct published
keys and proves that reaching the cap stops the run at a new key.
`first_plan` gives the singleton publication history and route at cap one.
[Guarantees](../../../proofs/Planning/Guarantees.lean) separates
the two phases at the first publication. `Enough` checks each phase's
actual demand and their combined demand on the engine.
For a solvable query, `Complete.found` supplies a successful route and
stop reason. With no cap and positive improvement work the returned
cost attains the minimum under `Enough`.

[Planner](../../../proofs/Planning/Planner.lean) instantiates `x1_t2_3`
with the X1 enumerator. The premises include a coherent snapshot, a safe
frontier, registered predictions, bounded providers and conforming readers.
The procedure models exact natural arithmetic and charged operations.
Rust data structures, callback internals and runtime costs remain outside
the proof. [PlannerTests](../../../proofs/Planning/PlannerTests.lean)
checks actor exclusions, invalid filters, validation work, repeated gauge
clauses, payloads, goal forms, ties, duplicate keys, publication cutoffs,
simultaneous exhaustion and errors during improvement.

[Transport](../../../proofs/Planning/Transport.lean) proves that the
template seed, native repairs, fixed fields, opaque choices and derived
readings move together. `Laws` states the fixed-name and callback premises
for each permitted permutation. The reader premise compares one reader
given corresponding dependency answers. `reads` derives equality at all
ranks. `allow`, `request` and `filters` transport the actual formulas.
The app supplies the action on typed fixed fields and the behavior of
callbacks. For every eligible candidate on a certified step, `provider`
requires the renamed value in the corresponding domain below the compacted
frontier. Raw stream membership alone can fail this test when the exact
allocation included temporary IDs.

[Canonical](../../../proofs/Planning/Canonical.lean) uses the X1 edge
relation and the same observable points as X1-T2.3. `collect` gathers
distinct births over the entire route. `compact_edge` uses the chosen
permutation and a compacted frontier. `Stable` compares individual edge
prices. `x1_t2_4` proves equivalence of successful traces at each fixed
label sequence and cost. The theorem concerns the semantic graph.
It does not compare ranks, work or cutoff answers.

## Evidence and limits

Run `python3 docs/proofs/affordance-planning/checks/x1_transitions.py` and
`python3 docs/proofs/affordance-planning/checks/x1_planning.py` from the root.
The [transition](checks/x1_transitions.py) and [search](checks/x1_planning.py)
checks passed on these domains.

- 7,020 single-slot cases use up to three effects on Health or Colour.
  800 paired cases check aliases, thresholds and comparisons.
- 432 cases combine two subjects, one native relation and optional Health.
  1,152 inventory cases check two packs, two items and joint Load promises.
  Fixtures cover templates, fixed edits, backlash, open and exhaustive
  outcomes, broken guarantees and references to absent roles.
- 12,288 searches cover all two-state, two-label graphs, two goal forms,
  horizons 0 through 3, two default prices and three cap settings. Compare
  witnesses with exhaustive paths and uncapped costs with the minimum.
  Fixtures exercise payloads, provenance, cutoffs on a coarse test meter,
  duplicate keys, improvement errors and 79 cases of transported bindings.

The [Rust X1 query](../../../musce_agency/src/plan/x1.rs) uses canonical
allocation. [Planner tests](../../../musce_agency/src/plan/tests/x1.rs)
exercise both goals, payloads, templates, ordinary references, per-successor
costs, cutoff boundaries and errors. App callbacks still owe the transport
premises. [E1 and travel](../../tech-debt.md#x1-dead-ends-e1) need separate X1 proofs.
