# Networking and Sessions

> Status: **transports, account/session attachment, durable embodiment, WebSocket
> reads, and parameter-aware canonical pointing actions built.** The raw TCP
> line-mode transport, the transport-agnostic `Connection`
> abstraction, the commands-in/events-out pipe (`musce_net`/`musce_proto`), and the
> authenticated session floor are implemented and wired into the tick loop. The
> **WebSocket transport is built** as a second `Connection` behind the same
> accept/serve path (both transports share one id counter and registry so ids never
> collide). It carries the text line pipe *and* a **structured JSON envelope**
> (`musce_proto::web`): the transport parses a `ClientMsg` into a typed `Input` and
> serializes a `ServerMsg`, so the sim sees typed messages while a telnet client
> still speaks bare text. Entity ids cross this envelope as **strings**, not JSON
> numbers (a browser's `JSON.parse` yields IEEE doubles, so a full-width or later
> sharded/URI id would lose precision as a number); the app formats an id out and
> parses it back at the dispatch boundary. The envelope's types **generate the
> client's TypeScript** via `ts-rs` behind a feature-gated derive, so the wire
> shapes cannot drift and no ts-rs enters a normal engine build.
>
> On that envelope the **read pair is built**: a `Query` (snapshot / offers)
> round-trips the sim thread as a pure read (no verb dispatch, no mutation, no
> audience) and returns an `Outgoing::Reply`, projected by the app's
> `snapshot` and `InteractionPolicy::offers` seams (see
> [engine-and-app.md](engine-and-app.md)). `Offer` carries the canonical signature,
> partial named bindings, app-selected candidates, and an
> `Available`/`Needs`/`Vetoed` classification. `Perform` carries an affordance id
> and complete typed input bindings; `Performed` acknowledges a committed action
> with typed results. The app gates supplied entity ids through the
> actor's perceivable set (the locus subtree plus that locus's exits, the scope the
> reads project), and a physical manipulation may additionally require
> reachability, possession, or control. The host independently validates the app's
> interaction policy, then routes the grounding through the shared canonical
> performer. The acting entity is resolved from the authenticated
> session's live embodiment and never appears as a client-controlled binding.
>
> The dispatcher routes bare commands through the connection's **session
> attachment**. `@play` records which character the connection drives, and the
> driven actor resolves live from that character's `Focus`; the audience resolver
> consumes the same derived connection-to-actor mapping. Persisted `Controls` and
> `Focus` make embodiment durable, and dynamic `@possess`/`@unpossess` is built.
> The **web pointing client** (`webclient/`) is built on the generic envelope: it
> bootstraps by embodying a guest, reads snapshots and offers, performs clicked or
> typed acts, and refreshes after each act. SSH, char/raw input-mode switching,
> encrypted remote authentication, and modal overlays remain proposed; password
> operations fail closed for non-loopback connections until a transport can attest
> encryption. Independent hardening work and conditional remote features are in
> [production-hardening.md](production-hardening.md).

## Three layers, and the thread boundary

Keep three concerns from bleeding together:

- **Transport** (TCP / WebSocket / SSH / telnet): how bytes are framed.
- **Session**: an authenticated connection (account identity, capabilities, input mode).
- **Control**: what your input actually drives (embodiment) and what's overlaid on it (modal UI).

The thread split from [concurrency.md](concurrency.md) holds: **net is a mostly-dumb pipe**, the sim owns the logic. Net turns a transport into `Command { connection_id, input }` for the sim and renders `Event`s back. The interesting routing happens sim-side where the state lives. The one thing net holds locally is **per-connection presentation state** (input mode, color/size capabilities), because it controls framing; the sim updates that via outbound events.

## Transports: one `Connection`, many backends

Every transport reduces to a bidirectional stream plus capability flags (line- vs char-capable, color, terminal size and resize events). Each transport implements a common `Connection`; the sim never knows which one a player is on, so adding transports is additive.

