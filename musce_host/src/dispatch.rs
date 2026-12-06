//! The single entry point the tick loop calls for each incoming message in the inbox.
//! It owns input-stack routing: the `@`-namespace always goes to the account
//! floor; a bare command goes to the active in-app frame (the embodiment frame),
//! which this slice realizes as the connection's session attachment plus the
//! injected app's command table. Keeping this seam means the loop holds no
//! command knowledge: it drains the inbox and calls `handle`. See
//! `docs/architecture/mutations.md` and `docs/architecture/engine-and-app.md`.

use std::collections::{BTreeMap, HashSet, VecDeque};

use musce_action::{
    AffordanceRegistry, Caller, ColdOp, CommandTable, Dispatched, PerformOutcome, RegistryError,
    dispatch_command, dispatch_perform, run_systems,
};
use musce_core::{EntityId, World};
use musce_proto::{
    ClientMsg, ConnectionId, EventKind, Incoming, Input, Lookup, Outgoing, Perform, ServerMsg,
};

use crate::accounts::{AccountEffect, AccountOp, AccountOutcome, AccountResponse};
use crate::interaction::{classified_to_wire, partial_from_wire, performed_to_wire, refusal_text};
use crate::session::{CredentialLimits, Sessions, resolve_actor};
use crate::{App, InteractionCtx, TickCtx};

/// A host-level async op a command produced, routed by the sim loop to the task
/// that owns the resource it touches: a cold read/write to the cold task, or an
/// account op to the account task.
pub(crate) enum HostOp {
    Cold(ColdOp),
    Account(AccountOp),
}

/// A bare command waiting in its connection's queue: a typed line or a pointed
/// action.
enum Queued {
    Line(String),
    Perform(Perform),
}

pub struct Dispatch {
    /// The always-present account/session floor: `@`-commands, lifecycle, and the
    /// conn->actor attachments that back the embodiment frame. Also holds each
    /// connection's cached authorization (account, resolved caps, su), which the
    /// account task fills in on a successful login.
    floor: Sessions,
    /// The injected app: its command table drives bare commands and its
    /// `choose_actor` policy backs the floor's `@play`. The runtime holds no app
    /// content beyond this value.
    app: App,
    /// The app's canonical affordance vocabulary, activated once at boot and shared
    /// read-only by every command, click, and tick-system context.
    affordances: AffordanceRegistry,
    /// Each connection's bare commands not yet run, oldest first. Ordered by
    /// connection so the tick's start runs the queues in a fixed order.
    queues: BTreeMap<ConnectionId, VecDeque<Queued>>,
    /// The actors that performed an action this tick.
    acted: HashSet<EntityId>,
    /// The most commands one connection's queue holds.
    max_queued: usize,
}

impl Dispatch {
    #[cfg(test)]
    pub fn new(app: App, world: &World) -> Result<Self, RegistryError> {
        Self::with_limits(
            app,
            world,
            CredentialLimits {
                password_bytes: 1024,
            },
            16,
        )
    }

    pub fn with_limits(
        app: App,
        world: &World,
        credential_limits: CredentialLimits,
        max_queued: usize,
    ) -> Result<Self, RegistryError> {
        let affordances = (app.affordances)(world, &app.caps)?;
        Ok(Self {
            floor: Sessions::with_credential_limits(credential_limits),
            app,
            affordances,
            queues: BTreeMap::new(),
            acted: HashSet::new(),
            max_queued,
        })
    }

    /// Start a tick: every actor may perform again, and each connection's waiting
    /// commands run before the tick's new input.
    pub fn start_tick(
        &mut self,
        world: &mut World,
        emit: &mut impl FnMut(Outgoing),
    ) -> Vec<HostOp> {
        self.acted.clear();
        let ids: Vec<ConnectionId> = self.queues.keys().copied().collect();
        let mut ops = Vec::new();
        for id in ids {
            ops.extend(self.pump(id, world, emit));
        }
        ops
    }

