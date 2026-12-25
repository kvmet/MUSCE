# Goal commands

> Status: built. `go home` is the reference app's one goal command, over the
> engine's `SessionView`, `Manager::pursue_as`, and `Manager::state`.

A goal command hands a player's want to the planner: the player names where to
be, and the [planning manager](planning-manager.md) finds and runs the route.
`go home` is the only one. A player who supplies the steps with `go n bridge`
uses the [command queue](../command-dispatch.md#the-command-queue) directly.

Two engine seams make it possible: the one-action-per-tick rule covers
pursuits as well as typed commands, and a pursuit can run under a player's
verdict. The command and its policy are app code. Staff verbs that order NPCs
around can use the same seams with no engine change.

## The command

- **`sethome` records a home.** It makes the room the actor stands in its home.
  Any player may use it. The home belongs to the body that walks there, the
  resolved actor, so a piloted drone keeps its own.
- **Home is a persisted `Home` relation** from the body to the room, with
  `Detach` on the room's despawn, so a destroyed room leaves the body homeless.
  Named bookmarks, if they come, are a separate component, so one home costs no
  migration later.
- **`go <exit>` steps.** Exits win, so an exit named `home` still steps.
  Quoted `"home"` and `home` within a sequence always name exits.
- **`go home` travels.** When no exit here is named `home`, the actor pursues
  being in its home (`LocusOf` actor is the home).
- **The verb refuses** with no home set ("You have no home.") and when the
  actor is already home. Otherwise it tells the player "You set off for home."
- **Starting the goal is not an action.** The verb performs nothing, so it
  spends no turn. The manager plans in the same tick, and the first step runs
  on the next.
- **`stop` cancels immediately.** The app releases the current body's pursuit
  and any pending replan. The host clears the issuing connection's queue.
- **`go home` again while traveling changes nothing.** The manager keeps a
  pursuit whose goal and principal are unchanged.

## Running the goal

The manager runs the goal as it runs an NPC's: one action per tick, a replan
after a refused step. The reference app's `home::end_trips` runs at the start of
its `pursue` system and ends each trip that is over:

- **The player acted.** A command that performed an action cancels the trip:
  "You stop heading home." A command that performs nothing, such as `look` or
  `say`, or one that was refused, leaves it running.
- **Arrived.** The actor is home: "You are home."
- **No route.** The pursuit is abandoned: "You can't find your way home."
- **Budget spent.** "You run out of time to plan your way home."
- **Replan limit.** "You give up trying to get home."
- **Stopped.** A handler broke its contract and the manager logged the error:
  "Something stops you on your way home."
- **The connection closed.** The manager ends the pursuit (below).

Every pursuit with a principal is a trip home, because `go home` is the only
player goal. A controller halts a creature's own pursuit, so its drives do not
fight the player; `pursue` keeps a pursuit with a principal, which is the
player's own.

Pursuits are not persisted, so a trip ends with a reboot, as the connection that
started it does.

## One action per tick across both paths

Host dispatch records the original actor when a command calls the performer,
including an admin command or a refused attempt. Systems run after the queue
and inbox drain. The host supplies a `SessionView` for the tick.

- `SystemCtx::acted(actor)`: whether the actor performed an action through
  command dispatch this tick.
- `SystemCtx::verdict_of(conn)`: the connection's current verdict, `None` when
  it is closed.

`run_systems` takes the view from the host. `SystemCtx::new` starts with
`NoSessions`, an empty view, and `with_sessions` replaces it.

`Manager::tick` gives no turn to an actor that acted. Typed commands run before
systems in a tick, so a typed action wins the tick and the pursuit waits. The
rule is the engine's; cancelling the trip is the app's policy on top of it. The
queue does not hold typed commands while a pursuit runs, so a player can answer
an attack mid-route.

## The player's verdict

A pursuit plans and acts under a verdict, and gates are checked against it. A
player's pursuit uses the player's capabilities, as a typed command does.

- `Manager::pursue_as(actor, goal, conn)` starts a pursuit with a principal
  connection, the one the verb's `Ctx::conn` names.
- Each planning run and turn of that pursuit reads `ctx.verdict_of(conn)`, so a
  quell, grant, or revoke applies at once. Authority stays per account, not per
  body ([authorization](../authorization.md)).
- A closed connection ends the pursuit: the manager releases it.
- A pursuit with no principal runs under the verdict `Manager::run` takes, so
  NPCs keep the app's chosen verdict.
- `Manager::principals` lists each pursuit with a principal and its connection.
- `Manager::state` reports the pursuit state and the reason planning ended,
  so a player's trip never stops in silence.

## Tests

- **Manager:** an actor that acted gets no turn; a principal's pursuit plans
  through a gated affordance only while its connection holds the cap; a closed
  connection ends the pursuit; `state` reports a stopped pursuit.
- **Host:** systems see who acted this tick and which connections are open.
- **Reference app:** `go home` walks home one step per tick; the player's own
  action stops the trip; no home refuses; a home behind a locked exit reports
  no route; a piloted body keeps its trip; a home survives a reload. Over the
  wire, a trip reaches home through a `look` and a typed step stops it.

## Staff orders

A staff verb that orders an NPC, such as `@order magpie go home`, chooses its
authority: `pursue_as` with the staff connection runs the order under staff
capabilities and ends it when staff disconnects; `pursue` runs it under the
NPC's verdict and outlives the session. Neither needs engine work. None is
built.
