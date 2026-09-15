# L0. Language coverage audit

> Status: re-scoped to the approved Entity-only core (Layer 0, register step 5,
> approved).
> L0.2 and L0.3 are closed by the core's one-value-sort boundary: the logic has no
> Symbol or Text input to correlate with state or test for equality, so those
> requests have no expression rather than an unproved formula. The no-disjunction
> grammar is approved (L0.4); its discharge policy is recorded at step 5 and
> approved with step 5. The proofs below that factor by sort
> or eliminate Text locals rely on the pre-rewrite T1.4, preserved in git at
> `ebce627`; that theorem is historical and distinct from the current C-T1.4
> renaming-invariance lemma. Sections 1 through 4 are rewritten to the core (the
> C-prefixed theorems, with Section 4's D4/T4 re-anchored to them) and approved.
> L0.5 is decided (register step 6): state is a product of gauge enums, so no
> Symbol or Text state slot is planned; Section 5's observation surface closes as
> C-D1.3 reads plus frontier, with gauge readings an Extension 1 enlargement.

## L0.1 Adequacy criterion

Constructor coverage establishes semantics for the chosen grammar. Functionality
coverage additionally requires each intended condition and effect to have a
representation that preserves its meaning across states and bindings. A change
of public parameter sorts, action identities, or world representation requires
its own argument; it is not automatically a syntax-level convenience.

This audit uses the engine's documented contracts, not the reference app's action
list. [The closed state algebra](../../architecture/affordances.md#a-closed-state-algebra)
and [component-value boundary](../../architecture/agency/preconditions.md#component-values)
explicitly choose categorical relations/component presence, ordered gauges, and
opaque execution for other hard calculations. [Typed signatures](../../architecture/affordance-authoring.md)
also admit Text and Symbol values. No documented requirement establishes generic
Text or Symbol field predicates. That absence does not prove they are unnecessary
for the user's intended API.

| Functionality | Representation or boundary |
| --- | --- |
| Identity, liveness, ownership, containment, control, and locus | Entity terms, functional relations, existence, and derived locus; native consequences in Section 2 |
| Finite relational joins and distinct witnesses | Shared Entity locals and Distinct; witnesses may alias unless excluded |
| Independent categorical flags | Component presence/absence with set/remove effects |
| Choice represented by a category entity | Relation equality, unset, and inequality; category targets are live entities with native lifecycle rules |
| Qualitative progress and endpoints | Out of Layer 0; Extension 1 (ordinal gauges, measure chains, state attributes); no exact magnitude or intermediate target promise |
| Typed payloads and future results | Results are Entity `PlanArgument` values; Text and Symbol are execution-layer payloads the logic never sees; predicates offer Distinct |
| A supplied Symbol/Text value matched to entity state | No Symbol/Text input sort in the core, so no formula expresses it; use category-as-entity or a sensor; L0.2 |
| Equality of arbitrary Text values | No Text sort in the core, so the request is outside the logic; L0.3 |
| General Boolean alternatives | No general disjunction constructor or transparent lowering; standing core boundary; L0.4 |
| Authority, learned cost, arbitrary handler calculations, and cold bytes | Separate contracts, not additional predicate operations |

The [reader implementation](../../../musce_action/src/state.rs) confirms this
boundary: `register_component` reads presence, `register_relation` reads an Entity
target, and `register_symbol_domain` supplies membership and enumeration. It
does not register a Symbol-valued state slot. `Condition` and `Effect` in
[schema.rs](../../../musce_action/src/schema.rs) have no Text/Symbol field slot.
[Cold storage](../../architecture/cold-storage.md) exposes app-owned bytes through
asynchronous operations, not C-D1.3's coherent observation. Reading or displaying
text does not itself require reasoning about its contents.

## L0.2 State and non-Entity inputs cannot be correlated

**Statement.** In the Entity-only core there is no Symbol or Text input to
correlate: every term has sort Entity (C-D1.1), so a state-dependent match on a
non-Entity input has no expression. Closed by the core boundary, not by a formula
theorem.

**Proof (historical).** The pre-rewrite multi-sort language could carry such an
input, and the pre-rewrite T1.4 (git `ebce627`, a sort-split lemma, distinct from
the current C-T1.4 renaming-invariance lemma) factored a formula by sort: all observation
reads occur in the Entity factor; the factor containing a Symbol or Text local `v`
reads no observation; the other factors are fixed. Ordered guards also conjoin such
factors, preserving this form. Authority and domain policies are fixed here, as
required by the query contract. So for fixed registry, query domains, and Entity
bindings, a formula with one varying Symbol or Text input `v` had truth
`A(O) and B(v)` and could not define a state-dependent match with `v`. The Entity-
only core drops the `v` input, so the request is no longer a formula at all.

For a concrete requirement, let an item's category be red or blue and let its
input be a member of that two-member Symbol domain. Matching requires:

| Stored category | Input red | Input blue |
| --- | --- | --- |
| Red | true | false |
| Blue | false | true |

Accepting both diagonal cases forces both state factors and both input factors
true, incorrectly accepting the off-diagonal cases. Thus no such formula existed.
The same argument applied to Text and to a required non-match. It held even if
Entity reads distinguish the category states perfectly.

**Encoding limits.** A `Red` component can express a fixed category test. It cannot
select which component to test from a Symbol input: component, relation, and
gauge identifiers are syntax, not value terms. A gauge reader also receives only
its Entity subject and state, not that input. These encodings did not remove the
factorization above.

An Entity input `category` with `Relation(item, Category, Is(category))` does
express the match. This changes the input sort and adds live category identities.
Encoding a scalar category also requires range and optionality rules; encoding
it with several flags requires the intended exclusivity rule. C-D2's native
consequences do not automatically supply those app invariants.

Splitting the operation into one affordance per finite Symbol member is another
representation, but changes action labels, input choices, and potentially C-D3.8
costs. Query-time filtering of Known inputs does not establish a guard for every
later modeled state. Neither is a transparent replacement for the original
typed schema. A hidden handler check leaves this condition outside planning.

## L0.3 Value equality and payloads

`Distinct` tests inequality. Retaining equal Entity values in result stores and
exclusions does not provide an equality predicate for an author. There is no Text
or Symbol sort in the core (C-D1.1), so the value-equality questions below are
about the pre-rewrite language, preserved in git at `ebce627`; in the core they
have no subject.

**Text non-definability (historical).** Suppose a pre-rewrite formula defined
`x = y` for arbitrary Text inputs. Eliminate Text locals by the pre-rewrite T1.4
(git `ebce627`, whose sort-split lemma retired with the sort). Choose a string `a`
outside its finite
constants and other fixed bindings. The formula must accept `x=y=a`. Its true
ground disequalities cannot include `Distinct(x,y)` or a self-comparison. Replace
`y` with a different fresh string `b`. Every previously true disequality remains
true, while all other sort factors are unchanged. The formula accepts `x!=y`, a
contradiction. For an assumed equality test accepting `x=c`, no true disequality
compares `x` with a fixed value equal to `c`; replacing `x` with a fresh string
preserves every true disequality, disproving equality to a fixed string as well.
A singleton supplied domain can specialize a query,
but did not define equality over the declared Text sort.

**Finite Symbol qualification (historical).** For a pre-rewrite Symbol domain
`|S(d)|=n`, Symbol equality could be expressed
using `n-1` locals, pairwise distinct and each distinct from both compared values.
If the values agree, the other `n-1` members witness the formula. If they differ,
only `n-2` members remain. For `n=1`, the empty conjunction is correct. Equality
to a fixed member needs only inequalities against every other member. This
finite-domain encoding still could not correlate a Symbol input with Entity state.

Text/Symbol may therefore carry instructions, narration, and opaque payloads
without a state-slot extension. However, a typed result alone does not constrain
which state value a handler returned. Likewise, no current effect states that
a Text field was assigned an input or that a returned Symbol equals a field.
If such guarantees are required, both read and outcome/transition meanings need
to be specified. Merely adding a parameter does not establish them.

## L0.4 Boolean structure and the agreed boundary

The language provides existential conjunction and the listed negative atoms,
not arbitrary Boolean composition. This is also explicit in the
[foundational formula design](../../architecture/agency/preconditions.md#conditions).

For example, consider a world with one live entity and two independent ordinary
component flags `A` and `B`. Fix every other read and binding. Entity locals have only that
entity as a witness. Each atom is a constant or a literal on one flag, so every
formula reduces to a conjunction of such literals. None defines `A or B` across
all four flag assignments. Adding a maintained aggregate flag changes the world
representation and requires a maintenance/transition argument.

This does not request unrestricted first-order logic. Finite lists of required
tests already use conjunction, and shared witnesses already express joins. It
does mean that any intended alternative, aggregate, or quantified condition needs
an explicit lowering or a scope decision. Naming reification as a policy does
not prove that every such condition has a faithful encoding.

The no-disjunction grammar is approved (C-D1.4, register steps 1 through 4). The
discharge policy is recorded at step 5, approved with it (README Layer 0
decision list):
discharged per intended condition by a sensor, planner search over action variants,
or app-side goal splitting, with a condition that fits none of these read as
evidence against the boundary rather than as a reason to add a disjunction
constructor.

## L0.5 Consequences and decisions

Sections 1 through 4 are rewritten to the Entity-only core (the C-prefixed
theorems, with Section 4's D4/T4 re-anchored to them) and approved. Their theorems
cover that language; this audit neither
refutes them nor establishes full functionality adequacy.

Decided with the user before Section 5 was written (register step 6): an action
condition does not match a supplied Symbol or Text value against entity state.
State is a product of gauge enums, so categorical state is an Extension 1
state-attribute gauge read, tested by Extension 1 equality atoms. Text is an
execution payload only; no Text equality or stored-content guarantee enters the
logic. No Symbol or Text state slot is planned, so the Section 5 observation
surface closes as C-D1.3 reads plus frontier, with the gauge readings an
Extension 1 enlargement that re-proves the Section 5 sufficiency theorem.

The pre-rewrite alternatives stay available and unneeded: a layer-0 categorical
test uses a `Red` component or an Entity-valued category with
`Relation(item, Category, Is(category))`, with the obligations in L0.2. L0.4's
Boolean boundary also needs confirmation or a proved encoding for each
additional required condition family.

A future Symbol or Text state slot is its own extension and owes a fresh
representation and transition proof; nothing in Layer 0 anticipates it. In the
pre-rewrite language (git `ebce627`) a Symbol state atom would have invalidated the
sort factoring the pre-rewrite T1.4 relied on, and a Text state atom would have
required replacing that lemma's Text-local elimination and the pre-rewrite D3.7
representation. Neither obstruction transfers as a live theorem, because the core
has no such sort; the point that survives is a forward one. Such an extension does
not by itself imply undecidability: with finitely many slots and operations
invariant under consistent renaming of unpinned values, a candidate representation
can retain equality classes across slots, pins, results, and local witnesses, and
would need finite candidate and local-witness enumeration plus truth, transition,
and cost-preservation proofs over the C core, as the register records for a future
Symbol state slot. Arbitrary string computations are a different contract.

## Evidence

Run `python3 docs/proofs/affordance-planning/checks/language_coverage.py`. The
check retains the pre-rewrite multi-sort model, so three of its four functions
witness the historical L0.2/L0.3 arguments (git `ebce627`), not claims about the
Entity-only core. They are kept as executable records of that argument, the way
`checks/extension1_gauges.py` preserves the pre-rewrite gauge checks.

The state/input factor check enumerates all 16 products of two Boolean row and
column factors; none gives the matching or non-matching table. The Text disequality
check covers all 64 conjunctions of disequalities among two Text inputs and one
constant over three distinct strings; none defines input equality or equality to
the constant. The Symbol check verifies the finite-domain equality encoding on 30
pairs over domain sizes 1 through 4. These witness the pre-rewrite factoring
eliminated with the sort.

Only the disjunction check is a live Layer 0 claim: all 16 conjunctions of the four
literals on two independent component flags fail to define disjunction, supporting
the standing L0.4 boundary (C-D1.4 has no disjunction constructor). These checks
support the arguments over the shown domains, not arbitrary-size proof or production
correspondence.
