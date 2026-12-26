# X1 Section 1. State vocabulary and evaluation

> Status: Reviewed in Rust and [Lean](lean-coverage.md#x1-section-1)
> for one observation. [Section 2](x1-02-planning.md#x1-d25-queries-edges-and-goals) covers planner admission.

The [Layer 1 decisions](rework-register.md#layer-1-decisions) extend the
[core language](01-language-and-domains.md) with tests on gauge readings.

## X1-D1.1 Registered vocabulary

Keep C-D1.1 and C-D1.2. Entity is the only term sort. The registry has
finitely many immutable gauge IDs. Each gauge `g` has one kind, a finite
nonempty set `V(g)` of distinct value IDs and one reader.

| Kind | Example | Operations on values |
| --- | --- | --- |
| State attribute | Colour with Red, Blue, Green | Equality and inequality |
| Measure | Health with Depleted < Critical < Hurt < Sound | Equality, inequality and a total order |

Use names for display and search. Resolve a specific target to an `EntityId`.
A component type or its registered ID can constrain candidates. Reference
an earlier result by the producer's `StepId` and the result's `ParameterId`.

`Health` and `Hurt` stand for IDs in the examples. A literal identifies
the pair `(g, v)` with `v ∈ V(g)`. IDs can have a symbolic encoding.
Display labels play no part in resolving a bound ID. A measure
declares its order explicitly, independently of ID encoding. Attributes
have no order. Gauge and value IDs cannot bind a local, fill an action
input or become a result. Raw levels and distances stay outside formulas.
A gauge needs no producing action to appear in a goal.

## X1-D1.2 Observations and readers

An extended observation `X` projects to one coherent core observation
`O` (C-D1.3). For every registered gauge it supplies a function

```text
G_g : I → Option(V(g))
```

For `e` outside the live set `L`, `G_g(e) = None`. A live entity can
also lack a reading. Absence is outside the value set and its order.
A patient at Depleted has a defined reading. A corpse retained as an ECS
entity can still have readings. A destroyed entity has none.
A failing read or a returned value outside `V(g)` is an error.

The same observation rules apply at a live snapshot and a modeled node.

- An opaque reader projects app state to a named value or absence. A
  modeled node supplies that projection for its own state. Consulting the
  live world for a hypothetical reading would bypass the node's changes.
- A derived reader is a function of the subject and declared inputs at
  that node. Inputs can include core reads, fixed component values and
  other gauge readings. A query over entities includes its membership as
  well as the requested data on each match. Recompute membership at the
  node. The formula's witness mask does not filter a reader's inputs.
- Include the gauges used to select query members in the dependency graph.
  The registry rejects unknown dependencies and cycles. Each declaration
  has finitely many dependencies. Evaluate each dependency before its
  consumers. The app supplies terminating, deterministic queries and readers.
  The engine restricts access to declared inputs and checks output membership.

For example, a pack's load can depend on the masses of its contents.
Moving an item between packs changes both membership sets even when every
mass stays fixed. For the same subject, equal inputs, including membership,
must give equal readings. The transition rules must establish the inputs at the
next node, including fixed values on new entities.

## X1-D1.3 Atoms

Keep every C-D1.4 atom. Add the forms below. Let `e` and `t` stand for
resolved entity terms, `a = G_g(e)`, `b = G_g(t)`, and `v ∈ V(g)`.

| Atom | True exactly when |
| --- | --- |
| `Is(e,g,v)` | `a = Some(v)` |
| `IsNot(e,g,v)` | `a ≠ Some(v)` |
| `IsSet(e,g)` | `a ≠ None` |
| `IsUnset(e,g)` | `a = None` |
| `AtLeast(e,g,v)` | `a = Some(u)` and `u ≥ v` |
| `AtMost(e,g,v)` | `a = Some(u)` and `u ≤ v` |
| `Compare(e,g,op,t)` | `a = Some(u)` and `b = Some(w)` and `u op w` |

The threshold forms require a measure. `Compare` uses one gauge on both
subjects. Both kinds admit `=` and `≠`. Only measures admit `<`, `≤`,
`>` and `≥`. The subjects may alias.

- An uncoloured shirt satisfies `IsNot(shirt,Colour,Red)`. Require
  `IsSet` as well to find a shirt of another colour.
- With either colour absent, both `Compare(x,Colour,=,y)` and
  `Compare(x,Colour,≠,y)` are false, even when `x = y`.
- At Hurt, both Health thresholds at Hurt hold. At Depleted,
  `AtMost(e,Health,Depleted)` holds. With no reading it fails.
- `IsUnset` alone cannot distinguish a live subject with no reading from
  a destroyed subject. Add `Exists(e,true)` when that distinction matters.

## X1-D1.4 Validation and evaluation

Use C-D1.2 term scopes, C-D1.5 bindings and C-D1.6 whole-input validation.
Validate each gauge, reader declaration, literal, operator and term before
testing truth, including the second term of a comparison. A colour threshold
is invalid even behind a false guard or over an empty witness domain.
A contradictory conjunction of valid tests is legal.

```text
evaluate(X, eta, formula, policy):
    validate the context, free bindings and all atoms
    D := L or L ∩ K according to this formula's policy
    for each assignment rho in D ^ count(formula.locals):
        resolve terms under eta and rho
        test atoms in order using O for core atoms and X1-D1.3 otherwise
        on the first false atom, continue with the next assignment
        return true
    return false
```

Stop on any validation or encountered read error. Planning must charge
enumeration and reads and propagate exhaustion separately. The truth
definition assumes successful reads and sufficient work. The empty tuple
is the one assignment to zero locals. All locals share the same domain
and repeated occurrences of a local share one identity.

For example, `exists x . Component(x,Shirt,true) and Compare(x,Colour,=,Actor)`
requires a single live witness for both tests. If the only matching shirt
lies outside `K`, the restricted formula is false. The actor is a free term.

## X1-T1.1 Read determinacy

**Claim.** Given fixed core reads, fixed inputs, opaque projections and
conforming readers, every requested gauge reading is uniquely determined
and evaluation of its dependencies terminates.

**Proof.** A nonlive subject gives absence directly. On live subjects the
opaque projections are supplied. Order the finite acyclic graph of derived
gauges by dependency. At each gauge, all predecessor readings have already
been determined on every live subject. Each declared query has finite
membership and terminating reads by X1-D1.2. The reader therefore receives
one input and returns one result in finite time. Induction over the order
gives the claim. Reader conformance remains an app obligation (O1).

## X1-T1.2 Evaluation and preservation of core truth

**Claim.** Assume X1-T1.1, C-D1.5, successful reads and sufficient work.
Validated evaluation terminates and returns true exactly when a satisfying
assignment exists. Every core formula has the same truth
in `X` and its projection `O` with the same bindings and domain.

**Proof.** C-T1.1 resolves each term uniquely. X1-T1.1 and the finite
comparisons of X1-D1.3 decide each added atom. The
[core evaluation proof](01-evaluation-proof.md#c-t13-evaluation-terminates-and-agrees-with-the-semantics)
then applies to the extended atom list. Each assignment succeeds exactly
when every conjunct holds. The finite product enumerates all assignments,
including the empty tuple. With any locals and no witnesses, the product
is empty. For a core formula every test reads only `O`, and projection
preserves the live set. Both evaluations therefore have the same candidate
assignments and agree on each, regardless of enumeration order.

## X1-T1.3 Substitution, scope and renaming

**Claim.** C-T1.2 and C-T1.5 extend to X1 on a fixed observation. C-T1.4
extends under its original hypotheses plus `G'_g(p(e)) = G_g(e)` for
every gauge and subject, with the same registered vocabulary and orders.

**Proof.** Replacing a free term by its bound identity preserves both
operands of every new test. Restriction of the witness domain only removes
assignments. Capture-free local renaming and reordering locals give the
same resolved operands under the corresponding assignments. Reordering
conjuncts preserves truth on successful reads. Under the bijection `p`,
C-T1.4 transports assignments. The extra hypothesis preserves both optional
readings, hence every row of X1-D1.3. This proves both directions.

Renaming here is a bijection between two modeled worlds. Live IDs remain
immutable. A reader choosing Red for even entity IDs and Blue for odd IDs
can change existential truth when a lone witness moves from ID 2 to ID 3.
Determinism alone cannot license C-T3.6. An X1 search using that reduction
must prove the reader property for the bijections it uses.

## Evidence and implementation obligations

Run `python3 docs/proofs/affordance-planning/checks/x1_evaluation.py` from
the root. The [bounded checks](checks/x1_evaluation.py) passed.

- 304 atom cases cover both example vocabularies and absence.
- Six invalid formulas fail both over an empty domain and after a false
  conjunct. Fixtures distinguish nonlive subjects, absent readings,
  failed reads and values outside the gauge's domain.
- 4,096 shirt queries vary live, known and shirt membership for two
  candidates and all optional colours for both candidates and the actor.
  Swapping candidates preserves truth. The ID parity counterexample
  confirms that recomputing a reading can break preservation.

The [Rust evaluator](../../../musce_action/src/state.rs) checks gauge
formulas before enumerating locals. [Readers](../../../musce_action/src/state/gauges.rs)
use declared dependencies at the node. [Rust checks](../../../musce_action/src/state/tests/gauges.rs)
cover missing readings, order, invalid inputs, reader errors and cutoffs.
The [inventory case](../../../musce_ref/src/inventory.rs) compares both
owners before and after a transfer with the live world and a modeled node.
The [planner](../../../musce_agency/src/plan.rs) still excludes gauges
until successor construction and commit validation cover these reads.
