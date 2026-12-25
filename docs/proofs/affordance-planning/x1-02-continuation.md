# X1 Section 2. Conditional exclusions and revalidation

> Status: X1-T2.5 reviewed in Lean and Rust. X1-T2.6 reviewed on paper.

Extend [X1-D2.5 through X1-T2.4](x1-02-planning.md). Revalidation answers
one question. Can the remaining planned labels still reach the goal from
the observed state? It neither chooses alternative actions nor prices them.

## X1-D2.8 Exclusion rules

Keep two lists. The first contains exact actions. The second contains
a finite sequence of rules for the request's actor. Each rule uses a
partial action and an optional formula in the guard scope of `Perform`.
An omitted condition means true. Validate every rule before search,
including unused rules. Check the schema ID, unique input IDs, supplied
types, formula, bindings and witness policy. Omitted inputs are wildcards,
including omitted payload fields. Match supplied payloads literally. Only Entity
inputs are terms in the formula.

Resolve the candidate's complete inputs first. In X1 search, revalidation
and dispatch, check actor and Entity input liveness, the authority gate,
exact resolved exclusions, ordered guards, then conditional exclusions,
in that order. Stop at the first rejection. A skipped test incurs no
charge and cannot report a read error. Validate both lists in full before
search even when an earlier check will always reject a candidate.

Visit conditional rules in request order. For each rule on the candidate's schema:

1. Compare every supplied value with the corresponding resolved value.
   Skip the rule on any difference.
2. Evaluate the condition on the predecessor with the candidate's actor
   and inputs, using the rule's own locals and X1-D1.4 witness policy.
   A true condition excludes the candidate. Stop at the first match.

For a `Perform` goal, test the request only after the candidate passes.
A rule never adds an input candidate. Exact exclusions from C-D3.8 fix
every input and have no condition. An unconditional rule with no supplied
inputs excludes the entire affordance. A rule fixing only the target Carl
excludes attacks on Carl with any weapon. A rule excluding cursed equipment
can cease to match after a modeled action lifts the curse.

Use the same modeled observation as guards and goals. The app supplies
perception, beliefs and the meaning of knowledge. Restricting witnesses
does not hide properties of an already bound subject. To avoid equipment
only when the actor knows of a curse, test an app fact about the actor's
knowledge. A read error stops evaluation. Charge all rule tests and witness
enumeration to the invoking procedure, including rejected candidates.

## X1-T2.5 Preservation of search guarantees

**Claim.** X1-T2.3 holds over the routes allowed by X1-D2.8. X1-T2.4
also holds when its premises include all rule data and dependencies.

**Proof.** For fixed query and predecessor, resolution gives one tuple.
Finite equality tests and X1-T1.2 decide every applicable rule, including
the empty conjunction. Short circuiting on a match decides precisely the
union of forbidden cases on successful reads. Thus each expansion retains
exactly the allowed edges, with costs unchanged on those edges. A rule
reads no future state. Truncating a trace preserves earlier decisions.
The finite tree, queue invariant, cutoff and lower bound arguments of
X1-T2.3 apply to this restricted tree.

Include supplied Entity values, constants, fixed bindings and witness
masks in the named data for X1-T2.4. Its permutation transports resolved
references and fixes supplied identities and payloads. X1-T1.3 preserves
condition truth on transported domains. Each rule therefore gives the same
decision in both directions. No rejection based on a rule at one node
licenses removing that label at every node.

### Coverage

[Query](../../../proofs/Planning/Query.lean) represents a registered schema
by its key, Entity inputs by name and supplied payloads by zero-based
position among payload slots. Registration supplies the vocabulary.
Rust resolves parameter IDs and checks symbol membership in the registry.
[Goals](../../../proofs/Planning/Goals.lean) proves `rules_iff` for validated
rules and includes it in `allowed_iff`. [Work](../../../proofs/Planning/Work.lean)
charges through the first match. [Transport](../../../proofs/Planning/Transport.lean)
fixes rule names and masks in `Laws` and proves `rule` in both directions.
[Exclusions](../../../proofs/Planning/Exclusions.lean) proves `x1_t2_5` for
the extended query. Only the allocation result needs `Transport.Invariant`.
The [Rust tests](../../../musce_agency/src/plan/tests/x1/rules.rs) exercise
skipped reads, errors, witness masks, changing predecessors and the work
to validate and match a wide signature.

## X1-D2.9 Revalidate a fixed sequence

Take a valid post-commit observation and frontier, the executed prefix
and its actual occurrence store with the active roles of each outcome,
and the remaining labels in order.
Use the original occurrence numbers. The root need not be reachable by
the predictions for the executed prefix. Fix the registry, request goal,
input eligibility, formula policies, exclusions and authority for this
check. Use the current observation and authority at its start. Keep the
original horizon and count the prefix toward it. Validate this context
and the label scopes under the original declarations.

The procedure starts after [execution](x1-03-execution.md) has checked
achievement. A success needs a nonempty witness starting at this root.
On the returned branch stop at the first achievement and discard the
unused labels. Another branch may reach the goal sooner. The driver
will check actual achievement again.

```text
visit(node, remaining):
    if remaining is empty: return Unsupported
    a = first remaining label
    resolve a against node.store
    if a needs a role absent from a valid actual outcome: return Unsupported
    if a is inapplicable at node under X1-D2.5 and X1-D2.8: return Unsupported
    for child in X1-D2.4(node, a):
        if the edge achieves the goal: return Witness(edge)
        suffix = visit(child, remaining after a)
        if suffix is a witness: return Witness(edge followed by suffix)
    return Unsupported
```

For a state goal evaluate the child. For `Perform` match the action on
the incoming edge and test its constraint on the parent. Enforce the
terminal payload rule of X1-D2.5. Do not substitute a new Known argument
or another role for a missing input. A malformed reference, lost promised
binding, or failure of validation or reading is an error. Each branch
extends its own store. No hypothetical binding enters the actual store.

Use a separate app allowance within the engine's work limit. D4.5 charges
apply before validation, calls, iterations, resolution, comparisons,
successor construction, witness construction and reads. Charge even a
rejected choice. Commit the witness only when complete. A failed charge
returns `Exhausted` with the exhausted allowance. Zero budget skips the
check. An encountered error aborts the whole check. No search weights,
improvement budget or plan cap participate.

## X1-T2.6 Soundness and completeness of revalidation

**Claim.** Given the stated inputs and conforming evaluators, a returned
witness reaches the goal via a nonempty prefix of the fixed labels.
A completed negative check rules out every such witness. The procedure
terminates, and a cutoff gives no negative conclusion.

**Proof.** Induct on the number of labels left. Zero admits no nonempty
prefix. Otherwise any witness must start with the specified label, its
unique resolved arguments and a permitted edge. An absent actual role
leaves no resolution. X1-T2.5 and X1-T2.1 test exactly the permitted
choices and enumerate all their children. Each successful first edge
supplies a witness directly. Every longer first achievement factors into
one such edge and a shorter witness at that child, which induction finds.
Conversely, prepending the tested edge to a recursive witness gives the
claimed prefix with the correct bindings. A failed branch changes no
sibling. Finite branching and decreasing length give termination. Charges
can interrupt the traversal before it proves absence. Only a finished
witness licenses retention.

This proof uses exact successors. Canonicalization at a new root would
also have to preserve the actual store, including ordinary results that
name future identities. X1-T2.4 at the original query root alone gives
no such permission.

See [bounded evidence](x1-03-proof.md#evidence-and-limits).
