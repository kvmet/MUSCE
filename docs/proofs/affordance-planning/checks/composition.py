#!/usr/bin/env python3
"""Bounded end-to-end checks for Section 6 (composition).

A tiny D4.6-style reference search plans over a model with one Create
action (newborn flags C, D unconstrained: four Post_Q successors sharing
one result tuple, annotation = first enumeration) and one guarded
SetRelation action, toward the admitted core goal Exists x. C(x) and
R(x) == e1. A reference validator executes under D5.1 to D5.3:
fresh dispatch, full-agreement support over Post_Q of the current
witness node, terminal goal on the committed observation. Mutants:
a lax pipeline combining stale dispatch, tuple-only support, and a
modeled terminal goal (plus a variant keeping only the first two),
annotation-chain trust, and empty-route refusal. Safety: reference
ObservedSuccess only when the real goal holds. Completeness: mutants
lose reference successes at recorded worlds.
"""

IDS = ["e0", "e1", "n", "g"]
ORD = [(True, True), (True, False), (False, True), (False, False)]


def st(live, comp, rel):
    return {"live": set(live), "comp": set(comp), "rel": dict(rel)}


def obs(s):
    o = {}
    for e in IDS:
        live = e in s["live"]
        o[("L", e)] = live
        o[("C", e)] = live and ("C", e) in s["comp"]
        o[("D", e)] = live and ("D", e) in s["comp"]
        o[("R", e)] = s["rel"].get(e) if live else None
    return o


def goal(s):
    """Core-admitted goal: an Entity existential over the live witnesses,
    Exists x. ComponentPresent(x, C) and RelationTarget(x) == e1."""
    o = obs(s)
    return any(o[("C", e)] and o[("R", e)] == "e1" for e in IDS)


INIT = st(["e0", "e1", "g"], [], {"g": None})


def post(label, s, store):
    if label == "make":
        return [(st(list(s["live"]) + ["n"],
                    ([("C", "n")] if c else []) +
                    ([("D", "n")] if d else []),
                    {**s["rel"], "n": None}), {(0, 0): "n"})
                for (c, d) in ORD]
    e = store.get((0, 0))
    if e is None or not obs(s)[("C", e)]:
        return []
    return [(st(s["live"], s["comp"], {**s["rel"], e: "e1"}), store)]


def search(state0, fixed_goal):
    if fixed_goal or goal(state0):
        return [], [state0]
    for s1, b1 in post("make", state0, {}):
        for s2, b2 in post("tune", s1, b1):
            if goal(s2):
                return ["make", "tune"], [state0, s1, s2]
    return None, None


def run_validator(route, nodes, world, mode, state0=None, refuse=False,
                  fail_make=False):
    # Returns (kind, real_goal_at_end).
    # ref: the spec validator. noempty: empty-route refusal mutant.
    # tuple and annot are LAX PIPELINE mutants, each carrying three spec
    # bypasses: (1) the dispatch guard reads the mutant's accepted model node,
    # not the fresh committed observation (D5.1 item 4); (2) support accepts by
    # result tuple (tuple) or annotation successor (annot), not full agreement
    # (D5.3 condition 2); (3) the terminal goal is evaluated on the accepted
    # model node, not the committed observation (D5.3 terminal rule).
    # tuple_fresh keeps bypasses 1 and 2 but evaluates the goal freshly.
    real, store, r = state0 or INIT, {}, nodes[0]
    if not route:
        if mode == "noempty":
            return ("Unsupported-empty", goal(real))
        return ("Success", goal(real)) if goal(real) \
            else ("Mismatch", goal(real))
    for j, label in enumerate(route):
        if label == "make" and fail_make:
            return ("Error", goal(real))
        belief = real if mode == "ref" else r
        if label == "tune" and not obs(belief)[("C", "n")]:
            return ("Blocked", goal(real))
        if label == "make":
            c, d = world
            real = st(["e0", "e1", "g", "n"],
                      ([("C", "n")] if c else []) +
                      ([("D", "n")] if d else []), {"g": None, "n": None})
            store = {(0, 0): "n"}
        elif refuse:
            return ("Refused", goal(real))
        else:
            real = st(real["live"], real["comp"],
                      {**real["rel"], "n": "e1"})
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
    g = goal(r if mode in ("tuple", "annot") else real)
    return ("Success", goal(real)) if g else ("Mismatch", goal(real))


def main():
    assert not goal(INIT)
    route, nodes = search(INIT, False)
    assert route == ["make", "tune"], "reference search finds the route"
    assert search(st(["e0", "e1", "g"], [("C", "g")], {"g": "e1"}),
                  True)[0] == []
    ok, lt, la, tf, blocked = 0, [], [], [], []
    for w in ORD:
        k, rg = run_validator(route, nodes, w, "ref")
        assert k != "Success" or rg, f"unsafe reference success at {w}"
        ok += k == "Success"
        blocked.append((k, w[0]))
        assert k == "Blocked" or k == "Success"
        km, rgm = run_validator(route, nodes, w, "tuple")
        kf, rgf = run_validator(route, nodes, w, "tuple_fresh")
        tf.append(kf)
        if km == "Success" and not rgm:
            lt.append(w)
            assert kf == "Mismatch" and not rgf, w
        ka, _ = run_validator(route, nodes, w, "annot")
        if ka != "Success" and k == "Success":
            la.append(w)
    assert ok == 2 and blocked.count(("Blocked", False)) == 2
    assert lt == [(False, True), (False, False)], lt
    assert tf == ["Success", "Success", "Mismatch", "Mismatch"], tf
    assert la == [(True, False)], la
    er, en = search(st(["e0", "e1", "g"], [("C", "g")], {"g": "e1"}), True)
    e0 = en[0]
    ke, rge = run_validator(er, en, ORD[0], "ref", e0)
    assert ke == "Success" and rge
    kn, _ = run_validator(er, en, ORD[0], "noempty", e0)
    assert kn == "Unsupported-empty"
    kr, _ = run_validator(route, nodes, (True, True), "ref", refuse=True)
    assert kr == "Refused"
    kf2, _ = run_validator(route, nodes, ORD[0], "ref", fail_make=True)
    assert kf2 == "Error"
    print(f"route worlds: 4 runs, reference successes {ok} "
          f"(safety: never with a false real goal), 2 Blocked on the "
          f"false guard")
    print(f"lax pipeline (stale dispatch + tuple-only support + modeled "
          f"terminal goal): {len(lt)} false successes {lt}")
    print(f"same mutant with fresh terminal goal: "
          f"{tf.count('Mismatch')} of them become Mismatch; only worlds "
          f"where the guard holds still succeed")
    print(f"annotation-chain mutant: {len(la)} lost success {la}")
    print("empty route: reference Success with no dispatch; noempty "
          "mutant diverges; refusal -> Refused; failed commit -> Error "
          "with an unextended store")
    print("composition checks passed")


if __name__ == "__main__":
    main()
