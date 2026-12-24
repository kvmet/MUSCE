# Planning rework register

> Status: each entry is a revision to Section 4 recorded after its approval.
> An entry's own status line says whether it is reviewed and whether
> production implements it.

These entries continue the [rework register](rework-register.md). Each names
what changed, why, what it costs, what stays unchanged, its evidence, and its
Lean and production status.

## Guided search at the entry point (specification revision)

D4.9 runs D4.11, a best-first search over D4.8's canonical successors guided by
D4.10's estimator, and returns `Route(route, exact_cost)` (D4.4). D4.6 and
D4.8 keep their minimum (T4.4, T4.6) as the baseline. T4.7 proves D4.11 sound,
complete, terminating, and metered against it for any estimator meeting
D4.10.1, and T4.8 proves the delete relaxation meets that contract. T6.1 and
D6.1 premise 2 accept either result.

- Rationale: D4.8's work grows as the branching factor to the horizon on every
  query, and a reachable goal saves nothing. Measured over the reference
  vocabulary, one replan in a room of 40 items costs about 2 million units.
- Cost: the entry no longer returns the minimum. A cheaper route can exist. A
  goal that the relaxation reaches but the horizon does not still costs about
  the full search.
- Unchanged: D4.6, D4.8, T4.1 through T4.5, and every Section 5 result. T4.6
  narrows to D4.8's correspondence; its D4.9 clause moves to T4.7. D4.4 gains
  `Route`. No node merge enters the search; D4.7's merge obligation stays open.
- Review: Lemma B first omitted C-D2.9's Focus cleanup, so a Controls write
  that cleared another identity's Focus had no achiever and E1 failed. The
  Controls rule in D4.10.2 and Lemma B's per-slot cases over C-D2.10 close it.
- checks/guided_search.py: 1,114,112 contract runs over a two-state and a
  three-state domain; 6 broken variants detected; a budget sweep.
- checks/relaxation.py: Lemma B over typed effects and the native construction,
  exhaustive on a core domain and sampled over `*` terms, Create, locals, and
  Locus; Lemma A; sampled E1 routes; 25 broken variants detected.
- Lean: outside the target by the gate (P6); `c1_route` takes T4.7(1)'s route
  premises, and `c1` derives them from T4.4.
- Production: `Query::plan` runs D4.11 with D4.10.2's estimator, tested
  against D4.8's traversal over drawn scenes
  ([correspondence map](implementation-correspondence.md)).

## Relevant groundings (specification revision)

D4.10.2's table holds only the relevant groundings: the least set closed under
"gives a goal atom or a need of a member". The table finds them backward from
the goal, each effect pinning the slots its terms read, with `*` kept in every
pinned slot. `rejects` keeps its definition and is decided by prefix as D4.11
enumerates candidates, so a grounding outside the table is grounded only there.
D4.11 permits an estimator to reject every extension of a prefix at once.

- Rationale: the full table grows as K to each schema's arity, and so do each
  node's rounds and each expansion's candidate enumeration. Measured over the
  reference vocabulary at 40 items, 82 of 6,806 groundings are relevant, and the
  table, the candidate enumeration, and the estimates after the root take
  49,331, 28,331, and 11,030 of the replan's 104,978 units.
- Cost: none in answers. A schema whose goal-relevant effect writes the actor or
  a constant still grounds every tuple.
- Unchanged: D4.10.1, D4.11's answers, T4.7, and every route: T4.8's Lemma D
  ([relevance proof](04-relevance-proof.md))
  shows that the estimator's four answers equal the full computation's, Lemma F
  that rejection by prefix rejects exactly the candidates `rejects` names, and
  the corollary that the search returns the same route.
- Rejected: skipping applicable labels outside the relevant set. `LocusOf` is
  free in the relaxation, so a move between rooms gives no relevant atom and is
  still the only route to food in another room.
- checks/relevance.py: Lemmas E, D, and F over 20,000 sampled registries each,
  E1 over the table on 1,500 sampled queries; 9 broken variants detected.
- Lean: outside the target by the gate (P6).
- Production: `Query::table` builds the relevant table and the guided search
  rejects by prefix, tested against a test-only full table
  ([correspondence map](implementation-correspondence.md)).

## Entry point rejects queries named above the frontier (specification correction)

D4.9 runs its search over D4.8's successors when C-T3.6's premise 1 holds and
returns Error when it fails. It does not fall back to D4.6. T4.7 states the
Error case.

- Rationale: by C-D3.4 every allocated identity lies below `initF`, so premise
  1 fails only when a query names an identity that does not exist yet. D4.6
  answers that query by enumerating every frontier choice and Create value in
  `[F, M]`. With a machine identity bound for `M`, that enumeration cannot
  complete, so the fallback could only return Exhausted.
