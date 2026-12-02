#!/usr/bin/env python3
"""Finite checks for T4.8's Lemmas A and B and E1 over typed effects and C-D2.6 to C-D2.9."""

from dataclasses import dataclass
from itertools import product
import random

from transitions import POLICIES, locus_area, read_locus


@dataclass(frozen=True)
class Domain:
    ids: tuple
    named: tuple
    relations: tuple
    acyclic: tuple
    components: tuple


CORE = Domain((0, 1, 2), (0, 1, 2), ("Controls", "Focus", "R"), ("Controls",), ("c",))
EXT = Domain(
    (0, 1, 2, 3),
    (0, 1, 2),
    ("Controls", "Focus", "R", "Contains"),
    ("Controls", "Contains"),
    ("c", "m"),
)
FRESH = 3  # EXT's one identity at or above initF
UNNAMED = "*"  # a term the grounding maps to `*`; the label resolves it
CREATED = "p"  # a Create result
LOCAL = "l"  # an existential guard local
ACTOR = 0  # the query's actor
CONTAINMENT = "Contains"


def actor_containment(cond):
    """D4.10.2's free actor containment: a target or forward-component read of
    the actor's containment slot."""
    return cond[0] in ("Rel", "FC") and cond[1] == ACTOR and cond[2] == CONTAINMENT


def acyclic(graph):
    for start in range(len(graph)):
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


def coherent(D, live, rel):
    if not all(acyclic(rel[r]) for r in (*D.acyclic, "Focus")):
        return False
    for r in D.relations:
        for s in D.ids:
            t = rel[r][s]
            if t is not None and (s not in live or t not in live):
                return False
    return all(focus_valid(s, rel["Focus"][s], rel["Controls"]) for s in D.ids)


def core_worlds():
    """Every coherent Controls, Focus, and R state over three named live identities."""
    targets = list(product((None, *CORE.ids), repeat=3))
    controls = [g for g in targets if acyclic(g)]
    live = frozenset(CORE.ids)
    comp = {"c": (False, True, False)}
    for ctl in controls:
        for foc in targets:
            rel = {"Controls": ctl, "Focus": foc, "R": (None,) * 3}
            if not coherent(CORE, live, rel):
                continue
            for r_graph in targets:
                yield live, {**rel, "R": r_graph}, comp


def sample_state(rng):
    """A coherent EXT state; FRESH is either live (created earlier) or unallocated."""
    while True:
        live = {e for e in EXT.named if rng.random() < 0.85}
        if rng.random() < 0.5:
            live.add(FRESH)
        pool = sorted(live)
        rel = {
            r: tuple(
                rng.choice(pool) if s in live and rng.random() < 0.5 else None for s in EXT.ids
            )
            for r in EXT.relations
        }
        if coherent(EXT, live, rel):
            comp = {
                c: tuple(e in live and rng.random() < 0.5 for e in EXT.ids)
                for c in EXT.components
            }
            return frozenset(live), rel, comp


def fresh_of(D, state):
    return FRESH if D is EXT and FRESH not in state[0] else None


def atoms(D, state):
    live, rel, comp = state
    out = set()
    for e in D.named:
        for c in D.components:
            out.add(("Comp", e, c, comp[c][e]))
        if e not in live:
            out.add(("Exists", e, False))
        for r in D.relations:
            t = rel[r][e]
            out.add(("FC", e, r, t is not None))
            if t is None:
                out.add(("Rel", e, r, "Unset"))
            elif t in D.named:
                out.add(("Rel", e, r, "Is", t))
            out.update(("Rel", e, r, "IsNot", u) for u in D.named if u != t)
    return frozenset(out)


def all_atoms(D):
    return frozenset(
        [("Comp", e, c, b) for e in D.named for c in D.components for b in (False, True)]
        + [("Exists", e, False) for e in D.named]
        + [("FC", e, r, b) for e in D.named for r in D.relations for b in (False, True)]
        + [("Rel", e, r, "Unset") for e in D.named for r in D.relations]
        + [
            ("Rel", e, r, form, t)
            for e in D.named
            for r in D.relations
            for form in ("Is", "IsNot")
            for t in D.named
        ]
    )


def core_effects():
    for s in CORE.ids:
        yield ("SetComp", s, "c")
        yield ("RemComp", s, "c")
        yield ("Destroy", s)
        yield ("RemId", s)
        for r in CORE.relations:
            yield ("ClearRel", s, r)
            yield ("SetFC", s, r)
            yield ("RemFC", s, r)
            for t in CORE.ids:
                yield ("SetRel", s, r, t)