    /// Route one incoming message, pushing output through `emit` and returning any
    /// host ops it raised: a cold-store request a verb queued, or an account op the
    /// floor raised. Lifecycle and the `@`-namespace land on the floor; a bare command
    /// acts through the connection's attached actor, or reports having none.
    pub fn handle(
        &mut self,
        incoming: Incoming,
        world: &mut World,
        emit: &mut impl FnMut(Outgoing),
    ) -> Vec<HostOp> {
        let id = incoming.connection;
        match incoming.input {
            Input::Connected { security, .. } => {
                self.floor.connect(id, security, emit);
                Vec::new()
            }
            Input::Disconnected => {
                self.floor.disconnect(id);
                self.queues.remove(&id);
                Vec::new()
            }
            Input::Client(ClientMsg::Line { line }) => {
                self.handle_line(id, line.trim(), world, emit)
            }
            Input::Client(ClientMsg::Lookup(lookup)) => {
                self.handle_lookup(id, lookup, world, emit);
                Vec::new()
            }
            Input::Client(ClientMsg::Credentials(request)) => {
                let mut ops = Vec::new();
                self.floor.credentials(id, request, &mut ops, emit);
                ops.into_iter().map(HostOp::Account).collect()
            }
            Input::Client(ClientMsg::Perform(perform)) => {
                self.handle_perform(id, perform, world, emit)
            }
        }
    }

    /// Apply an account-task outcome against session state: feed its line back, and
    /// bind the connection (a completed login) or refresh an account's cached caps
    /// wherever it is online (a completed grant/revoke), as the outcome directs.
    pub fn apply_account_outcome(
        &mut self,
        outcome: AccountOutcome,
        emit: &mut impl FnMut(Outgoing),
    ) {
        match outcome.response {
            AccountResponse::Event => emit(Outgoing::event(
                outcome.conn,
                EventKind::Feedback,
                outcome.line,
            )),
            AccountResponse::Credential(operation) => emit(Outgoing::server(
                outcome.conn,
                ServerMsg::Credentials(musce_proto::CredentialReply {
                    operation,
                    accepted: outcome.accepted,
                    message: outcome.line,
                }),
            )),
        }
        match outcome.effect {
            AccountEffect::Feedback => {}
            AccountEffect::ClearPending => self.floor.clear_pending(outcome.conn),
            AccountEffect::Authentication(authz) => {
                self.floor.clear_pending(outcome.conn);
                if let Some(authz) = authz {
                    self.floor.bind(outcome.conn, authz);
                }
            }
            AccountEffect::Refresh(authz) => self.floor.refresh(authz),
            AccountEffect::PasswordChanged(account) => {
                self.floor.clear_pending(outcome.conn);
                for ended in self.floor.end_sessions(account, Some(outcome.conn)) {
                    emit(Outgoing::event(
                        ended,
                        EventKind::Feedback,
                        "The password for this account changed. Log in again.",
                    ));
                }
            }
        }
    }

    /// Run the app's systems for one tick, in registration order. Each system
    /// mutates the world and emits semantic output into its own buffer; that
    /// output is then audience-resolved to connections through `emit`, exactly as
    /// `dispatch_command` does for a verb. Each nonempty buffer uses the sessions'
    /// current embodiment after that system returns.
    pub fn run_systems(&self, world: &mut World, ctx: &TickCtx, emit: &mut impl FnMut(Outgoing)) {
        run_systems(
            world,
            &self.affordances,
            &self.app.systems,
            |world| self.floor.audience_index(world),
            ctx.tick,
            ctx.now,
            &mut deliver(emit),
        );
    }

    /// Answer a lookup for the connection's actor. A pure read: it runs the
    /// app's projection seams and emits a structured `Reply`, never mutating the
    /// world, entering the verb/action path, or resolving an audience. A connection
    /// with no character yet has no actor to read from and is told to `@play`.
    fn handle_lookup(
        &self,
        id: ConnectionId,
        lookup: Lookup,
        world: &World,
        emit: &mut impl FnMut(Outgoing),
    ) {
        if !self.floor.is_live(id) {
            return;
        }
        let Some(character) = self.floor.character_of(id) else {
            emit(Outgoing::event(
                id,
                EventKind::Feedback,
                "You have no character. Use @play to enter the world.",
            ));
            return;
        };
        let actor = resolve_actor(world, character);
        let reply = match lookup {
            Lookup::Snapshot => ServerMsg::Snapshot((self.app.snapshot)(world, actor)),
            Lookup::Offers { clicked } => {
                let target = musce_core::EntityId(clicked.0);
                if !world.contains(target) {
                    emit(Outgoing::event(id, EventKind::Feedback, "No such thing."));
                    return;
                }
                let verdict = self.floor.verdict_of(id);
                let ctx = InteractionCtx::new(world, &self.affordances, actor, &verdict);
                let offers = (self.app.interactions.offers)(&ctx, target)
                    .into_iter()
                    .filter_map(|proposal| {
                        match self
                            .affordances
                            .classify_offer(world, &verdict, actor, proposal)
                        {
                            Ok(offer) => Some(classified_to_wire(&self.affordances, offer)),
                            Err(error) => {
                                tracing::error!(error = %error, "app proposed an invalid offer");
                                None
                            }
                        }
                    })
                    .collect();
                ServerMsg::Offers { offers, clicked }
            }
        };
        emit(Outgoing::server(id, reply));
    }

