#!/usr/bin/env python3
"""Finite checks for T4.8's Lemmas D, E, and F: D4.10.2's relevant groundings and
D4.11's prefix-pruned label filter, over slotted schemas and C-D2.6 to C-D2.9."""

from itertools import product
import random

from relaxation import (
    CREATED, EXT, FRESH, LOCAL, UNNAMED, atoms, condition_holds, gives, ground, guard_holds,
    policy_sets, resolutions, sample_state, successors,
)

INF = float("inf")
NEVER = ("Never",)  # the atom of a `Distinct` over one identity
REF = "ref"  # a label slot holding a result reference; its grounding is `*`
KINDS = (
    "SetComp", "RemComp", "Destroy", "RemId", "SetId", "ClearRel", "SetFC", "RemFC",
    "SetRel", "SetLocus", "ClearLocus",
)
CONDITIONS = ("Comp", "FC", "Unset", "Is", "IsNot", "Exists", "Distinct", "Locus")


def slot_of(term):
    return int(term[1:]) if isinstance(term, str) and term.startswith("x") else None


def substitute(terms, values):
    """Each slot term `x<i>` replaced by `values[i]`; `*` and REF become UNNAMED."""
    def value(x):
        i = slot_of(x)
        if i is None:
            return x
        v = values[i]
        return UNNAMED if v in (UNNAMED, REF) else v
    return [tuple(value(x) for x in t) for t in terms]


# Registries


class Registry:
    def __init__(self, schemas, known):
        self.schemas = schemas  # (guard, effects) with slot terms
        self.known = known  # per schema, per slot, the eligible Known values in order
        self.star = any(x in (CREATED, UNNAMED) for _, effects in schemas for e in effects
                        for x in e)
        self.candidates = [
            [[*slot, *([UNNAMED] if self.star else [])] for slot in known[s]]
            for s in range(len(schemas))
        ]

    def groundings(self):
        """Every grounding in table order: registry order, then slot order."""
        for s, cands in enumerate(self.candidates):
            for t in product(*cands):
                yield s, t

    def order(self, key):
        s, t = key
        return s, tuple(c.index(v) for c, v in zip(self.candidates[s], t))

    def needs(self, key):
        s, t = key
        excluded, needs = ground(substitute(self.schemas[s][0], t))
        return needs | {NEVER} if excluded else needs

    def gives(self, key):
        s, t = key
        return set().union(*(gives(EXT, e) for e in substitute(self.schemas[s][1], t)))


def sample_terms(rng, slots, extra):
    def draw():
        if slots and rng.random() < 0.5:
            return rng.choice(slots)
        return rng.choice((*EXT.named, *extra))
    return draw


def sample_schema(rng):
    slots = [f"x{i}" for i in range(rng.randint(0, 2))]
    create, result = rng.random() < 0.3, rng.random() < 0.15
    term = sample_terms(rng, slots, (*([CREATED] if create else []),
                                     *([UNNAMED] if result else [])))
    effects = [("Create", CREATED)] if create else []
    for _ in range(rng.randint(1, 2)):
        kind, s = rng.choice(KINDS), term()
        if kind in ("SetComp", "RemComp"):
            effects.append((kind, s, rng.choice(EXT.components)))
        elif kind in ("Destroy", "RemId", "SetId", "ClearLocus"):
            effects.append((kind, s))
        elif kind == "SetLocus":
            effects.append((kind, s, term()))
        elif kind == "SetRel":
            effects.append((kind, s, rng.choice(EXT.relations), term()))
        else:
            effects.append((kind, s, rng.choice(EXT.relations)))
    guard = sample_conditions(rng, sample_terms(rng, slots, (LOCAL,)), rng.randint(0, 3))
    known = [rng.sample(EXT.named, rng.randint(1, 3)) for _ in slots]
    return (guard, tuple(effects)), known


def sample_conditions(rng, term, size):
    out = []
    for _ in range(size):
        kind, e, t = rng.choice(CONDITIONS), term(), term()
        if kind == "Comp":
            out.append(("Comp", e, rng.choice(EXT.components), rng.random() < 0.5))
        elif kind == "FC":
            out.append(("FC", e, rng.choice(EXT.relations), rng.random() < 0.5))
        elif kind == "Unset":
            out.append(("Rel", e, rng.choice(EXT.relations), "Unset"))
        elif kind in ("Is", "IsNot"):
            out.append(("Rel", e, rng.choice(EXT.relations), kind, t))
        elif kind == "Exists":
            out.append(("Exists", e, rng.random() < 0.5))
        else:
            out.append((kind, e, t))
    return tuple(out)


