#!/usr/bin/env python3
"""Finite checks for D4.13's travel steps: D4.11 over the travel graph of a
sampled map finds a route exactly when a route of at most `H` levels exists
over the plain labels, and every route it returns expands to plain labels that
replay at their exact cost."""

from dataclasses import dataclass
import heapq
from inspect import getsource
import random

from guided_search import Route, estimators, guided
from planning import Query

ROOMS = (0, 1, 2)
STATES = (0, 1, 2)
ACTIONS = (0, 1)


@dataclass(frozen=True)
class Case:
    """A map of three rooms over three abstract states. The actor stands in a
    room; an action changes only the state, and a pure movement step only the
    room."""

    succ: dict  # (state, action) -> state, or None when the action has no successor
    app: dict  # (action, state) -> the rooms where the action applies
    exits: tuple  # (from, to, base weight, the states in which the exit is open)
    goal_states: frozenset
    goal_room: object  # a room the goal reads, or None for a goal that reads none
    horizon: int
    start: tuple = (0, 0)


def sample(rng: random.Random) -> Case:
    succ = {(s, a): rng.choice((None, *STATES)) for s in STATES for a in ACTIONS}
    app = {
        (a, s): frozenset(r for r in ROOMS if rng.random() < 0.4)
        for a in ACTIONS
        for s in STATES
    }
    exits = tuple(
        (f, t, rng.choice((1, 3)), frozenset(s for s in STATES if rng.random() < 0.7))
        for f in ROOMS
        for t in ROOMS
        if f != t and rng.random() < 0.6
    )
    goal_states = frozenset(s for s in STATES if rng.random() < 0.4)
    goal_room = rng.choice((None, None, *ROOMS))
    return Case(succ, app, exits, goal_states, goal_room, rng.choice((1, 2)))


def goal(case: Case, state: tuple) -> bool:
    room, s = state
    return s in case.goal_states and case.goal_room in (None, room)


def action_weight(action: int, prefix_len: int) -> int:
    return (1, 3)[action] + prefix_len


def walks(case: Case, room: int, s: int, prefix_len: int) -> dict:
    """The first walk popped from `room` to each room reached in state `s`,
    as (cost, plain steps), ties in filing order. A step's weight reads the
    whole prefix before it."""
    frontier = [(0, 0, room, ())]
    filed, found = 1, {}
    while frontier:
        cost, _, at, steps = heapq.heappop(frontier)
        if at in found:
            continue
        found[at] = (cost, steps)
        for f, t, base, open_in in case.exits:
            if f == at and s in open_in:
                weight = base + prefix_len + len(steps)
                heapq.heappush(frontier, (cost + weight, filed, t, steps + (("go", f, t),)))
                filed += 1
    return found


def travel_query(case: Case) -> tuple:
    """The travel graph as a query over (room, state): `("do", a, r)` walks to
    `r` and takes `a` there, and `("arrive", r)` walks to `r` alone, offered
    when the goal reads the room. Each is one level. Also returns `expand`,
    which maps a route to its plain steps."""
    arrives = case.goal_room is not None

    def successors(state, action):
        room, s = state
        paths = walks(case, room, s, 0)
        if action[0] == "do":
            _, a, r = action
            stations = case.app[(a, s)]
            if (
                (r == room or r in stations)
                and r in paths
                and r in case.app[(a, s)]
                and case.succ[(s, a)] is not None
            ):
                yield (r, case.succ[(s, a)]), True
        elif arrives and action[1] != room and action[1] in paths and goal(case, (action[1], s)):
            yield (action[1], s), True

    def expand(route):
        steps, (room, s) = (), case.start
        for action in route:
            r = action[-1]
            steps += walks(case, room, s, len(steps))[r][1]
            if action[0] == "do":
                steps += (("do", action[1]),)
                s = case.succ[(s, action[1])]
            room = r
        return steps

    def weight(prefix, action):
        steps = expand(prefix)
        room, s = plain_end(case, steps)
        paths = walks(case, room, s, len(steps))
        if action[-1] not in paths:
            return 0  # no successor: the search weighs every label before its successors
        cost, walked = paths[action[-1]]
        if action[0] == "do":
            cost += action_weight(action[1], len(steps) + len(walked))
        return cost

    actions = tuple(("do", a, r) for a in ACTIONS for r in ROOMS) + tuple(
        ("arrive", r) for r in ROOMS
    )
    query = Query(
        case.start, case.horizon, actions, successors, lambda state: goal(case, state), weight
    )
    return query, expand


def plain_end(case: Case, steps: tuple) -> tuple:
    room, s = case.start
    for step in steps:
        if step[0] == "go":
            room = step[2]
        else:
            s = case.succ[(s, step[1])]
    return room, s


