# Command Dispatch and Output

> Status: **built.** The command/action boundary, the `CommandTable` registry and
> its prefix lookup, and the sim-side `Event` output channel with audience
> resolution all ship in `musce_action`, which also owns the world-addressed
> `Event`/`Audience` authoring vocabulary and the connection-bound `Delivery` a
> resolved event becomes. The channel envelopes (`Incoming`/`Input` in,
> `Outgoing`/`Output` out) are `musce_proto`. This document covers the input edge (a command
> becoming a verb call) and the output edge (verbs emitting `Event`s); the
> mutation vocabulary and `apply`, which those verbs drive, are in
> [mutations.md](mutations.md).

## Command, action, and mutation

The thread boundary is unchanged from `concurrency.md`: the net thread speaks
`Incoming` in and a connection-bound `Outgoing` out (the host wraps each resolved
`Delivery` as one; net never sees the world-addressed `Event`/`Audience`). A
`Mutation` is internal to the sim and never crosses the channel.

- A **command** is what a player tells their actor to do: a typed line or a
  pointed `Perform`. It may be refused.
- An **action** (`Action`) is one actor running one affordance with every
  input bound. A gameplay verb parses a command into an action and performs it.
- A **mutation** (`Mutation`) is one change to the world, made by
  the affordance's handler.

Two distinct error channels. A refusal (a verb's parse failure, or the
performer's `Refusal`) changes nothing, and the reference app renders it as a
`Feedback` event. `apply` produces a structural `ApplyError`, which a correct
handler has already ruled out, so it signals a bug rather than ordinary play.

Scripted behavior reaches the same rules by performing the same affordances a
player command does, not by applying raw mutations. A sequence beat holds an
**intent**, which the app lowers to an action through the same `go` affordance a
player uses, so a scripted NPC walking into a now-locked door fails exactly as a
player would. A raw `Mutation` skips the gameplay rule and is reserved for the
rule-bypassing admin path and a beat's rule-free self-`Destroy`. (See
`sequences.md`.)

## Dispatch: a command table the runtime invokes

The parser is a **registry**, not one growing `match`. Verbs register into an
ordered command table. Lookup prefers an exact name, then the first
registered verb whose name starts with the input, so abbreviations fall out for
free (`n` → `north`, `inv` → `inventory`) and registration order is the explicit
tie-break for ambiguous prefixes. Each entry is a small parse function plus its
permission gate; verbs group by module (movement, combat, communication, building)
and register themselves, so adding a verb is a local change, not an edit to a
central switch. The current `Vec` performs at most two linear scans, exact and
then prefix, so lookup is O(verbs × name length). A trie or auxiliary exact-name map is
deferred until command-count measurements justify the added structure.

Registration is startup schema, not runtime input: `register` asserts that a name
is nonempty, already lowercase, contains no parser-recognized whitespace, and is
not an exact duplicate. Those states would otherwise be unreachable or shadowed.
Ambiguous prefixes are not rejected because the documented first-registration
tie-break makes them deliberate.

Two things keep a large command surface cheap:

- **N verbs are not N mutation paths.** Most verbs are thin parse functions over
  the tiny mutation set (the sugar table in [mutations.md](mutations.md)):
  `take`/`drop`/`give`/`put`/`@tel`/`@goto`/`@summon` are all one `Move` with a
  different computed destination and rule. What grows with the app is parse
  rules, not `apply`, which stays small and central.
- **Dispatch is a library layer the runtime invokes, not part of it.** The sim
  thread (`musce_host`) drains the inbox and calls one dispatch entry point with
  the world and an event sink; the command table, parse rules, and `apply` live
  in the action layer. The runtime holds no command knowledge.

Which table a command hits is the active input-stack frame (see
[networking-and-sessions.md](networking-and-sessions.md)): the `@`-namespace
routes to the account/admin table, bare commands to the active in-app frame.

## The command queue

Bare commands, typed lines and pointed `Perform`s alike, wait in a
per-connection queue in `musce_host` and run in arrival order:

- **One action per actor per tick.** A command that performs an action spends
  its actor's action for the tick. The queue stops there and resumes at the start
  of the next tick, before that tick's new input. The planning manager gives an
  NPC the same pace. Systems read who acted through `SystemCtx::acted`, and the
  manager gives no turn to an actor that acted, so a typed action and a pursuit
  never both act for one actor in one tick.
- **Names resolve when the command runs.** Each command reads the world the
  commands before it left, so a speedwalk `north`, `south` sent in one write finds
  the garden's south exit.
- **A refusal drops the rest.** A refused command drops every command queued
  behind it and tells the player how many. Those commands assume a world the
  refused step did not make, so the player replans by typing.

A command is refused when the dispatcher refuses it (an unknown verb, a closed
gate, no character), when its verb calls `Ctx::refuse`, or when `Ctx::perform`
does not commit. `dispatch_command` returns these facts as `Dispatched`. A verb
calls `Ctx::refuse` for a failure that should stop a burst, such as a missing
target or exit, and `Ctx::feedback` for a reply that should not.

