"""Finite checks for T2.1 through T2.5; run from any directory."""

from inspect import getsource
from itertools import product


VALUES = (None, *range(256))
CLAUSES = ("up", "down", "min", "max", "readable", "absent")
POLICIES = ("despawn", "detach", "reparent")


def gauge_sets(before, clauses, newborn=False):
    if not clauses:
        return set(VALUES) if newborn else {before}
    low, high, absent = 0, 255, True
    for clause in clauses:
        if clause in ("up", "down"):
            if before is None:
                return set()
            absent = False
            if clause == "up":
                low = max(low, before + 1)
            else:
                high = min(high, before - 1)
        elif clause == "min":
            high, absent = min(high, 0), False
        elif clause == "max":
            low, absent = max(low, 255), False
        elif clause == "readable":
            absent = False
        elif clause == "absent":
            high = -1
        else:
            raise ValueError(clause)
    return set(range(low, high + 1)) | ({None} if absent else set())


def gauge_reference(before, clauses, newborn=False):
    allowed = set()
    for after in VALUES:
        facts = {
            "up": before is not None and after is not None and before < after,
            "down": before is not None and after is not None and before > after,
            "min": after == 0,
            "max": after == 255,
            "readable": after is not None,
            "absent": after is None,
        }
        if clauses:
            holds = all(facts[c] for c in clauses)
        else:
            holds = newborn or after == before
        if holds:
            allowed.add(after)
    return allowed


def construct_native(graphs, policies, roots):
    size = len(graphs[0])
    dead = set(roots)
    pending = list(roots)
    while pending:
        target = pending.pop()
        for graph, policy in zip(graphs, policies):
            if policy == "despawn":
                for source, parent in enumerate(graph):
                    if parent == target and source not in dead:
                        dead.add(source)
                        pending.append(source)
    repaired = []
    for graph, policy in zip(graphs, policies):
        result = [None] * size
        for source in range(size):
            if source in dead:
                continue
            target = graph[source]
            if target in dead:
                if policy == "detach":
                    target = None
                elif policy == "despawn":
                    raise AssertionError("closure left a source of a dead target")
                else:
                    seen = set()
                    while target in dead:
                        if target in seen:
                            target = None
                            break
                        seen.add(target)
                        target = graph[target]
            result[source] = target
        repaired.append(tuple(result))
    return dead, tuple(repaired)


def reference_native(graphs, policies, roots):
    size = len(graphs[0])
    reachable = [[i == j for j in range(size)] for i in range(size)]
    for graph, policy in zip(graphs, policies):
        if policy == "despawn":
            for source, target in enumerate(graph):
                if target is not None:
                    reachable[target][source] = True
    for via in range(size):
        for start in range(size):
            for end in range(size):
                reachable[start][end] |= reachable[start][via] and reachable[via][end]
    dead = {i for i in range(size) if any(reachable[r][i] for r in roots)}
    repaired = []
    for graph, policy in zip(graphs, policies):
        row = []
        for source, target in enumerate(graph):
            if source in dead:
                row.append(None)
            elif policy == "reparent":
                path = []
                cursor = target
                for _ in range(size + 1):
                    path.append(cursor)
                    cursor = None if cursor is None else graph[cursor]
                row.append(next((v for v in path if v not in dead), None))
            else:
                row.append(None if target in dead else target)
        repaired.append(tuple(row))
    return dead, tuple(repaired)


def assert_gauge_case(candidate, before, clauses, newborn=False):
    actual = candidate(before, clauses, newborn)
    expected = gauge_reference(before, clauses, newborn)
    assert actual == expected, (before, clauses, newborn, actual, expected)


def assert_native_case(candidate, graphs, policies, roots):
    actual = candidate(graphs, policies, roots)
    expected = reference_native(graphs, policies, roots)
    assert actual == expected, (graphs, policies, roots, actual, expected)
    dead, repaired = actual
    assert roots <= dead
    assert all(t not in dead for row in repaired for t in row)


