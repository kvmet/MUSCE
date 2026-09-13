"""Bounded check of T1.4 (sort factoring) against the Section 1 semantics.

This models D1.3 through D1.5 directly; it does not exercise the Rust code.

For random observations, knowledge sets, bindings, and validated formulas it
compares three evaluations:

- reference: D1.5 truth over the product of local domains. Text locals range
  over B plus n fresh strings, where B is the Text values in constants and
  bindings and n is the number of Text locals.
- loose: the same with three more fresh strings, so Text truth must be stable.
- split: one existential per sort group. The Entity group reads the
  observation; Symbol groups are evaluated with no observation; the Text group
  uses Corollary B (true iff its ground atoms hold and no Distinct(z, z)).
- eliminated: the formula rewritten without Text locals, then evaluated by the
  reference evaluator.

Each mutant below breaks one step of the split. The check must detect it.
"""

import itertools
import random
import sys

IDS = range(5)
SYMBOLS = {"d0": ("o",), "d1": ("a", "b"), "d2": ("x", "y", "z")}
TEXT_CONSTANTS = ("p", "q")
SORTS = ("Entity", ("Symbol", "d0"), ("Symbol", "d1"), ("Symbol", "d2"), "Text")
FREE = {"actor": "Entity", "in_e": "Entity", "in_s": ("Symbol", "d1"), "in_t": "Text"}
MUTANTS = ("symbol_as_text", "ignore_self_distinct", "symbol_reads_knowledge")


def random_observation(rng):
    live = {i for i in IDS if rng.random() < 0.6}

    def target():
        return rng.choice([None] + sorted(live))

    return {
        "live": live,
        "rel": {r: {i: target() if i in live else None for i in IDS} for r in range(2)},
        "comp": {c: {i for i in live if rng.random() < 0.5} for c in range(2)},
        "loc": {i: target() if i in live else None for i in IDS},
        "gauge": {i: rng.choice([None, 0, 1, 128, 254, 255]) for i in IDS},
    }


def random_value(rng, sort):
    if sort == "Entity":
        return ("E", rng.choice(IDS))
    if sort == "Text":
        return ("T", rng.choice(TEXT_CONSTANTS))
    return ("S", sort[1], rng.choice(SYMBOLS[sort[1]]))


def random_formula(rng):
    locals_ = [(f"l{k}", rng.choice(SORTS)) for k in range(rng.randint(0, 4))]

    def term(sort):
        options = [("free", n) for n, s in FREE.items() if s == sort]
        options += [("local", n) for n, s in locals_ if s == sort]
        options.append(("const", random_value(rng, sort)))
        return rng.choice(options)

    atoms = []
    for _ in range(rng.randint(0, 5)):
        kind = rng.choice(["rel", "comp", "loc", "exists", "readable", "endpoint",
                           "distinct", "distinct"])
        if kind == "distinct":
            sort = rng.choice(SORTS)
            atoms.append(("distinct", sort, term(sort), term(sort)))
            continue
        e = term("Entity")
        if kind == "rel":
            mode = rng.choice(["is", "unset", "isnot"])
            atoms.append(("rel", "Entity", e, rng.randrange(2), mode, term("Entity")))
        elif kind == "comp":
            atoms.append(("comp", "Entity", e, rng.randrange(2), rng.random() < 0.5))
        elif kind == "loc":
            mode = rng.choice(["is", "unset", "isnot"])
            atoms.append(("loc", "Entity", e, mode, term("Entity")))
        elif kind == "exists":
            atoms.append(("exists", "Entity", e, rng.random() < 0.5))
        elif kind == "readable":
            atoms.append(("readable", "Entity", e, rng.random() < 0.5))
        else:
            atoms.append(("endpoint", "Entity", e, rng.choice([0, 255]), rng.random() < 0.5))
    return locals_, atoms


def terms(atom):
    return [t for t in atom[2:] if isinstance(t, tuple) and t[0] in ("free", "local", "const")]


def resolve(t, eta, rho):
    tag, x = t
    return eta[x] if tag == "free" else rho[x] if tag == "local" else x


def atom_truth(obs, eta, rho, atom):
    kind = atom[0]

    def ent(t):
        return resolve(t, eta, rho)[1]

    if kind == "distinct":
        return resolve(atom[2], eta, rho) != resolve(atom[3], eta, rho)
    if kind == "rel":
        _, _, e, r, mode, t = atom
        actual = obs["rel"][r][ent(e)]
        return actual is None if mode == "unset" else (actual == ent(t)) == (mode == "is")
    if kind == "loc":
        _, _, e, mode, t = atom
        actual = obs["loc"][ent(e)]
        return actual is None if mode == "unset" else (actual == ent(t)) == (mode == "is")
    if kind == "comp":
        return (ent(atom[2]) in obs["comp"][atom[3]]) == atom[4]
    if kind == "exists":
        return (ent(atom[2]) in obs["live"]) == atom[3]
    if kind == "readable":
        return (obs["gauge"][ent(atom[2])] is not None) == atom[3]
    return (obs["gauge"][ent(atom[2])] == atom[3]) == atom[4]