def sample_registry(rng):
    drawn = [sample_schema(rng) for _ in range(rng.randint(1, 3))]
    return Registry([s for s, _ in drawn], [k for _, k in drawn])


def labels(reg, state):
    """Every resolved label at `state`: a `*` slot resolves to any existing identity,
    as a result reference does, and a non-input `*` term likewise."""
    existing = (*EXT.named, *([FRESH] if FRESH in state[0] else []))
    for s, t in reg.groundings():
        guard, effects = reg.schemas[s]
        stars = [i for i, v in enumerate(t) if v == UNNAMED]
        for picked in product(existing, repeat=len(stars)):
            values = list(t)
            for i, v in zip(stars, picked):
                values[i] = v
            terms = substitute([*guard, *effects], values)
            for resolved in resolutions(EXT, state, terms):
                yield resolved[: len(guard)], resolved[len(guard):]


def sample_goal(rng, reg, policies):
    """Half the time, atoms a short walk gains, so routes exist; else drawn conditions."""
    state = sample_state(rng)
    if rng.random() < 0.5:
        x = state
        for _ in range(rng.randint(1, 2)):
            steps = [after for g, e in labels(reg, x) if guard_holds(x, g)
                     for after in successors(EXT, x, e, policies)]
            if not steps:
                break
            x = rng.choice(steps)
        gained = sorted(atoms(EXT, x) - atoms(EXT, state))
        if gained:
            return state, tuple(rng.sample(gained, min(len(gained), rng.randint(1, 2))))
    term = sample_terms(rng, [], (LOCAL,))
    return state, sample_conditions(rng, term, rng.randint(1, 2))


def goal_atoms(goal):
    excluded, needs = ground(goal)
    return needs | {NEVER} if excluded else needs


# The relevant set: its definition, and the backward procedure under test


def closure(reg, goal):
    """D4.10.2's definition: the least set holding every grounding whose `gives`
    meets the goal atoms or the needs of a member."""
    full = list(reg.groundings())
    given = {k: reg.gives(k) for k in full}
    relevant, R = set(), set(goal_atoms(goal))
    changed = True
    while changed:
        changed = False
        for k in full:
            if k not in relevant and given[k] & R:
                relevant.add(k)
                R |= reg.needs(k)
                changed = True
    return relevant, R


def term_pin(term, identity, pins, candidates, star_kept):
    """Narrow `pins` so `term` covers `identity`; None when no grounding can."""
    i = slot_of(term)
    if i is not None:
        allowed = {identity, *([UNNAMED] if star_kept else [])}
        pins[i] = pins.get(i, set(candidates[i])) & allowed
        return pins
    if term in (UNNAMED, CREATED):
        return pins
    return pins if term == identity else None


def focus_clear(atom):
    return (atom[0] == "Rel" and atom[2] == "Focus" and atom[3] in ("Unset", "IsNot")) or (
        atom[0] == "FC" and atom[2] == "Focus" and atom[3] is False)


def pins(effect, atom, candidates, mutant=None):
    """The pin rules: each way `effect` can give `atom`, as slot restrictions."""
    star_kept = mutant != "pinned slot without *"
    pin = lambda term, identity, p: term_pin(term, identity, p, candidates, star_kept)
    kind, s = effect[0], effect[1]
    out = []
    if atom == NEVER:
        return out
    u = atom[1]
    if kind in ("SetComp", "RemComp"):
        if atom[0] == "Comp" and atom[2] == effect[2] and atom[3] == (kind == "SetComp"):
            out.append(pin(s, u, {}))
    elif kind in ("Destroy", "RemId"):
        if not (atom[0] == "Comp" and atom[3] is True):
            out.append(pin(s, u, {}) if mutant == "destruction pins its subject" else {})
    elif kind in ("SetRel", "SetFC", "ClearRel", "RemFC"):
        r = effect[2]
        if atom[0] in ("Rel", "FC") and atom[2] == r:
            read = "FC" + str(atom[3]) if atom[0] == "FC" else atom[3]
            sets = kind in ("SetRel", "SetFC")
            if sets and read == "Is":
                p = pin(s, u, {})
                if kind == "SetRel" and p is not None:
                    p = pin(effect[3], atom[4], p)
                out.append(p)
            elif read == "IsNot":
                p = pin(s, u, {})
                if mutant == "IsNot pins the target" and kind == "SetRel" and p is not None:
                    p = pin(effect[3], atom[4], p)
                out.append(p)
            elif read == ("FCTrue" if sets else "FCFalse") or (not sets and read == "Unset"):
                out.append(pin(s, u, {}))
        if r == "Controls" and focus_clear(atom):
            out.append(pin(s, u, {}) if mutant == "Focus clause pins its source" else {})
    return [p for p in out if p is not None]


