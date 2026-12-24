# Planning language layering (opinion)

> Status: opinion, not a proof. It responded to the proposal to prove a core
> language first and add the disputed sorts as extensions. Register steps 1 through
> 4 approved the grammar this opinion recommended: the Entity-only core with one
> value sort and no disjunction constructor, with Text/Symbol execution-only. Its
> L0.4 discharge policy and category-as-entity deferral are recorded at and
> approved with step 5. See the [agreed Layer 1 design](rework-register.md#layer-1-decisions)
> and the [reviewed evaluation rules](x1-01-state-and-evaluation.md) for gauges.
> X1 supersedes three recommendations below. Read-only measures can have
> order. The witness domain selects candidates and `Compare` tests them.
> A change to a dependency can change a derived comparison even without
> an explicit gauge effect.

## The layering is the right order

Prove Layer 0 (Entity-only) completely, then admit gauges and anything else as
conservative extensions with their own obligations. Three reasons this earns
its cost:

1. The three audit limits die by construction, not by argument. L0.2 (no match
   of a Symbol/Text input against state) and L0.3 (no Text equality) have no
   subject when guards contain only Entity terms. L0.4 (no disjunction) stays,
   but becomes a stated boundary of the core rather than a decision blocking
   Section 5.
2. The hard combinatorics are already sort-free. Create/Destroy against the
   allocation frontier, liveness, native closure, frame, joint effects, and
   cross-step result freshness (Sections 2 and 3) never touch Text or Symbol.
   Gauge QSIM regression is the easiest part of the package. Layering puts the
   rigor where the difficulty already is.
3. The proof architecture is already sectioned by layer. Making conservativity
   a named obligation per extension matches the existing register and keeps the
   combined theorem (C1) compositional.

This is sequencing of definition and proof, not a rollback. Gauges are built,
with an oracle and the reference health vertical. Keep that vertical as the
acceptance test for the gauge extension.

## Layer 0: the core

Values: Entity only. Terms, contexts, witness domains, and validation as in D1
minus Text/Symbol sorts. Atoms: `Relation` (Is/IsUnset/IsNot), `Component`,
`Locus`, `Exists`, and `Distinct` on Entity terms. Effects: `Set/ClearRelation`,
`Set/RemoveComponent`, `Set/ClearLocus`, `Create`, `Destroy`. No gauge effects.

Retires: L0.2, L0.3, L4 (Text locals), the Text-quotient and sort-split
machinery, the Text/Symbol-equality part of R2, and T1.4's cross-sort factoring
(degenerates to the Entity factor).

Keeps, unchanged: L0.4, allocation and freshness, native closure, Sections 4
through 6. Closedness needs one explicit statement: an executed step changes a
core atom only through a declared effect or a documented native consequence.
Hidden handler writes to component or relation state are a contract violation,
not an effect the plan silently absorbs.

What the core cannot do, and must not be sold as being able to:
goal-level alternatives (a red or blue shirt is not one core goal), ordered
progress (health), or runtime-chosen categories. Each is the subject of a
named extension or an app-side split, below.

## Extensions must carry conservativity plus interaction

Conservativity alone is too weak to be honest. Adding gauge atoms and effects
does not change the truth of core formulas, and effects that write only gauge
slots do not change core-atom transitions, so core theorems carry over. But the
hard obligations of the full language are exactly the cross-layer ones the core
proof never sees: S2 (gauge appearance, disappearance, and dead subjects under
Destroy), correlated readers that read several entities, reader stability (O1),
and the oracle's result-subject scans. Each extension's obligation list must
re-run the Sections whose transition and representation claims it can touch,
not merely prove "old formulas unchanged". If the extension cannot discharge
them, it stays out. That is what keeps the system correct as it grows, which is
the point of layering.

## The category concept is represented three times; only two jobs exist

| Representation | Category as | Parameterizable | Touches state | Lifecycle/invariants |
| --- | --- | --- | --- | --- |
| Component | fixed syntax | No | Read and write | None |
| Relation target (category entity) | identity | Yes: `Relation(e,r,Is(t))` reads it, `SetRelation` writes it | Read and write | Live entities, exclusivity owed by the app |
| Symbol | bare value | Carried only | Never: L0.2 is the general result | None |

The smell the discussion noticed is real. A category that a formula must match
or produce against entity state needs either syntax (component) or identity
(relation target). A Symbol cannot occupy either position; L0.2 proves no
formula correlates a Symbol input with state. So within the logic, Symbol has
no job left: fixed categories are components, runtime categories are entities,
and a Symbol only carries payloads between opaque handlers. Keeping Text and
Symbol as execution-layer wire and handler types costs the proofs nothing,
because the logic never sees them.

Do not read this as a permanent ban. A Symbol state slot is a definable future
extension; the audit's L0.5 already names its burden (a replacement for T1.4's
elimination plus fresh representation and transition proofs). Layering makes
that a later, additive decision instead of a present omission. Nothing in
Layer 0 forecloses it, and nothing in Layer 0's proofs would survive it
unexamined, which is the honest ordering.

