#!/usr/bin/env python3
"""Finite checks for Section 4's bounded optimistic route search."""

from dataclasses import dataclass
import inspect
from itertools import product
from typing import Callable, Iterable, Optional


State = int
Action = int
Prefix = tuple[Action, ...]
Successors = Callable[[State, Action], Iterable[tuple[State, bool]]]
Goal = Callable[[State], bool]
Weight = Callable[[Prefix, Action], int]


@dataclass(frozen=True)
class Query:
    start: State
    horizon: int
    actions: tuple[Action, ...]
    successors: Successors
    goal: Goal
    weight: Weight
    valid: bool = True


@dataclass(frozen=True)
class Optimal:
    cost: int
    route: Prefix


@dataclass(frozen=True)
class NoRoute:
    pass


@dataclass(frozen=True)
class Exhausted:
    pass


@dataclass(frozen=True)
class Error:
    message: str


Result = Optimal | NoRoute | Exhausted | Error


class OutOfWork(Exception):
    pass


class Meter:
    def __init__(self, limit: Optional[int]) -> None:
        self.limit = limit
        self.used = 0

    def spend(self) -> None:
        if self.limit is not None and self.used >= self.limit:
            raise OutOfWork
        self.used += 1


def search(query: Query, limit: Optional[int] = None) -> tuple[Result, int]:
    """Exhaustive DFS. A goal ends its path because every weight is nonnegative."""
    meter = Meter(limit)
    best: Optional[Optimal] = None

    def visit(state: State, remaining: int, prefix: Prefix, cost: int) -> None:
        nonlocal best
        meter.spend()  # node visit
        meter.spend()  # goal observation
        if query.goal(state):
            candidate = Optimal(cost, prefix)
            meter.spend()  # best-route comparison
            if best is None or candidate.cost < best.cost:
                best = candidate
            return
        if remaining == 0:
            return
        meter.spend()  # action iterator construction
        actions = iter(query.actions)
        while True:
            meter.spend()  # action iterator advancement, including exhaustion
            try:
                action = next(actions)
            except StopIteration:
                break
            meter.spend()  # action candidate
            meter.spend()  # cost callback
            step_cost = query.weight(prefix, action)
            if not isinstance(step_cost, int) or isinstance(step_cost, bool) or step_cost < 0:
                raise ValueError("weight must be a nonnegative integer")
            meter.spend()  # successor iterator construction
            successors = iter(query.successors(state, action))
            while True:
                meter.spend()  # iterator advancement, including exhaustion
                try:
                    successor, accepted = next(successors)
                except StopIteration:
                    break
                meter.spend()  # successor candidate or rejection
                if accepted:
                    meter.spend()  # exact cost addition
                    next_cost = cost + step_cost
                    visit(successor, remaining - 1, prefix + (action,), next_cost)

    try:
        meter.spend()  # whole-query validation precedes every truth observation
        if not query.valid or query.horizon < 0:
            raise ValueError("invalid query")
        visit(query.start, query.horizon, (), 0)
        return (best if best is not None else NoRoute()), meter.used
    except OutOfWork:
        return Exhausted(), meter.used
    except Exception as error:  # the public boundary makes callback errors explicit
        return Error(str(error)), meter.used


def brute_force(query: Query) -> Result:
    """Independent enumeration of all label/state sequences through length H.

    It deliberately continues paths after the goal. Nonnegative weights imply that
    doing so cannot improve on the first goal on the same path.
    """
    if not query.valid or query.horizon < 0:
        return Error("invalid query")
    routes: list[Optimal] = []
    frontier: list[tuple[State, Prefix, int]] = [(query.start, (), 0)]
    try:
        for depth in range(query.horizon + 1):
            following: list[tuple[State, Prefix, int]] = []
            for state, prefix, cost in frontier:
                if query.goal(state):
                    routes.append(Optimal(cost, prefix))
                if depth == query.horizon:
                    continue
                for action in query.actions:
                    step_cost = query.weight(prefix, action)
                    if (
                        not isinstance(step_cost, int)
                        or isinstance(step_cost, bool)
                        or step_cost < 0
                    ):
                        raise ValueError("weight must be a nonnegative integer")
                    for successor, accepted in query.successors(state, action):
                        if accepted:
                            following.append(
                                (successor, prefix + (action,), cost + step_cost)
                            )
            frontier = following
        return min(routes, key=lambda route: route.cost) if routes else NoRoute()
    except Exception as error:
        return Error(str(error))


def graph_successors(table: tuple[int, ...]) -> Successors:
    def successors(state: State, action: Action) -> Iterable[tuple[State, bool]]:
        mask = table[state * 2 + action]
        for successor in (0, 1):
            yield successor, bool(mask & (1 << successor))

    return successors


