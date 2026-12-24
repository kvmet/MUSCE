//! Social verbs: speaking and gesturing to others in the room. The three emit
//! shapes an interaction can take are all exercised here: `say` broadcasts to the
//! room, `tell` directs a private line to one entity, and `wave at` is three-party
//! (actor, target, and the rest of the room each read their own line).

use musce::action::Ctx;
use musce::wire::EventKind;

use crate::names::{self, Scope};
use crate::narration::{Activity, announce};
use crate::perception::Sight;

/// `say <message>`: speak to the room. Mutates nothing; pure output.
pub fn say(ctx: &mut Ctx, args: &str) {
    let msg = args.trim();
    if msg.is_empty() {
        ctx.emit_self(EventKind::Feedback, "Say what?");
        return;
    }
    if ctx.world.enclosing_locus(ctx.actor()).is_none() {
        ctx.emit_self(EventKind::Feedback, "There is no one to hear you.");
        return;
    }

    let actor = ctx.actor();
    ctx.emit_entity(actor, EventKind::Feedback, format!("You say, \"{msg}\""));
    let words = std::sync::Arc::<str>::from(msg);
    announce(ctx, actor, &[], |_| Activity::Said(words.clone()));
}

/// Private speech reaches the target and the issuing connection.
pub fn tell(ctx: &mut Ctx, args: &str) {
    let (query, msg) = match args.trim().split_once(char::is_whitespace) {
        Some((q, m)) => (q, m.trim()),
        None => (args.trim(), ""),
    };
    if query.is_empty() {
        ctx.emit_self(EventKind::Feedback, "Tell whom?");
        return;
    }
    let Some(target) = names::resolve(ctx.world, ctx.actor(), Scope::Room, query) else {
        ctx.emit_self(
            EventKind::Feedback,
            format!("You don't see \"{query}\" here."),
        );
        return;
    };
    let them = Sight::new(ctx.world, ctx.actor()).display_name(target);
    if msg.is_empty() {
        ctx.emit_self(EventKind::Feedback, format!("Tell {them} what?"));
        return;
    }

    let who = Sight::new(ctx.world, target).display_name(ctx.actor());
    ctx.emit_self(EventKind::Feedback, format!("You tell {them}, \"{msg}\""));
    ctx.emit_entity(
        target,
        EventKind::Narration,
        format!("{who} tells you, \"{msg}\""),
    );
}

/// A directed wave gives each participant a separate view.
pub fn wave(ctx: &mut Ctx, args: &str) {
    let rest = args.trim();
    let query = match rest.split_once(char::is_whitespace) {
        Some(("at", who)) => who.trim(),
        _ => rest,
    };
    if ctx.world.enclosing_locus(ctx.actor()).is_none() {
        ctx.emit_self(EventKind::Feedback, "There is no one to see you.");
        return;
    }
    let actor = ctx.actor();

    if query.is_empty() {
        ctx.emit_entity(actor, EventKind::Feedback, "You wave.");
        announce(ctx, actor, &[], |_| Activity::Waved(None));
        return;
    }

    let Some(target) = names::resolve(ctx.world, ctx.actor(), Scope::Room, query) else {
        ctx.emit_self(
            EventKind::Feedback,
            format!("You don't see \"{query}\" here."),
        );
        return;
    };
    let them = Sight::new(ctx.world, actor).display_name(target);
    ctx.emit_entity(actor, EventKind::Feedback, format!("You wave at {them}."));
    if let Some(sender) = Sight::new(ctx.world, target).appearance(actor) {
        let who = sender.label().unwrap_or_else(|| "someone".into());
        ctx.emit_entity(target, EventKind::Narration, format!("{who} waves at you."));
    }
    announce(ctx, actor, &[target], |sight| {
        Activity::Waved(Some(sight.person(target)))
    });
}