    /// Queue a pointed action behind the connection's other bare commands. A
    /// connection waiting on an authentication result acts through nothing else,
    /// exactly as a line does mid-auth (lookups are harmless and skip this; a
    /// perform mutates, so it holds).
    fn handle_perform(
        &mut self,
        id: ConnectionId,
        perform: Perform,
        world: &mut World,
        emit: &mut impl FnMut(Outgoing),
    ) -> Vec<HostOp> {
        if !self.floor.is_live(id) {
            return Vec::new();
        }
        if self.floor.is_pending(id) {
            emit(Outgoing::event(
                id,
                EventKind::Feedback,
                "Still authenticating; one moment.",
            ));
            return Vec::new();
        }
        self.enqueue(id, Queued::Perform(perform), world, emit)
    }

    /// Add a bare command to the end of the connection's queue, then run the queue.
    fn enqueue(
        &mut self,
        id: ConnectionId,
        command: Queued,
        world: &mut World,
        emit: &mut impl FnMut(Outgoing),
    ) -> Vec<HostOp> {
        let queue = self.queues.entry(id).or_default();
        if queue.len() >= self.max_queued {
            emit(Outgoing::event(
                id,
                EventKind::Feedback,
                "You have too many commands waiting, so that one was dropped.",
            ));
            return Vec::new();
        }
        queue.push_back(command);
        self.pump(id, world, emit)
    }

    /// Run the connection's queued commands in order. The run stops when the
    /// actor has already performed an action this tick, so each actor performs at
    /// most one action per tick. A refused command drops every command behind it:
    /// the commands after a failed step assume a world that did not happen, and the
    /// player replans by typing. A command resolves names when it runs, so it
    /// reads the world the commands before it left.
    fn pump(
        &mut self,
        id: ConnectionId,
        world: &mut World,
        emit: &mut impl FnMut(Outgoing),
    ) -> Vec<HostOp> {
        let mut ops = Vec::new();
        loop {
            if !self.floor.is_live(id) {
                self.queues.remove(&id);
                break;
            }
            if self.floor.is_pending(id) {
                break;
            }
            let actor = self
                .floor
                .character_of(id)
                .map(|character| resolve_actor(world, character));
            if actor.is_some_and(|actor| self.acted.contains(&actor)) {
                break;
            }
            let Some(command) = self.queues.get_mut(&id).and_then(VecDeque::pop_front) else {
                self.queues.remove(&id);
                break;
            };
            let dispatched = match command {
                Queued::Line(line) => dispatch_through_actor(
                    &self.floor,
                    &self.app.commands,
                    &self.affordances,
                    id,
                    &line,
                    world,
                    emit,
                ),
                Queued::Perform(perform) => self.run_perform(id, perform, world, emit),
            };
            ops.extend(dispatched.cold.into_iter().map(HostOp::Cold));
            if dispatched.performed
                && let Some(actor) = actor
            {
                self.acted.insert(actor);
            }
            if dispatched.refused {
                let dropped = self.queues.remove(&id).map_or(0, |queue| queue.len());
                if dropped > 0 {
                    let noun = if dropped == 1 { "command" } else { "commands" };
                    emit(Outgoing::event(
                        id,
                        EventKind::Feedback,
                        format!("Dropped {dropped} waiting {noun}."),
                    ));
                }
                break;
            }
        }
        ops
    }

