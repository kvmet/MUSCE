# Drives and the Agency Loop

> Status: **categorical reference drives built.** Drives remain app policy over
> need state and emit canonical condition formulas. The reference hunger and
> hoard drives use components and relations. Gauge goals do not plan until
> Extension 1.

A drive turns an actor's internal need into a goal and an urgency. It does not
choose actions. The arbiter chooses among goals, the planner finds actions, and
the driver performs them.

## Responsibilities

A drive reads the actor's own persisted state:

```text
drive(actor) -> Option<Goal { condition, urgency }>
```

It may use exact app components to compute urgency. The goal it emits must use the
planner's comparable condition algebra. This keeps need policy app-specific while
goal achievement remains generic.

Drives do not query the world for candidate objects. A hunger drive knows that the
actor wants a lower hunger reading; the planner decides which known food and which
affordances can move it there.

## Goals over categorical state

The reference hunger drive reads an exact need level for urgency and emits a
categorical goal:

```text
hunger drive:
    goal = HasComponent(Actor, Fed)
    urgency = app_curve(current_hunger)
```

An `eat(food)` affordance advertises:

```text
RemoveComponent(food, Edible)
SetComponent(Actor, Fed)
```

The goal identifies no food. The planner tries `eat` with each known `food`; its
guards hold only for food the actor holds:

```text
HasComponent(food, Edible)
RelationTargetIs(food, ContainedBy, Actor)
```

so the route takes a known food first. This is the ordinary input binding path,
not a special consume mechanism. A gauge goal such as
`GaugeAtMost(Actor, Hunger, Sated)` is a planning error until Extension 1.

Categorical drives remain ordinary formulas. A hoarding goal can be:

```text
exists item:
    HasComponent(item, Shiny)
    RelationTargetIs(item, ContainedBy, nest)
```

## Urgency and satisfaction

Urgency is drive policy, not generic gauge distance. `GaugeLevel` is ordinal, so
the engine may not assume that a larger numeric gap means proportionally more
urgency or effort. The app maps its exact need state to `Urgency`.

A goal already true yields an empty route and `Achieved`. A standing drive may also
fade its urgency or stop offering once its need is sufficiently relieved. The
arbiter does not independently reinterpret the goal.

## Competing drives and the incumbent goal

Two near-equal drives must not switch the actor's goal every tick. The arbiter
holds the incumbent goal and applies hysteresis: a challenger replaces the
incumbent only when it clears the configured margin.

The incumbent across ticks is app-owned persisted state identifying the selected
drive or goal family. Each tick:

1. drives compute fresh goals and urgency;
2. the app maps the persisted incumbent to the corresponding live goal;
3. a reconstructed arbiter resumes that incumbent;
4. selection applies hysteresis;
5. the selected drive id is persisted again.

The incumbent goal formula is always taken from current drive output. A stale
record cannot revive a goal the drive no longer offers.

## Knowledge

The drive does not locate objects. The planner binds entity parameters from the
actor's known candidates. The app's perception policy decides that set: room
contents, inventory, a personal cache, sensed entities, and remembered entities
may differ by actor. Rungs of wider knowledge add rooms and what lies in them,
and the route walks there ([movement](movement.md)). The reference magpie plans
from its memory of where it saw things, and does not know what a room it never
saw holds. When it wants a shiny thing and knows of none it can reach, its seek
drive sends it to the room it searched longest ago
([go and look](movement.md#go-and-look)).

Ignorance remains gameplay. A drive that wants food does not consult a global food
index.

## The tick loop

```text
metabolism: update persisted need state
drives:     produce current goals and urgency
arbiter:    resume the incumbent and select one goal
manager:    pursue it, queue a request, and plan within the tick's budget
driver:     run one turn per tick, queuing a replan on contested failure
narration:  emit the app's account of committed actions
```

Metabolism changes needs according to app rules. Drives only interpret them.
Planning and execution never reset a drive directly; relief is observable through
the world state left by successful actions.

Controlled actors may suspend autonomous drive processing while keeping their
persisted need state. That is app policy over embodiment, not planner behavior.

## Falsifiability

A reference drive is complete only when tests prove:

- its need changes over time;
- its urgency crosses an actionable threshold;
- the emitted goal selects affordances through static effects;
- free action parameters bind from known candidates;
- real execution moves the target gauge or categorical state;
- satisfaction reduces or retires the drive;
- competing drives hold the incumbent goal rather than thrashing;
- impossible or contested-failure pursuits do not falsely relieve the need.

## Relation to the other docs

- [README](README.md): the full agency stack.
- [arbiter.md](arbiter.md): the incumbent goal and hysteresis.
- [planner.md](planner.md): effect-goal matching and free-parameter binding.
- [execution.md](execution.md): execution and replanning.
- [../gauges.md](../gauges.md): normalized readings and QSIM direction.
