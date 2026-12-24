//! The single entry point the tick loop calls for each incoming message in the inbox.
//! It owns input-stack routing: the `@`-namespace always goes to the account
//! floor; a bare command goes to the active in-app frame (the embodiment frame),
//! which this slice realizes as the connection's session attachment plus the
//! injected app's command table. Keeping this seam means the loop holds no
//! command knowledge: it drains the inbox and calls `handle`. See
//! `docs/architecture/mutations.md` and `docs/architecture/engine-and-app.md`.

use std::collections::{BTreeMap, HashSet, VecDeque};

use musce_action::{
    AffordanceRegistry, Caller, ColdOp, CommandTable, Dispatched, PerformOutcome, QueueInput,
    RegistryError, SessionView, Verdict, dispatch_command, dispatch_perform, run_systems,
};
use musce_core::{EntityId, World};
use musce_proto::{
    ClientMsg, ConnectionId, EventKind, Incoming, Input, Lookup, Outgoing, Perform, ServerMsg,
};

use crate::accounts::{AccountEffect, AccountOp, AccountOutcome, AccountResponse};
use crate::interaction::{classified_to_wire, partial_from_wire, performed_to_wire, refusal_text};
use crate::session::{CredentialLimits, Sessions, resolve_actor};
use crate::{App, InteractionCtx, TickCtx};

/// Keep each command's cold requests together so the host can admit all or none.
pub(crate) enum HostOp {
    Cold(ConnectionId, Vec<ColdOp>),
    Account(AccountOp),
}

impl HostOp {
    fn cold(conn: ConnectionId, requests: Vec<ColdOp>) -> Option<Self> {
        (!requests.is_empty()).then_some(Self::Cold(conn, requests))
    }
}

/// The session floor as the tick's systems read it.
struct TickSessions<'a> {
    floor: &'a Sessions,
    acted: &'a HashSet<EntityId>,
}

