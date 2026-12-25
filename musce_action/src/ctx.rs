//! The command context and its emit API: the engine surface an app's
//! verbs program against. `Ctx` carries the world a verb mutates, the actor
//! it acts through, the connection that issued the command, and the output buffer
//! it emits into. The emit methods address output semantically (first-person to
//! the actor, third-person to the locus with the actor or a set of parties
//! excluded, or directed to a specific entity); the dispatcher resolves those
//! audiences to connections
//! afterward. See
//! `docs/architecture/mutations.md`.

use std::time::SystemTime;

use musce_core::{EntityId, Fact, World};
use musce_proto::{ConnectionId, EventKind};

use crate::output::Observation;
use crate::{EventBatch, Output};

use crate::audience::StagedEvent;
use crate::bindings::Actors;
use crate::caps::{CapId, Verdict};
use crate::event::Event;
use crate::perform::{AffordanceRegistry, PerformError, PerformOutcome};
use crate::schema::Action;
use crate::sessions::{NoSessions, SessionView};

static DEFAULT_SETTINGS: crate::Settings = crate::Settings::EMPTY;

/// Authority and settings belong to the issuing connection even when it pilots another body.
#[derive(Clone, Copy)]
pub struct Caller<'a> {
    actor: EntityId,
    conn: ConnectionId,
    verdict: &'a Verdict,
    settings: &'a crate::Settings,
}

impl<'a> Caller<'a> {
    pub fn new(actor: EntityId, conn: ConnectionId, verdict: &'a Verdict) -> Self {
        Self {
            actor,
            conn,
            verdict,
            settings: &DEFAULT_SETTINGS,
        }
    }

    pub fn with_settings(mut self, settings: &'a crate::Settings) -> Self {
        self.settings = settings;
        self
    }

    pub fn actor(&self) -> EntityId {
        self.actor
    }

    pub fn conn(&self) -> ConnectionId {
        self.conn
    }

    pub fn verdict(&self) -> &'a Verdict {
        self.verdict
    }
}

/// A verb's request to the cold content store ([`musce_persistence::KvStore`]),
/// recorded during a command and carried out afterward, off the sim thread. A verb
/// cannot touch the store directly (the sim holds none, and the store is async), so
/// it records the operation here exactly as it records perception output in `out`; the
/// runtime drains these and hands them to the cold task. A `Read` result is decoded
/// by the app and delivered straight to `conn`; a `Write` overwrites the key's
/// bytes and acks `conn`. See `docs/architecture/persistence.md`.
pub enum ColdOp {
    /// Fetch `key`; deliver its decoded value to `conn` rendered as `kind` (or a
    /// "nothing there" line if the key is absent).
    Read {
        key: String,
        conn: ConnectionId,
        kind: EventKind,
    },
    /// Store `bytes` under `key`, overwriting; ack `conn` on completion.
    Write {
        key: String,
        bytes: Vec<u8>,
        conn: ConnectionId,
    },
}

/// How one command ended, for the host's command queue.
#[derive(Default)]
pub struct Dispatched {
    /// Cold-store requests the verb recorded, for the host to route.
    pub cold: Vec<ColdOp>,
    /// The verb performed an action, which spends the actor's action for the tick.
    pub performed: bool,
    /// The command was refused: by the dispatcher, by [`Ctx::refuse`], or by a
    /// perform that did not commit.
    pub refused: bool,
}

