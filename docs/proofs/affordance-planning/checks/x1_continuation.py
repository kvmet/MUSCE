"""Bounded checks for conditional exclusions and fixed sequences."""

from itertools import product

from arguments import resolve, validate_argument
from x1_evaluation import HEALTH, atom
from x1_planning import Cutoff, guided


def excluded(rules, action, inputs, state):
    for schema, fixed, condition in rules:
        if schema != action or any(inputs[k] != v for k, v in fixed.items()):
            continue
        if condition is None or condition(state, inputs):
            return True
    return False


def check_rules():
    def critical(state, inputs):
        return atom("Health", "AtMost", state, "Critical")

    store = {(0, "result"): 1}
    args = (("known", 1), ("ref", 0, "result"), ("known", 2))
    cases = 0
    for target, weapon in product(args, repeat=2):
        inputs = {"target": resolve(target, store), "weapon": resolve(weapon, store)}
        for t, w, conditional in product((None, 1, 2), (None, 1, 2), (False, True)):
            fixed = {k: v for k, v in (("target", t), ("weapon", w)) if v is not None}
            rules = [("attack", fixed, critical if conditional else None)]
            for state in (None, *HEALTH):
                match = (t is None or t == inputs["target"]) and (w is None or w == inputs["weapon"])
                applies = not conditional or state in ("Depleted", "Critical")
                assert excluded(rules, "attack", inputs, state) == (match and applies)
                assert not excluded(rules, "parry", inputs, state)
                cases += 1

    rules = [("tell", {"message": "hi"}, None), ("tell", {"target": 2}, None)]
    for target, text in product((1, 2), ("hi", "bye")):
        inputs = {"target": target, "message": text}
        assert excluded(rules, "tell", inputs, None) == (target == 2 or text == "hi")
    return cases


def replay(root, labels, children, achieved, budget=1000, engine=1000):
    """Use coarse charges for calls, edge checks and witness assembly."""
    def charge():
        nonlocal budget, engine
        if engine == 0:
            raise Cutoff("engine")
        if budget == 0:
            raise Cutoff("revalidation")
        budget -= 1
        engine -= 1

    def visit(node, tail):
        charge()
        if not tail:
            return None
        action = tail[0]
        for child in children(node, action):
            charge()
            rest = () if achieved(node, action, child) else visit(child, tail[1:])
            if rest is not None:
                charge()
                return (child,) + rest
        return None

    try:
        witness = visit(root, labels)
    except Cutoff as stop:
        return "Exhausted", str(stop)
    if witness is None:
        return "Unsupported", None
    return "Witness", witness


def check_graphs():
    edges = tuple(product(range(2), repeat=3))
    words = [p for n in range(4) for p in product(range(2), repeat=n)]
    cases = 0
    for mask in range(256):
        graph = {edge for i, edge in enumerate(edges) if mask & (1 << i)}
        for forbidden, perform in product((None, 0, 1), (False, True)):
            rules = [] if forbidden is None else [(1, {}, lambda x, args: x == forbidden)]

            def children(x, action):
                if excluded(rules, action, {}, x):
                    return ()
                return tuple(y for y in range(2) if (x, action, y) in graph)

            def achieved(x, action, y):
                return (x, action) == (1, 1) if perform else y == 1

            def options(x):
                return [(a, y) for a in range(2) for y in children(x, a)]

            def goal(states, labels):
                return bool(labels) and achieved(states[-2], labels[-1], states[-1])

            # Enumerate every possible state word independently of replay.
            costs = []
            for labels in words:
                expected = set()
                for path in product(range(2), repeat=len(labels)):
                    for i, (x, a, y) in enumerate(zip((0,) + path, labels, path)):
                        if (x, a, y) not in graph or (a == 1 and x == forbidden):
                            break
                        success = (x == 1 and a == 1) if perform else y == 1
                        if success:
                            expected.add(path[:i + 1])
                            break
                status, result = replay(0, labels, children, achieved)
                if expected:
                    assert status == "Witness" and result in expected
                    costs.extend(len(p) for p in expected)
                else:
                    assert (status, result) == ("Unsupported", None)
                cases += 1
            plan, _ = guided(0, options, goal, lambda *args: 1, lambda s, p: 0, 3)
            if costs:
                assert plan[0] == min(costs)
            else:
                assert plan == "NoRoute"
    return cases


def check_boundaries():
    rules = [("equip", {}, lambda cursed, inputs: cursed)]

    def children(cursed, action):
        if excluded(rules, action, {}, cursed):
            return ()
        return (False,) if action == "lift" else (cursed,)

    def equip(before, action, after):
        return action == "equip"

    assert replay(True, ("equip",), children, equip) == ("Unsupported", None)
    assert replay(True, ("lift", "equip"), children, equip) == ("Witness", (False, False))

    # The first branch permits the next step but blocks the last one.
    def branches(state, action):
        if action == "choose":
            return (0, 1)
        if action == "wait":
            return (state,)
        return (2,) if state else ()

    def finish(before, action, after):
        return after == 2

    path = ("choose", "wait", "finish")
    assert replay(0, path[1:], branches, finish) == ("Unsupported", None)
    for limit in ("budget", "engine"):
        for n in range(14):
            status, result = replay(0, path, branches, finish, **{limit: n})
            if n < 13:
                assert status == "Exhausted"
                assert result == ("engine" if limit == "engine" else "revalidation")
            else:
                assert (status, result) == ("Witness", (1, 1, 2))

    def broken(state, action):
        raise ValueError("reader failure")

    try:
        replay(0, path, broken, finish)
    except ValueError as exc:
        assert str(exc) == "reader failure"
    else:
        raise AssertionError("a read error became a failed branch")


def check_roles():
    ref = ("ref", 0, "product")

    def equip(node, action):
        actual_roles, bindings = node
        validate_argument(ref, 1, {(0, "product")})
        if "product" not in actual_roles:
            return ()
        item = resolve(ref, bindings)
        return (item,) if item == "sword" else ()

    def check(roles, bindings):
        return replay((roles, bindings), ("equip",), equip, lambda x, a, y: True)

    assert check({"product"}, {(0, "product"): "sword"})[0] == "Witness"
    assert check({"product"}, {(0, "product"): "scrap"})[0] == "Unsupported"
    assert check({"scrap"}, {(0, "scrap"): "sword"})[0] == "Unsupported"
    try:
        check({"product"}, {})
    except KeyError as exc:
        assert exc.args == ((0, "product"),)
    else:
        raise AssertionError("a lost binding became a valid missing role")


if __name__ == "__main__":
    print(f"{check_rules()} exclusion cases passed")
    print(f"{check_graphs()} replay comparisons and 1536 search comparisons passed")
    check_boundaries()
    check_roles()
    print("role, curse, branch, cutoff and error fixtures passed")