def form_of(atom):
    return atom[3] if atom[0] == "Rel" else atom[0]


def reach(D, term, unnamed_reach):
    """The named identities an effect term stands for (D4.10.2)."""
    if term in (UNNAMED, CREATED):
        return D.named if unnamed_reach else ()
    return (term,)


def relation_atoms(D, u, r, targets, keep):
    """`Rel(u, r, ...)` for a set (`targets` the named targets) or a clear (`targets` None)."""
    out = set()
    if targets is None:
        if keep("Unset"):
            out.add(("Rel", u, r, "Unset"))
        if keep("FC"):
            out.add(("FC", u, r, False))
    else:
        if keep("Is"):
            out |= {("Rel", u, r, "Is", t) for t in targets}
        if keep("FC"):
            out.add(("FC", u, r, True))
    if keep("IsNot"):
        out |= {("Rel", u, r, "IsNot", t) for t in D.named}
    return out


def gives(D, effect, drop=frozenset(), destruction_reach=True, unnamed_reach=True):
    """D4.10.2's achiever table. `drop` holds (row, atom form) pairs; it and the flags
    exist only to build the table mutants."""
    kind = effect[0]

    def keeper(row):
        return lambda form: (row, form) not in drop

    if kind in ("SetComp", "RemComp"):
        _, s, c = effect
        if not keeper(kind)("Comp"):
            return set()
        return {("Comp", u, c, kind == "SetComp") for u in reach(D, s, unnamed_reach)}
    if kind in ("Destroy", "RemId"):
        sources = D.named if destruction_reach else reach(D, effect[1], unnamed_reach)
        keep = keeper("Destroy")
        return {
            a
            for a in all_atoms(D)
            if a[1] in sources and not (a[0] == "Comp" and a[3] is True) and keep(form_of(a))
        }
    if kind in ("SetId", "SetLocus", "ClearLocus", "Create"):
        return set()
    s, r = effect[1], effect[2]
    if kind == "SetRel":
        row, targets = "SetRel", reach(D, effect[3], unnamed_reach)
    elif kind == "SetFC":
        row, targets = "SetFC", D.named
    else:
        row, targets = "Clear", None
    out = set()
    for u in reach(D, s, unnamed_reach):
        out |= relation_atoms(D, u, r, targets, keeper(row))
    if r == "Controls":
        for u in D.named:
            out |= relation_atoms(D, u, "Focus", None, keeper("Controls"))
    return out


def resolutions(D, state, terms):
    """Every label resolution of the UNNAMED slots in `terms`, a list of tuples.

    A result reference resolves to an identity that already exists: a named one, or
    FRESH once it is allocated."""
    domain = (*D.named, *([FRESH] if D is EXT and FRESH in state[0] else []))
    slots = [(i, j) for i, t in enumerate(terms) for j, x in enumerate(t) if x == UNNAMED]
    for values in product(domain, repeat=len(slots)):
        out = [list(t) for t in terms]
        for (i, j), v in zip(slots, values):
            out[i][j] = v
        yield [tuple(t) for t in out]


def successors(D, state, schema, policies):
    """C-D2.4 and C-D2.6 to C-D2.9 for a resolved schema, then C-D2.3."""
    live, rel, comp = state
    if any(e[0] == "Create" for e in schema):
        fresh = fresh_of(D, state)
        if fresh is None:
            return []
        live = live | {fresh}
        schema = [tuple(fresh if x == CREATED else x for x in e) for e in schema]
    patch = {r: list(rel[r]) for r in D.relations}
    comp_patch = {c: list(comp[c]) for c in D.components}
    fixed, free, roots = {}, [], set()
    for effect in schema:
        kind, s = effect[0], effect[1]
        if kind in ("Create", "SetId", "SetLocus", "ClearLocus"):
            continue
        if kind in ("Destroy", "RemId"):
            if s in live:
                roots.add(s)
            continue
        if kind in ("SetComp", "RemComp"):
            c, value = effect[2], kind == "SetComp"
            if s not in live and value:
                return []
            if fixed.setdefault(("c", c, s), value) != value:
                return []
            comp_patch[c][s] = value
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
        result = construct(D, live, trial, comp_patch, roots, policies)
        if result is not None and clauses_hold(D, result, schema):
            out.append(result)
    return out