    /// Perform an action for the connection's actor: decode and validate the
    /// app-defined input bindings, apply the app's exposure policy, then run the
    /// action through the shared canonical performer. A connection with no character is
    /// told to `@play`, exactly as a bare command is. The verdict is the
    /// connection's cached authorization, never the resolved body.
    fn run_perform(
        &mut self,
        id: ConnectionId,
        perform: Perform,
        world: &mut World,
        emit: &mut impl FnMut(Outgoing),
    ) -> Dispatched {
        let refused = Dispatched {
            refused: true,
            ..Dispatched::default()
        };
        let Some(character) = self.floor.character_of(id) else {
            emit(Outgoing::event(
                id,
                EventKind::Feedback,
                "You have no character. Use @play to enter the world.",
            ));
            return refused;
        };
        let partial = match partial_from_wire(perform) {
            Ok(partial) => partial,
            Err(error) => {
                tracing::warn!(%error, "client sent a malformed partial action");
                emit(Outgoing::event(
                    id,
                    EventKind::Feedback,
                    "That action is malformed.",
                ));
                return refused;
            }
        };
        let actor = resolve_actor(world, character);
        let action = match self.affordances.complete_action(world, actor, &partial) {
            Ok(action) => action,
            Err(error) => {
                tracing::warn!(%error, "client partial action did not match the affordance schema");
                emit(Outgoing::event(
                    id,
                    EventKind::Feedback,
                    "You can't do that.",
                ));
                return refused;
            }
        };
        let verdict = self.floor.verdict_of(id);
        let interaction = InteractionCtx::new(world, &self.affordances, actor, &verdict);
        if let Err(reason) = (self.app.interactions.validate)(&interaction, &action) {
            emit(Outgoing::event(id, EventKind::Feedback, reason));
            return refused;
        }
        let actors = self.floor.audience_index(world);
        let performed = dispatch_perform(
            world,
            &self.affordances,
            &actors,
            Caller::new(actor, id, &verdict),
            &action,
            &mut deliver(emit),
        );
        let committed = matches!(performed, Ok(PerformOutcome::Committed(_)));
        match performed {
            Ok(PerformOutcome::Committed(outcome)) => {
                emit(Outgoing::server(
                    id,
                    ServerMsg::Performed(performed_to_wire(&self.affordances, &action, &outcome)),
                ));
            }
            Ok(PerformOutcome::Refused(refusal)) => emit(Outgoing::event(
                id,
                EventKind::Feedback,
                refusal_text(refusal),
            )),
            Err(error) => {
                tracing::error!(error = %error, "canonical perform failed");
                emit(Outgoing::event(
                    id,
                    EventKind::Feedback,
                    "You can't do that.",
                ));
            }
        }
        Dispatched {
            cold: Vec::new(),
            performed: true,
            refused: !committed,
        }
    }

    fn handle_line(
        &mut self,
        id: ConnectionId,
        line: &str,
        world: &mut World,
        emit: &mut impl FnMut(Outgoing),
    ) -> Vec<HostOp> {
        if !self.floor.is_live(id) || line.is_empty() {
            return Vec::new();
        }

        // A connection waiting on an authentication result runs nothing else: one
        // in-flight auth per connection, so a line arriving mid-auth is rejected
        // rather than queued (it caps the argon2 work a connection can provoke).
        if self.floor.is_pending(id) {
            emit(Outgoing::event(
                id,
                EventKind::Feedback,
                "Still authenticating; one moment.",
            ));
            return Vec::new();
        }

        if let Some(rest) = line.strip_prefix('@') {
            // The floor owns the lifecycle and account verbs; any other @-verb is an
            // admin/builder command, dispatched against the app's admin table with
            // the same actor resolution the bare frame uses. Recognized account verbs
            // may raise account ops (an authenticate, a grant); those flow out here.
            let mut ops = Vec::new();
            if self
                .floor
                .account_command(id, rest, world, self.app.choose_actor, &mut ops, emit)
            {
                ops.into_iter().map(HostOp::Account).collect()
            } else {
                dispatch_through_actor(
                    &self.floor,
                    &self.app.admin,
                    &self.affordances,
                    id,
                    rest,
                    world,
                    emit,
                )
                .cold
                .into_iter()
                .map(HostOp::Cold)
                .collect()
            }
        } else {
            self.enqueue(id, Queued::Line(line.to_owned()), world, emit)
        }
    }
}

/// Resolve a connection's character to its live actor and run `line` against
/// `table`. The character is session state; the driven actor is derived live from
/// its `Focus` (so piloting redirects bare commands and admin verbs alike). A
/// connection with no character has nothing to act through, is told to `@play`,
/// and the command is refused.
fn dispatch_through_actor(
    floor: &Sessions,
    table: &CommandTable,
    affordances: &AffordanceRegistry,
    id: ConnectionId,
    line: &str,
    world: &mut World,
    emit: &mut impl FnMut(Outgoing),
) -> Dispatched {
    let Some(character) = floor.character_of(id) else {
        emit(Outgoing::event(
            id,
            EventKind::Feedback,
            "You have no character. Use @play to enter the world.",
        ));
        return Dispatched {
            refused: true,
            ..Dispatched::default()
        };
    };
    let actor = resolve_actor(world, character);
    // The verdict is the connection's cached authorization (account caps + su, quell
    // applied), never the resolved actor, so a possessed or `@play`-selected body
    // cannot borrow authority. Gates the app table and the admin table alike.
    let verdict = floor.verdict_of(id);
    let actors = floor.audience_index(world);
    dispatch_command(
        table,
        world,
        affordances,
        &actors,
        Caller::new(actor, id, &verdict),
        line,
        &mut deliver(emit),
    )
}

