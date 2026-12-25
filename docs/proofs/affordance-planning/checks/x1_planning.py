"""Bounded comparisons for X1-D2.5 to X1-D2.7 and canonical allocation."""

from heapq import heappop, heappush
from itertools import product

from arguments import certificate_cases, resolve
from x1_evaluation import HEALTH
from x1_transitions import choices


class Cutoff(Exception):
    pass


def guided(root, edges, goal, weight, estimate, horizon, default=1, cap=None,
           search=10000, improve=10000, engine=20000):
    phase = search
    best = None
    seen = set()
    queue = []
    serial = 0

    def charge():
        nonlocal phase, engine
        if not engine:
            raise Cutoff("engine")
        if not phase:
            raise Cutoff("search" if best is None else "improvement")
        phase -= 1
        engine -= 1

    def file(states, labels, cost):
        nonlocal serial
        charge()
        rank = cost + estimate(states, labels) * default
        heappush(queue, (rank, serial, cost, states, labels))
        serial += 1

    try:
        charge()
        for limit in (horizon, search, improve, engine, default):
            if type(limit) is not int or limit < 0:
                raise ValueError("invalid search parameter")
        if cap is not None and (type(cap) is not int or cap <= 0):
            raise ValueError("invalid plan cap")
        file((root,), (), 0)
        while queue:
            charge()
            if best is not None and all(entry[2] >= best[0] for entry in queue):
                return best, "bound"
            _, _, cost, states, labels = heappop(queue)
            if goal(states, labels):
                charge()
                if best is None:
                    phase = improve
                if best is None or cost < best[0]:
                    best = cost, states, labels
                if cap is not None:
                    seen.add(labels)
                    if len(seen) == cap:
                        return best, "cap"
                if improve == 0:
                    return best, "improvement"
            elif len(labels) < horizon:
                for action, child in edges(states[-1]):
                    charge()
                    amount = weight(root, labels, action, states[-1], child)
                    if amount < 0:
                        raise ValueError("invalid weight")
                    file(states + (child,), labels + (action,), cost + amount)
    except Cutoff as stop:
        return (best if best is not None else "Exhausted"), str(stop)
    return (best if best is not None else "NoRoute"), "empty"


def check_graphs():
    cases = 0
    triples = tuple(product(range(2), repeat=3))
    for mask in range(256):
        graph = {edge for i, edge in enumerate(triples) if mask & (1 << i)}

        def edges(x):
            return sorted((a, y) for s, a, y in graph if s == x)

        def weight(root, prefix, action, x, y):
            return (len(prefix) + action + x + 2 * y + root) % 4

        for perform, horizon in product((False, True), range(4)):
            def goal(states, labels):
                if perform:
                    return bool(labels) and labels[-1] == 1 and states[-2] == 1
                return states[-1] == 1

            # Enumerate words of edges independently of the queue and its bound.
            successes = set()
            for n in range(horizon + 1):
                for path in product(tuple(graph), repeat=n):
                    states = (0,) + tuple(y for _, _, y in path)
                    if any(x != states[i] for i, (x, _, _) in enumerate(path)):
                        continue
                    labels = tuple(a for _, a, _ in path)
                    success = states[-1] == 1
                    if perform:
                        success = bool(path) and path[-1][:2] == (1, 1)
                    if success:
                        cost = sum((i + a + x + 2 * y) % 4 for i, (x, a, y) in enumerate(path))
                        successes.add((cost, states, labels))
            for default in (0, 7):
                for cap in (None, 1, 2):
                    result, reason = guided(0, edges, goal, weight, lambda s, p: s[-1] + len(p),
                                            horizon, default, cap)
                    assert reason in ("empty", "bound", "cap")
                    if not successes:
                        assert (result, reason) == ("NoRoute", "empty")
                    else:
                        assert result in successes
                        if cap is None:
                            assert result[0] == min(successes)[0]
                    cases += 1
    return cases