- **Raw TCP line-mode** — the dumb dev transport, built first to make the loop interactive. A plain client talks to it in line mode.
- **WebSocket** — **built.** First-class, for the web client. A second
  `Connection` impl (`musce_net::ws`) behind the same accept/serve path as TCP.
  Unlike telnet it owns a wire *format*: each frame is a JSON envelope
  (`musce_proto::web`), which the transport parses into a typed `Input` and
  produces from a typed `ServerMsg`. This is why the transport boundary yields
  `Input` (not raw strings): each transport owns its own framing and parsing, and
  the sim only ever sees typed values. Carries text commands, the structured read
  pair, and canonical perform requests carrying typed named inputs. The envelope's entity
  ids are strings and its types generate the client's TypeScript via `ts-rs` (see
  the status blockquote). Sim dispatch grounds those bindings against the app's
  immutable schema registry, applies app exposure policy and canonical checks, and
  returns typed result bindings after commitment.
- **SSH** — first-class for terminal clients, preferred over telnet for the control it gives: a real PTY with raw mode, terminal size, resize events, and auth/encryption for free. Enables TUIs, in-app VI, WASD movement. (`russh` for an in-process server.)
- **Telnet** — the classic, but the cruftiest (IAC option negotiation). Optional/later behind the same abstraction.

Neither built transport proves encryption. They therefore remain useful for local
development and non-secret commands, but the session floor refuses `@login`,
`@password`/`@pw`, and password-bearing account creation from non-loopback peers.
Remote password authentication remains unavailable until an encrypted transport
can attest that property to the session.

Output renders `Event`s to the connection's format (ANSI text first). Keep events semantic where reasonable so a web client can render richly later.

## Input mode: a connection state, not a separate port

Line vs char/raw is a **switchable property of the connection, driven by the active controller**, not a second endpoint.

- Normal play is **line-mode**: the client echoes locally and sends on Enter. This matters because per-keystroke server echo is a network round-trip per character (the reason telnet line-mode exists).
- When a controller needs keystrokes (in-app VI, a WASD movement mode, a menu), it **declares it wants char/raw mode**. The sim emits a mode-change event; net flips the connection. On exit, the controller beneath asks for line-mode again.

So "real-time echo-back" is just the active controller asking for keystrokes. VI, WASD, menus, a fullscreen map all fall out of one mechanism. SSH/PTY and WebSocket support it natively; telnet via negotiation; a line-only client simply can't enter those modes (graceful degradation).