## Gauges: the category proposal was pointing at a missing split

An endpoint is a legal landmark. `Endpoint(e, g, Max)` is a first-class atom
(D1.4), `GaugeEndpoint(e, g, Max)` is a first-class unconditional effect
(D1.7), and an overwrite operator can promise it: `paint(item, green-paint)`
effecting `Endpoint(item, Color, Max)` holds regardless of prior color. The
earlier charge that a sufficiency gauge has "no honest producer" was wrong for
such operators. A reader already decides what saturates: "Min/Max defined by
the gauge logic" needs no language change, because that is what a saturating
reader is.

The wall this file first defended (interior bands unplannable, endpoints
anchored to raw extremes) was real but misattributed. Skip-through is not a
property of interior states; it is a corollary of an effect vocabulary whose
only non-extreme producers are directed one-region steps. Once set-to-state
exists as an unconditional effect, the exact middle landmark has a producer
that can promise it, and the prohibition loses its premise.

That exposes the conflation the discussion kept circling. What `gauge` names
today is two abstractions forced through one raw-chain shape:

| | Measure | State attribute |
| --- | --- | --- |
| Backing | scalar quantity (hit points, fullness) | content or classification (color, mode, a per-subject reading) |
| Order | real; up means more of it | invented or absent |
| Atoms | `state >= X`, endpoints, readable | `state Is/IsNot/IsUnset(s)`; mirrors the Relation atom table with vocabulary instead of identity |
| Effects | `Up`/`Down`: strict progression along the chain | `SetState(e,g,s)`, `ClearState(e,g)` |
| Frame/regression | one-sided goals preserved by steps; rank bound on repetitions | STRIPS-style: unconditional assignment, no order used |
| Termination duty | repeated `Up` reaches Max under progress and applicability (C2) | none needed; an assignment is one step |

With the enum ordered, "up" is exactly progression along it, and the proposal
holds: "up eventually leads to max" drops from special case to the rank
argument on a finite chain, which is already what the rank lemma (T2.5) pays
in. The byte is never the currency of that proof; chain rank is. So the raw
`u8` has no authoring-facing job left. Its remaining duties are an
app-internal normalization convenience for genuine measures and imperative
handler queries, and both can stay behind the reader. Engine-facing
vocabulary reduces to: a chain of named states (total order only when some
action advertises movement along it), `None`/undef, velocity effects on
ordered chains, set-to effects anywhere, and validation refusing velocity on
an unordered set. `Up`/`Down` with no honest mover: don't order the chain.
`Stay` is derivable from the frame (absence of effect preserves) and earns
its place only as a contested-outcome assertion.

Why each side was uncomfortable before: classification gauges were forced to
declare a fabricated order and prove a monotone projection with no referent
(nothing orders RGB intrinsically), and measures gained nothing from
equality atoms but inherited the ban on their own middle states. The split
keeps the QSIM argument for measures untouched and gives classification the
honest effect shape. As a bonus it completes the category table: component is
the Boolean attribute, state attribute the enum-valued one, Relation target
the category with identity and lifecycle, and Symbol has no remaining logic
job beyond execution payload.

Coherent uses, restated:

- Health, hunger, affinity: measure. Velocity, one-sided goals, pursuit.
- Color, mode, lukewarm, "green enough": state attribute. A set-to effect
  can establish the classification; an existing classification can be found
  and preserved without a producer. A yellow-shirt delivery goal can therefore
  use an already-yellow shirt even when no action changes color. Paint or
  mixing may advertise a particular state only when its modeled successful
  transition commits to that state. A read-only classification remains usable
  in both guards and goals through a conforming reader.
- Runtime-chosen categories: still neither. State names are vocabulary, not
  values; matching a requested category remains category-as-entity or per-
  member action variants.

Subjectivity lands on the state side without new logic. A subject's view is a
landmark that subject assigns, not analog truth: an examine action set-to's a
state on the reified attitude/belief entity (`Relation(belief, About, water)`,
`Clarity(belief) Is Murky`), and acting on it still rechecks the world at
commit, per E1. Velocity on belief is rarely honest; set-to usually is.

Correlated flips remain the standing cost of derived readings on both sides:
an action that moves a reader's backing state without advertising a gauge
effect flips the reading silently. Regression frame and the oracle cover
advertised movement only; silent flips are caught at execution recheck or,
better, disciplined away by S2 app conformance, already open.

## Intent, direction, and comparative goals

An effect's measure-side promise is a direction with no magnitude: a
successful shift crosses at least one state boundary and promises nothing
about where it lands. That is the existing contract and should stay;
direction names orientation, velocity would wrongly imply a rate.

Intent can then take three forms, with different proof shapes:

- A named state target. Direction is derived from current reading versus
  target, and regression compares state names symbolically. The designed
  case.