def check_limits():
    # The second A is a cheaper prediction. Only B can fill the second slot.
    prices = {1: 9, 2: 6, 3: 4, 4: 1}
    estimates = {0: 0, 1: 0, 2: 10, 3: 20, 4: 100}

    def run(**options):
        return guided(0, lambda x: (("A", 1), ("A", 2), ("B", 3), ("C", 4)),
                      lambda s, p: bool(p), lambda r, p, a, x, y: prices[y],
                      lambda s, p: estimates[s[-1]], 1, **options)

    first = (9, (0, 1), ("A",))
    assert run(cap=1) == (first, "cap")
    assert run(improve=0) == (first, "improvement")
    assert run(engine=13) == (first, "engine")
    assert run(cap=2) == ((4, (0, 3), ("B",)), "cap")
    cheapest = (1, (0, 4), ("C",))
    assert run(cap=6) == run() == (cheapest, "empty")
    assert run(default=0) == (cheapest, "bound")
    for n in range(20):
        assert run(search=n) == (("Exhausted", "search") if n < 13 else run())
        for result, limit, left in ((run(improve=n), "improvement", n),
                                    (run(engine=n), "engine", n - 13)):
            if left < 0:
                assert result == ("Exhausted", limit)
            elif left < 6:
                witness, reason = result
                assert reason == limit and witness[0] == (9, 6, 4)[left // 2]
            else:
                assert result == (cheapest, "empty")
    for invalid in ({"cap": 0}, {"cap": 1.5}, {"search": -1}, {"improve": -1},
                    {"engine": -1}, {"default": -1}):
        try:
            run(**invalid)
        except ValueError as error:
            expected = "invalid plan cap" if "cap" in invalid else "invalid search parameter"
            assert str(error) == expected
        else:
            raise AssertionError(invalid)

    def visit(x):
        if x == 0:
            return (("finish", 1), ("start", 2))
        raise ValueError("read during improvement")

    def search(**opts):
        return guided(0, visit, lambda s, p: s[-1] == 1, lambda r, p, a, x, y: 2 - y,
                      lambda s, p: 100 if s[-1] == 2 else 0, 2, **opts)

    assert search(cap=1) == ((1, (0, 1), ("finish",)), "cap")
    try:
        search()
    except ValueError as error:
        assert str(error) == "read during improvement"
    else:
        raise AssertionError("a published route masked an error")


def check_requests():
    store = {(0, "product"): 2}
    inputs = (("known", 1), ("known", 2), ("ref", 0, "product"))

    def tell(arg, message):
        return ("tell", arg, message)

    def matches(label, fixed, favourite, excluded):
        _, arg, text = label
        target = resolve(arg, store)
        return ((fixed is None or fixed == target) and target != favourite
                and text == "hi" and (target, text) not in excluded)

    offered = {tell(arg, text) for arg, text in product(inputs, ("hi", "bye"))}
    acceptable = {tell(inputs[1], "hi"), tell(inputs[2], "hi")}
    for fixed in (2, None):
        assert {a for a in offered if matches(a, fixed, 1, set())} == acceptable
    assert not any(matches(a, 2, None, {(2, "hi")}) for a in offered)
    assert not any(matches(a, 3, None, set()) for a in offered)

    def prices(cap):
        def options(state):
            return [(tell(arg, "hi"), i) for i, arg in enumerate(reversed(inputs))]

        return guided(-1, options, lambda s, p: bool(p), lambda r, p, a, x, y: 3 - y,
                      lambda s, p: s[-1] * 2 if p else 0, 1, cap=cap)

    # Two references to the same execution value retain distinct plan keys.
    assert prices(2)[0][0] == 2
    assert prices(3)[0][0] == 1

    def steps(state):
        if state == "Critical":
            for after in choices(HEALTH, state, ("Up",)):
                yield "heal", after
        if state == "Hurt":
            yield "smoke", "Hurt"

    def request(h):
        return guided("Critical", steps, lambda s, p: p[-1:] == ("smoke",),
                      lambda r, p, a, x, y: HEALTH.index(y), lambda s, p: 0, h)

    assert request(1) == ("NoRoute", "empty")
    assert request(2) == ((4, ("Critical", "Hurt", "Hurt"), ("heal", "smoke")), "empty")
    root = guided(0, None, lambda s, p: True, None, lambda s, p: 0, 0)
    assert root == ((0, (0,), ()), "empty")


def check_allocation():
    cases = 0
    for frontier, slots in product(range(2, 5), (1, 2)):
        for final, births, temporary in certificate_cases(frontier, 6, slots):
            canonical = tuple(range(frontier, frontier + slots))
            rename = dict(zip(births, canonical))
            rename.update(zip(sorted(set(canonical) - set(births)),
                              sorted(set(births) - set(canonical))))
            assert {rename.get(i, i) for i in range(7)} == set(range(7))
            assert all(rename.get(i, i) == i for i in range(frontier))
            # Actual bindings and ordinary aliases of these births survive compaction.
            compact = frontier + slots
            for item in (*range(frontier), *births):
                assert item < final and rename.get(item, item) < compact
            for item in temporary:
                assert item < final and rename.get(item, item) >= compact
            for role, owner in enumerate(births):
                masses = dict(zip(births, range(1, slots + 1)))
                moved = {rename[i]: mass for i, mass in masses.items()}
                ref = ("ref", 0, role)
                bound = resolve(ref, {(0, role): owner})
                transported = resolve(ref, {(0, role): canonical[role]})
                assert rename[bound] == transported
                assert masses[bound] == moved[transported]
                assert final - frontier == slots + len(temporary)
                cases += 1
    advances = certificate_cases(2, 4, 1)
    assert {(3, (2,), frozenset()), (4, (3,), frozenset({2}))} <= advances
    assert {birth % 2 for _, (birth,), _ in advances} == {0, 1}
    assert {final - 2 for final, _, _ in advances} == {1, 2}
    return cases


if __name__ == "__main__":
    print(f"{check_graphs()} guided comparisons passed")
    check_limits()
    check_requests()
    print("budgets, caps, error propagation and action requests passed")
    print(f"{check_allocation()} allocation cases and counterexamples passed")