def construct(D, live, patch, comp_patch, roots, policies):
    dead = set(roots)
    pending = list(roots)
    while pending:
        target = pending.pop()
        for r in D.relations:
            if policies[r] == "despawn":
                for source in D.ids:
                    if source in live and source not in dead and patch[r][source] == target:
                        dead.add(source)
                        pending.append(source)
    survivors = frozenset(live) - dead
    repaired = {}
    for r in D.relations:
        graph = [None] * len(D.ids)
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
    if not all(acyclic(repaired[r]) for r in D.acyclic):
        return None
    repaired["Focus"] = tuple(
        t if focus_valid(s, t, repaired["Controls"]) else None
        for s, t in enumerate(repaired["Focus"])
    )
    comp = {c: tuple(comp_patch[c][e] and e in survivors for e in D.ids) for c in D.components}
    state = (survivors, repaired, comp)
    return state if coherent(D, survivors, repaired) else None


def locus_state(state):
    live, rel, comp = state
    return rel["Contains"], live, {e for e, m in enumerate(comp["m"]) if m}


def clauses_hold(D, state, schema):
    live, rel, comp = state
    for effect in schema:
        kind, s = effect[0], effect[1]
        if kind in ("Destroy", "RemId"):
            ok = s not in live
        elif kind in ("Create", "SetId"):
            ok = s in live
        elif kind in ("SetLocus", "ClearLocus"):
            want = effect[2] if kind == "SetLocus" else None
            loci = locus_state(state)
            ok = all(read_locus(loci, m) == want for m in locus_area(loci, s))
        elif kind == "SetComp":
            ok = comp[effect[2]][s]
        elif kind == "RemComp":
            ok = not comp[effect[2]][s]
        elif kind == "SetRel":
            ok = rel[effect[2]][s] == effect[3]
        elif kind == "SetFC":
            ok = rel[effect[2]][s] is not None
        else:
            ok = rel[effect[2]][s] is None
        if not ok:
            return False
    return True


def policy_sets(D):
    cascading = [r for r in D.relations if r != "Focus"]
    return [
        {**dict(zip(cascading, picked)), "Focus": "detach"}
        for picked in product(POLICIES, repeat=len(cascading))
    ]


# Lemma B


def lemma_b(table, schemas, sample=None):
    """Return a counterexample to Lemma B over the core states under `table`, or None."""
    rng = random.Random(0)
    for state in core_worlds():
        before = atoms(CORE, state)
        for policies in policy_sets(CORE):
            for schema in schemas if sample is None else rng.sample(schemas, sample):
                given = set().union(*(table(CORE, e) for e in schema))
                for after in successors(CORE, state, schema, policies):
                    gained = atoms(CORE, after) - before
                    if not gained <= given:
                        return state, schema, policies, gained - given
    return None


KINDS = (
    "SetComp", "RemComp", "Destroy", "RemId", "SetId", "ClearRel", "SetFC", "RemFC",
    "SetRel", "SetLocus", "ClearLocus",
)


def unnamed_slots(terms):
    return sum(x == UNNAMED for t in terms for x in t)


def bounded(draw, limit):
    """Redraw until at most `limit` slots are unnamed, which bounds the resolutions."""
    while True:
        terms = draw()
        if unnamed_slots(terms) <= limit:
            return terms


def sample_effects(rng, size):
    """A schema of `size` effects over named, unnamed, and Create result terms."""
    create = rng.random() < 0.3
    terms = (*EXT.named, UNNAMED, *([CREATED] if create else []))
    out = [("Create", CREATED)] if create else []
    for _ in range(size):
        kind, s = rng.choice(KINDS), rng.choice(terms)
        if kind in ("SetComp", "RemComp"):
            out.append((kind, s, rng.choice(EXT.components)))
        elif kind in ("Destroy", "RemId", "SetId", "ClearLocus"):
            out.append((kind, s))
        elif kind == "SetLocus":
            out.append((kind, s, rng.choice(terms)))
        elif kind == "SetRel":
            out.append((kind, s, rng.choice(EXT.relations), rng.choice(terms)))
        else:
            out.append((kind, s, rng.choice(EXT.relations)))
    return out


def lemma_b_sampled(table, trials, coverage=None):
    """Lemma B over sampled EXT states and schemas, under every resolution of `*`."""
    rng = random.Random(2)
    for _ in range(trials):
        state = sample_state(rng)
        policies = rng.choice(policy_sets(EXT))
        schema = sample_effects(rng, rng.randint(1, 3))
        given = set().union(*(table(EXT, e) for e in schema))
        before = atoms(EXT, state)
        for resolved in resolutions(EXT, state, schema):
            for after in successors(EXT, state, resolved, policies):
                gained = atoms(EXT, after) - before
                if not gained <= given:
                    return state, schema, resolved, policies, gained - given
                if coverage is not None:
                    record(coverage, state, schema, resolved, after, gained)
    return None


