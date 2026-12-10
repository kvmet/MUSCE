# Goal commands

> Status: not implemented, pending review before implementation.

A goal command hands a player's want to the planner: the player names where to
be, and the [planning manager](planning-manager.md) finds and runs the route.
`go home` is the only one. Every other player command stays a single typed
step, because the planner earns its cost on travel, not on `get` or `put`.

Two engine gaps block it, and both close here: the one-action-per-tick rule
covers only typed commands, and every pursuit runs under one verdict. With them
closed, the command and its policy are app code. Staff verbs that order NPCs
around can later use the same seams with no engine change.

## The command

- **`sethome` records a home.** It makes the room the actor stands in its home.
  Any player may use it. The home belongs to the body that walks there, the
  resolved actor, so a piloted drone keeps its own.
- **Home is a persisted `Home` relation** from the body to the room, with
  `Detach` on the room's despawn, so a destroyed room leaves the body homeless.
  Named bookmarks, if they come, are a separate component, so one home now
  costs no migration later.
- **`go <exit>` steps, as today.** Exits win, so an exit named `home` still
  steps.
- **`go home` travels.** When no exit here is named `home`, the actor pursues
  being in its home (`LocusOf` actor is the home).
- **The verb refuses** with no home set ("You have no home.") and when the
  actor is already home. Otherwise it tells the player "You set off for home."
- **Starting the goal is not an action.** The verb performs nothing, so it
  spends no turn. The manager plans in the same tick, and the first step runs
  on the next.
- **`go home` again while traveling changes nothing.** The manager keeps a
  pursuit whose goal is unchanged.

## Running the goal

The manager runs the goal as it runs an NPC's: one action per tick, a replan
after a refused step. The reference app's `pursue` system sets the policy
before each manager tick:

- **Arrived.** The actor is home: release the goal and tell the player.
- **No route.** The pursuit is abandoned: release it and say "You can't find
  your way home."
- **The player acted.** A command that performed an action cancels the goal:
  "You stop heading home." A command that performs nothing, such as
  `look` or `say`, or one that was refused, leaves the goal running.
- **Stopped.** A handler broke its contract and the manager logged the error:
  release the goal and tell the player it stopped.
- **The connection closed.** The engine ends the goal (below).

The reference app's `pursue` now drops the pursuit of every controlled body, so
a drive does not fight the player. It keeps a pursuit that has a principal
connection, which marks it as the player's own goal.

Pursuits are not persisted, so a goal ends with a reboot, as the connection
that issued it does.

## Gap 1: one action per tick across both paths

The command queue records who acted this tick in `Dispatch::acted`, in
`musce_host`. Systems run after the queue and the inbox drain, and the manager
cannot see that record. A player who types `get coin` while a goal runs would
act twice in one tick.

The host gives systems a read-only view of the session floor for the tick:

- `SystemCtx::acted(actor) -> bool`: whether the actor performed an action
  through dispatch this tick.
- `SystemCtx::verdict_of(conn) -> Option<Verdict>`: the connection's current
  verdict, `None` when it is closed (used by gap 2).

`run_systems` takes the view from the host. `SystemCtx::new` keeps its
signature and starts with an empty view (no actor acted, no connection open),
so the tests and benches that build one are unchanged.

`Manager::tick` gives no turn to an actor that acted. Typed commands run before
systems in a tick, so a typed action wins the tick and the pursuit waits. The
rule is the engine's; cancelling the goal is the app's policy on top of it.
Holding typed commands while a goal runs was the other option, and it is
wrong: a player could not answer an attack mid-route.

## Gap 2: the player's verdict

`Manager::run` takes one `Verdict` for every pursuit, and the reference app
passes `Verdict::guest()`. A player's pursuit must plan and act under the
player's own capabilities, or it plans through an affordance the player may not
use. The reference app hides the gap only because every affordance is
`gate Open`.

- `Manager::pursue_as(actor, goal, conn)` starts a pursuit with a principal
  connection, the one the verb's `Ctx::conn` names.
- Each planning run and turn of that pursuit reads `ctx.verdict_of(conn)`, so a
  quell, grant, or revoke applies at once, as it does for a typed command.
  Authority stays per account, not per body ([authorization](../authorization.md)).
- A closed connection ends the pursuit: the manager releases it.
- A pursuit with no principal runs under the verdict `run` takes, so
  `Manager::run` keeps its signature and NPCs keep the app's chosen verdict.
- `Manager::principal(actor) -> Option<ConnectionId>` lets the app tell a
  player's goal from an NPC's.

## Pursuit state

Only `Manager::abandoned` is public, so the app cannot see a stopped pursuit,
and a player's goal would sit silent after a contract error.
`Manager::state(actor)` returns the pursuit's state (running, abandoned, or
stopped), so the app can tell the player. `abandoned` stays, because the
magpie compares its goal.

## Tests

Each fails on today's code:

- **Manager:** an actor that acted gets no turn; a principal's pursuit plans
  through a gated affordance only while its connection holds the cap; a
  closed connection releases the pursuit; `state` reports a stopped pursuit.
- **Host:** a typed action and a running goal in the same tick perform one
  action.
- **Reference app** (play session): after `sethome` in the garden, `go home`
  from the cellar reaches the garden one step per tick; a typed `south`
  mid-route cancels it; `look` does not; `go home` with no home refuses; a home
  behind a locked exit reports no route; a home survives a reload.

## Docs to update when built

[command-dispatch.md](../command-dispatch.md) (the acted view),
[planning-manager.md](planning-manager.md) (principal, verdict, skipped turns),
[authorization.md](../authorization.md) (a pursuit under a player's verdict),
and the agency [README](README.md) (goal commands built).

## Later, app-side

A staff verb that orders an NPC, such as `@order magpie go home`, chooses its
authority: `pursue_as` with the staff connection runs the order under staff
capabilities and ends it when staff disconnects; `pursue` runs it under the
NPC's verdict and outlives the session. Neither needs engine work.
