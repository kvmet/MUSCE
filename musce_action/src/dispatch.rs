//! The command table: a registry of in-app verbs the dispatcher looks up by
//! name, plus the single entry point the host calls for a bare (embodied)
//! command. An app registers its verbs here rather than into a growing `match`,
//! and lookup resolves abbreviations (`n` -> `north`, `dr` -> `drop`) so adding a
//! verb is a local change. The table, registration, and lookup are engine
//! mechanism; the verbs themselves are app content. See
//! `docs/architecture/mutations.md`.

use std::borrow::Borrow;

use crate::{EventBatch, Output};
use musce_core::World;

use crate::bindings::Actors;
use crate::caps::{CapId, Verdict};
use crate::ctx::{Caller, Ctx, Dispatched};
use crate::perform::AffordanceRegistry;
use crate::perform::{PerformError, PerformOutcome};
use crate::schema::Action;

/// A verb's parse-and-act function. Receives the command context and the
/// argument tail (everything after the verb word). An app writes these and
/// registers them; the engine only invokes them.
pub type VerbFn = fn(&mut Ctx, &str);

/// Permission required to run a verb, checked at dispatch before the verb runs.
/// `Open` is every in-app verb; `Cap` gates a verb on an account capability. The
/// capability is app vocabulary (an interned [`CapId`] the app's caps registry
/// mints); the engine owns only this membership check. su bypasses gates, so a
/// superuser passes any `Cap` gate regardless of its grants. See
/// `docs/architecture/authorization.md`.
///
/// A gate reads only the account `Verdict`: `permits` takes no world, actor, or
/// inputs, so its answer is the same at every node the planner searches, and the
/// planner may check it once per query. A variant that reads anything else breaks that
/// premise (GateBlind in the planning proofs) and must change this signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    Open,
    Cap(CapId),
}

impl Gate {
    pub fn permits(self, verdict: &Verdict) -> bool {
        match self {
            Gate::Open => true,
            Gate::Cap(cap) => verdict.permits(cap),
        }
    }
}

type SplitArgs = fn(&str) -> Result<Vec<String>, &'static str>;

