"""X1-D2.1 to X1-D2.4 on finite readings and small inventory models."""

from itertools import product

from arguments import resolve
from transitions import construct_native, reference_native
from x1_evaluation import COLOUR, HEALTH, atom


def choices(values, before, clauses, live=True, default=None, created=False):
    if not clauses:
        return {None if not live else default if created else before}
    allowed = {None, *values} if live else {None}
    for effect in clauses:
        if effect in ("Up", "Down"):
            if before is None:
                return set()
            index = values.index(before)
            allowed.intersection_update(values[index + 1:] if effect == "Up" else values[:index])
        else:
            allowed.intersection_update({effect})
    return allowed


def holds(before, after, effect):
    if effect == "Up":
        return atom("Health", ">", after, before)
    if effect == "Down":
        return atom("Health", "<", after, before)
    return after == effect


def check_slots():
    cases = 0
    for values in (HEALTH, COLOUR):
        readings = (None, *values)
        effects = (*readings, "Up", "Down") if values == HEALTH else readings
        for size in range(4):
            for clauses in product(effects, repeat=size):
                for before in readings:
                    for live in (True, False):
                        expected = {b for b in readings if (live or b is None)
                                    and all(holds(before, b, e) for e in clauses)
                                    and (clauses or b == (before if live else None))}
                        assert choices(values, before, clauses, live) == expected
                        cases += 1
                for default in readings:
                    expected = {b for b in readings if all(holds(None, b, e) for e in clauses)
                                and (clauses or b == default)}
                    assert choices(values, None, clauses, default=default, created=True) == expected
                    cases += 1
    return cases


def check_joint():
    cases = 0
    values = (None, *HEALTH)
    for a, b, alias in product(values, values, (True, False)):
        for left, right in product(("Up", "Down", "Hurt", None), repeat=2):
            before = (a,) if alias else (a, b)
            slots = ((left, right),) if alias else ((left,), (right,))
            actual = set(product(*(choices(HEALTH, x, cs) for x, cs in zip(before, slots))))
            expected = {ys for ys in product(values, repeat=len(before))
                        if holds(a, ys[0], left) and holds(before[-1], ys[-1], right)}
            assert actual == expected
            for ys in actual:
                equal = ys[0] is not None and ys[0] == ys[-1]
                assert atom("Health", "=", ys[0], ys[-1]) == equal
                for i, name in enumerate(HEALTH):
                    assert atom("Health", "AtLeast", ys[0], name) == (ys[0] in HEALTH[i:])
                    assert atom("Health", "AtMost", ys[0], name) == (ys[0] in HEALTH[:i + 1])
            cases += 1
    return cases


def successors(graph, policy, roots, readings, effects):
    dead, graphs = construct_native((graph,), (policy,), roots)
    domains = [choices(HEALTH, value, effects.get(entity, ()), entity not in dead)
               for entity, value in enumerate(readings)]
    for after in product(*domains):
        yield dead, graphs, after


def check_projection():
    cases = 0
    for graph in product((None, 0, 1), repeat=2):
        for roots in ((), (0,), (1,), (0, 1)):
            for policy in ("detach", "reparent", "despawn"):
                dead, repaired = reference_native((graph,), (policy,), roots)
                for readings in ((), ("Hurt", "Critical")):
                    for effects in ([{}, {0: ("Up",)}, {1: (None,)}] if readings else [{}]):
                        expected = set()
                        for after in product((None, *HEALTH), repeat=len(readings)):
                            if any(after[i] is not None for i in dead if i < len(readings)):
                                continue
                            if all(holds(before, after[i], effects[i][0]) if i in effects
                                   else after[i] == (None if i in dead else before)
                                   for i, before in enumerate(readings)):
                                expected.add(after)
                        results = list(successors(graph, policy, roots, readings, effects))
                        assert all(d == dead and g == repaired for d, g, _ in results)
                        assert {ys for _, _, ys in results} == expected
                        cases += 1
    return cases


def fixed_preserved(before, after):
    return all(before[i] == after[i] for i in before.keys() & after.keys())


