# 1. Evaluation proof

> Status: T1.1 through T1.5 reviewed under their stated assumptions. Production
> correspondence remains open. These proofs are not machine checked.

These theorems use the [language and domains](01-language-and-domains.md).

## T1.1 Unique typed resolution

**Statement.** Every term admitted by D1.6 has one declared sort. Under a matching
environment and local assignment it resolves to exactly one value of that sort.

**Assumptions.** D1.1, D1.2, D1.5, and D1.6 hold; each referenced local is bound.

**Proof.** Case analysis exhausts Term. Actor selects one Entity binding. Input
and Result select one unique declaration of the required mode and its one typed
binding. Local selects one declaration in this formula and its binding. Constant
selects its own tagged value, with Symbol membership already checked. The cases
are disjoint, and each selects exactly one value of its declared sort.

**Implementation obligation.** Translate stable parameter identifiers to their
declared mode and slot. Do not infer identity from label or declaration order.

## T1.2 Substitution preserves meaning

**Statement.** Replace any selected free terms with constants equal to their
values in `eta`. Formula truth is unchanged in the same observation and domains.

**Assumptions.** The formula is validated; substitution preserves sorts and does
not replace or capture bound locals. Witness domains remain fixed.

**Proof.** T1.1 gives the same value before and after each replacement. Each atom
in D1.4 reads the same functions at the same values, so its truth is unchanged.
For every local assignment all conjuncts therefore agree. Quantifying over the
same assignments preserves agreement for the complete formula.

**Implementation obligation.** Replacing a local with a candidate constant is a
different operation: it must also retain membership in that local's domain. A
dead constant cannot witness an Entity existential merely because its negative
component or relation tests hold.

## T1.3 Evaluation of finite witness domains

**Statement.** The following procedure returns true exactly when the formula
satisfies D1.5, and terminates for finite local domains.

```text
evaluate_validated(O, eta, formula, domains):
    visit(i, rho):
        if i == count(formula.locals):
            return all(atom_truth(O, eta, rho, a) for a in formula.atoms)
        x = formula.locals[i]
        for v in domains[x]:
            if visit(i + 1, rho extended with x = v):
                return true
        return false
    return visit(0, empty_assignment)
```

**Assumptions.** Validation has completed independently of this procedure. Each
domain has a finite, terminating enumeration of exactly its members. Atomic reads
satisfy D1.3.

**Proof.** Induct on the number of unbound locals. With none left, T1.1 resolves
every term and D1.4 supplies each atom's truth. Induction on the finite atom list
proves that `all` equals conjunction, including the empty list. For the induction
step, the recursive call is true exactly when a chosen value has a satisfying
extension, by the hypothesis. Enumerating the complete domain therefore returns
true exactly when such a value exists. An empty domain yields false. Each call
reduces the remaining local count, and each domain and atom list is finite, so
the call tree is finite. Total atomic reads complete the termination argument.

**Implementation obligation.** Keep local assignments scoped to each recursion
branch. Validate before short circuiting; propagate any operational read error.
Planning must meter enumeration rather than treating this finite tree as cheap.

## T1.4 Finite evaluation of Text locals

**Statement.** For a fixed formula and environment, Text locals can be evaluated
using a finite representative domain without changing truth.

**Assumptions.** Text appears only in same-sort Distinct atoms. Let `B` be the
finite set of Text values in constants and available free bindings. Let `n` be
the number of Text locals. Choose `n` distinct strings outside `B`, a set `F`.
Use `B union F` for each Text local, with other domains unchanged.
Construct `F` by enumerating strings in length order, then byte order, and taking
the first `n` values outside `B`.

**Proof.** Every representative assignment is an actual Text assignment, so
restricted truth implies full truth. Conversely, take a satisfying full
assignment. Keep every value in `B` unchanged. Partition the other Text-local
values by equality. There are at most `n` such classes, so assign a distinct
member of `F` to each class. This preserves equality and inequality between all
Text terms and leaves other atoms unchanged. The resulting representative
assignment satisfies the same formula. Finite UTF-8 strings form an infinite
set, so the finite choice of `F` exists. T1.3 now supplies a terminating evaluator.

**Implementation obligation.** These representatives witness formula truth. They
are not invented action inputs or predictions of a handler's output. This lemma
does not cover Text-sensitive costs, exclusions, result binding, or arbitrary
predicates on string content. Section 3 must prove any planning quotient apart
from this local evaluation result.

## T1.5 Domain restriction and scope

**Statement.** Restricting local domains can only remove satisfying assignments.
In particular, knowledge-scoped truth implies canonical truth. Consistent local
renaming and reordering the local declarations or conjuncts preserve truth.

**Assumptions.** The same validated atom meanings and free environment are used.
Renaming is injective and capture-free; each local retains its domain.

**Proof.** A product of subset domains is a subset of the original product. Every
restricted satisfying assignment is therefore an original one. Renaming and
declaration reordering induce bijections on assignments with identical resolved
values. Conjunct reordering preserves conjunction. These maps also cover unused
locals and empty domains. No converse to domain restriction follows: the only
satisfying entity may be live but outside knowledge.

**Implementation obligation.** A new evaluation must obtain current live domains.
Destroying a witness can falsify a formula; creating one can make it true. Two
guards may choose different witnesses even if their local labels match.