type CancelFn = fn(&mut World, Caller<'_>) -> &'static str;

enum Handler {
    Single(VerbFn),
    Sequence(SplitArgs, VerbFn),
    Cancel(CancelFn),
}

/// Input routing happens before the host runs any step. The app can split
/// arguments without seeing the actor or looking ahead into the world.
pub enum QueueInput {
    Single,
    Sequence(Vec<String>),
    Cancel,
}

struct Verb {
    name: &'static str,
    gate: Gate,
    handler: Handler,
}

/// The registry of in-app verbs. Ordered: lookup prefers an exact name, then the
/// first registered verb the input is a prefix of, so registration order is the
/// abbreviation tie-break (register movement before `say`, so `s` is south and
/// `sa` is say). An app builds one at boot and the runtime shares it read-only
/// across ticks.
pub struct CommandTable {
    verbs: Vec<Verb>,
    shorthands: Vec<(char, &'static str)>,
}

impl CommandTable {
    /// A fresh, empty table. An app fills it by `register`ing its verbs.
    pub fn new() -> Self {
        CommandTable {
            verbs: Vec::new(),
            shorthands: Vec::new(),
        }
    }

    /// Reserve a leading symbol for an existing verb, with no space required.
    pub fn register_shorthand(&mut self, symbol: char, name: &'static str) {
        assert!(
            !symbol.is_whitespace() && !symbol.is_alphanumeric(),
            "expected a command symbol"
        );
        assert!(
            self.verbs.iter().any(|v| v.name == name),
            "unknown command {name:?}"
        );
        assert!(
            !self.verbs.iter().any(|v| v.name.starts_with(symbol))
                && !self.shorthands.iter().any(|&(s, _)| s == symbol),
            "command symbol {symbol:?} is already in use"
        );
        self.shorthands.push((symbol, name));
    }

    fn split_command<'a>(&self, line: &'a str) -> (&'a str, &'a str) {
        let line = line.trim();
        for &(symbol, name) in &self.shorthands {
            if let Some(rest) = line.strip_prefix(symbol) {
                return (name, rest.trim_start());
            }
        }
        line.split_once(char::is_whitespace)
            .map_or((line, ""), |(word, rest)| (word, rest.trim_start()))
    }

    /// Register a verb: its name, its permission gate, and its function. Order
    /// matters for abbreviation ties (see the type docs). Names are boot-time
    /// declarations and must already be nonempty, lowercase parser words; duplicate
    /// exact names are unreachable and therefore rejected.
    pub fn register(&mut self, name: &'static str, gate: Gate, run: VerbFn) {
        self.insert(name, gate, Handler::Single(run));
    }

    /// Each argument becomes a separate invocation of this verb with its own gate check.
    pub fn register_sequence(
        &mut self,
        name: &'static str,
        gate: Gate,
        split: SplitArgs,
        run: VerbFn,
    ) {
        self.insert(name, gate, Handler::Sequence(split, run));
    }

    /// Cancellation bypasses turn pacing, so the callback gets no action performer.
    pub fn register_cancel(&mut self, name: &'static str, cancel: CancelFn) {
        self.insert(name, Gate::Open, Handler::Cancel(cancel));
    }

    fn insert(&mut self, name: &'static str, gate: Gate, handler: Handler) {
        assert!(!name.is_empty(), "command name must not be empty");
        assert!(
            !name.chars().any(char::is_whitespace),
            "command name {name:?} must be one parser word"
        );
        assert_eq!(
            name,
            name.to_lowercase(),
            "command name {name:?} must be lowercase"
        );
        assert!(
            !self.verbs.iter().any(|verb| verb.name == name),
            "command name {name:?} is already registered"
        );
        assert!(
            !self.shorthands.iter().any(|&(s, _)| name.starts_with(s)),
            "command name {name:?} starts with a reserved shorthand"
        );
        self.verbs.push(Verb {
            name,
            gate,
            handler,
        });
    }

    pub fn prepare(&self, line: &str) -> Result<QueueInput, &'static str> {
        let (word, args) = self.split_command(line);
        let Some(verb) = self.lookup(&word.to_lowercase()) else {
            return Ok(QueueInput::Single);
        };
        match verb.handler {
            Handler::Single(_) => Ok(QueueInput::Single),
            Handler::Cancel(_) => Ok(QueueInput::Cancel),
            Handler::Sequence(split, _) => {
                let steps = split(args)?;
                if steps.is_empty() {
                    return Err("No steps supplied.");
                }
                Ok(QueueInput::Sequence(
                    steps
                        .into_iter()
                        .map(|arg| format!("{} {arg}", verb.name))
                        .collect(),
                ))
            }
        }
    }

    fn lookup(&self, word: &str) -> Option<&Verb> {
        self.verbs
            .iter()
            .find(|v| v.name == word)
            .or_else(|| self.verbs.iter().find(|v| v.name.starts_with(word)))
    }
}

impl Default for CommandTable {
    fn default() -> Self {
        Self::new()
    }
}

/// Dispatch one command line against a command table for a [`Caller`]: look the verb
/// up, gate-check it on the caller's verdict, run it to gather semantic
/// output, then publish observations and connection deliveries. Input
/// stack selection (`@`-floor vs embodiment vs admin) is the host's job; this runs
/// whichever table the host hands it, so it serves both the bare embodiment frame
/// (the app table) and the admin frame (the `@`-verb table), the gate carrying the
/// difference.
pub fn dispatch_command(
    table: &CommandTable,
    world: &mut World,
    affordances: &AffordanceRegistry,
    actors: &Actors,
    caller: Caller,
    line: &str,
    output: Output<'_>,
) -> Dispatched {
    dispatch_command_with_audience(table, world, affordances, |_| actors, caller, line, output)
}

