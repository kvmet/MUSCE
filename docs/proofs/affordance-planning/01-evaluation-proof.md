# 1. Evaluation proof (Layer 0)

> Status: written; critical review of C-T1.1 through C-T1.5 is recorded in the
> [rework register](obligations.md#layer-0-rework-register). Production
> correspondence remains open. These proofs are not machine checked.

These theorems use the [language and domains](01-language-and-domains.md).

## C-T1.1 Unique resolution

**Statement.** Every term admitted by C-D1.6 resolves, under a matching
environment and local assignment, to exactly one Entity value.

**Assumptions.** C-D1.1, C-D1.2, C-D1.5, and C-D1.6 hold; each referenced
local is bound.

**Proof.** Case analysis exhausts Term. Actor selects one binding. Input and
Result select one unique declaration of the required mode and its binding.
Local selects this formula's unique declaration and its assignment. Constant
selects its own identity. The cases are disjoint and each yields one value.

**Implementation obligation.** Translate stable parameter identifiers to their
declared mode and slot. Do not infer identity from label or declaration order.

## C-T1.2 Substitution preserves meaning

**Statement.** Replace any selected free terms with constants equal to their
values in `eta`. Formula truth is unchanged in the same observation and
domains.

**Assumptions.** The formula is validated; substitution does not replace or
capture bound locals. Witness domains remain fixed.

**Proof.** C-T1.1 gives the same value before and after each replacement. Each
C-D1.4 atom reads the same functions at the same values, so its truth is
unchanged. For every local assignment all conjuncts therefore agree, and
quantifying over the same assignments preserves agreement.

**Implementation obligation.** Replacing a local with a candidate constant is
a different operation: it must also retain membership in the formula's domain.
A dead constant cannot witness an existential merely because its negative
component or relation tests hold.

## C-T1.3 Evaluation terminates and agrees with the semantics

**Statement.** The procedure below returns true exactly when the formula
satisfies C-D1.5, and it terminates for every observation under either
admitted domain policy.

```text
evaluate_validated(O, eta, formula, domain):
    visit(i, rho):
        if i == count(formula.locals):
            return all(atom_truth(O, eta, rho, a) for a in formula.atoms)
        for v in domain:
            if visit(i + 1, rho extended with x_i = v):
                return true
        return false
    return visit(0, empty_assignment)
```

**Assumptions.** Validation has completed independently of this procedure. The
domain is the formula's domain under C-D1.5, so it is finite with a terminating
enumeration of exactly its members. Atomic reads satisfy C-D1.3.

**Proof.** Induct on the number of unbound locals. With none left, C-T1.1
resolves every term and C-D1.4 supplies each atom's truth; induction on the
finite atom list proves that `all` equals conjunction, including the empty
list. In the induction step, the recursive call is true exactly when a chosen
value has a satisfying extension, by the hypothesis, so enumerating the
complete domain returns true exactly when such a value exists. An empty domain
yields false. Each call reduces the remaining local count over a finite
domain and atom list, so the call tree is finite.

**Implementation obligation.** Keep local assignments scoped to each recursion
branch. Validate before short circuiting and propagate any operational read
error (L3). Planning must meter enumeration rather than treating this finite
tree as cheap.

## C-T1.4 Renaming invariance

**Statement.** Let `p` be a bijection of `I` that fixes the value of every free
term and of every `Constant` that occurs in the formula, so `p(i) = i` for each
constant's identity `i`. Let `O'` be the observation with `L' = p(L)`,
`R'_r(p(i)) = p(R_r(i))` for every relation `r` and identity `i`,
`C'_c(p(i)) = C_c(i)` for every component `c`, and `Loc'(p(i)) = p(Loc(i))`;
under a knowledge-scoped policy the knowledge sets likewise satisfy
`K' = p(K)`. Then `O, eta` satisfies a formula exactly when `O', eta` does.

**Assumptions.** The same validated formula and free environment. A `Constant`
is a closed term whose value an author fixed (C-D1.2), so it is not a binding
`eta` varies; the statement pins each such identity under `p` explicitly, because
elsewhere "free term" is read against "constant" (C-D1.5) and a moved constant
would change formula truth. Registered vocabulary is unchanged: `p` relabels
identities, not relation or component identifiers. `p` extends to optional values
by `p(None) = None`.

**Proof.** `p` restricts to a bijection `L -> L'`, and to a bijection
`L intersect K -> L' intersect K'` under a knowledge-scoped policy, so it
extends to a bijection `rho -> p o rho` on local assignments. Case check on
the nine atoms: each reads only registered functions of resolved terms, and
every read is covariant under `p`, so an atom is true under `rho` in `O` exactly
when it is true under `p o rho` in `O'`. Free terms and each formula constant are
unchanged because `p` fixes them, and `Distinct` is preserved because `p` is
injective. A satisfying assignment exists for one observation exactly when its
image satisfies the other.

**Consequence.** Truth distinguishes identities only through the free-term and
formula-constant values and the relational structure around them, never through
names. Relabeling identities by any bijection that fixes the free terms and every
formula constant leaves every formula's truth unchanged. A search may therefore
not conclude differently about two observations that differ only by such a
relabeling, subject to Sections 3 and 4's additional conditions: C-T3.4 grants
that preservation over a completed trace only to a bijection that is also the
identity on the query's constants, known values, and bound results, fixes the
frontier, and transports every state to a well-formed state.

**Implementation obligation.** This theorem licenses relabeling only, not
merging. Merging even perfectly indistinguishable live identities is not
truth-preserving: in an observation whose only live entities are twins `a` and
`b`, `exists x, y . Distinct(x, y)` is true, and it is false once they are
merged into one witness ([checks/reduction.py](checks/reduction.py)). C-T3.4
supplies the separate relabeling lemma and the required conditions on any
sound merge: fix `N union B union E`, keep every participating atom's truth,
and leave each formula domain the witnesses its formulas demand (bounded
uniformly by `min(|D|, W)` across formula sets, not per query). Whether a
precise criterion exists that suffices is open (C-D3.7). Pinning one extra
identity makes the observation
strictly stronger, a strengthening no theorem in this package covers.

## C-T1.5 Domain restriction and scope

**Statement.** Restricting a formula's domain can only remove satisfying
assignments. In particular, knowledge-scoped truth implies canonical truth.
Consistent local renaming, reordering local declarations, and reordering
conjuncts preserve truth.

**Assumptions.** The same validated atom meanings and free environment.
Renaming is injective and capture-free; the formula retains its domain.

**Proof.** A product of subset domains is a subset of the original product, so
every restricted satisfying assignment is an original one. Renaming and
reordering induce bijections on assignments with identical resolved values,
and conjunct reordering preserves conjunction. These maps also cover unused
locals and empty domains. No converse follows: the only satisfying entity may
be live but outside knowledge.

**Implementation obligation.** A new evaluation must obtain current live
domains. Destroying a witness can falsify a formula; creating one can make it
true. Two guards may choose different witnesses even if their local labels
match.
