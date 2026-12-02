#!/usr/bin/env python3
"""Finite checks for D4.12's rooted run against T4.9's two clauses."""

from dataclasses import replace
from itertools import product

from guided_search import (
    INF,
    Route,
    accepted,
    deterministic_successors,
    estimators,
    guided,
    mutated,
    steps_to_goal,
)
from planning import Query, route_cost


def walks(query: Query, length: int):
    """Every walk of `length` accepted steps from the query's start."""
    if length == 0:
        yield ()
        return
    for walk in walks(query, length - 1):
        state = walk[-1][1] if walk else query.start
        for action in query.actions:
            for successor in accepted(query, state, action):
                yield walk + ((action, successor),)


def rooted_cases():
    """The deep domain's tables, a weight that reads the prefix, suffix horizons
    1 and 2, and every walk of one or two steps."""
    for table in product((None, 0, 1, 2), repeat=6):
        successors = deterministic_successors(table)
        for goals, rest in product(range(8), (1, 2)):
            base = Query(
                0,
                0,
                (0, 1),
                successors,
                lambda state, goals=goals: bool(goals & (1 << state)),
                lambda prefix, action: (1, 3)[action] + len(prefix),
            )
            for length in (1, 2):
                for walk in walks(base, length):
                    yield replace(base, horizon=length + rest), walk, rest


def replays(query: Query, walk: tuple, route: tuple) -> bool:
    """Whether the route's steps after the walk reach a goal from its end."""
    states = {walk[-1][1]}
    for action in route[len(walk):]:
        states = {s for state in states for s in accepted(query, state, action)}
    return any(query.goal(state) for state in states)


def agrees(search, query: Query, walk: tuple, rest: int, est, helpful_first: bool) -> bool:
    """T4.9 for one run: a route exactly when one extends the walk within
    `rest` more steps, and a returned route extends the walk, fits the
    horizon, costs its exact cost with the walk's weights, and replays."""
    result, _ = search(query, est, helpful_first, walk=walk)
    expected = steps_to_goal(query, walk[-1][1], rest) < INF
    if isinstance(result, Route) != expected:
        return False
    if not expected:
        return True
    route = result.route
    return (
        route[: len(walk)] == tuple(action for action, _ in walk)
        and len(route) <= query.horizon
        and result.cost == route_cost(query, route)
        and replays(query, walk, route)
    )


def rooted_runs() -> int:
    runs = 0
    for query, walk, rest in rooted_cases():
        for est in estimators(query).values():
            for helpful_first in (False, True):
                assert agrees(guided, query, walk, rest, est, helpful_first), (walk, rest)
                runs += 1
    return runs


ROOTED_MUTANTS = {
    "the root filed at cost zero": (
        "file(est.key(start, rest), 1, route_cost(query, prefix), root)",
        "file(est.key(start, rest), 1, 0, root)",
    ),
    "the root's trace without the walk": (
        "root = dict(state=start, prefix=prefix,",
        "root = dict(state=start, prefix=(),",
    ),
    "the horizon counted from the walk's end": (
        'remaining = query.horizon - len(e["prefix"])',
        'remaining = query.horizon - len(e["prefix"]) + len(walk)',
    ),
    "a weight that reads only the plan's prefix": (
        'step_cost = query.weight(e["prefix"], action)',
        'step_cost = query.weight(e["prefix"][len(walk):], action)',
    ),
}


def broken() -> int:
    for name, (old, new) in ROOTED_MUTANTS.items():
        search = mutated(guided, old, new)
        assert any(
            not agrees(search, query, walk, rest, est, True)
            for query, walk, rest in rooted_cases()
            for est in estimators(query).values()
        ), name
    return len(ROOTED_MUTANTS)


def main() -> None:
    cases = sum(1 for _ in rooted_cases())
    runs = rooted_runs()
    caught = broken()
    print(f"walks: {cases} rooted cases, {runs} rooted runs passed")
    print(f"walks: {caught} broken variants detected")


if __name__ == "__main__":
    main()
