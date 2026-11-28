# 2. Transition proof (Layer 0)

> Status: rewritten to the Entity-only core; review status is in the
> [rework register](rework-register.md). Section 3 supplies
> complete successor enumeration; production correspondence remains open.
> The gauge theorems (pre-rewrite T2.4 and T2.5) are Extension 1 obligations.

These results concern [Nominal](02-transitions.md), using the
[native construction](02-native-closure.md). They do not equate predicted success
with every actual outcome.

## C-T2.1 Exact death closure

**Statement.** C-D2.7 terminates and returns exactly the identities reachable from
`D0` by traversing incoming DespawnSources edges of `P*`.

**Assumptions.** `U`, the relation registry, and each source enumeration are
finite; predecessor enumeration is exact. Targets in `P*` are in `U` or None.

**Proof.** Initially every worklist identity has a path of length zero from a
root. Each addition extends a path by one incoming edge, so every added identity
is reachable. Conversely, induction on path length puts every reachable identity
in `D`: roots are initial members, and processing a reachable predecessor adds
the next identity if needed. Each identity enters the worklist at most once.
Thus the worklist terminates, and its result is both the reachability set and the
least set containing `D0` closed under these edges. Root order and worklist order
cannot change this unique set.

**Implementation obligation.** Use all native cascade relations and one fixed
patched graph. Current actor knowledge is not a bound on cascade effects.

## C-T2.2 Total target repair

**Statement.** C-D2.8 produces only live targets or None, and its Reparent result is
the first surviving identity on the original same-relation path, or None if no
such identity occurs. The result does not depend on repair iteration order.

**Assumptions.** C-T2.1's closure and the fixed map `P*` are supplied.

**Proof.** Each Reparent loop either exits at None or a survivor, or records a
previously unseen member of `D`. At most `|D|` distinct members can be recorded.
A repeated identity in a functional graph repeats the same suffix forever, so
there is no unvisited survivor beyond that repetition. The returned value is
therefore exactly the first survivor or None. Detach explicitly clears a dead
target. A surviving DespawnSources source with a dead target would contradict
closure. Every case is endpoint-safe, and each reads only `P*` and `D`.

If a patched relation is acyclic, Reparent cannot create a cycle: expand every
repaired edge into its nonempty original path. A repaired cycle would yield a
closed directed walk in `P*`, contradicting acyclicity. C-D2.8 still validates the
final graph because the candidate patch itself may contain cycles.

**Implementation obligation.** Bound or detect cycles even for relation kinds
that allow them. Do not silently ignore a failed native relation mutation and
claim that the mathematical repair was applied.

## C-T2.3 Native invariants and exact frame

**Statement.** Every accepted candidate has coherent liveness, component aliases,
relation targets, Focus, and locus, and satisfies exactly C-D2.10's structural frame.

**Assumptions.** The predecessor satisfies C-D1.3. Fresh identities satisfy C-D2.2.
Candidate patching, native metadata, and final validation follow C-D2.6 to C-D2.9.

**Proof.** C-T2.1 determines the final live set. Removing dead subjects eliminates
their components and outgoing relations. C-T2.2 ensures live target endpoints.
Final validation enforces registered acyclicity. Every retained Focus edge
`s -> t` has a nonempty path from `t` to `s` in the repaired Controls graph.
A Focus cycle would therefore give a closed Controls walk by traversing the
cycle in reverse order and expanding each edge into its Controls path. That
contradicts Controls acyclicity. Each retained Focus is valid, and each cleared
Focus violates that final validity condition.

Id and relation-component reads are defined from the corresponding primitives,
so their equalities hold by construction. C-D2.8 validates Containment
acyclicity, and validation rejects candidates whose Controls graph is cyclic,
so the accepted final graphs give a unique ancestor path and hence a unique
first marked strict ancestor. Thus locus is total and coherent. The Area
traversal terminates and includes exactly the root and descendants before each
marker boundary.

For the frame, the initial copy retains every old slot and gives every new
subject the empty start. The patch changes only declared normalized slots. Subsequent changes are exactly death, target repair,
and invalid Focus cleanup. Derived reads change only with their defining
primitives. These exhaust the construction's write sites and C-D2.10's exceptions.
For locus, unchanged reads along the original lookup give the same next ancestor
and marker decision at each step, hence the same result. Thus a locus change
requires at least one of those reads to change.

**Implementation obligation.** Derived aliases cannot be independent search
variables. Native metadata and consequence rules need correspondence with World;
this proof alone does not establish it.

## C-T2.4 Candidate soundness and conditional completeness

**Statement.** Construction followed by final validation accepts exactly the
nominal successors in C-D2.5, provided all permitted bindings, fresh identities,
and relation-presence targets are supplied. A new subject adds no choice: its
patch starts empty (C-D2.6). This is acceptance
equivalence relative to C-D2.5's construction-based definition: final validation
adds no restriction beyond its listed clauses.

**Assumptions.** The supplied choices are exhaustive and satisfy their declared
domains. Operational errors are reported. C-T2.1 through C-T2.3 apply.

**Proof.** For soundness, C-T2.1 to C-T2.3 establish the candidate's native
equations and structural frame. Final validation establishes every effect clause.
These are all conjuncts of C-D2.5. Conversely, a C-D2.5 successor has witnessing
candidate choices. On those choices, C-T2.1 and C-T2.2 give the specified unique
closure and repairs; component assignment and derived reads then give its
structural projection. Its final clauses pass validation. Exhaustive choices must
therefore include this witness.

**Implementation obligation.** C-D3.9 and C-T3.5 supply exhaustiveness and a
finite representation of all choices. This conditional theorem does not itself
prove a concrete handler realizes every nominal successor.

## Evidence

Run `python3 docs/proofs/affordance-planning/checks/transitions.py` from the
repository root. The [check](checks/transitions.py) compares worklist closure and
visited-path repair with a transitive-reachability reference. The executed checks
passed:

| Check | Exhaustive domain | Comparisons |
| --- | --- | ---: |
| Death closure and target repair | Two functional relation maps on three identities, all three cascade policies per relation, every root subset | 294,912 |
| Death closure and target repair | One functional relation map on four identities, all three cascade policies, every root subset | 30,000 |
| Derived locus and Area | 2,593 live forest/marker states on four identities; five subjects including one always nonlive | 12,965 |
| Locus effect clauses | The same states and subjects, with None or each of five identities as the target | 77,790 |
| Locus frame | Every pair of 171 live forest/marker states on three identities, with four subjects | 116,964 |

Locus and Area are compared with an independent ancestor-closure definition.
The frame check finds 53,448 cases that preserve the primitive reads used by the
original locus lookup and verifies that their locus is unchanged.

Two mutations of the candidate functions each fail a targeted case through the
same differential assertion helpers: one-hop Reparent, and a nontransitive
cascade. A separate four-identity fixture distinguishes final Focus preservation
from intermediate cleanup. A two-identity fixture repairs a cyclic patched Focus
to a valid acyclic graph; the three-policy enumeration above does not cover
Focus cleanup. These checks exercise the indicated local rules, not freshness,
component normalization, full successor enumeration, or the Rust implementation.

The pre-rewrite gauge-clause and ordinal-progress checks (old D2.5, T2.4, and
T2.5) are preserved in [checks/extension1_gauges.py](checks/extension1_gauges.py)
as starting evidence for the Extension 1 measure obligations; their old
coverage appears in the [rework register](rework-register.md).