def record(coverage, state, schema, resolved, after, gained):
    kinds = {e[0] for e in schema}
    if "Create" in kinds:
        coverage["Create"] += 1
    if {"SetLocus", "ClearLocus"} & kinds:
        coverage["Locus"] += 1
    if len(after[0]) < len(state[0]):
        coverage["destruction"] += 1
    if any(x == UNNAMED for e in schema for x in e) and gained:
        coverage["unnamed term with a gained atom"] += 1
    if any(a[0] == "Rel" and a[2] == "Focus" and a[3] == "Unset" for a in gained):
        coverage["Focus cleared"] += 1


# Lemma A and E2


CONDITIONS = ("Comp", "FC", "Unset", "Is", "IsNot", "Exists", "Distinct", "Locus")


def sample_guard(rng):
    """A conjunction of conditions under one existential local."""
    terms = (*EXT.named, UNNAMED, LOCAL)
    out = []
    for _ in range(rng.randint(1, 3)):
        kind, e, t = rng.choice(CONDITIONS), rng.choice(terms), rng.choice(terms)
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


def condition_holds(state, cond, witness):
    live, rel, comp = state
    cond = tuple(witness if x == LOCAL else x for x in cond)
    kind, e = cond[0], cond[1]
    if kind == "Comp":
        return comp[cond[2]][e] == cond[3]
    if kind == "FC":
        return (rel[cond[2]][e] is not None) == cond[3]
    if kind == "Exists":
        return (e in live) == cond[2]
    if kind == "Distinct":
        return e != cond[2]
    if kind == "Locus":
        return read_locus(locus_state(state), e) == cond[2]
    target = rel[cond[2]][e]
    if cond[3] == "Unset":
        return target is None
    return (target == cond[4]) == (cond[3] == "Is")


def guard_holds(state, guard):
    witnesses = sorted(state[0]) if any(LOCAL in c for c in guard) else [None]
    return any(all(condition_holds(state, c, w) for c in guard) for w in witnesses)


def ground(guard, local_as_named=False, free=actor_containment):
    """D4.10.2's grounding of a guard: (excluded, needs). The flag builds the mutant
    that grounds a local as the named identity 0, and `free` the mutants of the
    free actor containment."""
    needs, excluded = set(), False
    for cond in guard:
        if local_as_named:
            cond = tuple(0 if x == LOCAL else x for x in cond)
        if UNNAMED in cond or LOCAL in cond or free(cond):
            continue
        kind = cond[0]
        if kind == "Distinct":
            excluded |= cond[1] == cond[2]
        elif kind == "Exists":
            if cond[2] is False:
                needs.add(cond)
        elif kind != "Locus":
            needs.add(cond)
    return excluded, frozenset(needs)


def lemma_a(trials, local_as_named=False):
    """Lemma A, so E2: wherever a guard holds, its grounding is not rejected."""
    rng = random.Random(3)
    for _ in range(trials):
        state = sample_state(rng)
        guard = bounded(lambda: sample_guard(rng), 3)
        excluded, needs = ground(guard, local_as_named)
        here = atoms(EXT, state)
        for resolved in resolutions(EXT, state, list(guard)):
            if guard_holds(state, resolved) and (excluded or not needs <= here):
                return state, guard, resolved
    return None


def movement_frame(trials, free=actor_containment):
    """A step of `SetRelation(actor, Contains, t)`, `SetLocus(actor, t)`, or
    both changes no atom that `free` leaves bound."""
    rng = random.Random(5)
    shapes = [
        [("SetRel", ACTOR, CONTAINMENT)],
        [("SetLocus", ACTOR)],
        [("SetRel", ACTOR, CONTAINMENT), ("SetLocus", ACTOR)],
    ]
    for _ in range(trials):
        state = sample_state(rng)
        policies = rng.choice(policy_sets(EXT))
        target = rng.choice(EXT.named)
        step = [effect + (target,) for effect in rng.choice(shapes)]
        bound = {a for a in all_atoms(EXT) if not free(a)}
        before = atoms(EXT, state) & bound
        for after in successors(EXT, state, step, policies):
            if atoms(EXT, after) & bound != before:
                return state, step, after
    return None


# E1