def backward(reg, goal, mutant=None):
    """D4.10.2's procedure: from each pending atom, every grounding an effect pins."""
    R = set(goal_atoms(goal))
    pending, found = list(R), {}
    while pending:
        atom = pending.pop()
        for s, (_, effects) in enumerate(reg.schemas):
            cands = reg.candidates[s]
            for e in effects:
                for p in pins(e, atom, cands, mutant):
                    for t in product(*(sorted(p[i], key=str) if i in p else c
                                       for i, c in enumerate(cands))):
                        if (s, t) in found:
                            continue
                        found[(s, t)] = reg.needs((s, t))
                        for need in found[(s, t)] - R:
                            R.add(need)
                            if mutant != "closure one level deep":
                                pending.append(need)
    return set(found), R


# Costs and the estimator (D4.10.2)


def table(reg, keys, atomset, order_mutant=False):
    rows = sorted(keys, key=reg.order, reverse=order_mutant)
    return [(k, reg.needs(k), reg.gives(k) & atomset) for k in rows]


def costs(rows, atomset, here, rounds, stop_on=None):
    mx = {a: 0 if a in here else INF for a in atomset}
    add, achiever = dict(mx), {}
    for _ in range(rounds):
        changed = False
        for key, needs, given in rows:
            if any(mx[n] == INF for n in needs):
                continue
            m = 1 + max((mx[n] for n in needs), default=0)
            s = 1 + sum(add[n] for n in needs)
            for a in given:
                lowered = False
                if m < mx[a]:
                    mx[a], lowered = m, True
                if s < add[a]:
                    add[a], achiever[a], lowered = s, [key], True
                elif s == add[a] < INF and key not in achiever[a]:
                    achiever[a].append(key)
                if lowered and (stop_on is None or a in stop_on):
                    changed = True
        if not changed:
            break
    return mx, add, achiever


def estimate(rows, atomset, goal, here, rounds, stop_on_goal=False):
    G = goal_atoms(goal)
    mx, add, achiever = costs(rows, atomset, here, rounds, G if stop_on_goal else None)
    dead = NEVER in G or max((mx[a] for a in G), default=0) == INF
    if dead:
        return (True, INF, frozenset()), (mx, add, achiever)
    key = sum(add[a] for a in G)
    needs = {k: n for k, n, _ in rows}
    reached, seen, pending = set(), set(), list(G)
    while pending:
        a = pending.pop()
        if add[a] == 0 or a in seen:
            continue
        seen.add(a)
        for k in achiever[a]:
            if k not in reached:
                reached.add(k)
                pending.extend(needs[k])
    helpful = frozenset(k for k in reached if needs[k] <= here)
    return (False, key, helpful), (mx, add, achiever)


def full_table(reg, goal):
    keys = list(reg.groundings())
    atomset = set(goal_atoms(goal)).union(*(reg.needs(k) for k in keys))
    return table(reg, keys, atomset), atomset


def cut_table(reg, goal, mutant=None):
    keys, R = backward(reg, goal, None if mutant in ESTIMATE_MUTANTS else mutant)
    return table(reg, keys, R, order_mutant=mutant == "out of table order"), R


# Checks


def lemma_e(trials, mutant=None):
    """The backward procedure finds exactly the least closed set and its atoms."""
    rng = random.Random(5)
    for _ in range(trials):
        reg = sample_registry(rng)
        _, goal = sample_goal(rng, reg, rng.choice(policy_sets(EXT)))
        if backward(reg, goal, mutant) != closure(reg, goal):
            return reg.schemas, goal
    return None


