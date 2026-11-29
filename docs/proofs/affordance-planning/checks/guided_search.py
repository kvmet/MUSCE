#!/usr/bin/env python3
"""Finite checks for D4.11's guided search against T4.7's two clauses."""

from dataclasses import dataclass
import heapq
from itertools import product
from typing import Callable, Optional

from planning import (
    Action,
    Exhausted,
    Meter,
    NoRoute,
    Optimal,
    OutOfWork,
    Prefix,
    Query,
    State,
    brute_force,
    graph_successors,
    route_cost,
    verify_optimal,
)

INF = float("inf")


@dataclass(frozen=True)
class Estimator:
    """D4.10.1 over the abstract model: E1 binds `dead`, E2 binds `rejects`."""

    dead: Callable[[State, int], bool]
    rejects: Callable[[State, Action], bool]
    key: Callable[[State, int], float]
    helpful: Callable[[State, int], frozenset[Action]]


def accepted(query: Query, state: State, action: Action) -> list[State]:
    return [successor for successor, ok in query.successors(state, action) if ok]


def steps_to_goal(query: Query, state: State, remaining: int) -> float:
    """The fewest steps from `state` to a goal state within `remaining`."""
    if query.goal(state):
        return 0
    if remaining == 0:
        return INF
    best = INF
    for action in query.actions:
        for successor in accepted(query, state, action):
            best = min(best, 1 + steps_to_goal(query, successor, remaining - 1))
    return best


def estimators(query: Query) -> dict[str, Estimator]:
    def reachable(state: State, remaining: int) -> bool:
        return steps_to_goal(query, state, remaining) < INF

    def no_edge(state: State, action: Action) -> bool:
        return not accepted(query, state, action)

    def closer(state: State, remaining: int) -> frozenset[Action]:
        here = steps_to_goal(query, state, remaining)
        return frozenset(
            action
            for action in query.actions
            for successor in accepted(query, state, action)
            if 1 + steps_to_goal(query, successor, max(remaining - 1, 0)) == here
        )

    return {
        "exact": Estimator(
            lambda s, r: not reachable(s, r),
            no_edge,
            lambda s, r: steps_to_goal(query, s, r),
            closer,
        ),
        "zero": Estimator(
            lambda _s, _r: False,
            lambda _s, _a: False,
            lambda _s, _r: 0,
            lambda _s, _r: frozenset(),
        ),
        "adversarial": Estimator(
            lambda s, r: not reachable(s, r),
            lambda _s, _a: False,
            lambda s, r: -steps_to_goal(query, s, r) if reachable(s, r) else 0,
            lambda s, _r: frozenset(a for a in query.actions if no_edge(s, a)),
        ),
        "filter": Estimator(
            lambda _s, _r: False,
            no_edge,
            lambda _s, _r: 0,
            lambda _s, _r: frozenset(query.actions),
        ),
    }


@dataclass(frozen=True)
class Route:
    cost: int
    route: Prefix


def guided(
    query: Query,
    est: Estimator,
    helpful_first: bool,
    limit: Optional[int] = None,
    rest_expands: bool = True,
    goal_at_first_pop: bool = True,
):
    """D4.11. The two flags exist only to build the procedure mutants."""
    meter = Meter(limit)
    frontier: list = []
    filed = 0

    def file(key: float, flag: int, cost: int, entry: dict) -> None:
        nonlocal filed
        meter.spend()  # filing
        heapq.heappush(frontier, (key, flag, cost, filed, entry))
        filed += 1

    try:
        meter.spend()  # validation
        if not query.valid or query.horizon < 0:
            raise ValueError("invalid query")
        meter.spend()  # dead test
        if est.dead(query.start, query.horizon):
            return NoRoute(), meter.used
        meter.spend()  # key
        root = dict(state=query.start, prefix=(), own=True, expanded=None)
        file(est.key(query.start, query.horizon), 1, 0, root)
        while frontier:
            meter.spend()  # pop
            k, flag, cost, _, e = heapq.heappop(frontier)
            remaining = query.horizon - len(e["prefix"])
            own = k
            if not e["own"]:
                meter.spend()  # dead test
                if est.dead(e["state"], remaining):
                    continue
                meter.spend()  # key and comparison
                own = est.key(e["state"], remaining)
                e["own"] = True
                if own > k:
                    file(own, flag, cost, e)
                    continue
            remainder = e["expanded"] is not None
            if remainder != goal_at_first_pop:
                meter.spend()  # goal observation
                if query.goal(e["state"]):
                    return Route(cost, e["prefix"]), meter.used
            if remaining == 0:
                continue
            candidates = []
            for action in query.actions:
                meter.spend()  # rejects test
                if not est.rejects(e["state"], action):
                    candidates.append(action)
            if remainder:
                labels = [a for a in candidates if a not in e["expanded"]] if rest_expands else []
                preferred = False
            else:
                meter.spend()  # helpful set
                helpful = est.helpful(e["state"], remaining) if helpful_first else frozenset()
                labels = [a for a in candidates if a in helpful]
                preferred = bool(labels)
                if not labels:
                    labels = candidates
            meter.spend()  # inherited key
            inherited = max(own - 1, 0) if own != INF else INF
            for action in labels:
                meter.spend()  # weight
                step_cost = query.weight(e["prefix"], action)
                for successor, ok in query.successors(e["state"], action):
                    meter.spend()  # successor candidate
                    if ok:
                        meter.spend()  # exact cost addition
                        child = dict(
                            state=successor,
                            prefix=e["prefix"] + (action,),
                            own=False,
                            expanded=None,
                        )
                        file(inherited, 0 if preferred else 1, cost + step_cost, child)
            if preferred:
                e["expanded"] = frozenset(labels)
                file(own, 1, cost, e)
        return NoRoute(), meter.used
    except OutOfWork:
        return Exhausted(), meter.used


