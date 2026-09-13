# 2. Transition proof

> Status: reviewed arguments under stated assumptions. Section 3 supplies
> complete successor enumeration; production correspondence remains open.

These results concern [Nominal](02-transitions.md), using the
[native construction](02-native-closure.md). They do not equate predicted success
with every actual outcome.

## T2.1 Exact death closure

**Statement.** D2.8 terminates and returns exactly the identities reachable from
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

## T2.2 Total target repair

**Statement.** D2.9 produces only live targets or None, and its Reparent result is
the first surviving identity on the original same-relation path, or None if no
such identity occurs. The result does not depend on repair iteration order.

**Assumptions.** T2.1's closure and the fixed map `P*` are supplied.

**Proof.** Each Reparent loop either exits at None or a survivor, or records a
previously unseen member of `D`. At most `|D|` distinct members can be recorded.
A repeated identity in a functional graph repeats the same suffix forever, so
there is no unvisited survivor beyond that repetition. The returned value is
therefore exactly the first survivor or None. Detach explicitly clears a dead
target. A surviving DespawnSources source with a dead target would contradict
closure. Every case is endpoint-safe, and each reads only `P*` and `D`.

If a patched relation is acyclic, Reparent cannot create a cycle: expand every
repaired edge into its nonempty original path. A repaired cycle would yield a
closed directed walk in `P*`, contradicting acyclicity. D2.9 still validates the
final graph because the candidate patch itself may contain cycles.

**Implementation obligation.** Bound or detect cycles even for relation kinds
that allow them. Do not silently ignore a failed native relation mutation and
claim that the mathematical repair was applied.

## T2.3 Native invariants and exact frame

**Statement.** Every accepted candidate has coherent liveness, component aliases,
relation targets, Focus, and locus, and satisfies exactly D2.11's structural frame.

**Assumptions.** The predecessor satisfies D1.3. Fresh identities satisfy D2.2.
Candidate patching, native metadata, and final validation follow D2.7 to D2.10.

**Proof.** T2.1 determines the final live set. Removing dead subjects eliminates
their components and outgoing relations. T2.2 ensures live target endpoints.
Final validation enforces registered acyclicity. Focus retains only edges toward
proper descendants in the final acyclic Controls graph; following such edges
strictly descends that graph and therefore cannot form a cycle. Each retained
Focus is valid, and each cleared Focus violates that final validity condition.

Id and relation-component reads are defined from the corresponding primitives,
so their equalities hold by construction. Finite acyclic containment gives a
unique ancestor path and hence a unique first marked strict ancestor. Thus locus
is total and coherent. The Area traversal terminates and includes exactly the
root and descendants before each marker boundary.

For the frame, the initial copy retains every old slot. The patch changes only
declared normalized slots. Subsequent changes are exactly death, target repair,
and invalid Focus cleanup. Derived reads change only with their defining
primitives. These exhaust the construction's write sites and D2.11's exceptions.
For locus, unchanged reads along the original lookup give the same next ancestor
and marker decision at each step, hence the same result. Thus a locus change
requires at least one of those reads to change.

**Implementation obligation.** Derived aliases cannot be independent search
variables. Native metadata and consequence rules need correspondence with World;
this proof alone does not establish it.

## T2.4 Gauge compatibility and frame

**Statement.** For fixed predecessor readings and a result binding, a gauge pair
satisfies its declared clauses exactly when its successor reading belongs to
their intersection. Unmentioned old pairs have exactly one permitted successor
reading: their original value.

**Assumptions.** Readings range over `V = {None,0,...,255}`. Effect subjects have
been resolved and grouped by identity and GaugeId. D2.5 supplies the frame.

**Proof.** Each gauge clause defines a subset of `V` for the fixed predecessor
reading. Conjunction is membership in every such subset, hence in their
intersection. An empty intersection has no witness. Without a clause, D2.5 is
the equality `q' = q` on old identities. On births, the unconstrained set is `V`.
This exhausts the local cases, including None. Combining the checks evaluates
the same complete pair of observations; it proves neither independence of
concrete readers nor that an arbitrary handler realizes a witness.