def domain(sort, obs, knowledge, text_universe):
    if sort == "Entity":
        return [("E", i) for i in sorted(obs["live"] & knowledge)]
    if sort == "Text":
        return [("T", s) for s in text_universe]
    return [("S", sort[1], m) for m in SYMBOLS[sort[1]]]


def satisfiable(locals_, atoms, obs, eta, knowledge, text_universe):
    names = [n for n, _ in locals_]
    domains = [domain(s, obs, knowledge, text_universe) for _, s in locals_]
    return any(
        all(atom_truth(obs, eta, dict(zip(names, rho)), a) for a in atoms)
        for rho in itertools.product(*domains)
    )


def text_universe(locals_, atoms, eta, extra):
    base = {v[1] for v in eta.values() if v[0] == "T"}
    base |= {t[1][1] for a in atoms for t in terms(a) if t[0] == "const" and t[1][0] == "T"}
    n = sum(1 for _, s in locals_ if s == "Text")
    return sorted(base) + [f"fresh{k}" for k in range(n + extra)]


def eliminate_text(locals_, atoms):
    """The T1.4 rewrite: drop Text locals and every atom mentioning one."""
    text_locals = {n for n, s in locals_ if s == "Text"}
    kept_atoms, self_distinct = [], False
    for atom in atoms:
        mentions = [t for t in terms(atom) if t[0] == "local" and t[1] in text_locals]
        if not mentions:
            kept_atoms.append(atom)
        elif atom[0] == "distinct" and atom[2] == atom[3]:
            self_distinct = True
    if self_distinct:
        kept_atoms.append(("distinct", "Entity", ("free", "actor"), ("free", "actor")))
    return [(n, s) for n, s in locals_ if s != "Text"], kept_atoms


def split_parts(locals_, atoms, obs, eta, knowledge, mutant=None):
    """Truth of each sort group, keyed by sort."""
    sorts = {s for _, s in locals_} | {a[1] for a in atoms}
    parts = {}
    for sort in sorts:
        group_locals = [(n, s) for n, s in locals_ if s == sort]
        group_atoms = [a for a in atoms if a[1] == sort]
        text_rule = sort == "Text" or (mutant == "symbol_as_text" and sort != "Entity")
        if sort == "Entity":
            parts[sort] = satisfiable(group_locals, group_atoms, obs, eta, knowledge, [])
        elif text_rule:
            ground = [a for a in group_atoms if all(t[0] != "local" for t in terms(a))]
            self_distinct = any(a[2] == a[3] and a[2][0] == "local" for a in group_atoms)
            if mutant == "ignore_self_distinct":
                self_distinct = False
            parts[sort] = not self_distinct and all(atom_truth(None, eta, {}, a) for a in ground)
        elif mutant == "symbol_reads_knowledge" and not knowledge:
            parts[sort] = False
        else:
            parts[sort] = satisfiable(group_locals, group_atoms, None, eta, set(), [])
    return parts


def main(trials, seed):
    rng = random.Random(seed)
    coverage = {"true": 0, "false": 0, "entity_part_false": 0, "symbol_part_false": 0,
                "text_part_false": 0, "text_locals_removed": 0, "empty_entity_domain": 0}
    caught = dict.fromkeys(MUTANTS, 0)
    for _ in range(trials):
        obs = random_observation(rng)
        knowledge = set(IDS) if rng.random() < 0.5 else {i for i in IDS if rng.random() < 0.5}
        eta = {name: random_value(rng, sort) for name, sort in FREE.items()}
        locals_, atoms = random_formula(rng)

        reference = satisfiable(locals_, atoms, obs, eta, knowledge,
                                text_universe(locals_, atoms, eta, 0))
        loose = satisfiable(locals_, atoms, obs, eta, knowledge,
                            text_universe(locals_, atoms, eta, 3))
        parts = split_parts(locals_, atoms, obs, eta, knowledge)
        split = all(parts.values())
        eliminated = satisfiable(*eliminate_text(locals_, atoms), obs, eta, knowledge, [])
        if reference != loose or reference != split or reference != eliminated:
            print("counterexample", locals_, atoms, eta, knowledge, obs, sep="\n")
            return 1

        coverage["true" if reference else "false"] += 1
        coverage["entity_part_false"] += parts.get("Entity") is False
        coverage["symbol_part_false"] += any(
            v is False for k, v in parts.items() if isinstance(k, tuple))
        coverage["text_part_false"] += parts.get("Text") is False
        coverage["text_locals_removed"] += any(s == "Text" for _, s in locals_)
        coverage["empty_entity_domain"] += not (obs["live"] & knowledge)
        for mutant in MUTANTS:
            caught[mutant] += all(
                split_parts(locals_, atoms, obs, eta, knowledge, mutant).values()) != reference

    print(f"trials={trials} seed={seed}: "
          "reference == loose == split == eliminated in every trial")
    print("coverage:", coverage)
    print("mutant detections:", caught)
    return 0 if all(caught.values()) else 2


if __name__ == "__main__":
    trials = int(sys.argv[1]) if len(sys.argv) > 1 else 100_000
    seed = int(sys.argv[2]) if len(sys.argv) > 2 else 1
    sys.exit(main(trials, seed))
