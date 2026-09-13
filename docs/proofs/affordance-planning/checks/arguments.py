"""Bounded checks for Section 3 argument and allocation definitions."""

from inspect import getsource
from itertools import combinations, permutations, product


PINS = ("pin0", "pin1")
PIN_CLASSES = (("pin", 0), ("pin", 1))


def validate_argument(argument, consumer, declarations):
    tag, *body = argument
    if tag == "known":
        value_sort, _ = body
        if value_sort != consumer:
            raise ValueError("ill-typed known value")
        return
    producer, parameter = body
    if producer >= declarations["consumer"]:
        raise ValueError("forward reference")
    result_sort = declarations["results"].get((producer, parameter))
    if result_sort is None:
        raise ValueError("missing result declaration")
    if result_sort != consumer:
        raise ValueError("ill-typed result reference")


def resolve(argument, bindings):
    if argument[0] == "known":
        return argument[2]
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


def abstract_extensions(result_count):
    def visit(results, anonymous):
        if len(results) == result_count:
            yield tuple(results)
            return
        choices = list(PIN_CLASSES)
        choices.extend(("anon", index) for index in range(anonymous))
        choices.append(("anon", anonymous))
        for choice in choices:
            yield from visit(results + [choice], anonymous + (choice == ("anon", anonymous)))

    return visit([], 0)


def origin_weights(result_count):
    weights = [("known0", 101), ("known1", 103)]
    weights.extend((f"result{step}", 1 << step) for step in range(result_count))
    return tuple(weights)


def abstract_observation(results):
    origins = (("known0", PIN_CLASSES[0]), ("known1", PIN_CLASSES[1])) + tuple(
        (f"result{step}", value) for step, value in enumerate(results)
    )
    weights = dict(origin_weights(len(results)))
    exclusions = tuple(
        (pin, tuple(label for label, value in origins if value == pin))
        for pin in PIN_CLASSES
    )
    weighted = tuple((label, value, weights[label]) for label, value in origins)
    minima = tuple(
        (value, min(weight for _, other, weight in weighted if other == value))
        for value in dict.fromkeys(value for _, value in origins)
    )
    resolved_key = tuple(value for _, value in origins)
    return resolved_key, exclusions, weighted, minima


def concrete_classify(results):
    classes = []
    next_anonymous = 0
    for index, value in enumerate(results):
        if value == PINS[0]:
            classes.append(PIN_CLASSES[0])
        elif value == PINS[1]:
            classes.append(PIN_CLASSES[1])
        else:
            earlier = next(
                (at for at in range(index) if results[at] == value),
                None,
            )
            if earlier is None:
                classes.append(("anon", next_anonymous))
                next_anonymous += 1
            else:
                classes.append(classes[earlier])
    return tuple(classes)


def concrete_observation(results):
    classes = concrete_classify(results)
    origins = (("known0", PINS[0]), ("known1", PINS[1])) + tuple(
        (f"result{step}", value) for step, value in enumerate(results)
    )
    weights = dict(origin_weights(len(results)))
    resolved_key = PIN_CLASSES + classes
    exclusions = tuple(
        (PIN_CLASSES[pin], tuple(label for label, value in origins if value == PINS[pin]))
        for pin in range(len(PINS))
    )
    weighted = tuple(
        (label, resolved_key[index], weights[label])
        for index, (label, _) in enumerate(origins)
    )
    minima = tuple(
        (value, min(weight for _, other, weight in weighted if other == value))
        for value in dict.fromkeys(resolved_key)
    )
    return resolved_key, exclusions, weighted, minima


def mutated(function, old, new):
    source = getsource(function)
    assert source.count(old) == 1, (function.__name__, old)
    namespace = dict(globals())
    exec(compile(source.replace(old, new), f"<mutant:{function.__name__}>", "exec"), namespace)
    return namespace[function.__name__]


