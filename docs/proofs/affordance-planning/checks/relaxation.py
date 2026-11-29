#!/usr/bin/env python3
"""Finite checks for T4.8's Lemma B and E1 over typed effects and C-D2.6 to C-D2.9."""

from itertools import product
import random

from transitions import POLICIES

N = 3
IDS = range(N)
RELATIONS = ("Controls", "Focus", "R")
ACYCLIC = ("Controls",)


def acyclic(graph):
    for start in IDS:
        seen, node = set(), start
        while node is not None:
            if node in seen:
                return False
            seen.add(node)
            node = graph[node]
    return True


def focus_valid(source, target, controls):
    """C-D2.9: following Controls from `target` reaches `source` in one or more steps."""
    if target is None:
        return True
    if source == target:
        return False
    seen, node = set(), controls[target]
    while node is not None and node not in seen:
        if node == source:
            return True
        seen.add(node)
        node = controls[node]
    return False


def coherent(live, rel):
    if not acyclic(rel["Controls"]) or not acyclic(rel["Focus"]):
        return False
    for r in RELATIONS:
        for s in IDS:
            t = rel[r][s]
            if t is not None and (s not in live or t not in live):
                return False
    return all(focus_valid(s, rel["Focus"][s], rel["Controls"]) for s in IDS)


COMPONENTS = (False, True, False)


def worlds():
    """Every coherent Controls, Focus, and R state over three named live identities."""
    targets = list(product((None, *IDS), repeat=N))
    controls = [g for g in targets if acyclic(g)]
    live = frozenset(IDS)
    for ctl in controls:
        for foc in targets:
            rel = {"Controls": ctl, "Focus": foc, "R": (None,) * N}
            if not coherent(live, rel):
                continue
            for r_graph in targets:
                yield live, {**rel, "R": r_graph}, COMPONENTS


def atoms(state):
    live, rel, comp = state
    out = set()
    for e in IDS:
        out.add(("Comp", e, comp[e]))
        if e not in live:
            out.add(("Exists", e, False))
        for r in RELATIONS:
            t = rel[r][e]
            out.add(("FC", e, r, t is not None))
            out.add(("Rel", e, r, "Unset") if t is None else ("Rel", e, r, "Is", t))
            for u in IDS:
                if t != u:
                    out.add(("Rel", e, r, "IsNot", u))
    return frozenset(out)


ALL_ATOMS = frozenset(
    [("Comp", e, b) for e in IDS for b in (False, True)]
    + [("Exists", e, False) for e in IDS]
    + [("FC", e, r, b) for e in IDS for r in RELATIONS for b in (False, True)]
    + [("Rel", e, r, "Unset") for e in IDS for r in RELATIONS]
    + [
        ("Rel", e, r, form, t)
        for e in IDS
        for r in RELATIONS
        for form in ("Is", "IsNot")
        for t in IDS
    ]
)


def effects():
    for s in IDS:
        yield ("SetComp", s)
        yield ("RemComp", s)
        yield ("Destroy", s)
        yield ("RemId", s)
        for r in RELATIONS:
            yield ("ClearRel", s, r)
            yield ("SetFC", s, r)
            yield ("RemFC", s, r)
            for t in IDS:
                yield ("SetRel", s, r, t)


def relation_gives(s, r, kind, target=None):
    if kind == "set":
        out = {("FC", s, r, True)}
        out |= {("Rel", s, r, "Is", t) for t in (IDS if target is None else (target,))}
    else:
        out = {("FC", s, r, False), ("Rel", s, r, "Unset")}
    return out | {("Rel", s, r, "IsNot", u) for u in IDS}


def focus_clears():
    return {a for u in IDS for a in relation_gives(u, "Focus", "clear")}


def gives(effect, focus_rule=True, destruction_reach=True):
    """D4.10.2's achiever table; the flags exist only to build the table mutants."""
    kind, s = effect[0], effect[1]
    if kind == "SetComp":
        return {("Comp", s, True)}
    if kind == "RemComp":
        return {("Comp", s, False)}
    if kind in ("Destroy", "RemId"):
        reach = ALL_ATOMS if destruction_reach else {a for a in ALL_ATOMS if a[1] == s}
        return {a for a in reach if not (a[0] == "Comp" and a[2] is True)}
    r = effect[2]
    if kind == "SetRel":
        out = relation_gives(s, r, "set", effect[3])
    elif kind == "SetFC":
        out = relation_gives(s, r, "set")
    else:
        out = relation_gives(s, r, "clear")
    if focus_rule and r == "Controls":
        out |= focus_clears()
    return out


def successors(state, schema, policies):
    """C-D2.4 and C-D2.6 to C-D2.9 for a schema of old-subject effects, then C-D2.3."""
    live, rel, comp = state
    patch = {r: list(rel[r]) for r in RELATIONS}
    comp_patch = list(comp)
    fixed, free = {}, []
    roots = set()
    for effect in schema:
        kind, s = effect[0], effect[1]
        if kind in ("Destroy", "RemId"):
            if s in live:
                roots.add(s)
            continue
        if kind in ("SetComp", "RemComp"):
            value = kind == "SetComp"
            if s not in live and value:
                return []
            if fixed.setdefault(("c", s), value) != value:
                return []
            comp_patch[s] = value
            continue
        r = effect[2]
        if kind == "SetRel":
            value = effect[3]
            if s not in live or value not in live:
                return []
        elif kind == "SetFC":
            if s not in live:
                return []
            free.append((s, r))
            continue
        else:
            value = None
        if fixed.setdefault((r, s), value) != value:
            return []
        patch[r][s] = value
    choices = []
    for s, r in free:
        bound = fixed.get((r, s), "free")
        if bound is None:
            return []
        choices.append([bound] if bound != "free" else sorted(live))
    out = []
    for picked in product(*choices):
        trial = {r: list(g) for r, g in patch.items()}
        for (s, r), t in zip(free, picked):
            trial[r][s] = t
        result = construct(live, trial, comp_patch, roots, policies)
        if result is not None and clauses_hold(result, schema):
            out.append(result)
    return out