def plain_labels(case: Case, state: tuple):
    """Each plain label at `state`: a pure movement step through an open exit,
    or an action where it applies, with its successor."""
    room, s = state
    for f, t, base, open_in in case.exits:
        if f == room and s in open_in:
            yield ("go", f, t), (t, s), base
    for a in ACTIONS:
        if room in case.app[(a, s)] and case.succ[(s, a)] is not None:
            yield ("do", a), (room, case.succ[(s, a)]), None


def reaches(case: Case, state: tuple, levels: int, walked=None) -> bool:
    """Whether some plain route reaches the goal within `levels` levels: one
    action after a walk, or a walk alone, is a level, and a walk visits each
    room once."""
    if goal(case, state) and (walked is None or levels > 0):
        return True
    for step, after, _ in plain_labels(case, state):
        if step[0] == "go":
            rooms = walked if walked is not None else {state[0]}
            if after[0] not in rooms and reaches(case, after, levels, rooms | {after[0]}):
                return True
        elif levels > 0 and reaches(case, after, levels - 1):
            return True
    return False


def replays(case: Case, steps: tuple, cost: int) -> bool:
    """Whether `steps` are plain labels from the start that end at the goal
    within the horizon's levels, at exactly `cost`."""
    state, total, levels = case.start, 0, 0
    rooms = {state[0]}
    for i, step in enumerate(steps):
        found = [(after, base) for label, after, base in plain_labels(case, state) if label == step]
        if not found:
            return False
        state, base = found[0]
        if step[0] == "go":
            total += base + i
            if state[0] in rooms:
                return False
            rooms.add(state[0])
        else:
            total += action_weight(step[1], i)
            levels += 1
            rooms = {state[0]}
    levels += len(rooms) > 1
    return goal(case, state) and levels <= case.horizon and total == cost


def agrees(builder, case: Case) -> bool:
    query, expand = builder(case)
    expected = reaches(case, case.start, case.horizon)
    for est in estimators(query).values():
        for helpful_first in (False, True):
            result, _ = guided(query, est, helpful_first)
            if isinstance(result, Route) != expected:
                return False
            if expected and not replays(case, expand(result.route), result.cost):
                return False
    return True


def cases(count: int):
    rng = random.Random(11)
    for _ in range(count):
        yield sample(rng)


def mutated(function, old: str, new: str):
    source = getsource(function)
    assert source.count(old) == 1, (function.__name__, old)
    namespace = dict(globals())
    exec(compile(source.replace(old, new), f"<mutant:{function.__name__}>", "exec"), namespace)
    return namespace[function.__name__]


TRAVEL_MUTANTS = {
    "the walk's cost left out": (
        "cost, walked = paths[action[-1]]",
        "_, walked = paths[action[-1]]\n        cost = 0",
    ),
    "an action weight that reads only the plan's own prefix": (
        "cost += action_weight(action[1], len(steps) + len(walked))",
        "cost += action_weight(action[1], len(prefix))",
    ),
    "no arrival": (
        "arrives = case.goal_room is not None",
        "arrives = False",
    ),
    "doors read at the start state": (
        "paths = walks(case, room, s, 0)",
        "paths = walks(case, room, case.start[1], 0)",
    ),
    "applicability tested before the walk": (
        "and r in case.app[(a, s)]",
        "and room in case.app[(a, s)]",
    ),
    "stations read at the start state": (
        "stations = case.app[(a, s)]",
        "stations = case.app[(a, case.start[1])]",
    ),
}

WALK_MUTANTS = {
    "walk weights that read no prefix": (
        "weight = base + prefix_len + len(steps)",
        "weight = base",
    ),
}


def broken(count: int) -> int:
    global walks
    for name, (old, new) in TRAVEL_MUTANTS.items():
        builder = mutated(travel_query, old, new)
        assert any(not agrees(builder, case) for case in cases(count)), name
    original = walks
    for name, (old, new) in WALK_MUTANTS.items():
        walks = mutated(original, old, new)
        try:
            assert any(not agrees(travel_query, case) for case in cases(count)), name
        finally:
            walks = original
    return len(TRAVEL_MUTANTS) + len(WALK_MUTANTS)


def main() -> None:
    count = 3000
    routed = walked = 0
    for case in cases(count):
        assert agrees(travel_query, case), case
        query, expand = travel_query(case)
        if reaches(case, case.start, case.horizon):
            routed += 1
            result, _ = guided(query, estimators(query)["zero"], False)
            walked += any(step[0] == "go" for step in expand(result.route))
    assert routed > count // 4 and walked > count // 10, (routed, walked)
    caught = broken(count)
    print(f"walks: {count} sampled maps x 4 estimators x 2 expansion orders; "
          f"{routed} routed, {walked} with a walk")
    print(f"walks: {caught} broken variants detected")


if __name__ == "__main__":
    main()