/// Hand the action layer's resolved events to the connection channel.
fn deliver(emit: &mut impl FnMut(Outgoing)) -> impl FnMut(musce_action::Delivery) + '_ {
    |delivery| emit(Outgoing::event(delivery.to, delivery.kind, delivery.text))
}

#[cfg(test)]
mod tests {
    mod authentication;
    mod queue;
    mod systems;

    use super::*;
    use crate::accounts::Authorization;
    use musce_action::schema::{
        Action, ActionResults, AffordanceId, AffordanceSchema, PartialAction, Resolution,
    };
    use musce_action::state::StateRegistry;
    use musce_action::{
        AffordanceRegistryBuilder, CapId, CapRegistry, CapSet, Ctx, Gate, HandlerOutcome,
        OfferProposal,
    };
    use musce_auth::AccountId;
    use musce_core::EntityBuilder;
    use musce_core::{Description, EntityId, Id, Locus};
    use musce_proto::{Capabilities, OfferStatus as WireOfferStatus, Output, Performed, WireId};
    use std::net::SocketAddr;
    use std::sync::Arc;

    musce_core::marker!(
        /// A local stand-in for an app's player kind: the engine has no `Player`
        /// concept, so the router test defines its own marker to pick an actor by.
        Avatar, "avatar"
    );

    fn test_world() -> World {
        let mut world = World::new();
        world.register_component::<Avatar>();
        world
    }

    /// An engine-only `App` so the router can be exercised without a real app. Its
    /// seed makes one described room with a player avatar in it, `choose_actor`
    /// selects that avatar, `look` echoes the room description, and the admin table
    /// holds a capability-gated `poke`.
    fn test_app() -> App {
        fn seed(world: &mut World) {
            let room = {
                let mut b = EntityBuilder::new();
                b.add(Locus);
                b.add(Description("a test chamber".into()));
                world.spawn(b).unwrap()
            };
            let avatar = {
                let mut b = EntityBuilder::new();
                b.add(Avatar);
                b.add(Description("a tester".into()));
                world.spawn(b).unwrap()
            };
            world.move_entity(avatar, room).unwrap();
        }

        fn choose_actor(world: &World, _account: Option<AccountId>) -> Option<EntityId> {
            world
                .query::<(&Id, &Avatar)>()
                .iter()
                .next()
                .map(|(id, _)| id.0)
        }

        fn look(ctx: &mut Ctx, _args: &str) {
            let text = ctx
                .world
                .enclosing_locus(ctx.actor())
                .and_then(|r| ctx.world.get::<Description>(r).map(|d| d.0.clone()))
                .unwrap_or_else(|| "nowhere".into());
            ctx.emit_self(EventKind::Narration, text);
        }

        fn poke(ctx: &mut Ctx, _args: &str) {
            ctx.emit_self(EventKind::Feedback, "poked");
        }

        fn affordances(
            world: &World,
            _caps: &CapRegistry,
        ) -> Result<AffordanceRegistry, RegistryError> {
            let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
            builder.register(
                AffordanceSchema::new(
                    AffordanceId::new("ping").expect("static affordance id"),
                    "Ping",
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                    Gate::Open,
                    Resolution::Deterministic,
                ),
                |_, _| HandlerOutcome::committed(ActionResults::empty()),
            )?;
            builder.register(
                AffordanceSchema::new(
                    AffordanceId::new("hidden").expect("static affordance id"),
                    "Hidden",
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                    Gate::Open,
                    Resolution::Deterministic,
                ),
                |_, _| HandlerOutcome::committed(ActionResults::empty()),
            )?;
            builder.build(world)
        }

        fn offers(_ctx: &InteractionCtx<'_>, _clicked: EntityId) -> Vec<OfferProposal> {
            vec![OfferProposal::new(
                PartialAction::new(
                    AffordanceId::new("ping").expect("static affordance id"),
                    Vec::new(),
                ),
                Vec::new(),
            )]
        }

        fn validate(_ctx: &InteractionCtx<'_>, action: &Action) -> Result<(), String> {
            (action.affordance().as_str() == "ping")
                .then_some(())
                .ok_or_else(|| "not exposed".into())
        }

        let mut commands = CommandTable::new();
        commands.register("look", Gate::Open, look);
        let mut caps = CapRegistry::new();
        let poke_cap = caps.register("poke");
        let mut admin = CommandTable::new();
        admin.register("poke", Gate::Cap(poke_cap), poke);
        App {
            commands,
            admin,
            seed,
            choose_actor,
            systems: vec![],
            register: |_| {},
            affordances,
            caps: Arc::new(caps),
            login_veto: |_| Ok(()),
            decode_cold: |_| Ok(String::new()),
            // Echo the resolved actor so a lookup test can assert `@play` resolution.
            snapshot: |_, actor| musce_proto::SnapshotData {
                root: WireId(0),
                actor: WireId(actor.0),
                entities: Vec::new(),
            },
            interactions: crate::InteractionPolicy { offers, validate },
        }
    }