- A bare direction ("make it greener"). No new atom: the goal constructor
  pins the current state and compiles to `AtLeast` the next registered
  state above it. If the pin is already top, the goal is not producible,
  which is a correct result, not a limitation to patch.
- A comparison against another entity ("bring something greener than
  this"). An existing match can be found: the witness filter (candidate-domain
  policy, D1.5's `L intersect K`) enforces the comparison at selection,
  and as a guard atom it rechecks at execution. Its frame rule is clean:
  preserved unless an action advertises a state effect on either subject.

Direction can also establish a comparison under sufficient preconditions. For
readable `x` and `ref` on the same ordered chain, suppose `x = ref`, `x` is
below Max, and the reference is preserved. A strict Up gives
`x' > x = ref = ref'`, establishing `x' > ref'` without a magnitude promise.

Starting below the reference does not give that one-step guarantee: on
`0 < 1 < 2`, `x=0`, `ref=2`, and `x'=1` satisfy Up but not `x' > ref'`.
Repeated Up may establish the comparison when the reference stays below Max
and unchanged, with continued applicability and strict progress; that pursuit
needs the finite-chain argument. Regression must justify the comparison from
the preconditions, effects, and frame. Execution rechecks remain the backstop,
not a replacement for that argument.

## Where analog thresholds land

A goal like "greenness > 150" in raw units is the remaining candidate for
re-admission once Symbol is gone and graded preference has nowhere else to go.
It should stay out, for three concrete reasons, and each rejected form already
has a landing place:

1. The raw scale has no units. `gauges.md` declares generic numeric distance
   meaningless and forbids reading raw distance as effort or cost. A goal
   constant of 150 is vocabulary the engine's own semantics decline to
   interpret.
2. Raw constants pin the app's normalization. Re-tuning a reader's projection
   curve is app-internal data; a goal over raw levels silently changes meaning
   when the curve moves. Region ids are stable names for the same threshold.
3. Advertised effects are region crossings. A step promising "strictly higher
   region" does not entail any raw threshold, so regression through `ShiftGauge`
   toward a raw constant is unsound; the step can satisfy it or skip past within
   one advertised region move. A raw target as a test-only guard is sound for
   one evaluation but inherits (1) and (2) for no gain.

| Want | Landing place |
| --- | --- |
| Produce toward a one-sided graded threshold | Register a state boundary at it; goal is `AtLeast` on that state. Additive registered data, so per-threshold vocabulary is cheap. |
| Produce toward an exact interior band (lukewarm) | A state attribute with a `SetState(e, g, Lukewarm)` producer. Anything producible is a named state, not a numeric target. |
| Prefer greener without requiring it | Supplied cost input (D3.8), not a condition. |
| Test fine state without producing it | Sensor or handler query; both already allowed. |

The pressure Symbol removal puts on goals therefore routes to region
registration and cost, neither of which needs raw back in. One honest flag for
the gauge-extension proof: the audit's D1.4 restricts atoms to Min/Max
endpoints, so one-sided interior region thresholds (`GaugeAtLeast` on a middle
region) are not yet a proved atom even though the built system has them. The
extension owes that form's evaluation, frame, and effect-alignment proof;
encoding it as an endpoint on a derived saturating gauge runs into cross-gauge
effect alignment and is not obviously cheaper.

## Decisions this opinion recommends

1. Adopt the layering: prove Layer 0 (Entity-only, no gauge atoms or effects)
   through Section 6, then re-admit the ordinal state layer as Extension 1
   with conservativity and cross-layer obligations, using the health vertical
   as acceptance. The extension is the moment to design, not migrate.
2. Split the gauge into measure and state attribute: ordered chain plus
   velocity effects plus one-sided goals for measures; named-state set plus
   set-to effects plus equality atoms for classifications. Drop the raw `u8`
   from engine-facing vocabulary; keep it app-internal where a reader wants
   numeric normalization. Validate: velocity only on ordered chains, no
   ordering demanded without an advertised mover.
3. Require conforming readers for condition use. A goal may use an existing
   state preserved by the frame without any producer for that state. Establishing
   a missing condition requires a justified transition in the route; registration
   must not require a producer for every predicate appearing in a goal.
4. Keep Text and Symbol in the execution layer only; one value sort in the
   logic. Symbol's registered-domain idea survives as the state attribute's
   named value set, which is vocabulary, not a carried value.
5. Defer category-as-entity until a concrete within-plan need appears; it is
   additive syntax-free.
6. Record L0.4 as the core's standing boundary, discharged per intended
   condition by the sensor, planner search over action variants, or app-side
   goal splitting, with "fits none" treated as evidence against the boundary
   rather than as a reason to add a constructor.
7. Keep raw level constants out of formulas: graded production registers a
   state, graded preference is cost, fine tests are sensors. Extension 1 owes
   evaluation, frame, and effect-alignment proofs for both sides, including
   the one-sided interior threshold that D1.4's endpoint-only atom table has
   not yet covered and the mixed case of set-to steps alongside velocity
   steps on one chain.
