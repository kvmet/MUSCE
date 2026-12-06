#!/usr/bin/env python3
"""Bounded end-to-end checks for Section 6 (composition).

A tiny D4.6-style reference search plans over a model with one Create
action and one guarded SetRelation action. `make` declares Create(n),
SetComponent(n, C), and SetComponent(n, Held), where Held is the
forward-component of the acyclic relation H. The newborn starts empty
(C-D2.2), so its final state is the declared C plus one H target chosen
in U (C-D2.4): three Post_Q successors sharing one result tuple,
annotation = first enumeration. `tune` requires Relation(n, H, IsNot(g))
and sets R(n) = e1. The admitted core goal is Exists x. C(x) and
Relation(x, H, IsNot(g)) and R(x) == e1. A reference validator executes
under D5.1 to D5.3: fresh dispatch, full-agreement support over Post_Q
of the current witness node, terminal goal on the committed observation.
Mutants: a lax pipeline combining stale dispatch, tuple-only support,
and a modeled terminal goal (plus a variant keeping only the first two),
annotation-chain trust, and empty-route refusal. Safety: reference
ObservedSuccess only when the real goal holds. Completeness: mutants
lose reference successes at recorded worlds. A handler that attaches an
undeclared component to the newborn lands outside Nominal: the reference
reports Mismatch. Another actor's commit between steps (or before the
first): the reference rebases its witness onto each read and succeeds;
a validator carrying the previous successor reports a false Mismatch; a
commit that falsifies the goal before the terminal read yields Mismatch.
"""

IDS = ["e0", "e1", "n", "g"]
# H targets of the newborn: U minus n, which H's acyclicity excludes.
ORD = ["e0", "e1", "g"]


def st(live, comp, rel):
    return {"live": set(live), "comp": set(comp), "rel": dict(rel)}


def obs(s):
    o = {}
    for e in IDS:
        live = e in s["live"]
        o[("L", e)] = live
        o[("C", e)] = live and ("C", e) in s["comp"]
        o[("D", e)] = live and ("D", e) in s["comp"]
        o[("H", e)] = s["rel"].get(("H", e)) if live else None
        o[("R", e)] = s["rel"].get(("R", e)) if live else None
    return o


def goal(s):
    """Core-admitted goal: an Entity existential over the live witnesses,
    Exists x. Component(x, C, true) and Relation(x, H, IsNot(g)) and
    Relation(x, R, Is(e1))."""
    o = obs(s)
    return any(o[("C", e)] and o[("H", e)] != "g" and o[("R", e)] == "e1"
               for e in IDS if o[("L", e)])


INIT = st(["e0", "e1", "g"], [], {})
DONE = st(["e0", "e1", "g"], [("C", "g")], {("R", "g"): "e1"})


def born(s, target, undeclared=False):
    comp = set(s["comp"]) | {("C", "n")}
    if undeclared:
        comp.add(("D", "n"))
    return st(list(s["live"]) + ["n"], comp, {**s["rel"], ("H", "n"): target})


def post(label, s, store):
    if label == "make":
        return [(born(s, t), {(0, 0): "n"}) for t in ORD]
    e = store.get((0, 0))
    if e is None or obs(s)[("H", e)] == "g":
        return []
    return [(st(s["live"], s["comp"], {**s["rel"], ("R", e): "e1"}), store)]


def search(state0, fixed_goal):
    if fixed_goal or goal(state0):
        return [], [state0]
    for s1, b1 in post("make", state0, {}):
        for s2, b2 in post("tune", s1, b1):
            if goal(s2):
                return ["make", "tune"], [state0, s1, s2]
    return None, None


def noise(e):
    """Another actor's commit: component D at live identity e."""
    return lambda s: st(s["live"], set(s["comp"]) | {("D", e)}, s["rel"])


def retarget(s):
    """Another actor's commit: R(n) = e0, which falsifies the goal."""
    return st(s["live"], s["comp"], {**s["rel"], ("R", "n"): "e0"})