def h_max(D, state, schemas, table, rounds):
    """D4.10.2's costs for guard-carrying schemas `(needs, effects)`."""
    cost = {a: 0 for a in atoms(D, state)}
    for _ in range(rounds):
        changed = False
        for needs, schema in schemas:
            if all(a in cost for a in needs):
                m = 1 + max((cost[a] for a in needs), default=0)
                for e in schema:
                    for a in table(D, e):
                        if cost.get(a, m + 1) > m:
                            cost[a] = m
                            changed = True
        if not changed:
            break
    return cost


def late_atom(D, state, schemas, steps, cost, bound=lambda atom: True):
    """Lemma C over every route of at most two steps: a `bound` atom true too early in `cost`."""
    frontier = [state]
    for depth in (1, 2):
        frontier = [after for x in frontier for after in steps(x)]
        for x in frontier:
            late = [a for a in atoms(D, x) if bound(a) and cost.get(a, depth + 1) > depth]
            if late:
                return x, late
    return None


def e1(table, routes, size=6, rounds=2):
    """Lemma C and E1 over core states: every atom true after an n-step route has max <= n.

    Each trial draws a small schema set, so an atom often has one achiever and a
    missing table entry cannot hide behind another schema's direct write.
    """
    rng = random.Random(1)
    guards = [
        None, ("Comp", 0, "c", True), ("Rel", 1, "Controls", "Unset"), ("FC", 2, "Focus", True),
    ]
    library = [((g,) if g else (), (e,)) for e in core_effects() for g in guards]
    states = list(core_worlds())
    for _ in range(routes):
        state = rng.choice(states)
        policies = rng.choice(policy_sets(CORE))
        schemas = rng.sample(library, size)
        cost = h_max(CORE, state, schemas, table, rounds)

        def steps(x):
            here = atoms(CORE, x)
            return [
                after
                for needs, schema in schemas
                if all(a in here for a in needs)
                for after in successors(CORE, x, list(schema), policies)
            ]

        found = late_atom(CORE, state, schemas, steps, cost)
        if found:
            return (state, schemas, *found)
    return None


def e1_sampled(table, routes, size=6, rounds=2):
    """E1 over EXT: guards with locals and `*`, effects with `*`, Create, and Locus."""
    rng = random.Random(4)
    for _ in range(routes):
        state = sample_state(rng)
        policies = rng.choice(policy_sets(EXT))
        schemas = [
            (bounded(lambda: sample_guard(rng), 1),
             tuple(bounded(lambda: sample_effects(rng, rng.randint(1, 2)), 1)))
            for _ in range(size)
        ]
        grounded = [(ground(g)[1], effects) for g, effects in schemas if not ground(g)[0]]
        cost = h_max(EXT, state, grounded, table, rounds)

        def steps(x):
            out = []
            for guard, effects in schemas:
                for resolved in resolutions(EXT, x, [*guard, *effects]):
                    if guard_holds(x, resolved[: len(guard)]):
                        out.extend(successors(EXT, x, resolved[len(guard):], policies))
            return out

        found = late_atom(EXT, state, schemas, steps, cost)
        if found:
            return (state, schemas, *found)
    return None


MOVES = ([("SetLocus", ACTOR)], [("SetRel", ACTOR, CONTAINMENT), ("SetLocus", ACTOR)])


def walk_ends(state, policies, depth=2):
    """Every state at most `depth` pure movement steps from `state`, itself included."""
    def key(x):
        live, rel, comp = x
        return live, tuple(sorted(rel.items())), tuple(sorted(comp.items()))

    seen, frontier = {key(state): state}, [state]
    for _ in range(depth):
        frontier = [
            after
            for x in frontier
            for shape in MOVES
            for target in EXT.named
            for after in successors(EXT, x, [e + (target,) for e in shape], policies)
        ]
        frontier = [seen.setdefault(key(x), x) for x in frontier if key(x) not in seen]
    return list(seen.values())