    fn client_caps() -> Capabilities {
        Capabilities {
            color: false,
            line_mode_only: true,
            size: None,
        }
    }

    fn loopback() -> Option<SocketAddr> {
        Some("127.0.0.1:9000".parse().unwrap())
    }

    fn connect_from(
        d: &mut Dispatch,
        world: &mut World,
        id: ConnectionId,
        peer: Option<SocketAddr>,
    ) {
        d.handle(
            Incoming {
                connection: id,
                input: Input::Connected {
                    caps: client_caps(),
                    security: musce_proto::ConnectionSecurity::plaintext(
                        peer,
                        musce_proto::TransportKind::RawTcp,
                    ),
                },
            },
            world,
            &mut |_| {},
        );
    }

    fn connect(d: &mut Dispatch, world: &mut World, id: ConnectionId) {
        connect_from(d, world, id, loopback());
    }

    /// Drive one line and collect the connection-facing output.
    fn line(d: &mut Dispatch, world: &mut World, id: ConnectionId, s: &str) -> Vec<Outgoing> {
        let mut out = Vec::new();
        d.handle(
            Incoming {
                connection: id,
                input: Input::Client(ClientMsg::Line { line: s.into() }),
            },
            world,
            &mut |o| out.push(o),
        );
        out
    }

    /// Drive one lookup and collect the connection-facing output.
    fn lookup(d: &mut Dispatch, world: &mut World, id: ConnectionId, q: Lookup) -> Vec<Outgoing> {
        let mut out = Vec::new();
        d.handle(
            Incoming {
                connection: id,
                input: Input::Client(ClientMsg::Lookup(q)),
            },
            world,
            &mut |o| out.push(o),
        );
        out
    }

    /// Drive one `Perform` message and collect connection-facing output.
    fn perform(d: &mut Dispatch, world: &mut World, id: ConnectionId, p: Perform) -> Vec<Outgoing> {
        let mut out = Vec::new();
        d.handle(
            Incoming {
                connection: id,
                input: Input::Client(ClientMsg::Perform(p)),
            },
            world,
            &mut |o| out.push(o),
        );
        out
    }

    /// Drive one line and return the host ops it raised (dropping the output).
    fn ops(d: &mut Dispatch, world: &mut World, id: ConnectionId, s: &str) -> Vec<HostOp> {
        d.handle(
            Incoming {
                connection: id,
                input: Input::Client(ClientMsg::Line { line: s.into() }),
            },
            world,
            &mut |_| {},
        )
    }

    /// Bind a connection to a fresh superuser account, simulating a completed login
    /// (the account task normally hands this back as an `Authenticated` outcome).
    fn bind_su(d: &mut Dispatch, id: ConnectionId) {
        d.floor.bind(
            id,
            Authorization {
                account: AccountId::generate(),
                caps: CapSet::new(),
                su: true,
            },
        );
    }

    /// Bind a connection to a fresh plain account holding exactly `cap`.
    fn bind_capped(d: &mut Dispatch, id: ConnectionId, cap: CapId) {
        d.floor.bind(
            id,
            Authorization {
                account: AccountId::generate(),
                caps: [cap].into_iter().collect(),
                su: false,
            },
        );
    }

