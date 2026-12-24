"""X1 execution, observation sufficiency and progress on small worlds."""

from dataclasses import dataclass, replace
from itertools import product

from arguments import resolve
from x1_continuation import excluded, replay
from x1_evaluation import HEALTH, atom
from x1_planning import guided


@dataclass(frozen=True)
class State:
    material: bool = True
    mass: int = 2
    frontier: int = 2
    live_birth: int | None = None
    is_sword: bool = False
    equipped: bool = False
    cursed: bool = False


START = State()
SCRAP = State(material=False, frontier=3, live_birth=2)
SWORD = replace(SCRAP, is_sword=True)
REF = ("ref", 0, "product")
RULES = [("equip", {}, lambda s, args: s.cursed)]
CREATE_ROLES = {"forged": "product", "flawed": "product", "waste": "scrap"}


def forge_edges(node):
    state, store = node
    if state.material:
        item = state.frontier
        child = replace(state, material=False, frontier=item + 1, live_birth=item, is_sword=True)
        yield "forge", (child, store | {(0, "product"): item})


def equip_edges(node, action):
    state, store = node
    if REF[1:] not in store:
        return ()
    item = resolve(REF, store)
    if not state.is_sword or state.live_birth != item:
        return ()
    if excluded(RULES, action, {"item": item}, state):
        return ()
    return ((replace(state, equipped=True), store),)


def plan(perform):
    def children(node):
        yield from forge_edges(node)
        for child in equip_edges(node, "equip"):
            yield "equip", child

    def goal(states, labels):
        return labels[-1:] == ("forge",) if perform else states[-1][0].equipped

    result, _ = guided((START, {}), children, goal, lambda *args: 1, lambda *args: 0, 2)
    return result


def turn(route, perform, outcome, post, roles, exhaustive=False, budget=10,
         before=START, authorized=True, wrote=False, deterministic=False):
    _, nodes, labels = route
    if not perform and before.equipped:
        return "Achieved", {}
    if not authorized or not before.material:
        return "Blocked", {}
    if outcome == "refused":
        valid = not deterministic and not wrote and post == before and not roles
        return ("Refused" if valid else "Error"), {}

    role = CREATE_ROLES.get(outcome)
    if role is None and exhaustive:
        return "Error", {}
    if set(roles) != ({role} if role else set()):
        return "Error", {}
    # All resolved attempts consume the material. The old actor's mass is fixed.
    if post.material or post.mass != before.mass or post.frontier < before.frontier:
        return "Error", {}
    if role and not before.frontier <= roles[role] < post.frontier:
        return "Error", {}
    if role and roles[role] != post.live_birth:
        return "Error", {}
    if outcome == "forged" and not post.is_sword:
        return "Error", {}

    store = {(0, key): item for key, item in roles.items()}
    if perform and labels[0] == "forge" and before.material:
        return "Achieved", store
    if not perform and post.equipped:
        return "Achieved", store
    if (post, store) == nodes[1]:
        return "Keep", store
    status, _ = replay((post, store), labels[1:], equip_edges,
                       lambda x, a, y: y[0].equipped, budget)
    return status, store


def check_commits():
    cases = 0
    for perform in (False, True):
        route = plan(perform)
        assert route[2] == (("forge",) if perform else ("forge", "equip"))
        for outcome, exhaustive in product((*CREATE_ROLES, "other"), (False, True)):
            tuples = ({}, {"product": 2}, {"scrap": 2}, {"product": 1})
            for result, base, changed in product(tuples, (SWORD, SCRAP), (False, True)):
                after = replace(base, mass=3 if changed else 2)
                status, store = turn(route, perform, outcome, after, result, exhaustive)
                # Enumerate legal observations independently of the validator.
                legal = {
                    "forged": [(SWORD, {"product": 2})],
                    "flawed": [(state, {"product": 2}) for state in (SCRAP, SWORD)],
                    "waste": [(state, {"scrap": 2}) for state in (SCRAP, SWORD)],
                    "other": [] if exhaustive else [(state, {}) for state in (SCRAP, SWORD)],
                }
                if (after, result) not in legal[outcome]:
                    assert (status, store) == ("Error", {})
                else:
                    assert store == {(0, k): v for k, v in result.items()}
                    if perform:
                        assert status == "Achieved"
                    elif base == SWORD and "product" in result:
                        assert status == "Keep"
                    else:
                        assert status == "Unsupported"
                cases += 1
    return cases


def check_decisions():
    route = plan(False)
    actual = replace(SWORD, frontier=4, live_birth=3)
    attempt = (route, False, "forged", actual, {"product": 3})
    assert turn(*attempt) == ("Witness", {(0, "product"): 3})
    assert turn(*attempt, budget=0) == ("Exhausted", {(0, "product"): 3})
    assert turn(plan(True), True, "flawed", actual, {"product": 2}) == ("Error", {})
    assert turn(*attempt, authorized=False)[0] == "Blocked"
    assert turn(*attempt, before=replace(START, material=False))[0] == "Blocked"
    assert turn(*attempt, before=replace(START, equipped=True)) == ("Achieved", {})
    assert turn(route, False, "forged", replace(actual, frontier=3), {"product": 3})[0] == "Error"
    assert turn(route, False, "forged", replace(actual, cursed=True),
                {"product": 3})[0] == "Unsupported"
    assert turn(route, False, "other", replace(SCRAP, equipped=True), {}, budget=0)[0] == "Achieved"
    assert turn(route, False, "forged", replace(SCRAP, equipped=True), {}) == ("Error", {})
    assert turn(route, False, "refused", START, {}) == ("Refused", {})
    assert turn(route, False, "refused", SCRAP, {}) == ("Error", {})
    assert turn(route, False, "refused", START, {}, wrote=True) == ("Error", {})
    assert turn(route, False, "refused", START, {}, deterministic=True) == ("Error", {})

    # A new curse can block a previously witnessed step.
    _, store = turn(*attempt)
    assert equip_edges((actual, store), "equip")
    assert not equip_edges((replace(actual, cursed=True), store), "equip")


