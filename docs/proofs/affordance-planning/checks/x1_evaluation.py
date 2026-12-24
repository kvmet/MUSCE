"""X1 Section 1. Check optional readings, comparisons, validation and witness scope."""

from itertools import product
from operator import eq, ge, gt, le, lt, ne

HEALTH = ("Depleted", "Critical", "Hurt", "Sound")
COLOUR = ("Red", "Blue", "Green")
VALUES = {"Health": HEALTH, "Colour": COLOUR}
COMPARE = {"=": eq, "!=": ne, "<": lt, "<=": le, ">": gt, ">=": ge}


def validate(gauge, op, literal=None):
    if gauge not in VALUES:
        raise ValueError(gauge)
    if op in ("Is", "IsNot", "AtLeast", "AtMost"):
        if literal not in VALUES[gauge]:
            raise ValueError(literal)
    elif literal is not None or op not in (*COMPARE, "IsSet", "IsUnset"):
        raise ValueError(op)
    if op in ("AtLeast", "AtMost", "<", "<=", ">", ">=") and gauge != "Health":
        raise ValueError(op)


def read(gauge, subject, live, rows):
    if subject not in live:
        return None
    value = rows[subject][gauge]
    if value is not None and value not in VALUES[gauge]:
        raise ValueError((gauge, value))
    return value


def atom(gauge, op, a, b=None):
    if op == "IsSet":
        return a is not None
    if op == "IsUnset":
        return a is None
    if op == "Is":
        return a == b
    if op == "IsNot":
        return a != b
    if a is None or b is None:
        return False
    if op in ("=", "!="):
        return COMPARE[op](a, b)
    compare = {"AtLeast": ">=", "AtMost": "<="}.get(op, op)
    rank = VALUES[gauge].index
    return COMPARE[compare](rank(a), rank(b))


def check_atoms():
    count = 0
    for gauge, names in VALUES.items():
        readings = (None, *names)
        for a in readings:
            for op, expected in (("IsSet", a in names), ("IsUnset", a not in names)):
                validate(gauge, op)
                assert atom(gauge, op, a) == expected
                count += 1
            for index, name in enumerate(names):
                allowed = {"Is": [name], "IsNot": [x for x in readings if x != name]}
                if gauge == "Health":
                    allowed["AtLeast"] = names[index:]
                    allowed["AtMost"] = names[:index + 1]
                for op, accepted in allowed.items():
                    validate(gauge, op, name)
                    assert atom(gauge, op, a, name) == (a in accepted)
                    count += 1

        increasing = {(a, b) for i, a in enumerate(names) for b in names[i + 1:]}
        equal = {(a, a) for a in names}
        decreasing = {(b, a) for a, b in increasing}
        pairs = {"=": equal, "!=": set(product(names, repeat=2)) - equal}
        if gauge == "Health":
            pairs.update({
                "<": increasing, ">": decreasing,
                "<=": increasing | equal, ">=": decreasing | equal,
            })
        for op, accepted in pairs.items():
            validate(gauge, op)
            for a, b in product(readings, repeat=2):
                assert atom(gauge, op, a, b) == ((a, b) in accepted)
                count += 1
    return count


def check_validation():
    def evaluate(rows, atoms):
        for condition in atoms:
            validate(*condition)
        live = range(len(rows))
        return any(all(atom(g, op, read(g, i, live, rows), v) for g, op, v in atoms)
                   for i in live)

    row = {"Health": "Hurt", "Colour": None}
    first = ("Health", "Is", "Sound")
    assert not evaluate([row], [first])
    assert evaluate([row], [("Colour", "IsUnset", None)])
    assert read("Health", 0, set(), [row]) is None
    assert read("Health", 0, {0}, [row]) == "Hurt"
    try:
        evaluate([{"Health": "Red"}], [("Health", "IsNot", "Sound")])
    except ValueError as error:
        assert error.args == (("Health", "Red"),)
    else:
        raise AssertionError("an invalid reading satisfied IsNot")
    for invalid in (("Health", "Is", "Red"), ("Health", "AtMost", 42),
                    ("Colour", "AtLeast", "Green"), ("Colour", "<", None),
                    ("Missing", "IsSet", None), ("Health", "Unknown", None)):
        for rows in ([], [row]):
            try:
                evaluate(rows, [first, invalid])
            except ValueError:
                continue
            raise AssertionError((rows, invalid))
    try:
        evaluate([{}], [("Health", "IsUnset", None)])
    except KeyError as error:
        assert error.args == ("Health",)
    else:
        raise AssertionError("a missing read satisfied IsUnset")


def check_witnesses():
    def swap(group):
        return {1 - i for i in group}

    # The actor is free. The same local must be a shirt and match its colour.
    def matches(domain, shirts, colours, actor):
        return any(i in shirts and atom("Colour", "=", colours[i], actor)
                   for i in domain)

    count = 0
    subsets = (set(), {0}, {1}, {0, 1})
    for live, known, shirts in product(subsets, repeat=3):
        for a, b, actor in product((None, *COLOUR), repeat=3):
            colours = (a, b)
            eligible = {i for i in live & shirts if actor in COLOUR and colours[i] == actor}
            result = matches(live & known, shirts, colours, actor)
            assert result == bool(eligible & known)
            assert not result or matches(live, shirts, colours, actor)
            assert result == matches(swap(live & known), swap(shirts), (b, a), actor)
            count += 1
    return count


def check_renaming():
    def has_red(live, colours):
        return any(atom("Colour", "Is", colours[i], "Red") for i in live)

    before = {2: "Red"}
    transported = {3: before[2]}
    by_parity = {i: "Red" if i % 2 == 0 else "Blue" for i in (2, 3)}
    assert has_red({2}, before) and has_red({3}, transported)
    assert has_red({2}, by_parity) and not has_red({3}, by_parity)


if __name__ == "__main__":
    print(f"{check_atoms()} atom cases passed")
    check_validation()
    print("validation and read errors propagated")
    print(f"{check_witnesses()} witness cases passed")
    check_renaming()
    print("renaming counterexample confirmed")