def check_gauges():
    comparisons = 0
    for before in VALUES:
        for mask in range(1 << len(CLAUSES)):
            clauses = tuple(c for i, c in enumerate(CLAUSES) if mask & (1 << i))
            for newborn in (False, True):
                assert_gauge_case(gauge_sets, before, clauses, newborn)
                comparisons += 1
    ranks = 0
    for before, after in product(range(256), repeat=2):
        if after > before:
            assert 255 - after <= 255 - before - 1
            ranks += 1
        elif after < before:
            assert after <= before - 1
            ranks += 1
    return comparisons, ranks


def check_native(size, relation_count):
    graphs = list(product((None, *range(size)), repeat=size))
    comparisons = 0
    for selected in product(graphs, repeat=relation_count):
        for policies in product(POLICIES, repeat=relation_count):
            for mask in range(1 << size):
                roots = {i for i in range(size) if mask & (1 << i)}
                assert_native_case(construct_native, selected, policies, roots)
                comparisons += 1
    return comparisons


def mutated(function, old, new):
    source = getsource(function)
    assert source.count(old) == 1, (function.__name__, old)
    namespace = dict(globals())
    exec(compile(source.replace(old, new), f"<mutant:{function.__name__}>", "exec"), namespace)
    return namespace[function.__name__]


def check_mutants():
    cases = (
        (gauge_sets, "before + 1", "before", assert_gauge_case, (7, ("up",))),
        (gauge_sets, "return set(VALUES) if newborn else {before}",
         "return set(VALUES)", assert_gauge_case, (7, ())),
        (construct_native, "target = graph[target]",
         "target = graph[target]\n                        break", assert_native_case,
         (((0, 0, None),), ("reparent",), {0})),
        (construct_native, "pending.append(source)", "pass", assert_native_case,
         (((None, 0, 1),), ("despawn",), {0})),
    )
    for function, old, new, check, args in cases:
        check(function, *args)
        mutant = mutated(function, old, new)
        try:
            check(mutant, *args)
        except AssertionError:
            continue
        raise AssertionError(("mutation survived", function.__name__, old, new))
    return len(cases)


def check_focus_boundary():
    def valid(controller, target, controls):
        if target is None or target == controller:
            return False
        seen = set()
        cursor = controls[target]
        while cursor is not None and cursor not in seen:
            if cursor == controller:
                return True
            seen.add(cursor)
            cursor = controls[cursor]
        return False

    def repair(controls, focus):
        return tuple(t if valid(s, t, controls) else None for s, t in enumerate(focus))

    assert repair((None, 0), (1, 0)) == (1, None)

    # A=0, B=1, x=2, y=3. Both Focus edges are valid before and after the patch.
    controls = [None, 0, 1, 2]
    focus = [2, 3, None, None]
    final_controls = [1, None, 3, 0]
    assert all(valid(s, t, controls) for s, t in enumerate(focus) if t is not None)
    nominal = repair(final_controls, focus)
    assert nominal == tuple(focus)
    for source, target in ((1, None), (0, 1), (3, 0), (2, 3)):
        controls[source] = target
        focus = repair(controls, focus)
    assert controls == final_controls
    assert tuple(focus) == (None, 3, None, None)
    assert tuple(focus) != nominal


def forest_states(size):
    for parents in product((None, *range(size)), repeat=size):
        cyclic = False
        for source in range(size):
            seen, node = set(), source
            while node is not None:
                if node in seen:
                    cyclic = True
                    break
                seen.add(node)
                node = parents[node]
        if cyclic:
            continue
        for live_mask in range(1 << size):
            live = {i for i in range(size) if live_mask & (1 << i)}
            if any(t is not None and (s not in live or t not in live)
                   for s, t in enumerate(parents)):
                continue
            for marker_mask in range(1 << size):
                markers = {i for i in range(size) if marker_mask & (1 << i)}
                if markers <= live:
                    yield parents, live, markers


