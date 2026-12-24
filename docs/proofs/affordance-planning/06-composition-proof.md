# 6. Composition proof (Layer 0)

> Status: reviewed and approved (register step 7), with T6.1's `Route` case
> written for guided search, and T6.1(2) revised for D5.3's rebased witness,
> pending review. The travel corollary is pending review. The
> [Lean coverage map](lean-coverage.md) identifies the machine-checked
> parts and the search premises. Production correspondence remains open.

## T6.1 Combined correctness of reference plan-and-execute (C1)

**Theorem.** Assume D6.1. Let a validated query `Q` yield
`Optimal(route, exact_cost)` from D4.6's complete traversal, or
`Route(route, exact_cost)` from D4.9's (T4.7), and let the
reference validator execute that route. If the execution reports
`ObservedSuccess`, then:

1. the goal is true in the terminal read's observation under `Q`'s fixed
   bindings and recomputed live witnesses, by D4.3's evaluation rule;
2. the executed labels, with the D5.3 witness nodes and supporting successors,
   form a successful rebased route in `Q`'s scope of cost equal to
   `exact_cost`: each step is an edge of the modeled graph from its witness,
   and the goal holds at the terminal read's node (T5.2(3); for an empty route,
   the root rebased onto the read alone satisfies the goal). When nothing
   commits between planning and the terminal check, it is a modeled
   successful route from the root, the re-anchored route of T5.2(3);
3. every committed step passed a support test over `Post_Q`, and no `Refused`,
   `Blocked`, `Error`, or `Mismatch` step produced a success claim: the
   reported outcome kind and its witnesses are exactly D5.6's.

**Limits (part of the claim).** The claim ranges over the read facts of the
emitted terminal observation and the modeled route: nothing about unobserved
slots, other actors' views, persistence across a restart, future behavior, or
gauge values (Extension 1) follows. "Actual success" is exactly
`ObservedSuccess` as defined; no conclusion strengthens modeled success into a
claim about handler semantics beyond what the committed reads witness. The
result is conditional on D6.1; with open premises it licenses no production
guarantee.

**Proof.** Case `route = []`: execution is D5.3's empty-route rule;
`ObservedSuccess` is emitted exactly when the goal evaluation on the read `O`
is true, giving (1); the empty label sequence with the root rebased onto `O`
satisfies the route's edge conditions vacuously, its goal clause is the
terminal rule just used, and its cost is the 0 that the empty result reports,
giving (2); (3) is vacuous and outcome distinctness is T5.3.

Case of length `n >= 1`: by D5.6 and D5.3, `ObservedSuccess` is emitted only
after every step 0 through `n - 1` committed and found a supporter, and the
terminal goal evaluated true in the terminal read under the query's fixed
bindings and recomputed live witnesses. That is (1) directly. Each step's
support chose a successor `y_i` in `Post_Q(r_i, a_i)`, with `r_0` the search
root rerooted at the first read and `r_(i+1)` the rebase of `y_i` onto step
`i+1`'s read, so T5.2(3) applies: each step is an edge from its witness, and
the goal holds at the terminal read's node. The labels lie in `Q`'s scope,
because the rerooted query has `Q`'s scope. The cost uses D4.3's prefix
weights, which read the fixed query context, the label prefix, and the action;
rebasing keeps the prefix, so the rebased route and the annotated route have
equal costs, and T4.4 for `Optimal`, or T4.7(1) for `Route`, makes the
annotated route's cost the reported `exact_cost`. When nothing commits between
planning and the terminal check, T5.2(3) makes the rebased route a route from
the root. That is (2). (3): T5.3 shows the support verdict
requires all three D5.3 conditions and separates the five outcome kinds at
their emit sites, while D5.6 admits `ObservedSuccess` only through the terminal
rule used above; no refusal, block, error, or mismatch site emits it.

The limits hold by inspection of what each citation reads: T4.4 and T4.7
quantify over the query scope's modeled routes; T5.2 and T5.3 read only each
step's read, the committed observations, stores, witness nodes, and fixed query
data; D5.6's payload is
the terminal observation and the goal evaluation. No premise of D6.1 and no
step of the chain reads an unobserved slot, and the model has no gauge
vocabulary, so no conclusion can speak of one. ∎