def construct(live, patch, comp_patch, roots, policies):
    dead = set(roots)
    pending = list(roots)
    while pending:
        target = pending.pop()
        for r in RELATIONS:
            if policies[r] == "despawn":
                for source in IDS:
                    if source in live and source not in dead and patch[r][source] == target:
                        dead.add(source)
                        pending.append(source)
    survivors = frozenset(live) - dead
    repaired = {}
    for r in RELATIONS:
        graph = [None] * N
        for source in survivors:
            target = patch[r][source]
            if target in dead:
                if policies[r] == "reparent":
                    seen = set()
                    while target in dead:
                        if target in seen:
                            target = None
                            break
                        seen.add(target)
                        target = patch[r][target]
                else:
                    target = None
            graph[source] = target
        repaired[r] = tuple(graph)
    if not all(acyclic(repaired[r]) for r in ACYCLIC):
        return None
    repaired["Focus"] = tuple(
        t if focus_valid(s, t, repaired["Controls"]) else None
        for s, t in enumerate(repaired["Focus"])
    )
    comp = tuple(comp_patch[e] and e in survivors for e in IDS)
    state = (survivors, repaired, comp)
    return state if coherent(survivors, repaired) else None


def clauses_hold(state, schema):
    live, rel, comp = state
    for effect in schema:
        kind, s = effect[0], effect[1]
        if kind in ("Destroy", "RemId"):
            ok = s not in live
        elif kind == "SetComp":
            ok = comp[s]
        elif kind == "RemComp":
            ok = not comp[s]
        elif kind == "SetRel":
            ok = rel[effect[2]][s] == effect[3]
        elif kind == "SetFC":
            ok = rel[effect[2]][s] is not None
        else:
            ok = rel[effect[2]][s] is None
        if not ok:
            return False
    return True


POLICY_SETS = [
    {"Controls": c, "Focus": "detach", "R": r} for c in POLICIES for r in POLICIES
]


def lemma_b(table, schemas, sample=None):
    """Return a counterexample to Lemma B under `table`, or None."""
    rng = random.Random(0)
    for state in worlds():
        before = atoms(state)
        for policies in POLICY_SETS:
            for schema in schemas if sample is None else rng.sample(schemas, sample):
                given = set().union(*(table(e) for e in schema))
                for after in successors(state, schema, policies):
                    gained = atoms(after) - before
                    if not gained <= given:
                        return state, schema, policies, gained - given
    return None


def h_max(state, schemas, table, rounds):
    """D4.10.2's costs for guard-carrying schemas `(needs, effects)`."""
    cost = {a: 0 for a in atoms(state)}
    for _ in range(rounds):
        changed = False
        for needs, schema in schemas:
            if all(a in cost for a in needs):
                m = 1 + max((cost[a] for a in needs), default=0)
                for e in schema:
                    for a in table(e):
                        if cost.get(a, m + 1) > m:
                            cost[a] = m
                            changed = True
        if not changed:
            break
    return cost


def e1(table, routes, size=6, rounds=2):
    """Lemma C and E1: every atom true after an n-step route has max <= n.

    Each trial draws a small schema set, so an atom often has one achiever and a
    missing table entry cannot hide behind another schema's direct write.
    """
    rng = random.Random(1)
    guards = [None, ("Comp", 0, True), ("Rel", 1, "Controls", "Unset"), ("FC", 2, "Focus", True)]
    library = [((g,) if g else (), (e,)) for e in effects() for g in guards]
    states = list(worlds())
    for _ in range(routes):
        state = rng.choice(states)
        policies = rng.choice(POLICY_SETS)
        schemas = rng.sample(library, size)
        cost = h_max(state, schemas, table, rounds)
        frontier = [state]
        for depth in (1, 2):
            step = [
                after
                for x in frontier
                for needs, schema in schemas
                if all(a in atoms(x) for a in needs)
                for after in successors(x, schema, policies)
            ]
            for x in step:
                late = [a for a in atoms(x) if cost.get(a, depth + 1) > depth]
                if late:
                    return state, schemas, x, late
            frontier = step
    return None


def main() -> None:
    singles = [(e,) for e in effects()]
    pairs = [(a, b) for a in effects() for b in effects() if a < b]
    count = sum(1 for _ in worlds())
    assert lemma_b(gives, singles) is None
    assert lemma_b(gives, pairs, sample=40) is None
    assert e1(gives, TRIALS) is None
    tables = {
        "no Focus rule": lambda e: gives(e, focus_rule=False),
        "destruction on its own source": lambda e: gives(e, destruction_reach=False),
    }
    for name, table in tables.items():
        assert lemma_b(table, singles) is not None, name
        assert e1(table, TRIALS) is not None, name
    assert e1(gives, TRIALS, rounds=1) is not None, "one round short"
    print(f"relaxation: Lemma B over {count} states x {len(POLICY_SETS)} policy sets, "
          f"{len(singles)} single effects and 40 sampled pairs per state")
    print(f"relaxation: E1 over {TRIALS} sampled six-schema queries, routes of at most two steps")
    print(f"relaxation: {len(tables) + 1} broken variants detected")


TRIALS = 20000


if __name__ == "__main__":
    main()
