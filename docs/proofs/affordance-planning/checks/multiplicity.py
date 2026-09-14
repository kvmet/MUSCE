"""Bounded checks for C-T3.4 and C-D3.7: a relabeling fixing the named
identities preserves formula truth on a completed trace, the witness floor
blocks merges below the query's demand, the structure condition is required, a
completed-trace relabeling need not preserve a prefix's continuations, and two
merges that satisfy C-D3.7 conditions 1 and 3 still flip truth, so condition 2
is load-bearing. Run from any directory. Entity-only core; relation reads stand
in for the analogous locus and component reads."""

from inspect import getsource
from itertools import combinations, permutations, product

SIZE = 4
ACTOR = 0


def mutated(function, old, new):
    source = getsource(function)
    assert source.count(old) == 1, (function.__name__, old)
    namespace = dict(globals())
    exec(compile(source.replace(old, new), f"<mutant:{function.__name__}>", "exec"), namespace)
    return namespace[function.__name__]


def powerset(items):
    items = sorted(items)
    for size in range(len(items) + 1):
        for chosen in combinations(items, size):
            yield frozenset(chosen)


def obs(live, rel):
    return {"live": frozenset(live), "rel": {i: rel.get(i) for i in range(SIZE)}}


def domain(o, K):
    return o["live"] if K is None else o["live"] & frozenset(K)


def atom_truth(o, values, atom):
    kind = atom[0]
    if kind == "distinct":
        _, i, j = atom
        return values[i] != values[j]
    if kind == "distinct_const":
        return values[0] != atom[1]
    if kind == "rel_of":
        return o["rel"].get(atom[1]) == values[atom[2]]
    if kind == "rel_is_local":
        return o["rel"].get(ACTOR) == values[atom[1]]
    if kind == "rel_const":
        return o["rel"].get(ACTOR) == atom[1]
    raise ValueError(atom)


def evaluate(o, K, formula):
    count, atoms = formula
    for values in product(sorted(domain(o, K)), repeat=count):
        if all(atom_truth(o, values, a) for a in atoms):
            return True
    return False


def distinct_chain(k):
    return (k, [("distinct", i, j) for i in range(k) for j in range(i + 1, k)])


REL_IS = (1, [("rel_is_local", 0)])


def rel_const(c):
    return (0, [("rel_const", c)])


def relabel(o, perm):
    live = frozenset(perm[i] for i in o["live"])
    rel = {}
    for i in range(SIZE):
        target = o["rel"].get(i)
        rel[perm[i]] = None if target is None else perm[target]
    return {"live": live, "rel": rel}


def drop_witness(o, x):
    live = frozenset(i for i in o["live"] if i != x)
    rel = {i: (None if o["rel"].get(i) == x else o["rel"].get(i)) for i in range(SIZE)}
    return {"live": live, "rel": rel}


def merge(o, x, y):
    # Covariant transport under the non-injective map x -> y, identity elsewhere.
    def move(i):
        return y if i == x else i

    live = frozenset(move(i) for i in o["live"])
    rel = {}
    for i in range(SIZE):
        target = o["rel"].get(i)
        rel[move(i)] = None if target is None else move(target)
    return {"live": live, "rel": rel}


def check_relabel():
    # A reduction that is an automorphism fixing the named identities (here the
    # actor and the constant 1, the formula's only free terms) preserves every
    # participating formula.
    formulas = [distinct_chain(2), REL_IS, rel_const(1)]
    fix = {ACTOR, 1}
    perms = [
        {**{i: i for i in fix}, **dict(zip([2, 3], order))}
        for order in permutations([2, 3])
    ]
    triples = mismatches = 0
    for live in powerset(range(SIZE)):
        for target in [None, *[i for i in range(SIZE) if i in live]]:
            base = obs(live, {0: target})
            for perm in perms:
                moved = relabel(base, perm)
                for formula in formulas:
                    triples += 1
                    if evaluate(base, None, formula) != evaluate(moved, None, formula):
                        mismatches += 1
    assert mismatches == 0, f"{mismatches} relabeling mismatches"
    return triples


def check_floor():
    # The floor is per query domain D = L intersect K, and counts live witnesses
    # up to the witness demand W.
    live = {0, 1, 2, 3}
    for demand in (1, 2, 3):
        formula = distinct_chain(demand)
        # A domain of exactly `demand` witnesses satisfies it.
        mask = [i for i in (1, 2, 3)][:demand]
        base = obs(live, {})
        assert evaluate(base, mask, formula), (demand, "exactly-demand domain false")
        # A below-floor merge leaves one fewer live witness in D, modeled here by
        # dropping one: the count effect on the domain is identical.
        merged = drop_witness(base, mask[-1])
        assert not evaluate(merged, mask, formula), (demand, "below-floor merge kept truth")
    # Keeping at least `demand` witnesses preserves it (reduction respects floor).
    kept = drop_witness(obs(live, {}), 3)
    assert evaluate(kept, [1, 2, 3], distinct_chain(2)), "floor-respecting merge flipped"
    # Dropping a live identity outside the domain changes no demand: the floor is
    # per query domain, not per whole live set.
    base = obs(live, {})
    masked_out = drop_witness(base, 3)
    assert evaluate(masked_out, [1, 2], distinct_chain(2)) == evaluate(
        base, [1, 2], distinct_chain(2)
    ), "off-domain drop changed demand truth"


