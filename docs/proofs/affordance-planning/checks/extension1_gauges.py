"""Preserved gauge-clause checks for the pre-rewrite language (old D2.5, T2.4,
T2.5 at git ebce627), held as starting evidence for the Extension 1 measure
obligations; run from any directory."""

from inspect import getsource
from itertools import product


VALUES = (None, *range(256))
CLAUSES = ("up", "down", "min", "max", "readable", "absent")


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


def assert_gauge_case(candidate, before, clauses, newborn=False):
    actual = candidate(before, clauses, newborn)
    expected = gauge_reference(before, clauses, newborn)
    assert actual == expected, (before, clauses, newborn, actual, expected)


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


if __name__ == "__main__":
    gauges, ranks = check_gauges()
    mutants = check_mutants()
    print(f"gauge intersections/frame: {gauges} exhaustive comparisons passed")
    print(f"ordinal progress: {ranks} strict pairs passed")
    print(f"deliberate mutants detected: {mutants}")