def result_key(result: Result) -> tuple[str, Optional[int]]:
    if isinstance(result, Optimal):
        return "optimal", result.cost
    if isinstance(result, NoRoute):
        return "no-route", None
    if isinstance(result, Exhausted):
        return "exhausted", None
    return "error", None


def route_cost(query: Query, route: Prefix) -> int:
    """Recompute a route's prefix-sensitive cost from its label sequence alone."""
    return sum(query.weight(route[:i], route[i]) for i in range(len(route)))


def verify_optimal(query: Query, result: Result) -> None:
    """Independently replay an Optimal route, ignoring how search found it.

    A reported cost alone is not a proof of a route: a wrong route can carry the
    right total. Re-derive feasibility and cost from `query` directly. Every
    action must be one the query declares. Weight depends only on the action
    prefix, so the cost is a function of the label sequence, but goal feasibility
    needs an accepted-successor path of that exact sequence reaching a goal state
    within the horizon.
    """
    if not isinstance(result, Optimal):
        return
    route = result.route
    assert len(route) <= query.horizon, (query, result)
    assert all(action in query.actions for action in route), (query, result)
    assert route_cost(query, route) == result.cost, (query, result)
    states = {query.start}
    for action in route:
        following: set[State] = set()
        for state in states:
            for successor, accepted in query.successors(state, action):
                if accepted:
                    following.add(successor)
        states = following
    assert any(query.goal(state) for state in states), (query, result)


def exhaustive_differential() -> int:
    compared = 0
    for table in product(range(4), repeat=4):
        successors = graph_successors(table)
        for goals in range(4):
            goal = lambda state, goals=goals: bool(goals & (1 << state))
            for start, horizon, costs in product(range(2), range(4), product((0, 1, 3), repeat=2)):
                weight = lambda _prefix, action, costs=costs: costs[action]
                query = Query(start, horizon, (0, 1), successors, goal, weight)
                actual, _ = search(query)
                expected = brute_force(query)
                verify_optimal(query, actual)
                assert result_key(actual) == result_key(expected), (query, actual, expected)
                compared += 1
    return compared


def mutated_search(
    *replacements: tuple[str, str],
) -> Callable[[Query, Optional[int]], tuple[Result, int]]:
    source = inspect.getsource(search)
    source = source.replace("def search(", "def altered_search(", 1)
    for old, new in replacements:
        assert source.count(old) == 1, old
        source = source.replace(old, new, 1)
    namespace = dict(globals())
    exec(source, namespace)
    return namespace["altered_search"]


def differs_from_reference(
    query: Query,
    altered: Callable[[Query, Optional[int]], tuple[Result, int]],
) -> None:
    expected = brute_force(query)
    actual, _ = search(query)
    mutant, _ = altered(query)
    verify_optimal(query, actual)
    assert result_key(actual) == result_key(expected), (actual, expected)
    assert result_key(mutant) != result_key(expected), (mutant, expected)


