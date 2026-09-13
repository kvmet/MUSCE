# L0. Language coverage audit

> Status: audit reviewed. The existing proofs remain conditional on D1's language.
> Intended-functionality decisions below remain open; no language change is approved.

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
| Qualitative progress and endpoints | Optional ordinal gauges, Up/Down, Min/Max, and availability; no exact magnitude or intermediate target promise |
| Typed payloads and future results | Text/Symbol inputs, results, constants, and PlanArgument; binding identity is retained, while predicates offer Distinct |
| A supplied Symbol/Text value matched to entity state | Not definable in one current schema; L0.2 |
| Equality of arbitrary Text values | Not definable as a current formula; L0.3 |
| General Boolean alternatives | No general disjunction constructor or transparent lowering; L0.4 |
| Authority, learned cost, arbitrary handler calculations, and cold bytes | Separate contracts, not additional predicate operations |

The [reader implementation](../../../musce_action/src/state.rs) confirms this
boundary: `register_component` reads presence, `register_relation` reads an Entity
target, and `register_symbol_domain` supplies membership and enumeration. It
does not register a Symbol-valued state slot. `Condition` and `Effect` in
[schema.rs](../../../musce_action/src/schema.rs) have no Text/Symbol field slot.
[Cold storage](../../architecture/cold-storage.md) exposes app-owned bytes through
asynchronous operations, not D1.3's coherent observation. Reading or displaying
text does not itself require reasoning about its contents.

## L0.2 State and non-Entity inputs cannot be correlated

**Statement.** For fixed registry, query domains, Entity bindings, and other free
bindings, a D1 formula with one varying Symbol or Text input `v` has truth
`A(O) and B(v)`. It cannot define a state-dependent match with `v`.

**Proof.** T1.4 factors the formula by sort. All observation reads occur in the
Entity factor; the factor containing `v` reads no observation. The other factors
are fixed. Ordered guards also conjoin such factors, preserving this form.
Authority and domain policies are fixed here, as required by the query contract.

For a concrete requirement, let an item's category be red or blue and let its
input be a member of that two-member Symbol domain. Matching requires:

| Stored category | Input red | Input blue |
| --- | --- | --- |
| Red | true | false |
| Blue | false | true |

Accepting both diagonal cases forces both state factors and both input factors
true, incorrectly accepting the off-diagonal cases. Thus no such formula exists.
The same argument applies to Text and to a required non-match. It holds even if
Entity reads distinguish the category states perfectly.

**Encoding limits.** A `Red` component can express a fixed category test. It cannot
select which component to test from a Symbol input: component, relation, and
gauge identifiers are syntax, not value terms. A gauge reader also receives only
its Entity subject and state, not that input. These encodings do not remove the
factorization above.

An Entity input `category` with `Relation(item, Category, Is(category))` does
express the match. This changes the input sort and adds live category identities.
Encoding a scalar category also requires range and optionality rules; encoding
it with several flags requires the intended exclusivity rule. D2's general native
invariants do not automatically supply those app invariants.

Splitting the operation into one affordance per finite Symbol member is another
representation, but changes action labels, input choices, and potentially D3.8
costs. Query-time filtering of Known inputs does not establish a guard for every
later modeled state. Neither is a transparent replacement for the original
typed schema. A hidden handler check leaves this condition outside planning.

## L0.3 Value equality and payloads

`Distinct` tests inequality. Retaining equal Values in result stores and exclusions
does not provide an equality predicate for an author.

**Text non-definability.** Suppose a formula defines `x = y` for arbitrary Text
inputs. Eliminate Text locals by T1.4. Choose a string `a` outside its finite
constants and other fixed bindings. The formula must accept `x=y=a`. Its true
ground disequalities cannot include `Distinct(x,y)` or a self-comparison. Replace
`y` with a different fresh string `b`. Every previously true disequality remains
true, while all other sort factors are unchanged. The formula accepts `x!=y`, a
contradiction. For an assumed equality test accepting `x=c`, no true disequality
compares `x` with a fixed value equal to `c`; replacing `x` with a fresh string
preserves every true disequality, disproving equality to a fixed string as well.
A singleton supplied domain can specialize a query,
but does not define equality over the declared Text sort.

**Finite Symbol qualification.** For `|S(d)|=n`, Symbol equality can be expressed
using `n-1` locals, pairwise distinct and each distinct from both compared values.
If the values agree, the other `n-1` members witness the formula. If they differ,
only `n-2` members remain. For `n=1`, the empty conjunction is correct. Equality
to a fixed member needs only inequalities against every other member. This
finite-domain encoding still cannot correlate a Symbol input with Entity state.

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

## L0.5 Consequences and decisions

Sections 1 through 4 are unchanged. Their theorems cover the declared language;
this audit neither refutes them nor establishes full functionality adequacy.

Before fixing Section 5's observation surface, decide whether an action must
support a condition such as `item.category = requested: Symbol(Color)` while
retaining that typed signature. The current representation cannot do so. Using
Entity-valued categories is a concrete alternative, with the obligations in L0.2.
Then settle whether Text is only a payload or must support equality and stored
content guarantees. L0.4's Boolean boundary also needs confirmation or a proved
encoding for each additional required condition family.

A Symbol state atom would invalidate T1.4's sort factoring and Symbol corollary;
its finite domain does not by itself invalidate the Text representation. A Text
state atom would require replacing the current Text-local elimination and D3.7
representation. It does not by itself imply undecidability: with finitely many
Text slots and operations invariant under consistent renaming of unpinned Text
values, a candidate representation can retain equality classes across slots,
pins, results, and local witnesses. That extension needs finite candidate and
local-witness enumeration, with an evaluation proof replacing T1.4's elimination,
and truth, transition, and cost-preservation proofs. Needed initial reads must
terminate; modeled reads and callbacks must respect the represented classes.
Arbitrary string computations are a different contract.

## Evidence

Run `python3 docs/proofs/affordance-planning/checks/language_coverage.py`.
The bounded check enumerates all 16 products of two Boolean row and column
factors; none gives the matching or non-matching table. It checks all 64
conjunctions of disequalities among two Text inputs and one constant over three
distinct strings; none defines input equality or equality to the constant.
It verifies the finite Symbol equality encoding on 30 pairs over domain sizes
1 through 4, and all 16 conjunctions of the four literals on two flags fail to
define disjunction. These checks support the arguments, not arbitrary-size proof
or production correspondence.