def run_validator(route, nodes, world, mode, state0=None, refuse=False,
                  fail_make=False, between=None):
    # Returns (kind, real_goal_at_end).
    # ref: the spec validator, which rebases its witness onto each read.
    # carried: ref, but the witness is the previous supporting successor.
    # between: step index -> another actor's commit, applied before that
    # step dispatches (or before the terminal check at len(route)).
    # noempty: empty-route refusal mutant.
    # tuple and annot are LAX PIPELINE mutants, each carrying three spec
    # bypasses: (1) the dispatch guard reads the mutant's accepted model node,
    # not the fresh committed observation (D5.1 item 4); (2) support accepts by
    # result tuple (tuple) or annotation successor (annot), not full agreement
    # (D5.3 condition 2); (3) the terminal goal is evaluated on the accepted
    # model node, not the committed observation (D5.3 terminal rule).
    # tuple_fresh keeps bypasses 1 and 2 but evaluates the goal freshly.
    real, store, r = state0 or INIT, {}, nodes[0]
    between = between or {}

    def read(j, real, r):
        if j in between:
            real = between[j](real)
        return real, (real if mode == "ref" else r)

    if not route:
        if mode == "noempty":
            return ("Unsupported-empty", goal(real))
        return ("Success", goal(real)) if goal(real) \
            else ("Mismatch", goal(real))
    for j, label in enumerate(route):
        real, r = read(j, real, r)
        if label == "make" and fail_make:
            return ("Error", goal(real))
        belief = real if mode in ("ref", "carried") else r
        if label == "tune" and obs(belief)[("H", "n")] == "g":
            return ("Blocked", goal(real))
        if label == "make":
            target, undeclared = world
            real = born(real, target, undeclared)
            store = {(0, 0): "n"}
        elif refuse:
            return ("Refused", goal(real))
        else:
            real = st(real["live"], real["comp"],
                      {**real["rel"], ("R", "n"): "e1"})
        if mode == "annot":
            cands = [(nodes[j + 1], store)]
        else:
            cands = post(label, r, store)
        if mode in ("tuple", "tuple_fresh"):
            hit = [x for x in cands if x[1] == store][:1]
        else:
            hit = [x for x in cands if obs(x[0]) == obs(real)
                   and x[1] == store]
        if not hit:
            return ("Mismatch", goal(real))
        r, store = hit[0]
    real, r = read(len(route), real, r)
    g = goal(r if mode in ("tuple", "annot") else real)
    return ("Success", goal(real)) if g else ("Mismatch", goal(real))


def main():
    assert not goal(INIT)
    route, nodes = search(INIT, False)
    assert route == ["make", "tune"], "reference search finds the route"
    assert len(post("make", INIT, {})) == 3
    assert len({tuple(b.items()) for _, b in post("make", INIT, {})}) == 1
    assert search(DONE, True)[0] == []
    ok, lt, la, tf, blocked = 0, [], [], [], []
    for t in ORD:
        w = (t, False)
        k, rg = run_validator(route, nodes, w, "ref")
        assert k != "Success" or rg, f"unsafe reference success at {t}"
        ok += k == "Success"
        blocked.append((k, t))
        assert k == "Blocked" or k == "Success"
        km, rgm = run_validator(route, nodes, w, "tuple")
        kf, rgf = run_validator(route, nodes, w, "tuple_fresh")
        tf.append(kf)
        if km == "Success" and not rgm:
            lt.append(t)
            assert kf == "Mismatch" and not rgf, t
        ka, _ = run_validator(route, nodes, w, "annot")
        if ka != "Success" and k == "Success":
            la.append(t)
    assert ok == 2 and blocked == [("Success", "e0"), ("Success", "e1"),
                                   ("Blocked", "g")], blocked
    assert lt == ["g"], lt
    assert tf == ["Success", "Success", "Mismatch"], tf
    assert la == ["e1"], la
    off = ("e0", True)
    ko, _ = run_validator(route, nodes, off, "ref")
    assert ko == "Mismatch", ko
    kt, _ = run_validator(route, nodes, off, "tuple")
    assert kt == "Success", kt
    er, en = search(DONE, True)
    first = (ORD[0], False)
    ke, rge = run_validator(er, en, first, "ref", en[0])
    assert ke == "Success" and rge
    kn, _ = run_validator(er, en, first, "noempty", en[0])
    assert kn == "Unsupported-empty"
    kr, _ = run_validator(route, nodes, first, "ref", refuse=True)
    assert kr == "Refused"
    kf2, _ = run_validator(route, nodes, first, "ref", fail_make=True)
    assert kf2 == "Error"
    quiet = [run_validator(route, nodes, (t, False), "carried")
             for t in ORD]
    assert quiet == [run_validator(route, nodes, (t, False), "ref")
                     for t in ORD], quiet
    rebased, carried = [], []
    for at in (0, 1):
        kr2, rg2 = run_validator(route, nodes, first, "ref",
                                 between={at: noise("e0")})
        assert kr2 == "Success" and rg2, (at, kr2)
        rebased.append(kr2)
        kc, _ = run_validator(route, nodes, first, "carried",
                              between={at: noise("e0")})
        assert kc == "Mismatch", (at, kc)
        carried.append(kc)
    kg, rgg = run_validator(route, nodes, first, "ref",
                            between={2: retarget})
    assert kg == "Mismatch" and not rgg, kg
    print(f"route worlds: 3 runs, reference successes {ok} "
          f"(safety: never with a false real goal), 1 Blocked on the "
          f"false guard")
    print(f"lax pipeline (stale dispatch + tuple-only support + modeled "
          f"terminal goal): {len(lt)} false success {lt}")
    print(f"same mutant with fresh terminal goal: "
          f"{tf.count('Mismatch')} becomes Mismatch; only worlds "
          f"where the guard holds still succeed")
    print(f"annotation-chain mutant: {len(la)} lost success {la}")
    print("undeclared newborn component: reference Mismatch; tuple-only "
          "support accepts the commit")
    print("empty route: reference Success with no dispatch; noempty "
          "mutant diverges; refusal -> Refused; failed commit -> Error "
          "with an unextended store")
    print(f"another commit before step 0 or 1: rebased witness "
          f"{rebased}, carried witness {carried} on the same worlds; "
          f"the two agree on every quiet run")
    print("a commit falsifying the goal before the terminal read: "
          "reference Mismatch")
    print("composition checks passed")


if __name__ == "__main__":
    main()