def verify_route(query: Query, result) -> None:
    if isinstance(result, Route):
        verify_optimal(query, Optimal(result.cost, result.route))
        assert route_cost(query, result.route) == result.cost


def queries():
    for table in product(range(4), repeat=4):
        successors = graph_successors(table)
        for goals in range(4):
            goal = lambda state, goals=goals: bool(goals & (1 << state))
            for start, horizon, costs in product(range(2), range(4), product((0, 1, 3), repeat=2)):
                weight = lambda _prefix, action, costs=costs: costs[action]
                yield Query(start, horizon, (0, 1), successors, goal, weight)


def found(result) -> bool:
    return isinstance(result, (Route, Optimal))


def contract_runs() -> int:
    runs = 0
    for query in queries():
        expected = found(brute_force(query))
        for est in estimators(query).values():
            for helpful_first in (False, True):
                result, _ = guided(query, est, helpful_first)
                assert found(result) == expected, (query, result)
                verify_route(query, result)
                runs += 1
    return runs


def detected(make: Callable[[Query], Optional[tuple]]) -> bool:
    """Whether some query makes the variant disagree with the enumeration."""
    for query in queries():
        variant = make(query)
        if variant is None:
            continue
        est, helpful_first, kwargs = variant
        result, _ = guided(query, est, helpful_first, **kwargs)
        if found(result) != found(brute_force(query)):
            return True
    return False


def broken() -> int:
    caught = 0

    def short_cut(query: Query):
        exact = estimators(query)["exact"]
        cut = Estimator(
            lambda s, r: steps_to_goal(query, s, max(r - 1, 0)) == INF,
            exact.rejects,
            exact.key,
            exact.helpful,
        )
        return cut, False, {}

    def over_filter(query: Query):
        exact = estimators(query)["exact"]
        return Estimator(exact.dead, lambda _s, a: a == 0, exact.key, exact.helpful), False, {}

    def idle_rest(query: Query):
        return estimators(query)["adversarial"], True, {"rest_expands": False}

    def skipped_goal(query: Query):
        return estimators(query)["exact"], False, {"goal_at_first_pop": False}

    for variant in (short_cut, over_filter, idle_rest, skipped_goal):
        assert detected(variant), variant.__name__
        caught += 1
    return caught


def metering() -> int:
    query = Query(
        0,
        2,
        (0, 1),
        lambda state, action: ((state + 1, True),) if action == 1 else ((state, True),),
        lambda state: state == 2,
        lambda _p, _a: 1,
    )
    est = estimators(query)["zero"]
    answer, needed = guided(query, est, True)
    assert answer == Route(2, (1, 1)), answer
    for cutoff in range(needed):
        assert isinstance(guided(query, est, True, cutoff)[0], Exhausted)
    assert guided(query, est, True, needed)[0] == answer
    return needed


def main() -> None:
    runs = contract_runs()
    caught = broken()
    needed = metering()
    print(f"guided search: {runs} contract runs passed")
    print(f"guided search: {caught} broken variants detected")
    print(f"guided search budget: 0..{needed - 1} exhausted; {needed} completed")


if __name__ == "__main__":
    main()