/// The per-command context handed to a verb: the world it mutates, the actor
/// it acts through, the connection that issued it, and the output buffer it emits
/// into. The actor is explicit so verbs are callable directly in tests and,
/// later, by AI and sequences. It also carries the caller's account-scoped verdict
/// read-only: the command table checks it before invoking a verb, and an inline
/// rule can ask the same authority without deriving it from the actor body.
///
/// The principal fields are read-only to verbs:
///
/// ```compile_fail
/// use musce_action::Ctx;
/// use musce_core::EntityId;
///
/// fn redirect(ctx: &mut Ctx<'_>) {
///     ctx.actor = EntityId(99);
/// }
/// ```
pub struct Ctx<'a> {
    pub world: &'a mut World,
    affordances: &'a AffordanceRegistry,
    caller: Caller<'a>,
    out: &'a mut EventBatch,
    /// Cold-store requests the verb recorded. Owned (not a borrowed sink like
    /// `out`) because a cold op is self-contained and needs no world/actor
    /// resolution: the dispatcher moves this vec out after the verb and routes it
    /// to the cold task.
    cold: Vec<ColdOp>,
    performed: bool,
    refused: bool,
}

impl<'a> Ctx<'a> {
    pub fn new(
        world: &'a mut World,
        affordances: &'a AffordanceRegistry,
        caller: Caller<'a>,
        out: &'a mut EventBatch,
    ) -> Self {
        Ctx {
            world,
            affordances,
            caller,
            out,
            cold: Vec::new(),
            performed: false,
            refused: false,
        }
    }

    /// The body this command acts through.
    pub fn actor(&self) -> EntityId {
        self.caller.actor()
    }

    /// The connection that issued this command.
    pub fn conn(&self) -> ConnectionId {
        self.caller.conn()
    }

