#!/usr/bin/env python3
"""Bounded checks for Section 5 (execution). Supports T5.2-T5.4; see
05-execution-proof.md for the checked domains. Standard library only."""

from itertools import product

# (a) Support needs the observation, not only the result tuple (D5.3 cond. 2).


def support_validator(tuple_, state, successors):
    """D5.3: exact tuple equality AND full observation agreement."""
    for name, (stuple, sstate) in successors:
        if tuple_ == stuple and state == sstate:
            return name
    return None


def support_mutant(tuple_, state, successors):
    """Tuple-only matching; must be detected."""
    for name, (stuple, sstate) in successors:
        if tuple_ == stuple:
            return name
    return None


def check_support_needs_state():
    successors = [("a", (("x",), {0: 1})), ("b", (("x",), {0: 0}))]
    cases = mutant_errors = 0
    for pre, flip in product((0, 1), (None, 1, 0)):
        post = pre if flip is None else flip
        obs = {0: post}
        cases += 1
        good = support_validator(("x",), obs, successors)
        bad = support_mutant(("x",), obs, successors)
        # The true validator always names the observation-agreeing successor.
        assert good == ("a" if post == 1 else "b")
        # Tuple-only matching cannot tell the two successors apart.
        if bad != good:
            mutant_errors += 1
    return cases, mutant_errors


# (b) A stale observation flips the dispatch verdict (D5.3 recency rule).


def dispatch(guard, state):
    return guard(state)


def check_stale_observation():
    guards = {
        "c on": lambda o: o[0] == 1,
        "c off": lambda o: o[0] == 0,
    }
    pairs = stale_yes_fresh_no = stale_no_fresh_yes = 0
    for name, g in guards.items():
        for pre, flip in product((0, 1), (None, 1, 0)):
            post = pre if flip is None else flip
            stale, fresh = dispatch(g, {0: pre}), dispatch(g, {0: post})
            if stale != fresh:
                pairs += 1
                if stale and not fresh:
                    stale_yes_fresh_no += 1
                else:
                    stale_no_fresh_yes += 1
    # Both failure directions occur: stale data can wrongly accept and wrongly
    # reject a valid continuation.
    assert stale_yes_fresh_no > 0 and stale_no_fresh_yes > 0
    return pairs, stale_yes_fresh_no, stale_no_fresh_yes


# (c) Read-set invariance criterion (T5.4): which retained slot sets are sound.
# States obey C-D1.3 legality: a nonlive subject has no component, a relation
# has no target unless source and target are live.

SLOTS = ("L1", "L2", "C11", "C12", "REL")
RELVALS = (None, "e1", "e2")


def legal(s):
    if s["C11"] and not s["L1"]:
        return False
    if s["C12"] and not s["L2"]:
        return False
    if s["REL"] == "e1" and not s["L1"]:
        return False
    if s["REL"] == "e2" and not (s["L1"] and s["L2"]):
        return False
    return True


def legal_states():
    out = []
    for l1, l2, c11, c12 in product((0, 1), repeat=4):
        for rel in RELVALS:
            s = {"L1": l1, "L2": l2, "C11": c11, "C12": c12, "REL": rel}
            if legal(s):
                out.append(s)
    return out


def invariant_sets(states, decide):
    """Retained slot sets under which decide is constant on agreeing pairs."""
    decisions = [bool(decide(s)) for s in states]
    ok_sets = []
    witnesses = 0
    for mask in range(32):
        keep = [s for i, s in enumerate(SLOTS) if mask >> i & 1]
        ok = True
        for i in range(len(states)):
            for j in range(i + 1, len(states)):
                if decisions[i] == decisions[j]:
                    continue
                if all(states[i][k] == states[j][k] for k in keep):
                    ok = False
                    witnesses += 1
                    break
            if not ok:
                break
        if ok:
            ok_sets.append(tuple(keep))
    return ok_sets, witnesses


def flip_fixtures():
    """T5.4(2): per omitted slot, a single-candidate support test whose verdict
    flips on a legal pair differing only there."""
    cands = {
        "L1": ({"L1": 1, "L2": 1, "C11": 0, "C12": 0, "REL": None}, 0),
        "L2": ({"L1": 1, "L2": 1, "C11": 0, "C12": 0, "REL": None}, 0),
        "C11": ({"L1": 1, "L2": 1, "C11": 1, "C12": 1, "REL": "e1"}, 0),
        "C12": ({"L1": 1, "L2": 1, "C11": 1, "C12": 1, "REL": "e1"}, 0),
        "REL": ({"L1": 1, "L2": 1, "C11": 1, "C12": 1, "REL": "e1"}, None),
    }
    for slot, (cand, flip) in cands.items():
        other = dict(cand)
        other[slot] = flip
        assert legal(cand) and legal(other), slot
        assert cand[slot] != other[slot]
        yield slot, cand, other


def check_read_set_criterion():
    states = legal_states()
    # (c1) Reference support test (T5.4(2)): per omitted slot, a legal pair
    # agreeing everywhere else whose equality-to-candidate verdicts differ.
    # No single candidate admits all one-slot variants under legality, so the
    # fixture is chosen per slot.
    slots_witnessed = 0
    for slot, cand, other in flip_fixtures():
        assert cand in states and other in states
        assert all(cand[k] == other[k] for k in SLOTS if k != slot)
        assert other != cand
        slots_witnessed += 1
    # (c2) A dispatch decision: guard C12(e2) and Relation(e1, r, IsNot(e2))
    # with dispatch liveness of e1. Legality couples L2 to C12, so L2 alone is
    # droppable here; C11 is unread. Only the guard-essential slots are needed.
    dec = lambda s: s["L1"] and s["C12"] and s["REL"] != "e2"
    disp_sets, disp_wit = invariant_sets(states, dec)
    essential = {"L1", "C12", "REL"}
    assert all(essential <= set(k) for k in disp_sets)
    for slot in essential:
        assert tuple(s for s in SLOTS if s != slot) not in disp_sets
    assert tuple(s for s in SLOTS if s != "L2") in disp_sets
    assert tuple(s for s in SLOTS if s != "C11") in disp_sets
    return (len(states), slots_witnessed, disp_sets, disp_wit)


if __name__ == "__main__":
    a = check_support_needs_state()
    print(f"support needs state: {a[0]} commits, {a[1]} tuple-only mutant errors")
    b = check_stale_observation()
    print(f"stale observation: {b[0]} flipped pairs "
          f"({b[1]} stale-accepts, {b[2]} stale-rejects)")
    c = check_read_set_criterion()
    print(f"read-set criterion: {c[0]} legal states; support flipping fixtures "
          f"for {c[1]} of 5 slots; dispatch invariant {c[2]} "
          f"({c[3]} flipping witnesses)")
    print("execution checks passed")