A connection holds at most `max_queued_commands` (16 by default) waiting
commands. For a verb registered with `register_sequence`, the app splits the
arguments without reading the world. The host appends all steps before running
the first. A syntax error or insufficient space rejects the whole new line
and leaves earlier commands alone. Each step runs the same verb through the
ordinary gate and actor checks.

In `musce_ref`, `go n "garden gate" stairs` queues three moves. Each word or
double-quoted name is one exit. Only a standalone, unquoted `go home` can
[begin a pursuit](agency/goal-commands.md). A bare direction takes one step
and rejects extra arguments.

A verb registered with `register_cancel` bypasses the queue, even at capacity.
On success the host clears all waiting lines and pointed actions for that
connection. The reference game's `stop` also releases the driven actor's
current pursuit. Completed actions still count against the turn. A disconnect
drops the queue. Account and admin commands run outside the queue.

## Output is the Event channel, not a mutation

Communication mutates nothing, so it is not in the mutation vocabulary. The
primitive is the **Event**: the output side of the boundary that takes incoming
messages in and sends events out, addressed and typed.

```
Event { to: Audience, kind: EventKind, body: Body }
Body = Text(String) | View(Arc<dyn Present>)
Audience  = Locus(id) | Entity(id) | Connection(id)
EventKind = System | Feedback | Narration
```

