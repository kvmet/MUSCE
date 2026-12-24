# 5. Execution proof (Layer 0)

> Status: reviewed and approved (register step 6), under the stated
> assumptions. See [Lean coverage](lean-coverage.md) for the checked results.
> O1 (coherent, stable reads
> during evaluation) and D5.2's single-writer commit interval (no other commit
> lands between dispatch, the handler, and the post-commit read) are assumptions
> with named owners. T5.2 and T5.3 are revised for D5.3's rebased witness and
> `Stale`, pending review.

Fix `Q`, a route, and an execution as in Section 5. For travel, `Q` is the
[execution query](05-execution.md#travel-execution). T5.1 compares dispatch
and modeled applicability with the same live guard domain. A planning rung
may have used fewer witnesses. Write `Dec(j, O, F, Bnd, V,
r)` for any continuation decision taken at step `j` by D5.1 through D5.3: the
dispatch verdict (under the current authority context `V`), the support
verdict (against the current witness node `r`, whose `Post_Q` candidates
the test quantifies over), and the terminal goal verdict.

## T5.1 Dispatch agreement

**Theorem.** Suppose the actual `(O, F, Bnd)` agrees with a modeled node
`x = (O.model, F.model, Bnd.model, p)` on every read, the frontier, and every
store lookup that occurrence `|p|` resolves (equal values for present keys and
equal absence otherwise), and the current authority context equals the
query's fixed context `auth` (C-D1.7). Then D5.1 dispatch of occurrence `|p|` returns
`Dispatchable` exactly when D4.2 applicability holds at `x` for that label; it
returns `Blocked` or a store/evaluation `Error` exactly when the D4.2 decision
fails on a named condition or cannot complete.

**Proof.** Both decisions evaluate the same finite objects. Item 1 is lookup in
equal stores, so the verdicts coincide. Items 2 to 4 evaluate the D4.2
applicability atoms (liveness of actor and inputs, and each guard under C-D1.3
reads): equal observations make each atom's truth identical by C-D1.3's
functionality (each read has one value per state), and C-D1.5 determines formula
truth from the atoms over the recomputed live domain, which is identical for
equal live sets. Item 5 compares the same resolved `Action` identity
against the same finite exclusion set by C-D3.8 Entity equality. Evaluation
failure depends only on the formula, context, and reads, which are equal.
Evaluation order fixes which failure is reported first. Therefore dispatch
returns `Dispatchable` exactly when D4.2 applicability holds, and otherwise
reports `Blocked` with a failing item, a store error, or an evaluation error,
matching a D4.2 decision that fails or cannot complete. ∎

## T5.2 Continuation soundness

**Theorem.** Let a validated execution commit steps `0` through `j`, each
`Supported` (D5.3), with witness nodes `r_0, ..., r_j` and supporting
successors `y_0, ..., y_j`, where `y_i` is the chosen successor in
`Post_Q(r_i, a_i)` and `r_{i+1}` is `y_i` rebased onto step `i+1`'s read
(D5.3), and actual store `Bnd`. Then:

1. `Bnd(i, p) = y_i.Bnd(i, p)` for every `i <= j` and every declared result
   `p` of occurrence `i`, where `y_i.Bnd` is the store component of `y_i`.
2. Occurrence `j+1` (if any) is `Dispatchable` under D5.1, given T5.1's
   authority premise, exactly when the D4.2 applicability of label `a(j+1)`
   holds at the witness node `r_{j+1}`, whose reads, frontier, and resolved
   store keys the actual read and `Bnd` equal.
3. If the whole route executes with every step `Supported` and the terminal goal
   is true in the terminal read, the label sequence `a0, ..., a(n-1)` with the
   supporting successors is a successful rebased route: each `(r_i, a_i, y_i)`
   is an edge of the modeled graph (D4.2), and the goal holds at the node of
   the terminal read, `y_(n-1)` rebased onto it. When nothing commits between
   steps, each `r_{i+1}` is `y_i`, `r_0` is `x0`, and this is a successful route
   in the sense of D4.3: the re-anchored route, which may differ from the
   annotated one in its successors.

**Proof.** (1) By induction on `i`. At `i = 0`: `y_0` lies in
`Post_Q(r_0, a_0)`, and its store extends `r_0`'s store, the empty root store
(D4.2), by occurrence `0`'s result bindings only; condition 1 of D5.3 makes the
actual tuple equal those bindings and D5.2's extension adds exactly those keys.
Suppose keys below `i` agree with `y_(i-1)`'s store. Rebasing keeps the store,
so `r_i`'s store is `y_(i-1)`'s; `y_i`'s store extends it by occurrence `i`'s
result bindings only; condition 1 of D5.3 makes the actual `beta` equal those
new bindings, and D5.2 extension adds exactly those keys. Earlier keys agree by
the induction hypothesis. The successors' stores therefore match the actual
store step by step; this uses each successor's own store, not the annotation
chain's.

(2) `r_{j+1}` is step `j+1`'s read as a node, so its observation and frontier
are the read's by construction, and its store is `y_j`'s, which by (1) holds the
keys occurrence `j+1` resolves with the actual values. D5.1's dispatch decision
reads exactly these plus the current authority context; under T5.1's authority
premise, T5.1 transfers the verdict.

(3) Each `y_i` lies in `Post_Q(r_i, a_i)` by D5.3, so `(r_i, a_i, y_i)` is an
edge of the modeled graph and `a_i` was applicable at `r_i` (D4.2); the route
has `n <= H` steps because it was returned within the horizon. The terminal
goal is true in the terminal read, which is the observation of its node. The
step weights read the fixed context, the prefix, and the action (D4.3), and
rebasing keeps the prefix, so the rebased route's cost is the label sequence's
cost, the same as the annotated route's. When nothing commits between steps,
every read is the last commit's state, which support makes equal to `y_i`'s, so
rebasing returns `y_i`, and step 0's read is `x0`'s state: the rebased route is
a route from `x0`. No step of the argument reads anything beyond the reads the
execution actually took, so modeled success here carries no claim about
unobserved slots. The annotated route is not needed as an object of the claim;
it was only where the labels and the root came from. ∎

## T5.3 No silent continuation

**Theorem.** For any step attempt, the validator emits a supported-continuation
verdict only when some `x'` in `Post_Q(r_j, a_j)` satisfies all three D5.3
conditions. A store error, refusal, block, stale step, partial commit, or
mismatch never produces one, and the six outcome kinds of D5.6 remain pairwise
distinct at every step.

**Proof.** The D5.3 test is existential over `Post_Q` with all three conditions
conjoined; dropping any conjunct is not a validator decision, so the first claim
is definitional. For distinctness, examine the emit sites. `Blocked` is emitted
at D5.1 before any handler runs, so no world change and no store key exist for
the step. `Refused` is emitted when the handler refuses without commitment, also
with no store key; it differs from `Blocked` in that a handler ran. `Stale` is
emitted after dispatch passes and before any handler runs, when the witness
has no successor under the label; it differs from `Blocked` in its witness, an
empty `Post_Q` rather than a failing dispatch condition.
`Error` is emitted for a wrong arity, a commit failure, or a `Missing` store
lookup, all before publication, so by the store-published-last rule (D5.2) such
an occurrence has no key and a dependent step reports the store error rather
than resolving a value (D5.1 item 1); a post-publication `Error` stops
execution, so it has no dependent step. `Mismatch` is emitted when the support
test found no `x'` for a `Committed` step, or at a terminal check (including the
empty route) when the goal is false; its witness is a failed support test or a
false terminal evaluation, so it requires a taken observation and cannot
coincide with `Refused`, `Blocked`, `Stale`, or `Error`. Modeled `NoRoute`
and search `Exhausted` are answers of D4.4, emitted before execution by a
procedure that never dispatches; D5.6 emits nothing during search. Each pair is
separated by a required witness (a dispatch condition, an empty `Post_Q`, a
refusal reason, a diagnostic, a failed support test, a search scope, a budget
stop), so no pair collapses. ∎

## T5.4 Observation sufficiency and the reduction criterion

**Theorem.**

1. For every step `j` and every continuation decision `Dec(j, O, F, Bnd, V, r)`,
   if two executions reach step `j` with equal full observations, frontiers,
   stores, authority contexts, and witness nodes under the same query, their
   decisions coincide.
2. In the bounded model of Evidence, for each coordinate that admits two legal
   model states differing only there (the check enumerates five: liveness of
   either identity, the ordinary flag at either identity, the relation target),
   there exist a query and a reachable single-candidate support step (one
   distinct successor as a set) whose support verdict
   flips between the pair, with identical stores, witness nodes, and query
   data. Coordinates that legality or derivation fixes admit no such pair:
   `L(M)` is always false, since C-D3.4 requires live `< F <= M`, and presence
   and locus are derived reads (C-D1.3), so retaining the primitives can rebuild
   an omitted derived or implied slot. No minimality claim is made for any
   retained set; the invariance condition of D5.4 decides each reduction.
3. Therefore full agreement is a sufficient observation for O2, and a reduced
   validator is sound exactly under D5.4's invariance condition over the
   decisions it keeps. The flipping pairs show observation slots are not
   interchangeable; legality coupling (a nonlive subject has no component or
   target) and derivation can make a particular slot redundant for one
   decision, and that redundancy is exactly what the invariance condition
   requires be proved, slot by slot.

**Proof.** (1) By the D5.1 and D5.3 definitions, a decision is built from: store
lookups (equal stores), liveness and atom truth for guards and support
(C-D1.3: each read is a function of the observation; equal observations give
equal atom values, and C-D1.5 with the recomputed live domain gives equal
formula truth), gate truth (equal context `V`, C-D1.7), the support candidate
set (equal witness node `r` and action), exclusion comparison (a fixed finite set and equal
resolved identities, C-D3.8), tuple equality (equal stores), frontier equality,
and the terminal goal (equal observation and store plus the same recomputation
rule). Every constituent depends on the stated inputs alone.

(2) Fix a query whose remaining step is dispatch with no guards, whose support
candidate is one node `m` with observation `m.O` and frontier `F.m`, and whose
terminal test is out of scope. The Lean fixture takes an effect-free label at
frontier `F = M`: below `M` each `F'` in `{F, ..., M}` is a separate successor
(C-D3.5). `F = M` is a property of that fixture, not a requirement for every
singleton successor construction. Take a coordinate with two legal model states
`o1`, `o2` differing only there, as the check enumerates. Let `m.O = o1`; both
states are legal, agree elsewhere, and carry the same frontier `F.m`, so
condition 3 of D5.3 holds in both. No support candidate other than `m` exists,
and `m.O` equals `o1` and differs from `o2`, so support holds at `o1` and fails
at `o2` by condition 2. ∎

## Evidence

Run `python3 docs/proofs/affordance-planning/checks/execution.py`. Bounded
models (one commit step, component values over one subject; read-set states over
two entities, one relation with target `None | e1 | e2`, one ordinary flag
read at each entity, 19
C-D1.3-legal states) check: (a) all 6 commits of two successors that share a
result tuple and disagree on one component read: the D5.3 validator always names
the observation-agreeing successor, and the tuple-only mutant errs on 3; (b) all
8 pre-commit/post-commit pairs under a component guard: 4 pairs flip the dispatch
verdict (2 stale-accepts, 2 stale-rejects), so stale observations fail in both
directions; (c) T5.4(2) support fixtures: for each of the 5 read slots, a legal
pair agreeing everywhere else whose equality-to-candidate support verdicts
differ, and T5.4(1)-style invariance for one dispatch decision over all 32
retained-slot sets: exactly the sets containing its decision-essential slots
(liveness of the dispatch subject, the guard component, the relation read) are
invariant, 28 flipping pairs witness the rest. Check (c) models one dispatch
decision, not the whole `Dec` family; the model holds the authority context and
witness node fixed and omits derived reads (locus, presence), which are
functions of the primitive slots (C-D1.3). One mutant (tuple-only support) is
detected. These finite checks support the arguments over the shown
domains; they do not replace T5.1 through T5.4 or establish production
correspondence.

## Production obligations

The [implementation correspondence](implementation-correspondence.md) records
production's conformance to D5.1 through D5.6 row by row. These are coverage
facts for the Section 6 audit, not results of this section.