impl SessionView for TickSessions<'_> {
    fn acted(&self, actor: EntityId) -> bool {
        self.acted.contains(&actor)
    }

    fn verdict_of(&self, conn: ConnectionId) -> Option<Verdict> {
        self.floor
            .is_live(conn)
            .then(|| self.floor.verdict_of(conn))
    }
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
    observations: musce_action::ObservationQueue,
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
            crate::RuntimeLimits::default().observation_capacity,
        )
    }

    pub fn with_limits(
        app: App,
        world: &World,
        credential_limits: CredentialLimits,
        max_queued: usize,
        observation_capacity: usize,
    ) -> Result<Self, RegistryError> {
        let affordances = (app.affordances)(world, &app.caps)?;
        Ok(Self {
            floor: Sessions::new(credential_limits, app.settings.clone()),
            app,
            affordances,
            queues: BTreeMap::new(),
            acted: HashSet::new(),
            max_queued,
            observations: musce_action::ObservationQueue::new(observation_capacity),
        })
    }

    pub fn check_output(&self) -> Result<(), &'static str> {
        self.observations.check()
    }

    /// Start a tick: every actor may perform again, and each connection's waiting
    /// commands run before the tick's new input.
    pub fn start_tick(
        &mut self,
        world: &mut World,
        emit: &mut impl FnMut(Outgoing),
    ) -> Vec<HostOp> {
        self.observations.advance();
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
            Input::Connected { security, caps } => {
                self.floor.connect(id, security, caps, emit);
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
        mut outcome: AccountOutcome,
        emit: &mut impl FnMut(Outgoing),
    ) {
        match outcome.effect {
            AccountEffect::Preference(account, change) => {
                if outcome.accepted {
                    self.floor.refresh_preference(account, &change);
                }
                if !self.floor.belongs_to(outcome.conn, account) {
                    return;
                }
            }
            AccountEffect::Authentication(Some(login)) => {
                self.floor.bind(outcome.conn, login.authz);
                self.floor
                    .load_preferences(outcome.conn, login.preferences, &mut outcome.line);
            }
            AccountEffect::Authentication(None) | AccountEffect::ClearPending => {
                self.floor.clear_pending(outcome.conn)
            }
            AccountEffect::Feedback => {}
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
    }

    /// Run the app's systems for one tick, in registration order. Each system
    /// mutates the world and emits semantic output into its own buffer; that
    /// output is then audience-resolved to connections through `emit`, exactly as
    /// `dispatch_command` does for a verb. Each nonempty buffer uses the sessions'
    /// current embodiment after that system returns.
    pub fn run_systems(
        &mut self,
        world: &mut World,
        ctx: &TickCtx,
        emit: &mut impl FnMut(Outgoing),
    ) {
        run_systems(
            world,
            &self.affordances,
            &self.app.systems,
            |world| self.floor.audience_index(world),
            &TickSessions {
                floor: &self.floor,
                acted: &self.acted,
            },
            ctx.tick,
            ctx.now,
            musce_action::Output::new(&mut self.observations, &mut deliver(&self.floor, emit)),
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
                let verdict = self.floor.verdict_of(id);
                let ctx = InteractionCtx::new(world, &self.affordances, actor, &verdict);
                let policy = &self.app.interactions;
                let offers = policy
                    .classified_offers(&ctx, target)
                    .into_iter()
                    .map(|offer| classified_to_wire(&ctx, policy, offer))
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
        self.enqueue(id, std::iter::once(Queued::Perform(perform)), world, emit)
    }

    /// Admit the entire line before running its first step, so a refusal
    /// also drops the rest of that line.
    fn enqueue(
        &mut self,
        id: ConnectionId,
        commands: impl ExactSizeIterator<Item = Queued>,
        world: &mut World,
        emit: &mut impl FnMut(Outgoing),
    ) -> Vec<HostOp> {
        let queue = self.queues.entry(id).or_default();
        if commands.len() > self.max_queued - queue.len() {
            emit(Outgoing::event(
                id,
                EventKind::Feedback,
                if commands.len() == 1 {
                    "You have too many commands waiting, so that one was dropped."
                } else {
                    "That would queue too many commands. No steps were added."
                },
            ));
            return Vec::new();
        }
        queue.extend(commands);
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
                    &mut self.observations,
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
            ops.extend(HostOp::cold(id, dispatched.cold));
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
        let verdict = self.floor.verdict_of(id);
        let interaction = InteractionCtx::new(world, &self.affordances, actor, &verdict);
        let policy = &self.app.interactions;
        // Binding diagnostics must not distinguish unseen IDs from missing ones.
        if !policy.visible_bindings(&interaction, &partial) {
            emit(Outgoing::event(
                id,
                EventKind::Feedback,
                "You can't do that.",
            ));
            return refused;
        }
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
        if let Err(reason) = (policy.validate)(&interaction, &action) {
            emit(Outgoing::event(id, EventKind::Feedback, reason));
            return refused;
        }
        let actors = self.floor.audience_index(world);
        let performed = dispatch_perform(
            world,
            &self.affordances,
            &actors,
            Caller::new(actor, id, &verdict).with_settings(self.floor.settings(id)),
            &action,
            musce_action::Output::new(&mut self.observations, &mut deliver(&self.floor, emit)),
        );
        let committed = matches!(performed, Ok(PerformOutcome::Committed(_)));
        match performed {
            Ok(PerformOutcome::Committed(outcome)) => {
                let after = InteractionCtx::new(world, &self.affordances, actor, &verdict);
                let reply = performed_to_wire(&after, policy, &action, &outcome);
                emit(Outgoing::server(id, ServerMsg::Performed(reply)));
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
                let result = dispatch_through_actor(
                    &mut self.observations,
                    &self.floor,
                    &self.app.admin,
                    &self.affordances,
                    id,
                    rest,
                    world,
                    emit,
                );
                HostOp::cold(id, result.cold).into_iter().collect()
            }
        } else {
            match self.app.commands.prepare(line) {
                Ok(QueueInput::Single) => self.enqueue(
                    id,
                    std::iter::once(Queued::Line(line.to_owned())),
                    world,
                    emit,
                ),
                Ok(QueueInput::Sequence(lines)) => {
                    self.enqueue(id, lines.into_iter().map(Queued::Line), world, emit)
                }
                Ok(QueueInput::Cancel) => {
                    let result = dispatch_through_actor(
                        &mut self.observations,
                        &self.floor,
                        &self.app.commands,
                        &self.affordances,
                        id,
                        line,
                        world,
                        emit,
                    );
                    if !result.refused {
                        self.queues.remove(&id);
                    }
                    HostOp::cold(id, result.cold).into_iter().collect()
                }
                Err(reason) => {
                    emit(Outgoing::event(id, EventKind::Feedback, reason));
                    Vec::new()
                }
            }
        }
    }
}

/// Resolve a connection's character to its live actor and run `line` against
/// `table`. The character is session state; the driven actor is derived live from
/// its `Focus` (so piloting redirects bare commands and admin verbs alike). A
/// connection with no character has nothing to act through, is told to `@play`,
/// and the command is refused.
#[allow(clippy::too_many_arguments)]
fn dispatch_through_actor(
    observations: &mut musce_action::ObservationQueue,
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
        Caller::new(actor, id, &verdict).with_settings(floor.settings(id)),
        line,
        musce_action::Output::new(observations, &mut deliver(floor, emit)),
    )
}

/// Hand the action layer's resolved events to the connection channel.
fn deliver<'a>(
    floor: &'a Sessions,
    emit: &'a mut impl FnMut(Outgoing),
) -> impl FnMut(musce_action::Delivery) + 'a {
    move |delivery| {
        let to = delivery.to;
        let (text, node) = match delivery.body {
            musce_action::Body::Text(text) => (text, None),
            musce_action::Body::View(view) => {
                let Some(caps) = floor.presentation(to) else {
                    return;
                };
                let tree = view.render(floor.settings(to));
                match tree.text() {
                    Ok(text) => (text, caps.structured_output.then_some(tree)),
                    Err(reason) => {
                        tracing::error!(?to, ?reason, "presentation limit exceeded");
                        return emit(Outgoing::event(
                            to,
                            EventKind::Feedback,
                            "This message was too large to display.",
                        ));
                    }
                }
            }
        };
        emit(Outgoing::server(
            to,
            ServerMsg::Event {
                kind: delivery.kind,
                text,
                node,
            },
        ));
    }
}

#[cfg(test)]
mod tests;