def check_structure():
    # Equal live counts, but a named identity reads a different relation target:
    # preserving counts alone is not enough.
    reads_target = obs({0, 1}, {0: 1})
    reads_none = obs({0, 1}, {0: None})
    assert domain(reads_target, None) == domain(reads_none, None), "counts not equal"
    assert evaluate(reads_target, None, rel_const(1))
    assert not evaluate(reads_none, None, rel_const(1)), "structure change went unnoticed"


def check_prefix():
    # The completed-trace relabeling fixes B, which lists future Create
    # identities only once the trace ends; a prefix does not know that set.
    # F = 2, live {1}, and an earlier ordinary result holds the unallocated
    # identity 2. Swapping 2 and the allocator maximum M fixes every currently
    # named identity, keeps the live reads, and keeps every state well-formed,
    # yet continuation sets differ: the original prefix can Create 2 and pass a
    # liveness check on that stored result, and the renamed prefix cannot,
    # because allocation issues only the interval below M.
    frontier, maximum, stored = 2, 4, 2
    live = frozenset({1})
    assert stored not in live and frontier <= stored < maximum, "prefix premise false"
    assert all(i < frontier for i in live), "prefix not well-formed"

    def creatable(value):
        # Some continuation's Create allocates value exactly when it lies in the
        # interval the C-D3.4 allocator can still issue, after which a later
        # action resolves the stored result to a live input.
        return frontier <= value < maximum

    assert creatable(stored), "original prefix cannot create its stored value"
    assert not creatable(maximum), "renamed prefix can still create its stored value"


def check_merge():
    # Merge-onto-named over the canonical live domain D = L = {0, 1}, with the
    # formula exists x . Distinct(x, 0), so the only named identity is the actor
    # and identity 1 is anonymous. Condition 1 holds: the map 1 -> 0 is the
    # identity on the named set {actor 0}. Condition 3 holds: demand 1, floor
    # min(2, 1) = 1, and the image keeps one live witness. Truth still flips:
    # the merged witness was 0's only Distinct partner. Condition 2 is what
    # fails here: no surviving identity is distinct from 0. A knowledge-mask
    # fixture naming the merged witness would violate condition 1 instead.
    moved = {i: (0 if i == 1 else i) for i in range(SIZE)}
    assert moved[ACTOR] == ACTOR, "condition 1 (fix named) broken"
    base = obs({0, 1}, {})
    formula = (1, [("distinct_const", 0)])
    assert len(base["live"]) >= min(2, 1), "floor premise false"
    assert evaluate(base, None, formula), "merge-onto-named premise false"
    merged = merge(base, 1, 0)
    assert len(merged["live"]) >= min(1, 1), "floor not preserved by merge"
    assert evaluate(merged, None, formula) is False, "merge-onto-named went unnoticed"
    # Read disagreement. Condition 1 holds: the map 1 -> 2 is the identity on the
    # readers {0, 3}. Condition 3 holds: demand 2, floor min(4, 2) = 2, and three
    # live witnesses remain. Truth flips because no distinct pair of read targets
    # survives: condition 2's read agreement is again the only blocker.
    moved = {i: (2 if i == 1 else i) for i in range(SIZE)}
    assert all(moved[i] == i for i in {ACTOR, 3}), "condition 1 (fix named) broken"
    base = obs({0, 1, 2, 3}, {0: 1, 3: 2})
    formula = (2, [("rel_of", 0, 0), ("rel_of", 3, 1), ("distinct", 0, 1)])
    assert len(base["live"]) >= min(4, 2), "floor premise false"
    assert evaluate(base, None, formula), "read-disagreement premise false"
    merged = merge(base, 1, 2)
    assert len(merged["live"]) >= min(3, 2), "floor not preserved by merge"
    assert evaluate(merged, None, formula) is False, "read disagreement went unnoticed"


def check_mutants():
    global relabel, drop_witness, merge, check_prefix
    caught = 0

    original = relabel
    relabel = mutated(relabel, "None if target is None else perm[target]", "target")
    try:
        check_relabel()
    except AssertionError:
        caught += 1
    else:
        raise AssertionError("relabel structure mutation survived")
    finally:
        relabel = original

    original = drop_witness
    drop_witness = mutated(
        drop_witness, 'frozenset(i for i in o["live"] if i != x)', 'frozenset(o["live"])'
    )
    try:
        check_floor()
    except AssertionError:
        caught += 1
    else:
        raise AssertionError("merge no-drop mutation survived")
    finally:
        drop_witness = original

    original = merge
    merge = mutated(merge, "return y if i == x else i", "return i")
    try:
        check_merge()
    except AssertionError:
        caught += 1
    else:
        raise AssertionError("merge no-op mutation survived")
    finally:
        merge = original

    original = check_prefix
    check_prefix = mutated(
        check_prefix, "return frontier <= value < maximum",
        "return frontier <= value <= maximum",
    )
    try:
        check_prefix()
    except AssertionError:
        caught += 1
    else:
        raise AssertionError("allocatable interval mutation survived")
    finally:
        check_prefix = original

    return caught


def main():
    triples = check_relabel()
    check_floor()
    check_structure()
    check_prefix()
    check_merge()
    mutants = check_mutants()
    print(f"sound relabeling: {triples} observation-permutation-formula triples, 0 mismatches")
    print("witness floor: exactly-demand merges flip, floor-respecting and off-domain drops preserve")
    print("structure condition: equal counts with a rewired read differ")
    print("prefix counterexample: a completed-trace relabeling need not preserve a prefix's continuations")
    print("merge countermodels: with conditions 1 and 3 asserted to hold, "
          "merge-onto-named and read-disagreement still flip truth")
    print(f"deliberate mutants detected: {mutants}")


if __name__ == "__main__":
    main()
