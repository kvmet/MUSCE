"""Bounded checks for Section 3 argument and allocation definitions; run from
any directory. Entity-only core: resolution and allocation certificates."""

from inspect import getsource
from itertools import combinations, permutations


def validate_argument(argument, consumer, declarations):
    tag, *body = argument
    if tag == "known":
        return
    producer, parameter = body
    if producer >= consumer:
        raise ValueError("forward reference")
    if (producer, parameter) not in declarations:
        raise ValueError("missing result declaration")


def resolve(argument, bindings):
    if argument[0] == "known":
        return argument[1]
    key = argument[1:]
    if key not in bindings:
        raise KeyError(key)
    return bindings[key]


def certificate_cases(frontier, limit, slots):
    cases = set()
    for successor in range(frontier, limit + 1):
        allocated = tuple(range(frontier, successor))
        for created in permutations(allocated, slots):
            temporary = frozenset(allocated) - frozenset(created)
            cases.add((successor, created, temporary))
    return cases


def trace_cases(frontier, limit, slots):
    cases = set()
    capacity = limit - frontier
    for allocation_count in range(capacity + 1):
        allocated = []
        cursor = frontier
        for _ in range(allocation_count):
            assert cursor < limit
            allocated.append(cursor)
            cursor += 1
        for kept_count in range(len(allocated) + 1):
            for kept in combinations(allocated, kept_count):
                removed = frozenset(allocated) - frozenset(kept)
                for created in permutations(kept, slots):
                    if frozenset(created) == frozenset(kept):
                        cases.add((cursor, created, removed))
    return cases


def mutated(function, old, new):
    source = getsource(function)
    assert source.count(old) == 1, (function.__name__, old)
    namespace = dict(globals())
    exec(compile(source.replace(old, new), f"<mutant:{function.__name__}>", "exec"), namespace)
    return namespace[function.__name__]


def check_arguments():
    declarations = {(0, "e"), (1, "e")}
    valid = (
        ("known", 9),
        ("known", 0),
        ("known", 5),
        ("ref", 0, "e"),
        ("ref", 1, "e"),
    )
    for argument in valid:
        validate_argument(argument, 2, declarations)

    invalid = (
        (("ref", 2, "e"), "forward reference"),
        (("ref", 3, "e"), "forward reference"),
        (("ref", 0, "absent"), "missing result declaration"),
        (("ref", 1, "absent"), "missing result declaration"),
    )
    for argument, message in invalid:
        try:
            validate_argument(argument, 2, declarations)
        except ValueError as error:
            assert str(error) == message
        else:
            raise AssertionError((argument, "accepted"))

    dead_entity = 3
    bindings = {(0, "e"): dead_entity, (1, "e"): dead_entity}
    assert resolve(("ref", 0, "e"), bindings) == dead_entity
    assert resolve(("ref", 1, "e"), bindings) == dead_entity
    assert (0, "e") != (1, "e")
    assert resolve(("known", 7), bindings) == 7
    try:
        resolve(("ref", 0, "absent"), bindings)
    except KeyError:
        pass
    else:
        raise AssertionError("missing binding resolved")
    return len(valid) + len(invalid) + 4


def check_allocations(candidate=certificate_cases, limit=5, max_slots=3):
    comparisons = 0
    temporary_cases = future_aliases = 0
    for frontier in range(1, limit + 1):
        for slots in range(max_slots + 1):
            certificates = candidate(frontier, limit, slots)
            traces = trace_cases(frontier, limit, slots)
            assert certificates == traces, (frontier, slots, certificates ^ traces)
            comparisons += 1
            temporary_cases += sum(bool(case[2]) for case in certificates)
            future_constant = frontier
            future_aliases += sum(future_constant in created for _, created, _ in certificates)
            for successor, created, temporary in certificates:
                assert len(created) == len(set(created)) == slots
                assert all(frontier <= value < successor for value in created)
                assert temporary == frozenset(range(frontier, successor)) - set(created)
                assert successor >= frontier
    assert temporary_cases and future_aliases
    assert not candidate(limit, limit, 1)
    assert candidate(2, limit, 0) >= {(3, (), frozenset({2}))}
    certificates = candidate(2, 5, 1)
    assert (5, (4,), frozenset({2, 3})) in certificates
    assert not any(4 in created for successor, created, _ in certificates if successor <= 3)
    return comparisons, temporary_cases, future_aliases


def check_mutants():
    caught = 0

    # A certificate that omits the initial frontier identity disagrees with the
    # allocation traces.
    bad_cert = mutated(
        certificate_cases,
        "range(frontier, successor)",
        "range(frontier + 1, successor)",
    )
    try:
        check_allocations(bad_cert)
    except (AssertionError, KeyError, ValueError):
        caught += 1
    else:
        raise AssertionError("initial-drop mutation survived")

    # A trace generator that loses Create orderings disagrees with the
    # certificate set.
    global trace_cases
    original = trace_cases
    trace_cases = mutated(
        trace_cases,
        "for created in permutations(kept, slots):",
        "for created in combinations(kept, slots):",
    )
    try:
        check_allocations(certificate_cases)
    except (AssertionError, KeyError, ValueError):
        caught += 1
    else:
        raise AssertionError("ordering mutation survived")
    finally:
        trace_cases = original

    return caught


def main():
    arguments = check_arguments()
    allocations = check_allocations()
    mutants = check_mutants()
    print(f"arguments={arguments}")
    print(
        "allocation frontier/slot comparisons={}, temporary certificates={}, "
        "future-constant aliases={}".format(*allocations)
    )
    print(f"mutants caught={mutants}")


if __name__ == "__main__":
    main()