def fixtures_and_mutants() -> tuple[int, int, int]:
    fixtures = 0

    root_goal = Query(0, 0, (), lambda _s, _a: (), lambda state: state == 0, lambda _p, _a: 0)
    horizon_first = mutated_search((
        "        meter.spend()  # goal observation\n        if query.goal(state):",
        "        if remaining == 0:\n            return\n        meter.spend()  # goal observation\n        if query.goal(state):",
    ))
    differs_from_reference(root_goal, horizon_first)
    fixtures += 1

    late_cheap = Query(
        0,
        1,
        (0, 1),
        lambda _s, action: ((1, True),) if action in (0, 1) else (),
        lambda state: state == 1,
        lambda _prefix, action: (9, 1)[action],
    )
    first_found = mutated_search((
        "            if best is None or candidate.cost < best.cost:",
        "            if best is None:",
    ))
    differs_from_reference(late_cheap, first_found)
    fixtures += 1

    maximum = 2**32 - 1
    saturation = Query(
        0,
        2,
        (0, 1),
        lambda state, _action: ((state + 1, True),),
        lambda state: state == 2,
        lambda prefix, _action: maximum if not prefix else (10, 5)[prefix[0]],
    )
    saturating_add = mutated_search((
        "                    next_cost = cost + step_cost",
        "                    next_cost = min(cost + step_cost, 2**32 - 1)",
    ))
    differs_from_reference(saturation, saturating_add)
    fixtures += 1

    prefix_sensitive = Query(
        0,
        2,
        (0, 1),
        lambda state, action: ((1 if state == 0 and action == 1 else state, True),),
        lambda state: state == 1,
        lambda prefix, action: 0 if action == 0 or (prefix == (0,) and action == 1) else 5,
    )
    state_dedup = mutated_search(
        (
            "    best: Optional[Optimal] = None\n\n    def visit",
            "    best: Optional[Optimal] = None\n    seen: set[State] = set()\n\n    def visit",
        ),
        (
            "        nonlocal best\n        meter.spend()  # node visit",
            "        nonlocal best\n        if state in seen:\n            return\n        seen.add(state)\n        meter.spend()  # node visit",
        ),
    )
    differs_from_reference(prefix_sensitive, state_dedup)
    fixtures += 1

    optimistic = Query(
        0,
        1,
        (0,),
        lambda _s, _a: ((0, True), (1, True)),
        lambda state: state == 1,
        lambda _p, _a: 1,
    )
    assert search(optimistic)[0] == Optimal(1, (0,))
    fixtures += 1

    empty_post = Query(0, 3, (0,), lambda _s, _a: ((1, False),), lambda s: s == 1, lambda _p, _a: 0)
    assert isinstance(search(empty_post)[0], NoRoute)
    fixtures += 1

    invalid_true = Query(0, 0, (), lambda _s, _a: (), lambda _s: True, lambda _p, _a: 0, valid=False)
    assert isinstance(search(invalid_true, 0)[0], Exhausted)
    invalid_result, invalid_work = search(invalid_true, 1)
    assert isinstance(invalid_result, Error) and invalid_work == 1
    fixtures += 1

    reader_error = Query(0, 0, (), lambda _s, _a: (), lambda _s: (_ for _ in ()).throw(RuntimeError("reader")), lambda _p, _a: 0)
    assert isinstance(search(reader_error)[0], Error)
    weight_error = Query(0, 1, (0,), lambda _s, _a: ((1, True),), lambda s: s == 1, lambda _p, _a: (_ for _ in ()).throw(RuntimeError("weight")))
    assert isinstance(search(weight_error)[0], Error)
    fixtures += 1

    metered = Query(0, 1, (0,), lambda _s, _a: ((1, False), (1, True)), lambda s: s == 1, lambda _p, _a: 2)
    answer, needed = search(metered)
    assert answer == Optimal(2, (0,))
    for cutoff in range(needed):
        assert isinstance(search(metered, cutoff)[0], Exhausted)
    assert search(metered, needed)[0] == answer
    fixtures += 1

    # A route naming an undeclared action must be rejected even when its cost
    # and the successors' behavior match: eligibility is not derivable from them.
    undeclared = Query(0, 1, (0,), lambda _s, _a: ((1, True),), lambda s: s == 1, lambda _p, _a: 1)
    assert search(undeclared)[0] == Optimal(1, (0,))
    try:
        verify_optimal(undeclared, Optimal(1, (99,)))
    except AssertionError:
        pass
    else:
        raise AssertionError("verify_optimal accepted an undeclared action")
    fixtures += 1

    advancements: list[int] = []

    def instrumented_successors(_state: State, _action: Action) -> Iterable[tuple[State, bool]]:
        for index, accepted in enumerate((False, True)):
            advancements.append(index)
            yield 1, accepted

    iterator_metering = Query(
        0,
        1,
        (0,),
        instrumented_successors,
        lambda state: state == 1,
        lambda _p, _a: 1,
    )
    assert isinstance(search(iterator_metering, 8)[0], Exhausted)
    assert advancements == []
    assert isinstance(search(iterator_metering, 9)[0], Exhausted)
    assert advancements == [0]
    fixtures += 1

    goal_observations: list[int] = []
    priced_actions: list[int] = []

    def observed_goal(state: State) -> bool:
        goal_observations.append(state)
        return state == 1

    def observed_weight(_prefix: Prefix, action: Action) -> int:
        priced_actions.append(action)
        return (9, 1)[action]

    incumbent_then_cheap = Query(
        0,
        1,
        (0, 1),
        lambda _state, _action: ((1, True),),
        observed_goal,
        observed_weight,
    )
    completed, incumbent_work = search(incumbent_then_cheap)
    assert completed == Optimal(1, (1,))
    found_cutoff = False
    for cutoff in range(incumbent_work):
        goal_observations.clear()
        priced_actions.clear()
        result, _ = search(incumbent_then_cheap, cutoff)
        if goal_observations.count(1) == 1 and priced_actions == [0, 1]:
            assert isinstance(result, Exhausted)
            found_cutoff = True
            break
    assert found_cutoff
    fixtures += 1

    return fixtures, needed, incumbent_work


def main() -> None:
    comparisons = exhaustive_differential()
    fixtures, cutoff_work, incumbent_work = fixtures_and_mutants()
    print(f"planning differential: {comparisons} query comparisons passed")
    print(f"planning fixtures: {fixtures} groups passed")
    print(f"budget cutoffs: 0..{cutoff_work - 1} exhausted; {cutoff_work} completed")
    print(f"incumbent-before-exhaustion fixture: {incumbent_work} units to complete")


if __name__ == "__main__":
    main()