def check_templates():
    template = {"mass": 2, "colour": "Red"}
    before = {0: None, 1: 1}
    instances = {i: dict(template) for i in (2, 3)}
    instances[2]["colour"], = choices(COLOUR, None, ("Blue",), created=True,
                                       default=template["colour"])
    assert instances[2]["colour"] == "Blue"
    assert instances[3]["colour"] == template["colour"] == "Red"
    assert not choices(COLOUR, None, ("Blue", "Red"), created=True)
    after = before | {i: obj["mass"] for i, obj in instances.items()}
    assert fixed_preserved(before, after)
    changed = after | {2: 3}
    assert (after[2] < 4) == (changed[2] < 4)
    assert not fixed_preserved(after, changed)
    assert not fixed_preserved(after, after | {0: 1})
    assert not fixed_preserved(after, after | {1: None})
    assert fixed_preserved(after, before)

    def births(default, promised, destroy):
        target = default if promised is None else promised
        dead, (links,) = construct_native(((None, target),), ("detach",), destroy)
        if 1 in dead or (promised is not None and links[1] != promised):
            return set()
        return {links[1]}

    assert births(0, None, ()) == {0}
    assert births(0, None, (0,)) == {None}
    assert births(0, 0, (0,)) == set()
    assert births(None, 0, ()) == {0}


def loads(owners, masses):
    return tuple(sum(masses[i] for i, owner in enumerate(owners) if owner == pack)
                 for pack in (0, 1))


def inventory(owners, masses, item, target, promised):
    before = loads(owners, masses)
    final = list(owners)
    final[item] = target
    after = loads(final, masses)
    return {after} if all(after[p] < before[p] for p in promised) else set()


def check_membership():
    cases = 0
    for owners in product((None, 0, 1), repeat=2):
        for masses in product((1, 2), repeat=2):
            for item, target in product((0, 1), (None, 0, 1, "destroyed")):
                for promised in ((), (0,), (1,), (0, 1)):
                    expected = list(loads(owners, masses))
                    old = owners[item]
                    if old is not None:
                        expected[old] -= masses[item]
                    if target in (0, 1):
                        expected[target] += masses[item]
                    lowered = {old} if old is not None and old != target else set()
                    want = {tuple(expected)} if lowered.issuperset(promised) else set()
                    assert inventory(owners, masses, item, target, promised) == want
                    cases += 1
    return cases


def check_contracts():
    guarantees = {"mana": "Down"}
    intent = {"health": "Up"}
    rows = {"backlash": {"health": "Down"}}
    before = {"mana": "Hurt", "health": "Critical"}

    def accepted(name, after, exhaustive=False):
        if exhaustive and name not in rows:
            return False
        return all(holds(before[k], after[k], e)
                   for part in (guarantees, rows.get(name, {})) for k, e in part.items())

    assert choices(HEALTH, before["health"], (intent["health"],)) == {"Hurt", "Sound"}
    hurt = {"mana": "Critical", "health": "Depleted"}
    assert accepted("backlash", hurt)
    assert not accepted("backlash", dict(hurt, mana=before["mana"]))
    assert not accepted("backlash", dict(hurt, health="Hurt"))
    assert accepted("fizzle", dict(hurt, health="Critical"))
    assert not accepted("fizzle", hurt, exhaustive=True)
    assert not accepted("fizzle", {"mana": "Hurt", "health": "Sound"})

    def bind(step, roles, results, frontier):
        if set(results) != set(roles):
            raise ValueError("wrong roles")
        if any(not 0 <= value < frontier for value in results.values()):
            raise ValueError("unallocated result")
        return {(step, role): value for role, value in results.items()}

    ref = ("ref", 0, "product")
    assert resolve(ref, bind(0, ["product"], {"product": 2}, 3)) == 2
    assert resolve(ref, bind(0, ["product"], {"product": 3}, 4)) == 3
    assert resolve(ref, bind(0, ["product", "born"], {"product": 3, "born": 3}, 4)) == 3
    for value in (3, 4):
        try:
            bind(0, ["product"], {"product": value}, 3)
        except ValueError as error:
            assert str(error) == "unallocated result"
        else:
            raise AssertionError("a later allocation validated an earlier result")
    wrong = bind(0, ["scrap"], {"scrap": 2}, 3) | bind(1, ["product"], {"product": 2}, 4)
    try:
        resolve(ref, wrong)
    except KeyError as error:
        assert error.args == ((0, "product"),)
    else:
        raise AssertionError("a different occurrence or role supplied product")
    try:
        bind(0, ["product"], {}, 3)
    except ValueError as error:
        assert str(error) == "wrong roles"
    else:
        raise AssertionError("a promised result was missing")


if __name__ == "__main__":
    print(f"{check_slots()} slot comparisons passed")
    print(f"{check_joint()} alias and comparison cases passed")
    print(f"{check_projection()} native and gauge comparisons passed")
    print(f"{check_membership()} membership cases passed")
    check_contracts()
    check_templates()
    print("outcome, result role, template and fixed input cases passed")