    /// The account-scoped authorization this verb runs under. Its lifetime is
    /// independent of the `Ctx` borrow, so a verb may retain it while yielding
    /// the world/output pair to a shared performer.
    pub fn verdict(&self) -> &'a Verdict {
        self.caller.verdict()
    }

    pub fn affordances(&self) -> &'a AffordanceRegistry {
        self.affordances
    }

    pub fn settings(&self) -> &'a crate::Settings {
        self.caller.settings
    }

    /// Whether this caller may exercise `cap`. This names the authorization result,
    /// not literal membership: superuser authority also permits the capability.
    pub fn permits(&self, cap: CapId) -> bool {
        self.caller.verdict().permits(cap)
    }

    /// Whether superuser authority is in force for this command.
    pub fn is_su(&self) -> bool {
        self.caller.verdict().is_su()
    }

    /// The world and the raw output buffer together. The seam a shared app routine
    /// emits through when it has no `Ctx` in common with its other callers: the
    /// narrating perform runs from a verb (a `Ctx`), a click (a `Ctx`), and
    /// a tick system's driver closure (neither), so it takes these two borrows
    /// explicitly and each caller yields them from whatever context it holds. Split
    /// out as a pair because the routine mutates the world and emits at once, which a
    /// single `&mut self` accessor to either field alone could not satisfy.
    pub fn world_and_out(&mut self) -> (&mut World, &mut EventBatch) {
        (self.world, self.out)
    }

    /// Run a canonical action through the shared performer under this command's
    /// account authority. The action cannot substitute a different actor body.
    /// Any call spends the actor's action for the tick, and a perform that does
    /// not commit refuses the command.
    pub fn perform(&mut self, action: &Action) -> Result<PerformOutcome, PerformError> {
        self.performed = true;
        let result = if action.actor() != self.actor() {
            Err(PerformError::ActorMismatch {
                caller: self.actor(),
                action: action.actor(),
            })
        } else {
            let verdict = self.caller.verdict();
            self.affordances
                .perform(self.world, self.out, verdict, action)
        };
        if !matches!(result, Ok(PerformOutcome::Committed(_))) {
            self.refused = true;
        }
        result
    }

    /// Feedback that refuses the command: the host drops the commands queued
    /// behind it, so a burst stops where the player's plan went wrong.
    pub fn refuse(&mut self, text: impl Into<String>) {
        self.refused = true;
        self.feedback(text);
    }

    /// First-person output, straight to the acting connection.
    pub fn emit_self(&mut self, kind: EventKind, text: impl Into<String>) {
        self.out.push(StagedEvent::new(Event::to_connection(
            self.conn(),
            kind,
            text,
        )));
    }

    pub fn present_self(&mut self, kind: EventKind, view: impl crate::Present) {
        self.out.push(StagedEvent::new(Event::present(
            crate::Audience::Connection(self.conn()),
            kind,
            view,
        )));
    }

    /// Plain feedback to the acting connection. The dispatcher uses this for
    /// parse-level replies (unknown verb, gated) before any verb runs.
    pub fn feedback(&mut self, text: impl Into<String>) {
        self.emit_self(EventKind::Feedback, text);
    }

    /// Record a cold read: fetch `key` and deliver its decoded value to this
    /// command's connection, rendered as `kind`. The fetch runs off the sim thread
    /// after the verb returns; the result arrives asynchronously, so the verb
    /// emits nothing itself for the read.
    pub fn cold_read(&mut self, key: impl Into<String>, kind: EventKind) {
        self.cold.push(ColdOp::Read {
            key: key.into(),
            conn: self.conn(),
            kind,
        });
    }

    /// Record a cold write: store `bytes` under `key`, overwriting. Acked to this
    /// command's connection once durable. The app encodes `bytes`; the store keeps
    /// them opaque.
    pub fn cold_write(&mut self, key: impl Into<String>, bytes: Vec<u8>) {
        self.cold.push(ColdOp::Write {
            key: key.into(),
            bytes,
            conn: self.conn(),
        });
    }

    /// The cold-store requests recorded so far. For tests that drive a verb
    /// through a `Ctx` directly and assert what it queued.
    pub fn cold_ops(&self) -> &[ColdOp] {
        &self.cold
    }

    /// How the command ended. The dispatcher calls this once, after the verb.
    pub(crate) fn finish(self) -> Dispatched {
        Dispatched {
            cold: self.cold,
            performed: self.performed,
            refused: self.refused,
        }
    }

    /// Share one filtered value with the listener's systems and its connections.
    pub fn observe_entity(
        &mut self,
        listener: EntityId,
        kind: EventKind,
        view: impl crate::Present,
    ) {
        self.out.observe_entity(listener, kind, view);
    }

    pub fn present_entity(&mut self, target: EntityId, kind: EventKind, view: impl crate::Present) {
        self.out.push(StagedEvent::new(Event::present(
            crate::Audience::Entity(target),
            kind,
            view,
        )));
    }

    /// Directed output to a specific entity, resolved to the connection(s) driving
    /// it at output time. If the entity drives no connection it reaches no one, the
    /// same way narration to a locus of NPCs does; the in-world action still happened.
    pub fn emit_entity(&mut self, target: EntityId, kind: EventKind, text: impl Into<String>) {
        self.out
            .push(StagedEvent::new(Event::to_entity(target, kind, text)));
    }

    /// Third-person output to everyone in `locus` except the actor, so the actor
    /// does not see both their own first-person line and the locus's view of it.
    pub fn emit_locus_except_self(
        &mut self,
        locus: EntityId,
        kind: EventKind,
        text: impl Into<String>,
    ) {
        let actor = self.actor();
        self.emit_locus_except(locus, kind, text, &[actor]);
    }

    /// Third-person output to everyone in `locus` except the named entities. The
    /// general form of [`Ctx::emit_locus_except_self`]: a directed action (A waves at B)
    /// gives the actor and the target each their own line, then this to the locus so
    /// neither party reads the bystander view a second time.
    pub fn emit_locus_except(
        &mut self,
        locus: EntityId,
        kind: EventKind,
        text: impl Into<String>,
        exclude: &[EntityId],
    ) {
        self.out.push(StagedEvent::excluding(
            Event::to_locus(locus, kind, text),
            exclude.to_vec(),
        ));
    }
}