def lemma_d(trials, mutant=None, coverage=None):
    """At sampled nodes and horizons, the cut table's costs on its atoms and the
    estimator's dead, key, and helpful equal the full table's."""
    rng = random.Random(6)
    for _ in range(trials):
        reg = sample_registry(rng)
        _, goal = sample_goal(rng, reg, rng.choice(policy_sets(EXT)))
        full, full_atoms = full_table(reg, goal)
        cut, R = cut_table(reg, goal, mutant)
        if coverage is not None:
            coverage["groundings"] += len(full)
            coverage["relevant"] += len(cut)
        for _ in range(3):
            here = atoms(EXT, sample_state(rng))
            for rounds in (1, 2, 3):
                a, (fmx, fadd, fach) = estimate(full, full_atoms, goal, here, rounds)
                b, (cmx, cadd, cach) = estimate(
                    cut, R, goal, here, rounds, stop_on_goal=mutant == "stop on goal atoms")
                same = a == b and all(fmx[x] == cmx[x] and fadd[x] == cadd[x]
                                      and fach.get(x) == cach.get(x) for x in R)
                if not same:
                    return reg.schemas, goal, here, rounds, a, b
                if coverage is not None:
                    coverage["helpful"] += bool(a[2])
                    coverage["finite key"] += a[1] not in (0, INF)
                    coverage["tied"] += any(len(fach.get(x, ())) > 1 for x in R)
    return None


def e1(trials, mutant=None):
    """E1 over the cut table: a node with a successful route of at most `r` steps
    is not dead, over routes of at most two steps."""
    rng = random.Random(7)
    for _ in range(trials):
        reg = sample_registry(rng)
        policies = rng.choice(policy_sets(EXT))
        root, goal = sample_goal(rng, reg, policies)
        cut, R = cut_table(reg, goal, mutant)

        def steps(x):
            return [after for g, e in labels(reg, x) if guard_holds(x, g)
                    for after in successors(EXT, x, e, policies)]

        def reaches(x, r):
            if guard_holds(x, goal):
                return True
            return r > 0 and any(reaches(after, r - 1) for after in steps(x))

        for x, r in [(root, 2), *((after, 1) for after in steps(root)[:4])]:
            dead = estimate(cut, R, goal, atoms(EXT, x), r)[0][0]
            if dead and reaches(x, r):
                return reg.schemas, goal, x, r
    return None


def alternatives(goal, known, mutant=None):
    """D4.10.2's goal alternatives under a known witness set: one per known value
    for the local, or the goal itself when it reads none."""
    if not any(LOCAL in c for c in goal):
        return [goal]
    values = sorted(set(known), key=str)
    if mutant == "first known value only":
        values = values[:1]
    return [tuple(tuple(v if x == LOCAL else x for x in c) for c in goal) for v in values]


def known_dead(rows, atomset, alts, here, rounds, mutant=None):
    deads = [estimate(rows, atomset, alt, here, rounds)[0][0] for alt in alts]
    return any(deads) if mutant == "dead when any alternative is" else all(deads)


def abstracted(goal, rng):
    """`goal` with one named identity it reads made the local, when it reads one."""
    def is_named(x):
        return type(x) is int and x in EXT.named  # `False == 0`, so a flag is not a name

    named = sorted({x for c in goal for x in c[1:] if is_named(x)})
    if not named or any(LOCAL in c for c in goal):
        return goal
    v = rng.choice(named)
    return tuple(tuple(LOCAL if is_named(x) and x == v else x for x in c) for c in goal)


def e1_known(trials, mutant=None, coverage=None):
    """E1 under a `LiveKnown` witness set: a goal witnessed only by a live known
    value, estimated over its alternatives on the table cut for all of them, is
    not dead where a route of at most `r` steps reaches it."""
    rng = random.Random(9)
    for _ in range(trials):
        reg = sample_registry(rng)
        policies = rng.choice(policy_sets(EXT))
        root, goal = sample_goal(rng, reg, policies)
        goal = abstracted(goal, rng)
        known = rng.sample(EXT.named, rng.randint(0, len(EXT.named)))
        alts = alternatives(goal, known, mutant)
        cut, R = cut_table(reg, tuple(c for alt in alts for c in alt))

        def holds(x):
            if not any(LOCAL in c for c in goal):
                return guard_holds(x, goal)
            return any(all(condition_holds(x, c, w) for c in goal)
                       for w in x[0] & set(known))

        def steps(x):
            return [after for g, e in labels(reg, x) if guard_holds(x, g)
                    for after in successors(EXT, x, e, policies)]

        def reaches(x, r):
            return holds(x) or (r > 0 and any(reaches(after, r - 1) for after in steps(x)))

        for x, r in [(root, 2), *((after, 1) for after in steps(root)[:4])]:
            dead = known_dead(cut, R, alts, atoms(EXT, x), r, mutant)
            routed = reaches(x, r)
            if dead and routed:
                return reg.schemas, goal, known, x, r
            if coverage is not None and any(LOCAL in c for c in goal):
                live = estimate(*cut_table(reg, goal), goal, atoms(EXT, x), r)[0][0]
                coverage["routed"] += routed
                coverage["dead only when known"] += dead and not live
    return None