/// Resolve the whole command batch against the world after the verb returns.
pub fn dispatch_command_with_audience<A: Borrow<Actors>>(
    table: &CommandTable,
    world: &mut World,
    affordances: &AffordanceRegistry,
    audience_index: impl FnOnce(&World) -> A,
    caller: Caller,
    line: &str,
    mut output: Output<'_>,
) -> Dispatched {
    let (word, rest) = table.split_command(line);

    // A wordless line is a no-op, not a match. The empty string is a prefix of every
    // verb, so lookup would otherwise fire the first-registered one; the `@`-namespace
    // reaches here with an empty tail (a lone `@`), which the host's empty-line guard
    // does not catch. Silent, matching how an empty bare line is dropped upstream.
    if word.is_empty() {
        return Dispatched::default();
    }

    let mut out = EventBatch::default();
    // The block scopes `ctx` so its `&mut out` borrow ends before `out` is resolved.
    let dispatched = {
        let mut ctx = Ctx::new(world, affordances, caller, &mut out);
        match table.lookup(&word.to_lowercase()) {
            Some(verb) if verb.gate.permits(ctx.verdict()) => match verb.handler {
                Handler::Single(run) | Handler::Sequence(_, run) => run(&mut ctx, rest),
                Handler::Cancel(cancel) if rest.is_empty() => {
                    let message = cancel(ctx.world, caller);
                    ctx.feedback(message);
                }
                Handler::Cancel(_) => ctx.refuse(format!("Use {} by itself.", verb.name)),
            },
            Some(_) => ctx.refuse("You aren't allowed to do that."),
            None => ctx.refuse(format!("I don't understand \"{word}\".")),
        }
        ctx.finish()
    };

    output.publish_with(world, audience_index, out);

    dispatched
}

/// Perform one complete canonical action and audience-resolve its post-commit
/// narration. Front ends bind named typed inputs before entering this function;
/// no app callback or fixed role vocabulary takes part in the perform.
pub fn dispatch_perform(
    world: &mut World,
    affordances: &AffordanceRegistry,
    actors: &Actors,
    caller: Caller,
    action: &Action,
    output: Output<'_>,
) -> Result<PerformOutcome, PerformError> {
    dispatch_perform_with_audience(world, affordances, |_| actors, caller, action, output)
}