def check_repeat():
    active = None

    def offer(perform):
        nonlocal active
        if active is None or active[1] != perform:
            active = (plan(perform), perform)
        return active

    def run(*args, **kwargs):
        nonlocal active
        result = turn(*active, *args, **kwargs)
        if result[0] == "Achieved":
            active = None
        return result

    state_goal = offer(False)
    first = offer(True)
    assert first != state_goal and offer(True) is first
    assert run("flawed", SCRAP, {"product": 2}) == ("Achieved", {(0, "product"): 2})
    assert offer(True) is not first
    assert run("refused", SCRAP, {}, before=SCRAP) == ("Blocked", {})
    ready = replace(SCRAP, material=True, live_birth=None)
    actual = replace(SWORD, frontier=4, live_birth=3)
    assert run("forged", actual, {"product": 3}, before=ready) == (
        "Achieved", {(0, "product"): 3}
    )


def check_timing():
    def use(committed, reactions):
        observed = committed == "Empty"
        for change in reactions:
            committed = change(committed)
        return observed, committed

    assert use("Empty", [lambda vial: None]) == (True, None)
    assert use(None, []) == (False, None)


def check_observations():
    # At most one birth survives, either a sword or scrap.
    route = plan(False)
    decisions = {}
    flags = (False, True)
    for outcome, item, mass, frontier, live, sword, cursed, equipped in product(
        ("forged", "flawed"), (2, 3), (2, 3), (3, 4), (None, 2, 3), flags, flags, flags
    ):
        if (live is None and sword) or (live is not None and live >= frontier):
            continue
        state = State(False, mass, frontier, live, sword, equipped, cursed)
        key = outcome, item, mass, frontier, live, sword, cursed, equipped
        status, _ = turn(route, False, outcome, state, {"product": item})
        decisions[key] = status

    def sufficient(mask):
        verdicts = {}
        for key, result in decisions.items():
            visible = tuple(v for i, v in enumerate(key) if mask & (1 << i))
            if verdicts.setdefault(visible, result) != result:
                return False
        return True

    full = (1 << len(next(iter(decisions)))) - 1
    for mask in range(full + 1):
        assert sufficient(mask) == (mask == full)
    return len(decisions), full + 1


def progress(path, direction, target):
    rank = HEALTH.index

    def distance(reading):
        difference = rank(target) - rank(reading)
        return max(0, difference if direction == "AtLeast" else -difference)

    remaining = distance(path[0])
    initial = remaining
    count = reversals = 0
    for i, reading in enumerate(path):
        if i:
            change = distance(reading) - remaining
            if change > 0:
                reversals += change
            elif change < 0 and i % 2:
                count += 1
            remaining += change
        assert count + remaining <= initial + reversals
        reached = atom("Health", direction, reading, target)
        assert reached == (remaining == 0)
        assert reached or count < initial + reversals
        if reached:
            return True, count, reversals
    return False, count, reversals


def check_progress():
    cases = 0
    # Odd transitions are commits. Even transitions are between turns.
    for direction, target in product(("AtLeast", "AtMost"), HEALTH):
        order = HEALTH if direction == "AtLeast" else HEALTH[::-1]
        below = order[:order.index(target)]
        boundaries = {v: frozenset(below[order.index(v):]) for v in order}
        for path in product(HEALTH, repeat=7):
            steps = lost = 0
            for i, value in enumerate(path):
                if i:
                    old, new = boundaries[path[i - 1]], boundaries[value]
                    lost += len(new - old)
                    if i % 2 and old - new:
                        steps += 1
                if value not in below:
                    break
            expected = value not in below, steps, lost
            assert progress(path, direction, target) == expected
            cases += 1

    def down(*path):
        return progress(path, "AtMost", "Depleted")

    assert down("Sound", "Hurt", "Hurt", "Critical", "Critical", "Depleted") == (True, 3, 0)
    assert down("Sound", "Hurt", "Sound", "Hurt", "Sound", "Hurt",
                "Hurt", "Critical", "Critical", "Depleted") == (True, 5, 2)
    for n in (1, 2, 8, 32):
        assert down("Sound", *(("Hurt", "Sound") * n)) == (False, n, n)
        assert down(*(["Sound"] * (2 * n + 1))) == (False, 0, 0)
    return cases


if __name__ == "__main__":
    print(f"{check_commits()} contract and completion cases passed")
    check_decisions()
    check_repeat()
    check_timing()
    pairs, masks = check_observations()
    print(f"{pairs} report and state combinations checked under {masks} observation masks")
    print("dispatch, publication, continuation and cleanup fixtures passed")
    print(f"{check_progress()} progress cases and reversal examples passed")