`EventKind` is a **closed set of engine-intrinsic delivery tiers** and stays that
way: `System` (out-of-band server messages: the connect banner, shutdown),
`Feedback` (a solicited reply to the actor's own command, including the
dispatcher's refusals), and `Narration` (in-world description). These are what
engine mechanism itself emits, so the engine owns the set and an app never extends
the enum.

App presentation *channels* (speech vs emote vs a combat log vs a whisper the
client styles apart) are a different axis and ride an **additive, opaque `channel`
tag**, never new `EventKind` variants. This is deliberate and is the one rule that
keeps the protocol stable: a new variant is a wire-format and exhaustive-match
change (a migration), while an optional `channel` field defaults on old data (an
addition), so the open axis must never be enum cardinality. The field is unbuilt
until a client actually styles channels apart; today `say` emits `Narration` with
no channel, which is correct until then. When the need lands, add the field and a
`"speech"` value, touching no existing variant.

- Showing text to a player is just emitting an Event addressed to them
  (`to: Entity(player), kind: Narration`). No actor, no mutation. **Audience
  resolution is sim-side:** turning `Locus`/`Entity` into the connections that
  should see it needs world state (who is in the locus) and the
  connection-to-entity map, so the sim expands those audiences into
  `Connection`-addressed events before output reaches net. Net is a pure
  `Connection` pipe and never resolves audiences. (See
  [networking-and-sessions.md](networking-and-sessions.md).)
- Successful first-person `say` and `wave` output is entity-addressed, so every
  connection driving the speaker receives it. Parse and lookup errors remain
  addressed only to the connection that issued the command.
- In `musce_ref`, `look` (or `l`) replies only to the issuing connection.
  The room view shows the name and description when present, lists objects
  separately from creatures and other players, and ends with exits. Arrival
  through `go` uses the same view. `look <thing>` and `look at <thing>` show
  appearance. `look in <container>` lists visible contents. Both `look in`
  and `examine` respect the enclosing locus when showing contents.
- `examine <thing>` (or `x`) privately appends [actions](offers.md) to the
  detail view. Each usage keeps the player's phrase for the selected role and
  shows remaining inputs as placeholders. The app can explain a refusal or
  hide the action. Ordinary `look` output has no action list.
- `inventory` lists only visible items held directly by the actor. The issuing
  connection gets a structured list with a spoken form for screenreaders.
  The exact alias `i` takes precedence over the prefix of `inscribe`.
- `take` and `get` search the floor or a container's visible direct contents
  with `from <container>`. Both prefer carried containers, as does `put`.
- `put <item> in <container>` and `give <item> to <someone>` move a directly
  held item with its contents intact. A giver cannot give to `me`, `self` or
  `myself`. The parser accepts multiword names without a leading article and
  matches `in`, `from` and `to` regardless of case.
- Gating (a silence effect blocks speech) is a rule check in the `say` verb,
  as a take's reachability check is a guard on the `take` affordance. Gating is
  not a property of a mutation.
- The app can let an NPC hear speech by staging its filtered view with
  `Ctx::observe_entity`. Speech needs no world mutation.

So mutation funnels through `apply` (which emits nothing); output flows out as
Events from verbs and affordance narrators; the sim resolves their audiences to
connections on the way out. The same path carries a `System`'s output and a
reaction's narration (see [mutations.md](mutations.md)).

Each system's nonempty output buffer calls a host-supplied `&World -> Actors`
provider once after the system returns. The host derives these resolved bindings
from live sessions and `Focus`; the action layer owns no session storage. Every
event and exclusion in that buffer uses the same mapping and current world,
including output queued before a focus change. Delivery preserves event order
and finishes before the next system runs. Empty buffers build no audience index.

## What the observer can see

In `musce_ref`, `Sight` checks the observer's location and the app's optional
`Visibility` rule. The observer sees the current locus and its exits, or uses
the actor as the root outside a locus. A nested locus exposes only its shell.
A hidden container hides its contents.

For a visible entity the app's optional `Recognition` rule supplies an
`Appearance` for that observer. Ordinary appearances use the entity's name,
aliases and description. A game can supply a short description or a remembered
nickname and its own search terms. The resolver uses only the supplied fields.
For example, an observer who sees “a hooded courier” can examine the courier
and give the courier a key without learning the character's stored name.

The app decides separately whether the appearance can expose a stable ID.
Custom appearances default to withholding it. Snapshots and [pointing
interactions](offers.md) require permission for the entity and each container
on the path. The actor and snapshot root always have public IDs.

## Per-witness narration

In `musce_ref` the app walks the room's containment tree once per occurrence.
Players, creatures and controlled bodies can witness an event. The walk enters
ordinary containers and stops at nested loci. A body with several roles occurs
once in the tree. Direct participants receive their own lines and are excluded
from bystander narration.

Each witness has its own `Sight`. A witness who cannot see the subject gets
no bystander message, including for speech. Seeing the action can reveal that
someone received something without revealing the person or object. A witness
who cannot see the exit sees the departure without a direction. These are
reference game rules. A game with independent hearing can choose its own
speech policy.

The app captures the witness bodies and their permitted labels before an
affordance changes the world. The narrator stages their views only on success.
Movement captures departures before the move and arrivals afterward. The
mover receives feedback followed by the room view. [Destruction](facts.md)
has its own reaction at the time the fact is read.

`Ctx::present_entity` and `NarrationCtx::present_entity` stage one owned
observation per body. Each observation contains only approved labels and
event details. Delivery follows the body even if it changes rooms before
the buffer flushes. Later arrivals get no earlier events. Despawned bodies
receive nothing. A body without connections produces no rendered output.

## NPC observations

The app calls `observe_entity` on `Ctx`, `NarrationCtx` or `SystemCtx` to share
one filtered `Present` value between a listener and its connections. `Output`
queues the value once for the live body before resolving connections. No
connection or rendering is required. Plain text, ordinary presentation,
account replies and room broadcasts never enter the queue.

In `musce_ref`, creatures receive typed views of witnessed actions and social
verbs, including their own view as a direct target. A private `tell` reaches
only its target as an observation. Actor feedback and `look` stay private.
The destruction reaction sends text only.

Dispatch rotates its `ObservationQueue` before waiting commands run. Each
system can read the same previous tick through `ctx.observations::<T>()`.
The iterator yields live listener IDs and borrowed views of type `T` in
occurrence order. A reaction publishes for the following tick. The app assigns
each reaction to one system and decides what to remember. Batches expire on
rotation and never enter snapshots or the wire protocol.

The reference planner still gives every creature the map. Creatures with
memory use their sightings. Creatures without memory can search the direct
contents of every room.

A command, pointed action or system stages at most 4096 events in an
`EventBatch`. Narrators share the remaining budget. Witness capture stops
at the first excess view so staging reports overflow. The host also limits
observations across the tick with `RuntimeLimits::observation_capacity`
(default 4096). Either overflow stops the sim. A committed action stays
committed. Custom dispatch loops must check `ObservationQueue::check` before
advancing the tick.

## Per-connection presentation

`Ctx::present_self` targets the issuing connection. A post-commit narrator
uses `NarrationCtx::present_self` to reach every connection driving the actor.
`musce_ref` captures the visible names, descriptions, lists and exits in an
owned view while reading the world. Audience resolution shares that view.
The host calls `Present::render` with each recipient's [settings](accounts.md).
A renderer gets no world access. Literal feedback still uses `Body::Text`.

The app builds a `RenderNode` tree of paragraphs, lines, headings, inline
text, resolved mentions and lists. The screenreader room layout uses complete
labels for objects, occupants and exits, with no decorative blank lines.
Text rendering checks depth (32 edges), node count (4096 including list
entries) and UTF-8 size (64 KiB including separators). On overflow the host
logs the limit and sends that recipient a short feedback message. Other
recipients still receive their own layouts. Rendering never reruns an action.

Each event carries `text`. For a connection with `structured_output`, the host
also includes the validated tree as `node`. Both come from one render call.
Only the public `RenderNode` crosses this boundary. A mention carries a label
without an entity ID or a lookup handle. Views, NPC observations and settings
stay in the sim. Literal feedback, account messages, credential replies, cold
reads and rendering errors carry no node.

The browser adds one entry to its live log per event. It displays a supported
tree using escaped text, headings and resolved mentions. If any child is
unrecognized or the tree is absent, the entire entry uses `text` instead.