def candidates(reg, s):
    return [[*k, *([REF] if reg.star else [])] for k in reg.known[s]]


def rejects(reg, s, t, here):
    excluded, needs = ground(substitute(reg.schemas[s][0], t))
    return excluded or not needs <= here


def pruned(reg, s, here, mutant=None):
    """D4.11's slot-by-slot enumeration: a condition is tested once the prefix fixes
    every slot it reads, and a failing one rejects every extension."""
    guard, cands = reg.schemas[s][0], candidates(reg, s)
    read = [[slot_of(x) for x in c if slot_of(x) is not None] for c in guard]
    early = mutant == "a condition tested before its last slot"
    at = [(min(r) if early else max(r)) + 1 if r else 0 for r in read]

    def fails(cond, prefix):
        values = [*prefix, *(c[0] for c in cands[len(prefix):])]
        if mutant == "a reference slot tested as named":
            values = [0 if v == REF else v for v in values]
        excluded, needs = ground(substitute((cond,), values))
        return excluded or not needs <= here

    def walk(prefix):
        if any(at[i] == len(prefix) and fails(c, prefix) for i, c in enumerate(guard)):
            return
        if len(prefix) == len(cands):
            yield prefix
            return
        for v in cands[len(prefix)]:
            yield from walk((*prefix, v))

    return list(walk(()))


def lemma_f(trials, mutant=None):
    """The pruned enumeration is the full enumeration less `rejects`, in order."""
    rng = random.Random(8)
    for _ in range(trials):
        reg = sample_registry(rng)
        here = atoms(EXT, sample_state(rng))
        for s in range(len(reg.schemas)):
            full = [t for t in product(*candidates(reg, s)) if not rejects(reg, s, t, here)]
            if pruned(reg, s, here, mutant) != full:
                return reg.schemas[s], here
    return None


PIN_MUTANTS = (
    "pinned slot without *", "IsNot pins the target", "destruction pins its subject",
    "Focus clause pins its source", "closure one level deep",
)
ESTIMATE_MUTANTS = ("out of table order", "stop on goal atoms")
KNOWN_MUTANTS = ("first known value only", "dead when any alternative is")
FILTER_MUTANTS = ("a condition tested before its last slot", "a reference slot tested as named")


def main() -> None:
    coverage = dict.fromkeys(("groundings", "relevant", "helpful", "finite key", "tied"), 0)
    assert lemma_e(SAMPLED) is None
    assert lemma_d(SAMPLED, coverage=coverage) is None
    assert all(coverage.values()), coverage
    assert e1(ROUTES) is None
    known = dict.fromkeys(("routed", "dead only when known"), 0)
    assert e1_known(ROUTES, coverage=known) is None
    assert all(known.values()), known
    assert lemma_f(SAMPLED) is None

    for name in PIN_MUTANTS:
        assert lemma_e(SAMPLED, name) is not None, name
        assert lemma_d(SAMPLED, name) is not None, name
    wrong_dead = [name for name in PIN_MUTANTS if e1(ROUTES, name) is not None]
    for name in ESTIMATE_MUTANTS:
        assert lemma_d(SAMPLED, name) is not None, name
    for name in FILTER_MUTANTS:
        assert lemma_f(SAMPLED, name) is not None, name
    for name in KNOWN_MUTANTS:
        assert e1_known(ROUTES, name) is not None, name

    print(f"relevance: Lemma E and Lemma D over {SAMPLED} sampled registries each, "
          f"3 nodes x 3 horizons per registry; {coverage['relevant']} of "
          f"{coverage['groundings']} groundings relevant, {coverage['tied']} estimates "
          "with tied achievers")
    print(f"relevance: E1 over the cut table, {ROUTES} sampled queries, "
          "routes of at most two steps")
    print(f"relevance: E1 over known witnesses, {ROUTES} sampled queries; "
          f"{known['routed']} routed nodes, {known['dead only when known']} "
          "dead only under the known set")
    print(f"relevance: Lemma F over {SAMPLED} sampled registries")
    broken = len(PIN_MUTANTS) + len(ESTIMATE_MUTANTS) + len(FILTER_MUTANTS) + len(KNOWN_MUTANTS)
    print(f"relevance: {broken} "
          f"broken variants detected; a wrong dead end with a route from: {wrong_dead}")


SAMPLED = 20000
ROUTES = 1500


if __name__ == "__main__":
    main()