/// A tick-loop system: the simulation-side analogue of a verb [`VerbFn`]. It
/// mutates the world and emits semantic output through a [`SystemCtx`], which the
/// runtime resolves to connections the same way it does a verb's. An app registers
/// these in its `App.systems`; the engine only invokes them.
///
/// [`VerbFn`]: crate::VerbFn
pub type System = fn(&mut SystemCtx);

/// The per-tick context handed to a [`System`]. Mirrors [`Ctx`] for the
/// simulation half: the world a system mutates and the output buffer it emits
/// into, plus both clocks. There is no actor or connection, because a system acts
/// on the world's behalf, not a player's, so its output is third-person only.
///
/// Both clocks are carried even when a system uses only one: `tick` is
/// deterministic sim time (the default for app logic) and `now` is wall-clock
/// (for real-world scheduling). They come straight from the runtime's per-tick
/// context, captured once so every system in a tick sees the same instant.
///
/// `facts` is the tick's structural-fact batch: an observation stream of the
/// world mutations that have committed (destructions, and more as consumers need
/// them). A reaction system iterates it; a non-reactive system ignores it. The
/// slice borrows a buffer the runtime drained once before the system loop, so a
/// system never sees a fact another system in the same pass emitted.
pub struct SystemCtx<'a> {
    pub world: &'a mut World,
    affordances: &'a AffordanceRegistry,
    pub tick: u64,
    pub now: SystemTime,
    pub facts: &'a [Fact],
    out: &'a mut EventBatch,
    sessions: &'a dyn SessionView,
    observations: &'a [Observation],
}

impl<'a> SystemCtx<'a> {
    pub fn new(
        world: &'a mut World,
        affordances: &'a AffordanceRegistry,
        tick: u64,
        now: SystemTime,
        facts: &'a [Fact],
        out: &'a mut EventBatch,
    ) -> Self {
        SystemCtx {
            world,
            affordances,
            tick,
            now,
            facts,
            out,
            sessions: &NoSessions,
            observations: &[],
        }
    }

    /// Read the session floor through `sessions` instead of an empty one.
    pub fn with_sessions(mut self, sessions: &'a dyn SessionView) -> Self {
        self.sessions = sessions;
        self
    }

    /// Share one filtered value with the listener's systems and its connections.
    pub fn observe_entity(
        &mut self,
        listener: EntityId,
        kind: EventKind,
        view: impl crate::Present,
    ) {
        self.out.observe_entity(listener, kind, view);
    }

    /// Last tick's observations in occurrence order, filtered by type and live listener.
    pub fn observations<T: 'static>(&self) -> impl Iterator<Item = (EntityId, &'a T)> + '_ {
        self.observations.iter().filter_map(|entry| {
            let value = entry.value.downcast_ref::<T>()?;
            self.world
                .contains(entry.listener)
                .then_some((entry.listener, value))
        })
    }

    /// Whether `actor` performed an action through command dispatch this tick.
    pub fn acted(&self, actor: EntityId) -> bool {
        self.sessions.acted(actor)
    }

    /// The verdict `conn` runs under now; `None` when the connection is closed.
    pub fn verdict_of(&self, conn: ConnectionId) -> Option<Verdict> {
        self.sessions.verdict_of(conn)
    }

    /// Third-person output to everyone in `locus`. A system has no first person, so
    /// unlike [`Ctx::emit_locus_except_self`] there is no actor to exclude.
    pub fn emit_locus(&mut self, locus: EntityId, kind: EventKind, text: impl Into<String>) {
        self.out
            .push(StagedEvent::new(Event::to_locus(locus, kind, text)));
    }

    /// The world and the raw output buffer together, the [`Ctx::world_and_out`]
    /// analogue for the simulation half: a tick system driving an autonomous agent
    /// through the shared narrating perform hands the routine these two borrows, so
    /// an NPC's action narrates to the room from the same code a player's does.
    pub fn world_and_out(&mut self) -> (&mut World, &mut EventBatch) {
        (self.world, self.out)
    }

    /// Immutable planning inputs as one short-lived borrow. A pursuit can choose
    /// its next action, release this pair, then perform it through
    /// [`SystemCtx::perform`] without retaining a registry or world borrow.
    pub fn planning(&self) -> (&World, &AffordanceRegistry) {
        (self.world, self.affordances)
    }

    /// Check active promises before narration. Only dispatch uses the turn meter.
    pub fn perform_x1(
        &mut self,
        verdict: &Verdict,
        action: &Action,
        meter: &mut crate::Meter,
    ) -> Result<PerformOutcome, crate::Abort<PerformError>> {
        self.affordances
            .perform_metered(self.world, self.out, verdict, action, meter, true)
    }

    /// Run an autonomous canonical action through the same performer as a player.
    /// A system has no account principal of its own, so the caller supplies the
    /// verdict: the app's chosen default, or a player's from
    /// [`SystemCtx::verdict_of`]. Authority never derives from the chosen actor.
    pub fn perform(
        &mut self,
        verdict: &Verdict,
        action: &Action,
    ) -> Result<PerformOutcome, PerformError> {
        self.affordances
            .perform(self.world, self.out, verdict, action)
    }
}