/// Resolve narration against the world after the action commits.
pub fn dispatch_perform_with_audience<A: Borrow<Actors>>(
    world: &mut World,
    affordances: &AffordanceRegistry,
    audience_index: impl FnOnce(&World) -> A,
    caller: Caller,
    action: &Action,
    mut output: Output<'_>,
) -> Result<PerformOutcome, PerformError> {
    let mut out = EventBatch::default();
    let outcome = {
        let mut ctx = Ctx::new(world, affordances, caller, &mut out);
        ctx.perform(action)
    };

    output.publish_with(world, audience_index, out);
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CapSet, Delivery};
    use musce_core::EntityBuilder;
    use musce_core::{Description, EntityId, Locus};
    use musce_proto::{ConnectionId, EventKind};

    /// Test verbs over the public emit API, standing in for app content so the
    /// engine routing is exercised without depending on a real app. `ping` is
    /// registered first so the `p` prefix resolves to it; `petal` precedes `pet`
    /// so the exact-name test has a real competing prefix.
    fn table() -> CommandTable {
        let mut t = CommandTable::new();
        t.register("ping", Gate::Open, |c, _| c.feedback("pong"));
        t.register("petal", Gate::Open, |c, _| c.feedback("petals"));
        t.register("pet", Gate::Open, |c, _| c.feedback("purr"));
        t
    }

    #[test]
    #[should_panic(expected = "must not be empty")]
    fn registration_rejects_an_empty_name() {
        CommandTable::new().register("", Gate::Open, |_, _| {});
    }

    #[test]
    #[should_panic(expected = "one parser word")]
    fn registration_rejects_whitespace() {
        CommandTable::new().register("look here", Gate::Open, |_, _| {});
    }

    #[test]
    #[should_panic(expected = "must be lowercase")]
    fn registration_rejects_non_normalized_case() {
        CommandTable::new().register("Look", Gate::Open, |_, _| {});
    }

    #[test]
    #[should_panic(expected = "already registered")]
    fn registration_rejects_an_exact_duplicate() {
        let mut table = CommandTable::new();
        table.register("look", Gate::Open, |_, _| {});
        table.register("look", Gate::Open, |_, _| {});
    }

    fn world_with_player() -> (World, Actors, EntityId, ConnectionId) {
        let mut world = World::new();
        let locus = {
            let mut b = EntityBuilder::new();
            b.add(Locus);
            world.spawn(b).unwrap()
        };
        let actor = {
            let mut b = EntityBuilder::new();
            b.add(Description("an actor".into()));
            world.spawn(b).unwrap()
        };
        world.move_entity(actor, locus).unwrap();

        let conn = ConnectionId(1);
        let mut actors = Actors::default();
        actors.bind(conn, actor);
        (world, actors, actor, conn)
    }

    fn texts(
        world: &mut World,
        actors: &Actors,
        actor: EntityId,
        conn: ConnectionId,
        line: &str,
    ) -> Vec<String> {
        let table = table();
        let affordances = AffordanceRegistry::empty(world).unwrap();
        let mut out = Vec::new();
        dispatch_command(
            &table,
            world,
            &affordances,
            actors,
            Caller::new(actor, conn, &Verdict::guest()),
            line,
            crate::Output::new(&mut Default::default(), &mut |o| out.push(o)),
        );
        out.into_iter()
            .map(|delivery| delivery.body.text(&Default::default()).unwrap())
            .collect()
    }

    #[test]
    fn shorthand_uses_the_registered_verb_for_queueing_and_dispatch() {
        let mut t = table();
        t.register_sequence(
            "walk",
            Gate::Open,
            |args| Ok(vec![args.to_owned()]),
            |_, args| assert_eq!(args, "North Gate"),
        );
        t.register_shorthand('>', "walk");
        let Ok(QueueInput::Sequence(steps)) = t.prepare(">North Gate") else {
            panic!("expected a walk sequence");
        };
        assert_eq!(steps, ["walk North Gate"]);
        assert!(!dispatched(&t, ">North Gate").refused);
        assert!(dispatched(&table(), ">North Gate").refused);
    }

    #[test]
    #[should_panic(expected = "already in use")]
    fn shorthand_cannot_shadow_a_command() {
        let mut t = table();
        t.register("?help", Gate::Open, |_, _| {});
        t.register_shorthand('?', "ping");
    }

    #[test]
    #[should_panic(expected = "reserved shorthand")]
    fn commands_cannot_start_with_a_shorthand() {
        let mut t = table();
        t.register_shorthand('?', "ping");
        t.register("?help", Gate::Open, |_, _| {});
    }

    #[test]
    fn exact_name_beats_prefix() {
        let (mut world, actors, actor, conn) = world_with_player();
        // `petal` is registered before `pet`, but the exact pass must still win.
        let out = texts(&mut world, &actors, actor, conn, "pet");
        assert!(out.iter().any(|t| t.contains("purr")));
        assert!(!out.iter().any(|t| t.contains("petals")));
    }

    #[test]
    fn prefix_resolves_in_registration_order() {
        let (mut world, actors, actor, conn) = world_with_player();
        // "p" is a prefix of both; "ping" was registered first, so it wins.
        let out = texts(&mut world, &actors, actor, conn, "p");
        assert!(out.iter().any(|t| t.contains("pong")));
    }

    #[test]
    fn unknown_verb_feeds_back() {
        let (mut world, actors, actor, conn) = world_with_player();
        let out = texts(&mut world, &actors, actor, conn, "frobnicate");
        assert!(out.iter().any(|t| t.contains("I don't understand")));
    }

    #[test]
    fn empty_line_is_a_noop() {
        // A wordless line must not match a verb: the empty string is a prefix of
        // every registered verb, so without the guard this fires the first one. The
        // `@`-namespace reaches dispatch with an empty tail (a lone `@`), so this is
        // the engine's guard against a bare `@` running the first admin verb.
        let (mut world, actors, actor, conn) = world_with_player();
        assert!(texts(&mut world, &actors, actor, conn, "").is_empty());
        assert!(texts(&mut world, &actors, actor, conn, "   ").is_empty());
    }

    fn dispatched(table: &CommandTable, line: &str) -> Dispatched {
        let (mut world, actors, actor, conn) = world_with_player();
        let affordances = AffordanceRegistry::empty(&world).unwrap();
        dispatch_command(
            table,
            &mut world,
            &affordances,
            &actors,
            Caller::new(actor, conn, &Verdict::guest()),
            line,
            crate::Output::new(&mut Default::default(), &mut |_| {}),
        )
    }

    #[test]
    fn a_plain_verb_neither_performs_nor_refuses() {
        let ended = dispatched(&table(), "ping");
        assert!(!ended.performed && !ended.refused);
    }

    #[test]
    fn an_unknown_verb_refuses_the_command() {
        assert!(dispatched(&table(), "frobnicate").refused);
    }

    #[test]
    fn a_verb_refusal_refuses_the_command() {
        let mut t = CommandTable::new();
        t.register("balk", Gate::Open, |c, _| c.refuse("You balk."));
        assert!(dispatched(&t, "balk").refused);
    }

    #[test]
    fn a_perform_that_does_not_commit_spends_the_action_and_refuses() {
        let mut t = CommandTable::new();
        t.register("lurch", Gate::Open, |c, _| {
            let someone_else = EntityId(c.actor().0 + 1);
            let action = Action::new(
                crate::schema::AffordanceId::new("lurch").unwrap(),
                someone_else,
                Vec::new(),
            );
            assert!(c.perform(&action).is_err());
        });
        let ended = dispatched(&t, "lurch");
        assert!(ended.performed && ended.refused);
    }

    #[test]
    fn emit_kind_carries_through() {
        let (mut world, actors, actor, conn) = world_with_player();
        let mut t = CommandTable::new();
        t.register("yell", Gate::Open, |c, _| {
            c.emit_self(EventKind::Narration, "loud")
        });
        let affordances = AffordanceRegistry::empty(&world).unwrap();
        let mut out = Vec::new();
        dispatch_command(
            &t,
            &mut world,
            &affordances,
            &actors,
            Caller::new(actor, conn, &Verdict::guest()),
            "yell",
            crate::Output::new(&mut Default::default(), &mut |o| out.push(o)),
        );
        assert!(matches!(
            out.as_slice(),
            [Delivery {
                kind: EventKind::Narration,
                ..
            }]
        ));
    }

    /// A `Gate::Cap` verb runs under a verdict holding the capability and is refused
    /// (the verb never runs) under one without it. The verdict is what carries the
    /// permission, not anything on the actor.
    #[test]
    fn cap_gate_permits_only_with_the_cap() {
        let (mut world, actors, actor, conn) = world_with_player();
        let mut caps = crate::CapRegistry::new();
        let cap = caps.register("smite");

        let mut t = CommandTable::new();
        t.register("smite", Gate::Cap(cap), |c, _| c.feedback("zap"));
        t.register_shorthand('!', "smite");
        let affordances = AffordanceRegistry::empty(&world).unwrap();

        // Guest verdict lacks the cap: refused.
        let guest = Verdict::guest();
        let mut out = Vec::new();
        dispatch_command(
            &t,
            &mut world,
            &affordances,
            &actors,
            Caller::new(actor, conn, &guest),
            "!target",
            crate::Output::new(&mut Default::default(), &mut |o| out.push(o)),
        );
        let text = match &out[..] {
            [
                Delivery {
                    body: crate::Body::Text(text),
                    ..
                },
            ] => text.clone(),
            other => panic!("expected one event, got {other:?}"),
        };
        assert!(text.contains("aren't allowed"), "got: {text:?}");

        // A verdict holding the cap: now it runs.
        let granted = Verdict::new([cap].into_iter().collect(), false);
        let mut out = Vec::new();
        dispatch_command(
            &t,
            &mut world,
            &affordances,
            &actors,
            Caller::new(actor, conn, &granted),
            "smite",
            crate::Output::new(&mut Default::default(), &mut |o| out.push(o)),
        );
        assert!(
            matches!(&out[..], [Delivery { body: crate::Body::Text(text), .. }] if text.contains("zap")),
            "the granted verdict should run the verb, got: {out:?}"
        );

        // su bypasses the gate with no grant at all.
        let su = Verdict::new(CapSet::new(), true);
        let mut out = Vec::new();
        dispatch_command(
            &t,
            &mut world,
            &affordances,
            &actors,
            Caller::new(actor, conn, &su),
            "smite",
            crate::Output::new(&mut Default::default(), &mut |o| out.push(o)),
        );
        assert!(
            matches!(&out[..], [Delivery { body: crate::Body::Text(text), .. }] if text.contains("zap")),
            "su should bypass the gate, got: {out:?}"
        );
    }
}