    fn conn_texts(out: &[Outgoing]) -> Vec<String> {
        out.iter()
            .filter_map(|o| match o {
                Outgoing {
                    output: Output::Server(ServerMsg::Event { text, .. }),
                    ..
                } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    /// The `@`-namespace still reaches the floor: connect then `@quit` closes.
    #[test]
    fn at_command_routes_to_floor() {
        let mut world = test_world();
        let mut d = Dispatch::new(test_app(), &world).unwrap();
        let id = ConnectionId(1);
        connect(&mut d, &mut world, id);

        let out = line(&mut d, &mut world, id, "@quit");
        assert!(
            out.iter()
                .any(|o| matches!(o, Outgoing { to: c, output: Output::Close } if *c == id))
        );
    }

    /// A bare command before `@play` reports having no character.
    #[test]
    fn bare_without_actor_reports_no_character() {
        let mut world = test_world();
        let mut d = Dispatch::new(test_app(), &world).unwrap();
        let id = ConnectionId(1);
        connect(&mut d, &mut world, id);

        let out = line(&mut d, &mut world, id, "look");
        assert!(matches!(
            out.as_slice(),
            [Outgoing {
                output: Output::Server(ServerMsg::Event {
                    kind: EventKind::Feedback,
                    ..
                }),
                ..
            }]
        ));
    }

    /// End to end through the router: `@play` then a bare command acts through the
    /// injected app's table against its seeded world.
    #[test]
    fn play_then_bare_command_acts_through_the_game() {
        let app = test_app();
        let mut world = test_world();
        (app.seed)(&mut world);
        let mut d = Dispatch::new(app, &world).unwrap();
        let id = ConnectionId(1);
        connect(&mut d, &mut world, id);

        line(&mut d, &mut world, id, "@play");
        let out = line(&mut d, &mut world, id, "look");
        assert!(
            conn_texts(&out)
                .iter()
                .any(|t| t.contains("a test chamber"))
        );
    }

    /// A lookup before `@play` has no actor to read from: no reply, and the
    /// same `@play` hint a bare command gets.
    #[test]
    fn a_lookup_without_a_character_is_refused_with_a_play_hint() {
        let mut world = test_world();
        let mut d = Dispatch::new(test_app(), &world).unwrap();
        let id = ConnectionId(1);
        connect(&mut d, &mut world, id);

        let out = lookup(&mut d, &mut world, id, Lookup::Snapshot);
        assert!(
            out.iter().all(|o| !matches!(
                o,
                Outgoing {
                    output: Output::Server(ServerMsg::Snapshot(_)),
                    ..
                }
            )),
            "no reply without a character"
        );
        assert!(conn_texts(&out).iter().any(|t| t.contains("@play")));
    }

    /// A snapshot lookup after `@play` replies for the resolved actor: the router
    /// resolved the connection's character to its avatar and handed it to the app's
    /// snapshot seam.
    #[test]
    fn a_snapshot_lookup_replies_for_the_played_actor() {
        let app = test_app();
        let mut world = test_world();
        (app.seed)(&mut world);
        let mut d = Dispatch::new(app, &world).unwrap();
        let id = ConnectionId(1);
        connect(&mut d, &mut world, id);
        line(&mut d, &mut world, id, "@play");

        let out = lookup(&mut d, &mut world, id, Lookup::Snapshot);
        let avatar = world
            .query::<(&Id, &Avatar)>()
            .iter()
            .next()
            .map(|(id, _)| id.0)
            .unwrap();
        let reply = out
            .iter()
            .find_map(|o| match o {
                Outgoing {
                    output: Output::Server(ServerMsg::Snapshot(data)),
                    ..
                } => Some(data),
                _ => None,
            })
            .expect("a snapshot reply");
        assert_eq!(reply.actor, WireId(avatar.0));
    }

    /// An offers lookup echoes the clicked id (host-set, so the client can match the
    /// reply to its lookup) and carries the app policy's offers.
    #[test]
    fn an_offers_lookup_echoes_the_clicked_id_and_carries_the_offers() {
        let app = test_app();
        let mut world = test_world();
        (app.seed)(&mut world);
        let mut d = Dispatch::new(app, &world).unwrap();
        let id = ConnectionId(1);
        connect(&mut d, &mut world, id);
        line(&mut d, &mut world, id, "@play");
        let clicked_id = world
            .query::<(&Id, &Avatar)>()
            .iter()
            .next()
            .map(|(id, _)| WireId(id.0.0))
            .unwrap();

        let out = lookup(
            &mut d,
            &mut world,
            id,
            Lookup::Offers {
                clicked: clicked_id,
            },
        );
        let (clicked, offers) = out
            .iter()
            .find_map(|o| match o {
                Outgoing {
                    output: Output::Server(ServerMsg::Offers { clicked, offers }),
                    ..
                } => Some((*clicked, offers)),
                _ => None,
            })
            .expect("an offers reply");
        assert_eq!(clicked, clicked_id);
        assert_eq!(offers.len(), 1);
        assert_eq!(offers[0].affordance, "ping");
        assert!(matches!(offers[0].status, WireOfferStatus::Available));
    }

    /// A `Perform` message before `@play` has no actor to act through: the same `@play`
    /// hint a bare command gets, and nothing routed to the seam.
    #[test]
    fn a_perform_without_a_character_is_refused_with_a_play_hint() {
        let mut world = test_world();
        let mut d = Dispatch::new(test_app(), &world).unwrap();
        let id = ConnectionId(1);
        connect(&mut d, &mut world, id);

        let out = perform(
            &mut d,
            &mut world,
            id,
            Perform {
                affordance: "ping".into(),
                inputs: Vec::new(),
            },
        );
        assert!(conn_texts(&out).iter().any(|t| t.contains("@play")));
    }

    /// A `Perform` message after `@play` is validated by the app policy, run by
    /// the canonical performer, and acknowledged with typed results.
    #[test]
    fn a_perform_executes_through_the_canonical_registry() {
        let app = test_app();
        let mut world = test_world();
        (app.seed)(&mut world);
        let mut d = Dispatch::new(app, &world).unwrap();
        let id = ConnectionId(1);
        connect(&mut d, &mut world, id);
        line(&mut d, &mut world, id, "@play");

        let out = perform(
            &mut d,
            &mut world,
            id,
            Perform {
                affordance: "ping".into(),
                inputs: Vec::new(),
            },
        );
        assert!(
            matches!(
                out.as_slice(),
                [Outgoing { output: Output::Server(ServerMsg::Performed(Performed { affordance, results })), .. }]
                    if affordance == "ping" && results.is_empty()
            ),
            "got: {out:?}"
        );
    }

    #[test]
    fn a_registered_but_unexposed_affordance_is_refused_by_app_policy() {
        let app = test_app();
        let mut world = test_world();
        (app.seed)(&mut world);
        let mut dispatch = Dispatch::new(app, &world).unwrap();
        let id = ConnectionId(1);
        connect(&mut dispatch, &mut world, id);
        line(&mut dispatch, &mut world, id, "@play");

        let out = perform(
            &mut dispatch,
            &mut world,
            id,
            Perform {
                affordance: "hidden".into(),
                inputs: Vec::new(),
            },
        );
        assert!(conn_texts(&out).iter().any(|text| text == "not exposed"));
        assert!(out.iter().all(|outgoing| !matches!(
            outgoing,
            Outgoing {
                output: Output::Server(ServerMsg::Performed(_)),
                ..
            }
        )));
    }

    /// `App.systems` is a `Vec`, so the pipeline runs every registered system in
    /// one tick. Two distinct systems each leave a mark; both present proves both ran.
    #[test]
    fn run_systems_runs_every_registered_system() {
        use musce_action::SystemCtx;
        use std::time::SystemTime;

        musce_core::marker!(MarkA, "mark_a");
        musce_core::marker!(MarkB, "mark_b");

        fn add_a(ctx: &mut SystemCtx) {
            let mut b = EntityBuilder::new();
            b.add(MarkA);
            ctx.world.spawn(b).unwrap();
        }
        fn add_b(ctx: &mut SystemCtx) {
            let mut b = EntityBuilder::new();
            b.add(MarkB);
            ctx.world.spawn(b).unwrap();
        }

        let app = App {
            commands: CommandTable::new(),
            admin: CommandTable::new(),
            seed: |_| {},
            choose_actor: |_, _| None,
            systems: vec![add_a, add_b],
            register: |_| {},
            affordances: |world, _| AffordanceRegistry::empty(world),
            caps: Arc::new(CapRegistry::new()),
            login_veto: |_| Ok(()),
            decode_cold: |_| Ok(String::new()),
            snapshot: |_, _| musce_proto::SnapshotData {
                root: WireId(0),
                actor: WireId(0),
                entities: Vec::new(),
            },
            interactions: crate::InteractionPolicy::none(),
        };
        let mut world = World::new();
        world.register_component::<MarkA>();
        world.register_component::<MarkB>();
        let dispatch = Dispatch::new(app, &world).unwrap();
        let ctx = TickCtx {
            tick: 1,
            now: SystemTime::UNIX_EPOCH,
        };

        dispatch.run_systems(&mut world, &ctx, &mut |_| {});

        assert_eq!(world.query::<&MarkA>().iter().count(), 1);
        assert_eq!(world.query::<&MarkB>().iter().count(), 1);
    }
}
