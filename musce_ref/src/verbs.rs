//! The reference game's in-game verbs. Each parses its command's arguments. A
//! gameplay verb then performs an affordance, whose guards refuse with
//! player-facing feedback; other verbs emit output directly. Output goes through
//! the engine's `Ctx` emit API, and the dispatcher resolves audiences afterward.
//! See `docs/architecture/mutations.md`.
//!
//! The verbs are grouped by concern into submodules (`observe`, `movement`,
//! `manipulate`, `control`, `social`); this root owns the command table that
//! registers them and the `help` verb that lists them.

use musce::action::{CommandTable, Ctx, Gate};
use musce::wire::EventKind;

mod books;
mod combat;
mod containers;
mod control;
mod eat;
mod manipulate;
mod movement;
mod observe;
mod social;
#[cfg(test)]
mod tests;

pub use books::{inscribe, read};
pub use combat::attack;
pub use containers::{give, put};
pub use control::{pilot, release};
pub use eat::eat;
pub use manipulate::{drop, take};
pub use movement::{go, stop};
pub(crate) use observe::describe_room;
pub use observe::{examine, inventory, look};
pub use social::{say, tell, wave};

// Shared with the tick-loop movers (`wander`, sequences), which route through the
// one rule-checked move path; the `Locked` marker is registered for persistence.
pub(crate) use movement::Locked;
// The combat stat components: read by `attack`, seeded on the avatar and its foes,
// and registered for persistence in `systems::register`.
pub(crate) use combat::{Health, Special, attacker_strength, register_health_gauge, strike_health};
// The book marker and its key helper: seeded on readable entities and registered
// for persistence in `systems::register`.
pub(crate) use books::{Readable, book_key};

fn split_preposition<'a>(args: &'a str, preposition: &str) -> Option<(&'a str, &'a str)> {
    args.to_ascii_lowercase()
        .match_indices(preposition)
        .find_map(|(i, word)| {
            let left = &args[..i];
            let right = &args[i + word.len()..];
            ((left.is_empty() || left.ends_with(char::is_whitespace))
                && (right.is_empty() || right.starts_with(char::is_whitespace)))
            .then_some((left.trim(), right.trim()))
        })
}

/// Build the reference game's command table. Movement is registered first so
/// single-letter direction abbreviations win their prefix ties (`s` is south, so
/// `say` needs `sa`).
pub fn commands() -> CommandTable {
    let mut t = CommandTable::new();
    t.register("north", Gate::Open, |c, args| {
        movement::direction(c, "north", args)
    });
    t.register("south", Gate::Open, |c, args| {
        movement::direction(c, "south", args)
    });
    t.register("east", Gate::Open, |c, args| {
        movement::direction(c, "east", args)
    });
    t.register("west", Gate::Open, |c, args| {
        movement::direction(c, "west", args)
    });
    t.register("up", Gate::Open, |c, args| {
        movement::direction(c, "up", args)
    });
    t.register("down", Gate::Open, |c, args| {
        movement::direction(c, "down", args)
    });
    t.register("look", Gate::Open, look);
    t.register("examine", Gate::Open, examine);
    t.register("x", Gate::Open, examine);
    t.register("read", Gate::Open, read);
    t.register("inscribe", Gate::Open, inscribe);
    t.register("inventory", Gate::Open, inventory);
    t.register("i", Gate::Open, inventory);
    t.register_sequence("go", Gate::Open, movement::steps, go);
    t.register_cancel("stop", stop);
    t.register("sethome", Gate::Open, crate::home::sethome);
    t.register("take", Gate::Open, take);
    t.register("get", Gate::Open, take);
    t.register("drop", Gate::Open, drop);
    t.register("put", Gate::Open, put);
    t.register("eat", Gate::Open, eat);
    t.register("give", Gate::Open, give);
    t.register("pilot", Gate::Open, pilot);
    t.register("release", Gate::Open, release);
    t.register("say", Gate::Open, say);
    t.register_shorthand('\'', "say");
    t.register("tell", Gate::Open, tell);
    t.register("wave", Gate::Open, wave);
    t.register("attack", Gate::Open, attack);
    t.register("kill", Gate::Open, attack);
    t.register("help", Gate::Open, help);
    t
}

/// `help`: list the in-world verbs. This is the game's surface, so the game
/// documents it; the engine floor's `@help` covers only the account commands.
pub fn help(ctx: &mut Ctx, _args: &str) {
    ctx.emit_self(
        EventKind::Feedback,
        "You can: look (or l), look [at] <thing>, look in <container>, \
         examine <thing> (or x) for details and actions, read <thing>, \
         inscribe <thing> <words>, inventory (or i), \
         go <exit> [exit ...] (quote names like \"garden gate\") or a single direction, \
         stop, sethome, go home, \
         take <item> [from <container>] (or get), drop <item>, \
         put <item> in <container>, eat <food>, give <item> to <someone>, \
         pilot <thing>, release, say <message> or '<message>, tell <someone> <message>, \
         wave (or wave at <someone>), attack <thing> (or kill), help.",
    );
}