- Cost: a goal stated about a future allocation is rejected. A goal reaches a
  new identity through an existential witness instead.
- Unchanged: D4.6 stays the reference procedure. T4.1 through T4.5 are proved
  over it, and T4.6 relates D4.8 to it.

## Planning admission excludes unpinned presence constraints (specification correction)

The Section 1 preamble admits an affordance only when each relation-presence
constraint has a `SetRelation` on the same source term and relation.

- Rationale: an unpinned constraint's target ranges over `U`, so search
  branches once per live identity for each such slot.
- Cost: no reference affordance declares one. Such a schema still executes.
- Unchanged: C-D2.4 still defines the unpinned constraint, so Nominal, the
  successor construction, and every Section 2 theorem keep it.

## Travel steps (specification revision)

A request plans across rooms with D4.11 over a travel graph
([walks](04-walks.md)). D4.12 defines pure movement labels, walks, and the
first walk popped for each room. Only fixed edge weights guarantee the
cheapest walk. D4.13 defines the travel edges: a
step at the node, a walk to a room then one step there, or a terminal walk alone when
the goal reads a slot a walk moves, including containment link presence. Each edge counts one level of the horizon.
A travel step's inputs are bound at the node with the actor's place free, and
the step is tried at the walks to the rooms its guards place the actor in, or
at every walk when none is known. The request runs this search over what the
actor perceives, then over each rung added to everything before it, and
returns the first route; a rung's empty route is no route. T4.9
([walks proof](04-walks-proof.md)) gives the search T4.7's soundness and
completeness over routes of at most `H` levels, through Lemma P (a walk moves
only the actor's place) and Lemma S (binding and stations after a walk). T4.10
makes a request's route a route of one query.

- Rationale: a walk planned by D4.11 costs one horizon step per room, and the
  relaxation treats `LocusOf` as free, so every exit scores the same. The walk
  search expands each reached room at most once. Folding the walk
  into the step that needs it lets one plan cross rooms several times, such as
  taking an item in one room and stowing it in another, within a horizon of
  two.
- Cost: completeness is over levels, not steps: a route whose walk revisits
  a room within one level is not counted. Each expansion that tries a travel
  step computes the walks from its node once.
- Execution: the T6.1 travel corollary bounds expanded actions and their
  result references separately from levels. `Query::plan` uses D4.11's own
  edges and action horizon.
- checks/walks.py: T4.9 over 3,000 sampled maps; 7 broken variants detected.
  checks/relaxation.py: E1 over levels on 4,000 sampled queries; the free-rule
  variants detected.
- Lean: outside the target by the gate (P6).
- Production: implemented
  ([correspondence map](implementation-correspondence.md)).

## Binding by guard (specification revision)

Label enumeration may bind a slot from a guard's `RelationTarget` or `LocusOf`
condition, reading the relation's forward slot or reverse index, or a locus's
contents, at the node, before it
enumerates the slot's Known values ([estimators](04-estimators.md)). Lemma G
([relevance proof](04-relevance-proof.md)) shows the dropped candidates are
inapplicable and the rest keep C-D3.9's order, so labels are unchanged.

- Rationale: a schema such as `go(exit, destination)` grounds over every pair
  of Known values, so a walk over a map of `n` exits and rooms tested `n^2`
  candidates per room. Bound, a room tests its own exits, and `take`'s item
  under `same_locus` takes only what the room holds.
- Cost: the charge text of D4.11's enumeration.
- Unchanged: D4.1 through D4.11's definitions, T4.7, and T4.8.
- Evidence: the Rust differential tests and unit tests named in the relevance
  proof's evidence; the Python checkers do not model it.
- Lean: outside the target by the gate (P6).
- Production: implemented
  ([correspondence map](implementation-correspondence.md)).

## Free actor containment (specification revision)

D4.10.2 leaves the actor's containment slot free: a `RelationTarget` read of it
and a read of its forward component ground to no atom
([estimators](04-estimators.md)).

- Rationale: a step that only moves the actor then changes no atom, so a walk
  can sit inside one search step without a cost round per room. The relaxation
  already ignores `LocusOf`.
- Cost: no guidance toward a goal about where the actor stands.
- Unchanged: Lemmas A through C and E1, whose arguments read only the atoms
  the grounding produces; T4.7; T4.8.
- checks/relaxation.py: the movement frame over 10,000 sampled states, and
  three broken variants of the free rule detected.
- Lean: outside the target by the gate (P6).
- Production: implemented
  ([correspondence map](implementation-correspondence.md)).

## Goal witness grounding (specification revision)

Under a `LiveKnown(W)` witness domain, D4.10.2 grounds the goal once per
assignment of its locals over `W`'s distinct values. `dead` holds when no
alternative has finite `h_max`; `key` and `helpful` come from the alternatives
with the least `h_add` ([estimators](04-estimators.md)). Under `Live`, the goal
has one alternative, as before.

- Rationale: a goal such as "some known bead is in the nest" leaves the bead
  unnamed under one grounding, so its conditions on the bead ground to no atom.
  The estimate then neither cuts a node from which no known bead can reach the
  nest nor steers toward the bead in best reach.
- Cost: `|W|^k` alternatives for `k` goal locals, each grounded once per table
  and scanned once per estimate. Grounding by connected groups of locals would
  cut that to a sum of smaller products; it is an addition, deferred until a
  goal with several independent locals is measured.
- Unchanged: E2, Lemmas B through G, whose arguments read the goal atoms only
  as a set, which is now the atoms of every alternative; T4.7; T4.8. Lemma A's
  goal clause and E1 now take the alternative that assigns the route's
  witness ([relaxation proof](04-relaxation-proof.md)).
- checks/relevance.py: E1 over known witnesses on 1,500 sampled queries, and
  two broken variants detected (alternatives over the first value only; dead
  when any alternative is).
- Rust: the witness-goal differential test and the steering test named in the
  [relevance proof](04-relevance-proof.md)'s evidence.
- Lean: outside the target by the gate (P6).
- Production: implemented
  ([correspondence map](implementation-correspondence.md)).

## Tied achievers (specification revision)

D4.10.2 records every grounding whose `s` ties an atom's least finite `add` as
that atom's achiever, and `helpful` continues from each of them
([estimators](04-estimators.md)).

- Rationale: the relaxation reads no locus, so a step whose guard the actor
  can never meet ties a step that applies. With one achiever per atom, the
  search can prefer the first and expand every other candidate before it finds
  the second. A magpie's fetch across three rooms at 40 items cost 24,749 units
  for that reason ([benchmarks](../../architecture/benchmarks.md)).
- Cost: one unit for each tie recorded. A step that never applies and is
  strictly cheaper than one that does is still the only achiever; movement's
  door guidance names the trigger for reading locus in the relaxation.
- Unchanged: `dead`, `key`, and E1 and E2, which read no achiever; T4.7, T4.8,
  and T4.9, which hold for any `helpful`. Lemma D holds as before, because a
  grounding outside the relevant set ties no relevant atom
  ([relevance proof](04-relevance-proof.md)).
- checks/relevance.py: Lemma D over 20,000 sampled registries, with tied
  achievers in 18,966 estimates.
- Rust: `every_tied_achiever_is_helpful`, which fails with one achiever per
  atom; `a_cheaper_achiever_replaces_the_tied_ones`, which fails when a
  lowered `add` keeps the tied achievers; and the Lemma D differential test.
- Lean: outside the target by the gate (P6).
- Production: implemented
  ([correspondence map](implementation-correspondence.md)).

## Belief roots (specification revision)

A rung carries beliefs, each a relation target or a stored component's
presence, and its plan starts from the live observation with them applied
([walks](04-walks.md), D4.13). A belief about an entity the actor perceives is
skipped, and so is a stale one: a dead entity or target, or a cycle in an
acyclic relation. A malformed one aborts the request. Beliefs hold for their
rung alone; the Known sets still accumulate. Lemma R
([walks proof](04-walks-proof.md)) makes each root a coherent observation, so
T4.9 and T4.10 hold with the root as the query's initial observation.

- Rationale: an actor plans from what it remembers, as "the cucumber is in the
  store on Elm Street", without the planner knowing whether the memory is
  still true. Dispatch reads the truth, so a wrong memory costs a refusal.
- Cost: a wrong belief the app never corrects repeats its refusal at each
  replan until the driver's replan cap ends the pursuit; only a handler's
  refusal excludes its grounding. A skipped stale belief uses the live world's
  truth that the entity is gone or moved.
- Execution: the selected rung fixes input choices. Dispatch starts at the
  live read, guards use all live entities, and the goal uses perception at
  the terminal read. The T6.1 travel corollary covers the executed prefix.
- Rust: the belief differential against the world's own mutators (Lemma R),
  the drawn travel maps from belief roots, the request tests, and the reference
  magpie's wrong memory, named in the walks proof's evidence; nine broken
  variants detected.
- Lean: outside the target by the gate (P6).
- Production: implemented
  ([correspondence map](implementation-correspondence.md)).