/// Run `systems` over `world` for one tick and audience-resolve their output.
///
/// Drains the tick's structural facts once up front, so every system sees the same
/// batch and a fact a system emits buffers for the next tick rather than being seen
/// within this pass. Each system mutates the world and emits into its own buffer.
/// After it returns, a nonempty buffer calls `audience_index` once with the current
/// world. Publication uses that mapping before the next system runs. Each system
/// reads the previous tick's observations. Empty buffers do not build an index.
/// Every system reads the session floor through `sessions`.
///
/// This is the single system-loop implementation: the runtime's per-tick step
/// (`Dispatch::run_systems`) and the `tick_work` benchmark both call it, so neither
/// can drift from the other.
#[allow(clippy::too_many_arguments)]
pub fn run_systems(
    world: &mut World,
    affordances: &AffordanceRegistry,
    systems: &[System],
    mut audience_index: impl FnMut(&World) -> Actors,
    sessions: &dyn SessionView,
    tick: u64,
    now: SystemTime,
    mut output: Output<'_>,
) {
    let facts = world.take_facts();
    world.clear_journal();
    for system in systems {
        let mut out = EventBatch::default();
        {
            let mut sctx = SystemCtx::new(world, affordances, tick, now, &facts, &mut out)
                .with_sessions(sessions);
            sctx.observations = &output.observations.readable;
            system(&mut sctx);
        }
        output.publish_with(world, &mut audience_index, out);
    }
}

#[cfg(test)]
mod tests {
    mod systems;

    use super::*;
    use crate::CapRegistry;

    #[test]
    fn caller_keeps_body_connection_and_account_authority_together() {
        let mut caps = CapRegistry::new();
        let build = caps.register("build");
        let ban = caps.register("ban");
        let verdict = Verdict::new([build].into_iter().collect(), false);
        let caller = Caller::new(EntityId(7), ConnectionId(3), &verdict);

        assert_eq!(caller.actor(), EntityId(7));
        assert_eq!(caller.conn(), ConnectionId(3));

        let mut world = World::new();
        let affordances = AffordanceRegistry::empty(&world).unwrap();
        let mut out = EventBatch::default();
        let mut ctx = Ctx::new(&mut world, &affordances, caller, &mut out);
        assert_eq!(ctx.actor(), EntityId(7));
        assert_eq!(ctx.conn(), ConnectionId(3));
        assert!(ctx.permits(build));
        assert!(!ctx.permits(ban));
        assert!(!ctx.is_su());
        assert!(std::ptr::eq(ctx.verdict(), &verdict));

        ctx.cold_read("book", EventKind::Narration);
        assert!(matches!(
            ctx.cold_ops(),
            [ColdOp::Read { conn, .. }] if *conn == ConnectionId(3)
        ));
    }
}