Network ownership, shutdown, and cancellation-safe framing are defined in
[concurrency.md](concurrency.md#network-lifetime-and-framing). Connection IDs use
a shared counter that returns `None` on exhaustion; net refuses the connection.
`u64::MAX` is the exhausted counter, never an allocated connection ID.

## Sessions and control

The **input stack is never empty**: its bottom frame is always the account/session floor. What can be empty is the *control (embodiment) stack* on top of it. First login = empty control stack, so only the floor is active.

Input handling, top to bottom:

1. **Modal overlay** (menu/editor) if open. Captures input, offers an exit.
2. **Embodiment** if puppeting. Bare in-app commands act through the focused entity (the `Command -> Action -> execute` path in [actions.md](actions.md)).
3. **Account/session floor**, always present once authenticated: `@quit`, `@who`, character list, `@play <char>`, `@create`, staff puppet management.

The `@`-namespace always routes to the floor regardless of what's on top; bare commands go to the active frame. So `@quit` works whether you're a fresh login, deep in a possessed drone, or mid-edit.

One sim-side **dispatcher** implements this routing and is the single entry point the tick loop calls as it drains the command inbox. The runtime hands it each `Command` plus the world and an event sink; it selects the frame, emits output events, and (for in-app frames) produces `Action`s through `execute` (see [actions.md](actions.md)). The tick loop itself holds no command knowledge.

### Two kinds of control state (different homes, different durability)

The distinction that matters: embodied control is a *fact about the world*, not UI.

- **Embodiment / possession is world state, persisted**, and it is two separate facts that are easy to conflate:
  - **`Controls` is the capability wiring**: which entities a character is plugged into and *may* drive. A relation, with **source = the controlled entity** (it has one controller) and **target = the controller** (it has many sources); `ACYCLIC` (chains, never loops); cascade `Detach`, so a controller's death reverts each controlled entity to its own AI rather than destroying or reparenting it. A chain is just edges: character → mech → drone. This is a persistent capability: it holds whether or not you are currently driving any of them.
  - **`Focus` is the cursor**: a relation whose source is the controller and whose target is the single node in that chain your keystrokes are live on *right now*. One per controller (a source has one target), stored as the forward link on the character, persisted. Absence of `Focus` means "drive yourself" (the character); a present `Focus` means you are piloting that entity. Lowering `Focus` back to yourself tears down no `Controls` edge, so you step out of the mech and back in without re-establishing control. Making it a relation rather than a lone component is what lets a focused entity's despawn clear the cursor through the ordinary `Detach` cascade: the engine tracks focus -> target directly and never has to infer the focuser from the control wiring.

  Both persist, so a character piloting a robot survives a reboot still piloting it. The distinction only becomes *visible* with nested control (a cursor needs a chain to walk) or with stepping out of a puppet while keeping the ability to re-enter; in the flat single-puppet case the two look identical, which is why they are worth naming apart before that case arrives.
- **Modal UI overlay is session state, ephemeral.** Menus, an editor's cursor and undo buffer, the input mode. Even in-app VI splits this way: the *file* is a world entity (persisted), the *editing session* is the overlay (ephemeral).

Core enforces focus membership on every relation write and on load. A control
link change, including an intermediate controller's destruction, clears cursors
that no longer point within their controller's chain before actor resolution runs.

### Durability tiers

- **World control chain + `Focus`**: survives disconnect *and* reboot (persisted
  world state).
- **Live session** (account binding, character attachment, quell, overlays, input
  mode): currently connection-scoped and lost on disconnect.
- **Proposed resumption credential**: proves account identity to a new session; it
  does not preserve a socket, quell, overlay, or character attachment. See
  [production-hardening.md](production-hardening.md).
- **Connection**: ephemeral.

A reboot dropping your open menu is fine; a reboot dropping the fact you're piloting the robot is not.

### The account, and the root of the control chain

The **account is not a world entity.** It is a persisted DB record (auth, owned characters, permissions, settings) plus a live session, which is the floor.

- Login establishes the session floor. Changing account identity clears any character attachment, including a guest attachment. Reauthenticating the same account preserves it.
- `@play <char>` attaches the session to a character entity (a session→world `EntityId` pointer), re-established after an account change or reconnect.
- In-world control extends from that character via `Controls`.
- On reboot, char→robot and the character's `Focus` persist; on next login only the cheap session→char attachment is rebuilt, and you resume where you left off.

So there are two roots of two different trees, split exactly on the world / non-world line: the **account** is the root of ownership and session (it owns characters and is not a world entity), and the **character** is the root of the control chain (the `Controls` relation between world entities, with its `Focus`). `@play` is the bridge between them, and a session may hold several control-chain roots (the `p1`/`p2` characters) while the account sits above all of them and never enters the world.

### Resolving a command to an actor

Putting the layers together, a bare command on a connection resolves to the entity it drives by walking from the ephemeral edge down into persisted world state:

```
connection  →  session  →  character  →  Focus  →  actor
(ephemeral)    (session,    (session      (world,    (the entity the
               keyed by     attachment,   persisted)  command acts through)
               account)     a slot)
```

1. **connection → session**: the live transport; re-established on every connect.
2. **session → character**: the `@play` attachment (a slot, `p1` by default).
   Connection-scoped session state: rebuilt after login or future token resumption.
3. **character → `Focus` → actor**: `actor = focus_of(character).unwrap_or(character)`. World state, read live, so a `pilot` command that changes `Focus` redirects subsequent commands at once.

The reverse walk, from a driven puppet back up to its character, is `World::control_root` (app verbs like `pilot`/`release` act on the character, not the puppet, so they walk up from the resolved actor). The two compose safely because `set_focus` refuses a cursor outside the controller's `Controls` chain (`FocusError::NotControlled`): a character's `Focus` is always within its own control subtree, so down-then-up returns where it started. Establishing the `Controls` edge is app/admin policy; constraining where the cursor may point is structure, enforced at the single `set_focus` mutator.

The audience resolver derives actor-to-connection bindings from session attachments and live `Focus`. Each nonempty system output buffer refreshes this mapping once; events and exclusions use that system's final embodiment before the next system runs.

**Invalidation when the puppet dies.** Destroying the focused entity commits like any other action; nothing un-commits it. Because `Focus` is a relation with the focused entity as its target, that despawn clears the focuser's cursor through the ordinary `Detach` cascade, the same machinery that reverts a dead controller's puppets: the structural reset is automatic, and the relation layer already keeps the reverse index it needs, so there is no bespoke despawn path and no inference from the `Controls` wiring. Per the standing rule that reactions respond rather than veto (see [actions.md](actions.md)), the *prose* ("your puppet collapses; you are yourself again") belongs to a reaction on that despawn; the cursor reset itself is the cascade. The reaction layer is now built: structural mutations emit typed facts (`Fact::Destroyed`) that a `System` reads from `SystemCtx::facts` (see [facts.md](facts.md)), so this collapse narration is a reaction the app can add, written exactly like the reference app's `death_cry`. The cascade keeps world state consistent regardless; an app that adds no such reaction simply leaves the player back in their own body without narration. A resolution-time guard that refuses to hand a verb a dead actor stays as a **defensive backstop only**, and logs if it ever fires: load now rejects a dangling `Focus`, so with the cascade in place one aimed at a despawned entity means an engine invariant violation, not ordinary play. It is not the mechanism, and it must not silently paper over the dangling pointer.

### Establishing control: the target design and the first slice

> Status: **built.** Both the first embodiment slice and dynamic possession ship.
> The slice provides the `pilot`/`release` app verbs in `musce_ref` over the
> `Controls`/`Focus` relations and the `Focus`-resolved actor path; the admin
> `@possess`/`@unpossess` verbs establish and tear down a `Controls` edge at
> runtime. The target design above remains the canonical end state the gameplay
> possess-gate and the `p1`/`p2` multi-puppet slots grow into.

Creating a `Controls` edge at runtime is a staff `@possess <target>` /
`@unpossess <target>` pair in the admin table (the rule-bypassing admin bucket of
[actions.md](actions.md)). `@possess` establishes the `Controls` edge **only**: it
grants the capability to pilot the target and stops there. Aiming the control
cursor is the player `pilot` verb's job, which keeps "may drive" and "is driving"
separate (the `Controls` / `Focus` split above) so possessing a thing does not
yank your keystrokes onto it. `@unpossess` drops the edge; core relation mutation
clears any focus invalidated by the resulting control chain. It is named `@unpossess`,
not `@release`, to avoid colliding with the bare `release` focus verb. A later
gameplay possession (you may pilot this *if* you hold the key) is an app verb with
an app-supplied gate, the way the takeable rule is app policy.

The reference seed keeps one pre-wired `Controls` edge (a character controlling a
drone) as starter content, so the embodiment loop runs out of the box; `@possess`
is how a builder wires the same edge onto any other target at runtime.

A **known boundary**, out of scope for this slice: possessing a character that is
itself actively piloted nests control, and the focused entity's `control_root`
relocates to wherever that inner character's own pilot writes `Focus`. The flat
case is what is built: staff drives an NPC or object not itself driving anything.
Define nested-possession policy with an actual nested-control gameplay consumer.

The engine/app split holds throughout: `Controls` and `Focus` are engine
primitives, the resolution path and the possession actions (`Relate`/`Unrelate`
over the `Controls` edge) are engine, and which entities are possessable, the
verbs, and any gameplay gate are app policy in the reference app.

### Staff multi-puppet

The proposed session holds several character attachments (the `p1`/`p2`/... slots), each a session→entity pointer. A command prefix (`p2 say hi`) selects the slot; that character's `Focus` resolves the active driven entity. The slots are session state; everything they point at is world state. Cross-shard slots would additionally require the unbuilt locator and routing contract.

## Feature triggers

Raw/character input and modal overlays need an actual editor, menu, or gameplay
client. Multi-puppet slots and gameplay possession need their corresponding game
consumer. Account ownership and character selection belong with the first
multi-character account. SSH and Telnet need a named terminal client; OpenID
Connect needs an identity-provider integration. None is a mandatory next step.

## Built features and conditional extensions

1. **Built.** Raw TCP line-mode transport, to make the loop interactive (feeds the command inbox; events out to the connection).
2. **WebSocket built; SSH proposed.** Both behind the same `Connection`
   abstraction. WebSocket also carries the structured JSON envelope, the
   snapshot/offers read pair, and canonical perform requests with typed named
   bindings. Complete groundings reach `dispatch_perform`, then route through the
   shared narrating performer.
3. **Account/session floor and password authentication built.** Account creation,
   login, self-service password changes, capability resolution, and `@play` are
   wired. Password-bearing commands are loopback-only until encrypted transport is
   available.
4. **Embodiment**, in sub-steps (the model is spelled out under "Sessions and
   control" above):
   - **Built.** The session attachment: `@play` records which actor a connection
     drives as **session state** on the floor; the audience resolver derives its
     conn->actor index from those attachments. Which actor `@play` chooses is app
     policy, injected by the `App`'s `choose_actor`, which receives the session's
     authenticated `AccountId` (or `None` for a guest), so account ownership can
     constrain selection (see
     [engine-and-app.md](engine-and-app.md)); the floor (`@quit`/`@who`/`@help`)
     stays engine.
   - **Built (the first embodiment slice).** The `Controls` and `Focus` relations
     in `musce_core`; the resolution path rerouted through `Focus`
     (`actor = focus_of(character).unwrap_or(character)`, read live); a seeded
     control edge plus `pilot`/`release` app verbs in `musce_ref`; and the
     `Focus` `Detach` cascade that clears a controller's cursor when its puppet
     despawns. This makes durable embodiment real end to end without the admin
     table. See "Establishing control" and "Resolving a command to an actor"
     above.
   - **Built.** Dynamic possession (`@possess`/`@unpossess`): staff establish and
     tear down a `Controls` edge at runtime through the admin frame. `@possess`
     wires the edge only; aiming `Focus` stays with the `pilot` verb. Nested
     possession of an already-piloted character is a known unhandled boundary (see
     "Establishing control" above). **Deferred:** the gameplay possess-gate and the
     `p1`/`p2` multi-puppet slots, which back or extend the attachment without
     touching the verb handlers.
5. Modal overlays: menus and editors, with input-mode switching.

### What the first slice actually built

- `musce_net`: a `Connection` trait splitting any transport into line-oriented
  read/write halves plus `Capabilities`; the raw TCP impl; the per-connection
  task and event router; and the wire vocabulary in `musce_proto`
  (`Command`/`Input`, `Outgoing` carrying a connection-bound `Delivery`,
  `EventKind`, `ConnectionId`). That crate is the wire boundary only: it holds no
  world identity and depends on nothing, because output has been resolved to a
  connection by the time it reaches this layer. The semantic, world-addressed
  authoring form (`Event`/`Audience`) lives in `musce_action` next to the resolver.
  Net is the producer of `Command`s and consumer of `Outgoing`; it holds only
  per-connection presentation state.
- Connection lifecycle rides the command channel as `Input::Connected` /
  `Line` / `Disconnected`, so the sim has one entry point for allocating, driving,
  and tearing down a session.
- Net routes a `Delivery`, which is already bound to a single connection.
  Resolving `Entity`/`Locus` to the connections that should see an event is
  **sim-side** (it needs world state and the connection-to-entity map), done by the
  action layer's audience resolver, which produces `Delivery`s; an unresolved
  audience therefore cannot reach net by construction, rather than being caught by a
  runtime guard. A locus audience selects bindings whose driven actor has that
  `enclosing_locus`, so containment beneath ordinary containers stays visible and
  a nested locus remains a perception boundary. The conn->actor map the resolver
  consumes is derived from the floor's session attachments, which own it.
- A single sim-side dispatcher (`musce_host`, `dispatch.rs`) is the one entry
  point the tick loop calls as it drains the inbox; it owns the input-stack
  routing above and takes `&mut World`. The `@`-namespace and connection lifecycle
  land on the session floor (`session.rs`); a bare command routes to the
  embodiment frame, which this slice realizes as the connection's session
  attachment plus the injected app's command table ([actions.md](actions.md)).
  Built `Controls`/`Focus` relations resolve that attachment to the driven actor
  behind the same entry point.

Durable embodiment added two `musce_core` pieces, both new instances of the
relation layer with cascade `Detach`: the `Controls` relation (the capability
wiring; source the controlled entity, target the controller) and the `Focus`
relation (the cursor; source the controller, target the focused entity).