**Why this is a composition, not a strengthening.** T4.4 and T4.7 end at "a
modeled route exists"; T5.2 ends at "this execution witnesses a modeled route"; T6.1
chains them under D6.1 and adds no premise beyond the five listed. Each named
premise's owner and open status appear in D6.1 and the correspondence map, so
the theorem's reach is exactly the sections' reach.

## T6.1 Travel corollary

Assume D6.1 for an accepted D4.13 route. Take the prefix executed through
the first successful goal check, possibly empty, and the execution query
`E` of [Section 5](05-execution.md#travel-execution). If the reference
validator reports observed success for this prefix, the goal holds over
terminal perception. The committed steps form a supported rebased route
in `E` at the exact cost of that prefix. Only a complete execution inherits
the whole reported cost.

**Proof.** T4.9 and T4.10 give the expanded labels for one accepted rung.
Cutting the trace preserves the bound of `H` levels with at most `R + 1`
actions each. Summing gives the action bound `H * (R + 1)`, including when
`H = 0`. The expanded scope includes every producer index. Changing guard
masks to live, setting the terminal goal mask and replacing the initial
read leave structural admission, input choices, label scope and weights
unchanged. The guard list still has one mask per guard.

Apply `c1_route` to `E` and the executed labels. Its premises require their
scope, length and cost, so no goal at the planned endpoint is assumed.
The terminal mask intersects the terminal live set with current perception.
The chain checks each action under live guards, retaining only commits with
a supporting successor. The prefix cost is unchanged because the weight
function and each preceding label are unchanged. This is
[`c1_travel`](../../../proofs/L0/Travel.lean). It gives no success claim
for an abandoned suffix, a later replan or the original belief root. ∎

## Evidence

Run `python3 docs/proofs/affordance-planning/checks/composition.py`. A bounded
model (four identities; one Create action that declares component `C` and a
relation-presence constraint on the new identity for an acyclic relation `H`,
so its three `Post_Q` successors share one result tuple and differ only on the
`H` target chosen in `U` (C-D2.4), enumeration order fixing the route
annotation; one SetRelation action guarded by `Relation(n, H, IsNot(g))`; goal
`Exists x. C(x) and Relation(x, H, IsNot(g)) and R(x) == e1` over the live
witnesses; reference search over that model) checks:
the reference validator's 3 world runs report `ObservedSuccess` exactly on the
2 runs whose real terminal goal holds and `Blocked` on the 1 run whose
committed target falsifies the next guard; a lax pipeline combining three
bypasses (stale dispatch from the accepted node, tuple-only support, terminal
goal evaluated on the model node) reports `ObservedSuccess` on the 1
false-guard world where the reference blocks, and with the terminal rule
restored to fresh evaluation that run becomes `Mismatch` while the
true-guard worlds still succeed: on this run either fresh clause alone,
dispatch or the terminal rule, rejects the unsafe run; the
annotation-chain-trusting validator loses the reference success on the 1 world
where the commit re-anchors to a different `Post_Q` successor (a completeness
violation that witness re-anchoring avoids); a commit that attaches an
undeclared component to the new identity matches no `Post_Q` successor, so the
reference reports `Mismatch` while tuple-only support accepts the commit; an
empty route executes to
`ObservedSuccess` with no dispatch while a mutant requiring a commit diverges;
handler refusal yields `Refused` and a failed create `Error` with an unextended
store, neither a success. Another actor's commit (component `D` on `e0`)
before step 0 or step 1: the reference rebases its witness onto the read and
reports `ObservedSuccess` on both runs, while a validator carrying the previous
successor reports `Mismatch` on both; on every run with no such commit the two
agree. A commit that falsifies the goal before the terminal read yields
`Mismatch`, not success. These finite runs demonstrate the chain and its two
opposite mutant boundaries; they do not replace T6.1.

## Production correspondence

C1's premises 2 to 4 are open in production: the planner is not D4.6's
traversal, no check verifies O1's read coherence end to end, and the driver's
commit interval discipline is unaudited. Premise 5's support test is the
driver's: it rebases its witness onto the live world at each dispatch, as D5.3
does. T6.1 therefore certifies the specification's composition, and
[implementation correspondence](implementation-correspondence.md) is the audit
of what production would need to conform. This satisfies completion criterion
6 of the [README](README.md) as a coverage map, not as a conformance result.