For example, Up and Min are incompatible, as are Down and Max. Up with Max is
possible exactly when the predecessor is readable and below Max. Availability
alone constrains readability, not the reading's value. On a fresh identity, Up
still requires a readable before value; D1.3 does not universally exclude one.

**Implementation obligation.** Normalize aliased terms before combining effects.
Check availability and full optional readings; do not infer a one-level step or
discard the frame on unrelated gauge subjects.

## T2.5 Ordinal progress

**Statement.** For one fixed entity/gauge pair, a successful Up step decreases
`255-q` by at least one. A successful Down step decreases `q` by at least one.

**Assumptions.** Both readings are integers in `0..255` and satisfy the relevant
strict directional clause. For the sequence bound, every step concerns that same
pair, and each step's before reading equals the preceding step's after reading.

**Proof.** For Up, `q' > q` implies `q' >= q+1`, hence
`255-q' <= 255-q-1`. For Down, `q' < q` implies `q' <= q-1`.
Both ranks are nonnegative. Thus a sequence consisting solely of successful Up
steps has at most `255-q0` steps; the Down bound is `q0`. This bounds progress
steps, not elapsed time, retries, or actions needed to restore applicability.

**Implementation obligation.** Section 6 must add persistent applicability and
progress assumptions before concluding that a pursuit reaches its endpoint.

## T2.6 Candidate soundness and conditional completeness

**Statement.** Construction followed by final validation accepts exactly the
nominal successors in D2.6, provided all permitted bindings, fresh identities,
new properties, relation-presence targets, and gauge choices are supplied.
This is acceptance equivalence relative to D2.6's construction-based definition:
final validation adds no restriction beyond its listed clauses.

**Assumptions.** The supplied choices are exhaustive and satisfy their declared
domains. Operational errors are reported. T2.1 through T2.4 apply.

**Proof.** For soundness, T2.1 to T2.3 establish the candidate's native equations
and structural frame. Final validation establishes every effect clause, and
T2.4 establishes the gauge relation. These are all conjuncts of D2.6. Conversely,
a D2.6 successor has witnessing candidate choices. On those choices, T2.1 and
T2.2 give the specified unique closure and repairs; component assignment and
derived reads then give its structural projection. Its gauge values and final
clauses pass validation. Exhaustive choices must therefore include this witness.

**Implementation obligation.** Exhaustiveness and a finite representation of all
choices are Section 3 obligations. This conditional theorem does not discharge
them or prove a concrete handler realizes every nominal successor.

## Evidence

Run `python3 docs/proofs/affordance-planning/checks/transitions.py` from the
repository root. The [check](checks/transitions.py) compares worklist closure and
visited-path repair with a transitive-reachability reference, and gauge set
construction with direct clause evaluation. The executed checks passed:

| Check | Exhaustive domain | Comparisons |
| --- | --- | ---: |
| Gauge intersection and frame | 257 before readings, 64 subsets of six clauses, old/new subjects | 32,896 |
| Ordinal progress | Every strict ordered pair in `0..255` | 65,280 |
| Death closure and target repair | Two functional relation maps on three identities, all three cascade policies per relation, every root subset | 294,912 |
| Death closure and target repair | One functional relation map on four identities, all three cascade policies, every root subset | 30,000 |
| Derived locus and Area | 2,593 live forest/marker states on four identities; five subjects including one always nonlive | 12,965 |
| Locus effect clauses | The same states and subjects, with None or each of five identities as the target | 77,790 |
| Locus frame | Every pair of 171 live forest/marker states on three identities, with four subjects | 116,964 |

Locus and Area are compared with an independent ancestor-closure definition.
The frame check finds 53,448 cases that preserve the primitive reads used by the
original locus lookup and verifies that their locus is unchanged.

Four mutations of the candidate functions each fail a targeted case through the
same differential assertion helpers: non-strict Up, a missing gauge frame,
one-hop Reparent, and a nontransitive cascade. A separate four-identity fixture
distinguishes final Focus preservation from intermediate cleanup. A two-identity
fixture repairs a cyclic patched Focus to a valid acyclic graph; the three-policy
enumeration above does not cover Focus cleanup. These checks
exercise the indicated local rules, not freshness, component normalization,
full successor enumeration, or the Rust implementation.
