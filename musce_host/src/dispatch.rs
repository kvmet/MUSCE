//! The single entry point the tick loop calls for each incoming message in the inbox.
//! It owns input-stack routing: the `@`-namespace always goes to the account
//! floor; a bare command goes to the active in-app frame (the embodiment frame),
//! which this slice realizes as the connection's session attachment plus the
//! injected app's command table. Keeping this seam means the loop holds no
//! command knowledge: it drains the inbox and calls `handle`. See
//! `docs/architecture/mutations.md` and `docs/architecture/engine-and-app.md`.

use std::collections::{BTreeMap, HashMap, VecDeque};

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
use crate::session::{CredentialLimits, Sessions};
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
    acted: &'a HashMap<EntityId, ConnectionId>,
}

impl SessionView for TickSessions<'_> {
    fn acted(&self, actor: EntityId) -> bool {
        self.acted.contains_key(&actor)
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

enum Command<'a> {
    Bare(&'a str),
    Admin(&'a str),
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
    queues: BTreeMap<ConnectionId, VecDeque<Queued>>,
    /// The connection that spent each actor's turn, used to rotate shared turns.
    acted: HashMap<EntityId, ConnectionId>,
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
            acted: HashMap::new(),
            max_queued,
            observations: musce_action::ObservationQueue::new(observation_capacity),
        })
    }

    pub fn check_output(&self) -> Result<(), &'static str> {
        self.observations.check()
    }

    /// Rotate only the slots of connections driving the same actor.
    fn waiting_order(&self, world: &World) -> Vec<ConnectionId> {
        let mut ids: Vec<_> = self.queues.keys().copied().collect();
        if ids.len() < 2 || self.acted.is_empty() {
            return ids;
        }
        let mut drivers = HashMap::<EntityId, Vec<_>>::new();
        for (slot, &id) in ids.iter().enumerate() {
            if let Some(actor) = self.floor.actor_of(world, id)
                && self.acted.contains_key(&actor)
            {
                drivers.entry(actor).or_default().push((slot, id));
            }
        }
        for (actor, group) in drivers {
            let last = self.acted[&actor];
            let split = group.partition_point(|&(_, id)| id <= last);
            let order = group[split..].iter().chain(&group[..split]);
            for (&(slot, _), &(_, id)) in group.iter().zip(order) {
                ids[slot] = id;
            }
        }
        ids
    }

    pub fn start_tick(
        &mut self,
        world: &mut World,
        emit: &mut impl FnMut(Outgoing),
    ) -> Vec<HostOp> {
        self.observations.advance();
        self.queues.retain(|_, queue| !queue.is_empty());
        let ids = self.waiting_order(world);
        self.acted.clear();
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
        // Account changes still apply to peers after the requester leaves.
        if !self.floor.is_live(outcome.conn) {
            return;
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

    /// Pending credentials leave read access with the current attachment.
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
        let Some(actor) = self.floor.actor_of(world, id) else {
            emit(Outgoing::event(
                id,
                EventKind::Feedback,
                "You have no character. Use @play to enter the world.",
            ));
            return;
        };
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

    /// An earlier command can change the next command's actor or invalidate its targets.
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
            if let Some(actor) = self.floor.actor_of(world, id)
                && self.acted.contains_key(&actor)
            {
                break;
            }
            let Some(command) = self.queues.get_mut(&id).and_then(VecDeque::pop_front) else {
                self.queues.remove(&id);
                break;
            };
            let command = match command {
                Queued::Line(ref line) => Command::Bare(line),
                Queued::Perform(perform) => Command::Perform(perform),
            };
            let dispatched = self.dispatch_through_actor(id, command, world, emit);
            ops.extend(HostOp::cold(id, dispatched.cold));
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

    fn dispatch_through_actor(
        &mut self,
        id: ConnectionId,
        command: Command<'_>,
        world: &mut World,
        emit: &mut impl FnMut(Outgoing),
    ) -> Dispatched {
        let Some(actor) = self.floor.actor_of(world, id) else {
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
        let mut run_line = |table: &CommandTable, line: &str| {
            let verdict = self.floor.verdict_of(id);
            dispatch_command(
                table,
                world,
                &self.affordances,
                &self.floor.audience_index(world),
                Caller::new(actor, id, &verdict).with_settings(self.floor.settings(id)),
                line,
                musce_action::Output::new(&mut self.observations, &mut deliver(&self.floor, emit)),
            )
        };
        let result = match command {
            Command::Bare(line) => run_line(&self.app.commands, line),
            Command::Admin(line) => run_line(&self.app.admin, line),
            Command::Perform(perform) => self.run_perform(id, actor, perform, world, emit),
        };
        // The handler may have changed focus or destroyed the original actor.
        if result.performed {
            self.acted.insert(actor, id);
        }
        result
    }

    fn run_perform(
        &mut self,
        id: ConnectionId,
        actor: EntityId,
        perform: Perform,
        world: &mut World,
        emit: &mut impl FnMut(Outgoing),
    ) -> Dispatched {
        let refused = Dispatched {
            refused: true,
            ..Dispatched::default()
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
                if !self.floor.is_live(id) {
                    self.queues.remove(&id);
                }
                ops.into_iter().map(HostOp::Account).collect()
            } else {
                let result = self.dispatch_through_actor(id, Command::Admin(rest), world, emit);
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
                    let result = self.dispatch_through_actor(id, Command::Bare(line), world, emit);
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

/// Hand the action layer's resolved events to the connection channel.
fn deliver<'a>(
    floor: &'a Sessions,
    emit: &'a mut impl FnMut(Outgoing),
) -> impl FnMut(musce_action::Delivery) + 'a {
    move |delivery| {
        let to = delivery.to;
        let Some(caps) = floor.presentation(to) else {
            return;
        };
        let (text, node) = match delivery.body {
            musce_action::Body::Text(text) => (text, None),
            musce_action::Body::View(view) => {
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