def e1_travel(routes, free=actor_containment, size=6, rounds=2):
    """E1 over travel steps: a walk then one label is one level, and every atom
    outside the free list that is true after `n` levels has `max <= n`. `free`
    builds the grounding mutants; the free list itself stays fixed."""
    rng = random.Random(6)
    for _ in range(routes):
        state = sample_state(rng)
        policies = rng.choice(policy_sets(EXT))
        schemas = [
            (bounded(lambda: sample_guard(rng), 1),
             tuple(bounded(lambda: sample_effects(rng, rng.randint(1, 2)), 1)))
            for _ in range(size)
        ]
        grounded = [
            (ground(g, free=free)[1], effects)
            for g, effects in schemas
            if not ground(g, free=free)[0]
        ]
        cost = h_max(EXT, state, grounded, gives, rounds)

        def steps(x):
            out = []
            for end in walk_ends(x, policies):
                out.append(end)
                for guard, effects in schemas:
                    for resolved in resolutions(EXT, end, [*guard, *effects]):
                        if guard_holds(end, resolved[: len(guard)]):
                            out.extend(successors(EXT, end, resolved[len(guard):], policies))
            return out

        found = late_atom(EXT, state, schemas, steps, cost, bound=lambda a: not actor_containment(a))
        if found:
            return (state, schemas, *found)
    return None


# Mutants


ROW_FORMS = {
    "SetComp": ("Comp",),
    "RemComp": ("Comp",),
    "SetRel": ("Is", "IsNot", "FC"),
    "SetFC": ("Is", "IsNot", "FC"),
    "Clear": ("Unset", "IsNot", "FC"),
    "Destroy": ("Exists", "Comp", "FC", "Unset", "Is", "IsNot"),
    "Controls": ("Unset", "IsNot", "FC"),
}


def table_mutants():
    out = {
        f"{row} without {form}": (lambda D, e, d=frozenset({(row, form)}): gives(D, e, drop=d))
        for row, forms in ROW_FORMS.items()
        for form in forms
    }
    out["no Focus rule"] = lambda D, e: gives(
        D, e, drop=frozenset(("Controls", f) for f in ROW_FORMS["Controls"])
    )
    out["destruction on its own source"] = lambda D, e: gives(D, e, destruction_reach=False)
    out["an unnamed term that gives nothing"] = lambda D, e: gives(D, e, unnamed_reach=False)
    return out


def main() -> None:
    singles = [(e,) for e in core_effects()]
    pairs = [(a, b) for a in core_effects() for b in core_effects() if a < b]
    count = sum(1 for _ in core_worlds())
    assert lemma_b(gives, singles) is None
    assert lemma_b(gives, pairs, sample=40) is None
    assert e1(gives, TRIALS) is None
    coverage = dict.fromkeys(
        ("Create", "Locus", "destruction", "unnamed term with a gained atom", "Focus cleared"), 0
    )
    assert lemma_b_sampled(gives, SAMPLED, coverage) is None
    assert all(coverage.values()), coverage
    assert lemma_a(SAMPLED) is None
    assert e1_sampled(gives, SAMPLED) is None
    assert movement_frame(SAMPLED) is None
    assert e1_travel(TRAVEL) is None

    mutants = table_mutants()
    for name, table in mutants.items():
        assert lemma_b_sampled(table, SAMPLED) or lemma_b(table, singles) is not None, name
    for name in ("no Focus rule", "destruction on its own source"):
        assert e1(mutants[name], TRIALS) is not None, name
    assert e1_sampled(mutants["an unnamed term that gives nothing"], SAMPLED) is not None
    assert e1(gives, TRIALS, rounds=1) is not None, "one round short"
    assert lemma_a(SAMPLED, local_as_named=True) is not None, "a local grounded as named"
    for name, free in FREE_MUTANTS.items():
        assert movement_frame(SAMPLED, free) is not None, name
        assert e1_travel(TRAVEL, free) is not None, name

    print(f"relaxation: Lemma B over {count} core states x {len(policy_sets(CORE))} policy sets, "
          f"{len(singles)} single effects and 40 sampled pairs per state")
    print(f"relaxation: E1 over {TRIALS} sampled six-schema core queries, "
          "routes of at most two steps")
    print(f"relaxation: Lemma B, Lemma A, and E1 over {SAMPLED} sampled extended trials each; "
          f"successors covered: {coverage}")
    print(f"relaxation: a pure movement step keeps every bound atom over {SAMPLED} "
          "sampled extended states")
    print(f"relaxation: E1 over {TRAVEL} sampled extended queries whose steps each follow "
          "a walk of up to two pure movement steps")
    print(f"relaxation: {len(mutants) + 2 + len(FREE_MUTANTS)} broken variants detected")


TRIALS = 20000
SAMPLED = 10000
TRAVEL = 4000
FREE_MUTANTS = {
    "actor containment bound": lambda cond: False,
    "only the target read free": lambda cond: actor_containment(cond) and cond[0] == "Rel",
    "only the forward component free": lambda cond: actor_containment(cond) and cond[0] == "FC",
}


if __name__ == "__main__":
    main()
