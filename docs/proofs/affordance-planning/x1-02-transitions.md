# X1 Section 2. Predictions and outcome contracts

> Status: Rust and [Lean](lean-coverage.md#x1-declarations) cover declaration
> selection and joint clauses. [Template defaults](lean-coverage.md#x1-templates)
> are reviewed. [Modeled state](lean-coverage.md#x1-modeled-state) is reviewed.
> [Ordinary result binding](lean-coverage.md#x1-ordinary-results) is reviewed, including the post-action frontier bound.
> [Native construction](lean-coverage.md#x1-native-construction) is reviewed in Lean.
> [Reader dependencies](lean-coverage.md#x1-reader-dependencies) are reviewed in Lean.
> [Allocation and result enumeration](lean-coverage.md#x1-allocation-and-results) and
> [fixed input construction](#fixed-input-construction) are reviewed in Lean.
> [Joint gauge enumeration](#joint-gauge-enumeration) is reviewed in Lean.
> The Lean proofs of X1-T2.1 and X1-T2.2 are reviewed.

Use [X1 observations](x1-01-state-and-evaluation.md), the
[core transition](02-transitions.md) and [allocation](03-arguments-and-allocation.md).
[Planning](x1-02-planning.md) consumes predicted successors. Section 3 owns
dispatch, observation of the actual resolution and continuation.

## X1-D2.1 Two uses of a declaration

Keep C-D1.7's guards, gate and resolution policy. Each affordance has one
intent, unconditional guarantees, and a finite table of named outcomes,
open unless marked exhaustive. Each part declares a finite set of Entity
result roles and a conjunction of effects. The intent or guarantees can be empty.
An outcome ID selects one row. A gameplay failure can be a resolved outcome.
A refusal before resolution establishes no result and commits no effects.

| Use | Roles and effects in force |
| --- | --- |
| Predict the step | Guarantees and intent |
| Check a listed resolution | Guarantees and the selected row |
| Check an unlisted resolution on an open table | Guarantees alone |
| Unlisted resolution on an exhaustive table | Contract violation |

Use the union of the active roles. A shared role has one binding. Guarantees
can mention only guaranteed roles. Intent and each row can also use their
own roles. Give each role one stable ParameterId within the affordance.
Validate each active tuple against exactly its roles. An unlisted resolution
can establish only guaranteed roles for the plan. App data stays outside
that projection. A missing promised role is a violation.

Extend C-D3.2's store by the active tuple under this occurrence's StepId.
A predicted `product` can be a sword. A row binding scrap to `product`
makes the same reference resolve to scrap. A row binding only `scrap`
leaves the reference to `product` missing. Check equip guards on the bound
entity. Retain old keys even when their values cease to be live.
For X1, every Entity result must be strictly below that action's post-action
frontier, in predictions and actual resolutions. A violation at resolution
is a contract error. The Layer 0 identity domain remains general.

A heal can intend Health Up, guarantee mana consumption and declare a
backlash promising Health Down. Search never branches on the backlash.
Prediction needs no success row. Even an exhaustive table gives no proof
that any row realizes intent.

## X1-D2.2 Joint clauses

Use C-D2.3 plus the following clauses on a resolved subject and gauge.
Let `a` and `b` be the predecessor and final readings respectively.

| Effect | Required relation |
| --- | --- |
| `Set(e,g,v)` | `b = Some(v)` |
| `Clear(e,g)` | `b = None` |
| `Up(e,g)` | Both defined and `a < b` |
| `Down(e,g)` | Both defined and `b < a` |

Check a resolution against the observed pair, its active clauses, fresh
Create bindings and the fixed inputs of X1-D2.3. An extra change outside
the prediction frame can invalidate a suffix without breaking a promise.
A broken active clause is a contract violation even if intent holds.

Validate the entire registry before use. Check C-D1.2 scopes per part,
IDs, sorts, template references and readers. Only measures admit directions.
Check guarantees alone, with intent and separately with each row. Never intersect
different rows. Reject contradictory assignments to the same written slot
after native normalization, incompatible liveness requirements and empty
gauge relations. Decide the latter by intersecting the finite sets of
allowed pairs, restricting the before value to absence on a Create and
the after value to absence on destruction. Include implicit liveness from
positive reads. For example, `Up` with `Set(Depleted)` is impossible.
Different target terms may alias. Reject conflicting targets statically
only if they must differ. Leave reader and guard satisfiability to the node.

After binding, group by resolved identity and slot. Aliases can add
constraints. Failure of the joint test eliminates that candidate. A second
`Up` constrains the same pair and imposes no second increment. A new entity
has no before reading even if its template names a default.

## X1-D2.3 Prediction frame

Extend each node with the fixed fields declared as reader inputs and the
opaque projections. Include field availability. An absent component has no
fields. A surviving old subject keeps each fixed input, including absence.
Reject a predicted change to any such input, including one forced by a
component edit. A dying subject loses its inputs. At commit the engine must
check the same rule even for in-place edits or replacement that leaves
presence and all region IDs unchanged. Outside edits between turns require
fresh observation. [X1-D3.3](x1-03-execution.md#x1-d33-resolution-and-publication)
checks fixed inputs at the commit boundary.

At a belief root, removal clears a component's fixed inputs. Introducing
a component with fixed inputs requires a typed value. A typed belief may
also replace an existing component before prediction. Branches share one
immutable observation. Read each original opaque slot on first use and
keep predicted changes local to each node.

Each predicted Create role names at most one finite app template.
Copy its components, native links, fixed fields and opaque readings
separately for each birth. Omitted slots start absent. Validate types,
references and field availability. Reject missing required fields.
[Registered templates](../../architecture/affordances.md#creation-templates)
use typed component values for live creation and fixed field projection.
A link names a concrete identity live in the predecessor. An omitted
template supplies the empty initial state.

An explicit predicted assignment replaces the default on its normalized
slot. Intersect all explicit clauses, including guarantees. A presence
test alone leaves the template's concrete link target intact. A conflicting
intent cannot override a guarantee. A template can predict Common
quality and a resolution can yield Exceptional unless a promise forbids it.
Derived values are computed, never initialized by the template.

For search admission, each forward-component presence constraint needs
a target. Accept either a `SetRelation` on the same source term and
relation, or a concrete link from the template of that very Create role.
A possible alias after binding cannot supply the pin. Direct enumeration
can still examine unpinned schemas, as in Layer 0.

Check freshness against the original predecessor. Seed the C-D2.6 patch
with template values at the certified births. Apply explicit assignments
and native repairs. Recheck only explicit clauses on the repaired state.
If a chest dies, Reparent can move a newborn sword from the chest into
the room and satisfy a presence clause. Detach clears the link and fails
that clause. Neither repair satisfies an explicit target of the chest.

For each opaque slot choose as follows.

- A nonlive subject has only absence. Check all clauses even here.
- A mentioned slot on a survivor admits every final value satisfying the
  conjunction at the given before value, including absence only if allowed.
- An unmentioned slot keeps its old value or starts at its template default
  on creation. An opaque reading can change on a survivor only by an
  explicit prediction. Declare dependencies for computed changes.

For a shift visit every compatible value nearest first. Order opaque slots
by subject and gauge ID with the last slot varying fastest.

Recompute derived readings on demand from the whole final node in X1-D1.2 order.
Test all clauses on derived readings against that result. A promise about
a derived reading adds no primitive write. Recompute membership even for
subjects outside the formula's witness mask.

## X1-D2.4 Predicted successor enumeration

For each applicable label use C-D3.9 with the following construction.
The X1 reference ranges below the certified final frontier. Bind every
role in guarantees and intent once. The allocation certificate supplies
the Create bindings. An ordinary role has no Create. Two ordinary roles
may return the same ID or alias a Create, an input or an earlier result.
Keep dead IDs. Charge and skip provider values at or above the final frontier.

**Production domains.** The app supplies one finite deterministic stream
per ordinary role. Providers see the role, resolved action, predecessor,
registered readers, known IDs and Create bindings. Missing providers and
empty domains rule out the action. Completeness is relative to these domains.
Later steps can use a predicted `ResultRef` without extending Known.

**Joint filters.** Production requires an ordinary Entity result for either
filter, even an empty formula. Omitted filters pass. Validate both before
requesting candidates. Check declaration then request on the predecessor
with the whole tuple bound. Use X1-D1.4 with Entity terms and separate locals
per formula. Only active predicted roles are in scope. The witness mask limits
locals independently of candidate knowledge. A Create ID can be compared but
has no predecessor reading. Neither filter guards dispatch or promises an outcome.

**Order and work.** Rust allocates canonical Create IDs. Visit ordinary
roles in guarantee order followed by the remaining intent roles. Preserve
the first occurrence of each ID per role. The last role varies fastest.
Cache each stream as needed and charge every pull, duplicate, tuple test
and emission. Returning `ControlFlow::Break` stops the role, relation and
gauge loops immediately. The meter bounds engine work. Provider callbacks
and iterator steps must terminate.

```text
for each F' from F through M and each joint binding below F':
    require the C-D3.5 certificate for the distinct Create roles
    require both predecessor filters under the joint binding
    resolve effects, expand templates and normalize aliases
    for each accepted native candidate:
        construct and check fixed fields
        for each tuple from the opaque slot choices:
            compute derived readings from the candidate
            require all predicted final clauses
            emit the node with F', extended store and appended label
```

Compare successors by their native observation, tracked fixed inputs,
opaque readings, frontier and sequence of planned labels with their
result tuples. Reader inputs come from this observation, so cache layout
and the representation of sparse edits cannot distinguish successors.

A failed requirement skips a choice. Validation and read errors propagate.
Meter every loop, including rejected choices, as in X1-D2.7.

### Fixed input construction

[Fixed.lean](../../../proofs/Planning/Fixed.lean) takes a certified native
candidate for a patch on the same predecessor. Tracked inputs come from
stored components. On each live predecessor entity, each tracked input
must be available exactly when its component is present.

`constructFixed` checks only explicit component edits. `untouched` proves
that native repair preserves every other stored component on survivors,
uses template presence at birth and clears presence on death.
`fixed_presence` therefore extends the edit checks to all tracked slots.

`constructFixed_exact` proves agreement with `fixedFrame`.
`constructFixed_exists` proves the check passes exactly when the candidate
admits a fixed frame. `fixed_unique` proves all such frames agree on
tracked values. [FixedTests.lean](../../../proofs/Planning/FixedTests.lean)
checks Mass and Load across transfers, births, conflicting edits and
destruction cascades.

### Joint gauge enumeration

[Gauges.lean](../../../proofs/Planning/Gauges.lean) groups aliases by resolved
subject and gauge. `assignments_exact` proves that varying only mentioned
opaque slots covers every allowed assignment. `derived_exact` checks all
derived clauses on the same completed node.

`Conforms` requires opaque readers to return each node's projections.
For one binding and repaired candidate with valid fixed inputs,
`enumerate_exact` proves agreement with the frame under that premise.
`enumerate_nodup` rules out duplicate views per candidate. [GaugeTests.lean](../../../proofs/Planning/GaugeTests.lean)
checks order and a derived equality that admits three of nine pairs.

## X1-T2.1 Exact successors and frame

**Claim.** For coherent inputs, conforming readers and sufficient work,
X1-D2.4 terminates and enumerates exactly the predictions satisfying the
allocation, frame and joint clauses. A surviving subject keeps each
derived reading whose inputs are unchanged.

**Proof.** [Successors.lean](../../../proofs/Planning/Successors.lean) starts
with one applicable label, scoped filters, a valid role partition and
registered templates assigned only to Create roles. `liveTargets_iff` checks
every template target on the predecessor, even if an effect replaces it.
`bindings_exact` covers all certified allocations and both filters.
`expand_exact` combines native repair over complete vocabularies with
`complete_exact` for fixed inputs and joint gauges. Each loop uses a finite
list. X1-T1.1 gives each assignment a unique derived extension.

`successors_exact` proves both inclusions for finite app domains of numeric
IDs. `x1_t2_1` covers the full Layer 0 domain. [Edges](../../../proofs/Planning/Edges.lean)
specializes the last tuple to X1 with `within_iff` and `edges_exact`.
With acyclic containment and valid aliases, `successor_preserves` establishes
native coherence, the next frontier, fixed input availability, trace extension
and every joint clause. Equal reader inputs, including query membership,
preserve readings. Global uniqueness, metering and Rust correspondence
remain separate from membership.

**Consequences.** At Critical, Up admits Hurt and Sound. Both meet
`AtLeast(Hurt)`, only one meets `AtLeast(Sound)`. Intersecting with
`Set(Hurt)` leaves Hurt. Holding the other subject at Hurt makes equality
true on precisely that branch. If both subjects change, compare the two
final readings in the same candidate. A missing operand fails either
comparison.

In general, let `S` be the set of final readings projected from accepted
successors. A step can establish `AtLeast(t)` exactly when `S` intersects
the upper interval starting at `t`, by X1-D1.3 and exact enumeration.
The lower interval gives the dual result. For comparisons take the joint
projection and intersect it with the operator's relation. With one side
fixed at `v`, equality requires the other to reach that same defined `v`.
Taking the product of separate projections can invent pairs. For example,
two packs sharing a single item cannot both contain its mass.

## X1-T2.2 Preservation of core predictions

**Claim.** For a valid Layer 0 query, embed each schema with its original
result tuple and effects as the prediction. Add no clauses, filters,
templates, fixed fields or gauges. On the common domains, the projected
successors match exactly, including labels, bindings and frontier.

**Proof.** [Core.lean](../../../proofs/Planning/Core.lean) embeds the
original roles and effects. `store_embed` recovers the prefix store.
`predicts_iff` recovers the original binding and C-D3.5 certificate via
`Patch.empty_iff`. The empty frame adds no constraints.
[Preservation.lean](../../../proofs/Planning/Preservation.lean) uses X1-T1.2
for masked guards and X1-T2.1 for unrestricted `post_iff` and `x1_t2_2`.
[Frontier.lean](../../../proofs/Planning/Frontier.lean) proves `common_post` and
`common_route` with the frontier restriction at each occurrence on both sides.

X1 registration can reject a declaration that both sets and removes a
component. No core successor can meet both constraints. Adding a fixed
field can rule out a removal permitted in the embedded vocabulary.

See [bounded evidence and remaining obligations](x1-02-planning.md#evidence-and-limits).