def check_arguments():
    declarations = {
        "consumer": 2,
        "results": {(0, "entity"): "Entity", (0, "text"): "Text", (1, "entity"): "Entity"},
    }
    valid = (
        ("known", "Entity", 9),
        ("known", "Text", "x"),
        ("ref", 0, "entity"),
        ("ref", 1, "entity"),
        ("ref", 0, "text"),
    )
    for argument in valid:
        expected = "Text" if argument[-1] in ("x", "text") else "Entity"
        validate_argument(argument, expected, declarations)

    invalid = (
        (("known", "Text", "x"), "Entity", "ill-typed known value"),
        (("ref", 2, "entity"), "Entity", "forward reference"),
        (("ref", 0, "absent"), "Entity", "missing result declaration"),
        (("ref", 0, "text"), "Entity", "ill-typed result reference"),
    )
    for argument, sort, message in invalid:
        try:
            validate_argument(argument, sort, declarations)
        except ValueError as error:
            assert str(error) == message
        else:
            raise AssertionError((argument, sort, "accepted"))

    dead_entity = 3
    bindings = {(0, "entity"): dead_entity, (1, "entity"): dead_entity}
    assert resolve(("ref", 0, "entity"), bindings) == dead_entity
    assert resolve(("ref", 1, "entity"), bindings) == dead_entity
    assert (0, "entity") != (1, "entity")
    try:
        resolve(("ref", 0, "text"), bindings)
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


def check_text_quotient(generator=abstract_extensions, observer=abstract_observation, max_results=3):
    abstract_cases = concrete_tuples = 0
    for count in range(max_results + 1):
        abstract = {observer(results) for results in generator(count)}
        values = PINS + tuple(f"anonymous{index}" for index in range(count + 2))
        concrete_results = tuple(product(values, repeat=count))
        concrete = {concrete_observation(results) for results in concrete_results}
        assert abstract == concrete, (count, abstract ^ concrete)
        abstract_cases += len(abstract)
        concrete_tuples += len(concrete_results)

    bindings = {(0, "text"): "pin0"}
    known = ("known", "Text", "pin0")
    reference = ("ref", 0, "text")
    assert resolve(known, bindings) == resolve(reference, bindings)
    assert known != reference
    assert ("act", resolve(known, bindings)) == ("act", resolve(reference, bindings))
    weights = {known: 100, reference: 1}
    assert weights[known] != weights[reference]
    return max_results + 1, abstract_cases, concrete_tuples


def check_mutants():
    allocation_mutant = mutated(
        certificate_cases,
        "range(frontier, successor)",
        "range(frontier + 1, successor)",
    )
    text_mutants = (
        mutated(abstract_extensions, "range(anonymous)", "range(0)"),
        mutated(abstract_observation, "for pin in PIN_CLASSES", "for pin in PIN_CLASSES[:1]"),
        mutated(
            abstract_observation,
            "weighted = tuple((label, value, weights[label]) for label, value in origins)",
            "weighted = tuple(dict((value, (label, value, weights[label])) for label, value in origins).values())",
        ),
    )
    checks = ((check_allocations, (allocation_mutant,)),) + tuple(
        (check_text_quotient, (abstract_extensions, observer))
        for observer in text_mutants[1:]
    ) + ((check_text_quotient, (text_mutants[0], abstract_observation)),)
    for check, arguments in checks:
        try:
            check(*arguments)
        except (AssertionError, KeyError, ValueError):
            continue
        raise AssertionError(("mutation survived", check.__name__))
    return len(checks)


def main():
    arguments = check_arguments()
    allocations = check_allocations()
    text = check_text_quotient()
    mutants = check_mutants()
    print(f"arguments={arguments}")
    print(
        "allocation frontier/slot comparisons={}, temporary certificates={}, "
        "future-constant aliases={}".format(*allocations)
    )
    print(
        "text quotient result-count comparisons={}, abstract observations={}, "
        "concrete tuples={}".format(*text)
    )
    print(f"mutants caught={mutants}")


if __name__ == "__main__":
    main()