def read_locus(state, subject):
    parents, live, markers = state
    node = parents[subject] if subject in live else None
    while node is not None:
        if node in markers:
            return node
        node = parents[node]
    return None


def locus_area(state, root):
    parents, live, markers = state
    area, pending = set(), [root]
    while pending:
        node = pending.pop()
        area.add(node)
        if node in live and node not in markers:
            pending.extend(s for s in live if parents[s] == node)
    return area


def reference_loci(state):
    parents, live, markers = state
    size = len(parents)
    reach = [[parents[s] == t for t in range(size)] for s in range(size)]
    for via in range(size):
        for source in range(size):
            for target in range(size):
                reach[source][target] |= reach[source][via] and reach[via][target]
    loci = {}
    for source in range(size + 1):
        ancestors = {m for m in markers if source in live and reach[source][m]}
        nearest = [m for m in ancestors if not any(reach[n][m] for n in ancestors)]
        assert len(nearest) <= 1
        loci[source] = nearest[0] if nearest else None
    return reach, loci


def read_slot(state, slot):
    parents, live, markers = state
    kind, subject = slot
    if kind == "live":
        return subject in live
    if kind == "marker":
        return subject in markers
    if kind == "parent":
        return parents[subject] if subject in live else None
    raise ValueError(kind)


def locus_dependencies(state, subject):
    slots = {("live", subject)}
    node = subject if subject in state[1] else None
    while node is not None:
        slots.add(("parent", node))
        node = read_slot(state, ("parent", node))
        if node is not None:
            slots.add(("marker", node))
            if read_slot(state, ("marker", node)):
                break
    return {slot: read_slot(state, slot) for slot in slots}


def check_locus():
    subjects = clauses = framed = 0
    for state in forest_states(4):
        _, live, markers = state
        reach, expected = reference_loci(state)
        for root in range(5):
            area = {root}
            if root in live:
                area |= {s for s in live if reach[s][root] and not any(
                    reach[s][m] and (m == root or reach[m][root]) for m in markers)}
            assert read_locus(state, root) == expected[root]
            assert locus_area(state, root) == area
            subjects += 1
            for target in (None, *range(5)):
                actual = all(read_locus(state, s) == target for s in locus_area(state, root))
                required = all(expected[s] == target for s in area)
                assert actual == required == (expected[root] == target)
                clauses += 1
    states = [(s, reference_loci(s)[1]) for s in forest_states(3)]
    for before, initial_loci in states:
        for subject in range(4):
            dependencies = locus_dependencies(before, subject)
            for after, final_loci in states:
                if all(read_slot(after, slot) == value for slot, value in dependencies.items()):
                    assert initial_loci[subject] == final_loci[subject]
                    framed += 1
    return subjects, clauses, len(states) ** 2 * 4, framed


if __name__ == "__main__":
    gauges, ranks = check_gauges()
    native = check_native(3, 2)
    native_four = check_native(4, 1)
    mutants = check_mutants()
    check_focus_boundary()
    loci, locus_clauses, frame_pairs, framed = check_locus()
    print(f"gauge intersections/frame: {gauges} exhaustive comparisons passed")
    print(f"ordinal progress: {ranks} strict pairs passed")
    print(f"native closure/repair: {native} exhaustive comparisons passed")
    print(f"four-identity single relation: {native_four} exhaustive comparisons passed")
    print(f"deliberate mutants detected: {mutants}")
    print("Focus cleanup: cyclic patch and intermediate cleanup fixtures passed")
    print(f"derived locus and Area: {loci} exhaustive subject cases passed")
    print(f"locus effect clauses: {locus_clauses} exhaustive comparisons passed")
    print(f"locus frame: {frame_pairs} state/subject pairs checked; {framed} preserve dependencies")
