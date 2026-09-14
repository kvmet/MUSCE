"""Finite checks for C-T1.4 renaming invariance and the limits of
observation reduction; run from any directory."""

from itertools import combinations, permutations, product
from random import Random

REL, REL_U, REL_N = "rel_is", "rel_un", "rel_not"
COMP, LOC, LOC_U = "comp", "loc_is", "loc_un"
LOC_N, EX, DIST = "loc_not", "exists", "distinct"
MAX_LOCALS = 2


def subsets(items):
    items = sorted(items)
    for size in range(len(items) + 1):
        yield from combinations(items, size)


def atom_pool(count):
    terms = range(count + 1)
    pool = []
    for kind in (REL, REL_N, LOC, LOC_N, DIST):
        pool += [(kind, a, b, False) for a in terms for b in terms]
    pool += [(COMP, a, c, flag) for a in terms for c in (0, 1) for flag in (0, 1)]
    pool += [(EX, a, 0, flag) for a in terms for flag in (0, 1)]
    pool += [(REL_U, a, 0, False) for a in terms]
    pool += [(LOC_U, a, 0, False) for a in terms]
    return pool


def make_formulas(rng, per_slot):
    formulas = set()
    for count in range(MAX_LOCALS + 1):
        pool = atom_pool(count)
        for a in pool:
            formulas.add((count, (a,)))
        for size in (2, 3):
            for _ in range(per_slot):
                atoms = tuple(sorted(rng.choice(pool) for _ in range(size)))
                formulas.add((count, atoms))
    return sorted(formulas)


def observation_reads(n, live, rel, loc, c0, c1):
    return (frozenset(live), tuple(rel), (frozenset(c0), frozenset(c1)),
            tuple(loc))


def all_observations(n):
    for live in subsets(range(n)):
        live = frozenset(live)
        opts = [([None, *sorted(live)] if i in live else [None]) for i in range(n)]
        for rel in product(*opts):
            for loc in product(*opts):
                for c0 in subsets(live):
                    for c1 in subsets(live):
                        yield observation_reads(n, live, rel, loc, c0, c1)


def random_observation(n, rng):
    live = frozenset(i for i in range(n) if rng.random() < 0.6)
    opts = [None, *sorted(live)]
    rel = [rng.choice(opts) if i in live else None for i in range(n)]
    loc = [rng.choice(opts) if i in live else None for i in range(n)]
    c0 = [i for i in live if rng.random() < 0.5]
    c1 = [i for i in live if rng.random() < 0.5]
    return observation_reads(n, live, rel, loc, c0, c1)


def atom_truth(obs, actor, values, atom):
    live, rel, comp, loc = obs
    kind, a, b, flag = atom
    va = actor if a == 0 else values[a - 1]
    two_term = kind in (REL, REL_N, LOC, LOC_N, DIST)
    vb = (actor if b == 0 else values[b - 1]) if two_term else None
    if kind == COMP:
        return (va in comp[b]) == bool(flag)
    if kind == EX:
        return (va in live) == bool(flag)
    if kind == REL_U:
        return rel[va] is None
    if kind == LOC_U:
        return loc[va] is None
    if kind == REL:
        return rel[va] == vb
    if kind == REL_N:
        return rel[va] != vb
    if kind == LOC:
        return loc[va] == vb
    if kind == LOC_N:
        return loc[va] != vb
    return va != vb


def evaluate(obs, actor, formula):
    live, *_ = obs
    count, atoms = formula
    if count == 0:
        return all(atom_truth(obs, actor, (), a) for a in atoms)
    return any(all(atom_truth(obs, actor, values, a) for a in atoms)
               for values in product(sorted(live), repeat=count))


def permute(obs, perm):
    live, rel, comp, loc = obs
    n = len(rel)
    new_rel = [None] * n
    new_loc = [None] * n
    for i in range(n):
        new_rel[perm[i]] = None if rel[i] is None else perm[rel[i]]
        new_loc[perm[i]] = None if loc[i] is None else perm[loc[i]]
    return (frozenset(perm[i] for i in live), tuple(new_rel),
            tuple(frozenset(perm[i] for i in s) for s in comp),
            tuple(new_loc))


def merge(obs, drop):
    keep = [i for i in range(len(obs[1])) if i != drop]
    index = {old: new for new, old in enumerate(keep)}
    live, rel, comp, loc = obs
    return observation_reads(
        len(keep), [index[i] for i in live if i != drop],
        [None if rel[i] is None else index[rel[i]] for i in keep],
        [None if loc[i] is None else index[loc[i]] for i in keep],
        [index[i] for i in comp[0] if i != drop],
        [index[i] for i in comp[1] if i != drop])


def check_renaming(formulas, rng):
    triples = mismatches = 0
    for n in (3, 4):
        if n == 3:
            pool = list(all_observations(n))
        else:
            pool = {random_observation(n, rng) for _ in range(600)}
            pool = list(pool)[:120]
        rng.shuffle(pool)
        for obs in pool[:60]:
            for actor in range(n):
                others = [i for i in range(n) if i != actor]
                for order in permutations(others):
                    perm = {actor: actor, **dict(zip(others, order))}
                    moved = permute(obs, perm)
                    for formula in formulas:
                        triples += 1
                        if evaluate(obs, actor, formula) != evaluate(moved, actor, formula):
                            mismatches += 1
                            print(f"mismatch: obs={obs} actor={actor} perm={perm} "
                                  f"formula={formula}")
    assert mismatches == 0, f"{mismatches} renaming mismatches"
    print(f"renaming invariance: {triples} observation-permutation-formula triples, "
          f"0 mismatches ({len(formulas)} formulas)")


def check_merge(formulas, rng):
    distinct = (2, ((DIST, 1, 2, False),))
    minimal = observation_reads(2, {0, 1}, [None, None], [None, None], [], [])
    before = evaluate(minimal, 0, distinct)
    after = evaluate(merge(minimal, 1), 0, distinct)
    assert before and not after, "minimal twin countermodel failed"
    print(f"minimal merge countermodel: exists x,y . Distinct(x, y) True -> {after}")

    found = diverging = 0
    for _ in range(40):
        a, b = rng.sample(range(4), 2)
        shared = [rng.random() < 0.5, rng.random() < 0.5]
        obs = observation_reads(4, {a, b}, [None] * 4, [None] * 4,
                                [a, b] if shared[0] else [],
                                [a, b] if shared[1] else [])
        perm = {i: (b if i == a else a if i == b else i) for i in range(4)}
        assert permute(obs, perm) == obs, "constructed twins are not automorphic"
        actor = next(i for i in range(4) if i not in (a, b))
        merged = merge(obs, b)
        merged_actor = actor if actor < b else actor - 1
        changed = sum(1 for f in formulas
                      if evaluate(obs, actor, f) != evaluate(merged, merged_actor, f))
        found += 1
        diverging += changed > 0
    assert found and diverging == found, "not every twin merge diverged"
    print(f"merge counterexamples: all {found} constructed live-twin merges "
          f"changed truth; Distinct pair flips True -> False in each")


def main():
    rng = Random(20260913)
    formulas = make_formulas(rng, 250)
    check_renaming(formulas, rng)
    check_merge(formulas, rng)
    print("all reduction checks passed")


if __name__ == "__main__":
    main()
