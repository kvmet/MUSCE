# 1. Evaluation proof

> Status: T1.1 through T1.5 reviewed under their stated assumptions, and T1.4
> also has a bounded model check. Production correspondence remains open. These
> proofs are not machine checked.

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

## T1.4 Sort factoring and Text elimination

**Statement.** Group a formula's locals and atoms by sort; the proof below shows
that the terms of each atom share one sort. The formula is true exactly when
every group's own existential formula is true. Two corollaries follow:

- **A.** A Symbol or Text group reads no observation. Its truth depends only on
  `eta`, constants, and the registered members `S(d)`, not on `O` or on a
  knowledge set `K`.
- **B.** The Text group is true exactly when its atoms without locals are true
  and it contains no atom `Distinct(z,z)` for a Text local `z`.

Every formula is therefore equivalent to one without Text locals, which T1.3
evaluates.

**Assumptions.** D1.6 has validated the formula. Domains are selected as in
D1.5, including any knowledge policy on Entity domains. Text is the infinite set
of finite UTF-8 strings.

**Proof.** D1.4 gives every term of every atom other than Distinct sort Entity,
and D1.6 checks it. D1.6 also checks that Distinct compares two terms of equal
sorts. So the terms of each atom share one sort, and each atom mentions only
locals of that sort. Put each atom in the group of that sort.

D1.5 draws `rho` from a product of domains, and each local's domain depends only
on its sort, `O`, and `K`, never on another local's value. Regroup that product
by sort. Each atom's truth depends on `rho` only through its own group's part,
so `rho` satisfies every atom exactly when each part satisfies its group's atoms.
A product therefore contains a satisfying assignment exactly when every factor
contains one. If at least one Entity local is declared and its domain is empty,
the Entity assignment factor is empty, so the product has no satisfying
assignment. With no Entity locals, that factor contains the empty assignment;
any ground Entity atoms still determine whether that assignment satisfies the
Entity group.

For A: a Symbol or Text group contains only Distinct atoms, which compare
resolved tagged values. D1.5 fixes the domains `S(d)` and Text independently of
`O` and `K`. No atom or domain in the group reads `O`.

For B: an atom `Distinct(z,z)` is false under every assignment, and an atom
without locals does not depend on `rho`. For the converse, assume neither
obstacle is present. Let `B` be the finite set of Text values of the constants
and free bindings in the group. Assign the Text locals pairwise distinct strings
outside `B`. Such strings exist because Text is infinite. Every remaining atom
has a local on at least one side. If both sides are locals, they are different
locals, so their values differ. Otherwise the other side's value is in `B` and
the local's value is not. Every atom holds.

To eliminate the Text locals, remove them and every atom that mentions one. If a
removed atom had the form `Distinct(z,z)`, add `Distinct(Actor, Actor)`, which is
false. The result is in the grammar, has only finite domains, and by the
factoring and B has the same truth. This rewrite is syntactic: it reads neither
`O` nor `eta`, so one rewrite serves every observation and binding.

**Checked domain.** From the repository root:
`python3 docs/proofs/affordance-planning/checks/sort_split.py 200000 SEED` for
SEED 1, 2, and 3 found no counterexample in 600,000 random trials. Each trial
draws a formula, an observation, a binding, and a knowledge set. The check models
D1.3 through D1.5 directly; it does not exercise the Rust code. It covers
5 identities, 2 relations, 2 components, one gauge with readings in
`{None, 0, 1, 128, 254, 255}`, symbol domains of sizes 1, 2, and 3, 2 Text
constants, 0 to 4 locals, 0 to 5 atoms, and both canonical and knowledge-scoped
Entity domains. Its reference truth ranges Text locals over `B` plus `n` fresh
strings and over `B` plus `n + 3` fresh strings, where `n` is the number of Text
locals. Both agree with the factored truth and with the rewritten formula that
has no Text locals. The check does not evaluate over infinite Text. Three mutants
each break one proof step: the check detects each one in every seed. A finite
check supports the proof; it does not replace it.

**Implementation obligation.** Fresh strings outside `B` witness formula truth
only. They are not action inputs or predictions of a handler's output. The
result assumes resolved bindings. A PlanArgument ResultRef of Symbol or Text
sort has no value until execution. No transition can change a Distinct atom on
it, but its truth is still unknown at plan time. Section 3 owns that case, as
well as Text-sensitive costs and exclusions.

This result holds for the grammar in D1.4, where every atom other than Distinct
takes only Entity terms. An atom that reads a Symbol or Text value out of state
would void Corollary A for that sort, and Corollary B for Text. The
[L0 audit](language-coverage-audit.md) establishes the expressiveness limits;
the intended-functionality decisions remain open.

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
