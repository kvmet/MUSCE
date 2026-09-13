"""Finite witnesses for the L0 expressiveness audit."""

from itertools import combinations, combinations_with_replacement, product


def conjunctions(atom_tables):
    for selected in product((False, True), repeat=len(atom_tables)):
        yield tuple(
            all(table[index] for table, keep in zip(atom_tables, selected) if keep)
            for index in range(len(atom_tables[0]))
        )


def check_state_input_separation():
    cases = tuple(product(range(2), repeat=2))
    matching = tuple(state == value for state, value in cases)
    factors = tuple(product((False, True), repeat=2))
    tables = [
        tuple(rows[state] and columns[value] for state, value in cases)
        for rows, columns in product(factors, repeat=2)
    ]
    assert matching not in tables
    assert tuple(not value for value in matching) not in tables
    assert all(not (t[0] and t[3]) or (t[1] and t[2]) for t in tables)
    return len(tables)


def check_text_equalities():
    constant, fresh_a, fresh_b = "constant", "fresh-a", "fresh-b"
    cases = tuple(product((constant, fresh_a, fresh_b), repeat=2))
    terms = tuple((x, y, constant) for x, y in cases)
    atoms = [
        tuple(values[left] != values[right] for values in terms)
        for left, right in combinations_with_replacement(range(3), 2)
    ]
    tables = tuple(conjunctions(atoms))
    assert tuple(x == y for x, y in cases) not in tables
    assert tuple(x == constant for x, _ in cases) not in tables
    same = cases.index((fresh_a, fresh_a))
    split = cases.index((fresh_a, fresh_b))
    assert all(not table[same] or table[split] for table in tables)
    return len(tables)


def symbol_equal(left, right, domain):
    return any(
        all(a != b for a, b in combinations(witnesses, 2))
        and all(value != left and value != right for value in witnesses)
        for witnesses in product(domain, repeat=len(domain) - 1)
    )


def check_symbol_equality():
    count = 0
    for size in range(1, 5):
        domain = tuple(range(size))
        for left, right in product(domain, repeat=2):
            assert symbol_equal(left, right, domain) == (left == right)
            count += 1
    return count


def check_disjunction():
    cases = tuple(product((False, True), repeat=2))
    atoms = [tuple(values[index] == truth for values in cases)
             for index, truth in product(range(2), (False, True))]
    tables = tuple(conjunctions(atoms))
    assert tuple(a or b for a, b in cases) not in tables
    return len(tables)


if __name__ == "__main__":
    print(f"state/input factor products: {check_state_input_separation()}")
    print(f"Text disequality conjunctions: {check_text_equalities()}")
    print(f"Symbol equality pairs: {check_symbol_equality()}")
    print(f"Boolean literal conjunctions: {check_disjunction()}")
