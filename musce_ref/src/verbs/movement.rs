//! Movement command parsing. The app-owned `go` affordance is the only traversal
//! rule, mutation, and narration path for players, systems, and sequences.

use serde::{Deserialize, Serialize};

use musce::action::{Caller, Ctx};
use musce::agency::Manager;
use musce::world::{NamedComponent, World};

use crate::exits::ExitQueries;
use crate::names::{self, Scope};

pub(super) fn steps(args: &str) -> Result<Vec<String>, &'static str> {
    let mut rest = args.trim();
    if rest.is_empty() {
        return Err("Go where?");
    }
    if rest.eq_ignore_ascii_case("home") {
        return Ok(vec![rest.to_owned()]);
    }

    let mut steps = Vec::new();
    while !rest.is_empty() {
        let (exit, tail) = if let Some(quoted) = rest.strip_prefix('"') {
            let (name, tail) = quoted.split_once('"').ok_or("Missing closing quote.")?;
            if !tail.is_empty() && !tail.starts_with(char::is_whitespace) {
                return Err("Separate exits with spaces.");
            }
            (name.trim(), tail)
        } else {
            let (name, tail) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            if name.contains('"') {
                return Err("Put quotes around the whole exit name.");
            }
            (name, tail)
        };
        if exit.is_empty() {
            return Err("Give each step an exit name.");
        }
        steps.push(exit_argument(exit));
        rest = tail.trim_start();
    }
    Ok(steps)
}

/// A quoted "home" always means an exit, even if the exit disappears.
pub(super) fn exit_argument(name: &str) -> String {
    if name.contains(char::is_whitespace) || name.eq_ignore_ascii_case("home") {
        format!("\"{name}\"")
    } else {
        name.to_owned()
    }
}

pub(super) fn direction(ctx: &mut Ctx, dir: &str, args: &str) {
    if args.is_empty() {
        go(ctx, dir);
    } else {
        ctx.refuse("Use go to follow several exits.");
    }
}

pub fn stop(world: &mut World, caller: Caller<'_>) -> &'static str {
    Manager::scoped(world, |manager, _| {
        let actor = caller.actor();
        if manager.state(actor).is_some() {
            manager.release(actor);
            "You stop heading home."
        } else {
            "You stop."
        }
    })
}

/// Resolve the exit and destination in the actor's current room, then
/// perform the canonical `go` action. `go home` with no exit named `home` sets
/// off for the actor's home instead.
pub fn go(ctx: &mut Ctx, dir: &str) {
    let dir = dir.trim();
    let home = dir.eq_ignore_ascii_case("home");
    let dir = dir.trim_matches('"');
    if ctx.world.enclosing_locus(ctx.actor()).is_none() {
        ctx.refuse("You are nowhere.");
        return;
    }
    if dir.is_empty() {
        ctx.refuse("Go where?");
        return;
    }

    let Some(exit) = names::resolve(ctx.world, ctx.actor(), Scope::Exits, dir) else {
        if home {
            crate::home::set_off(ctx);
        } else {
            ctx.refuse("You can't go that way.");
        }
        return;
    };

    let Some(destination) = ctx.world.exit_destination(exit) else {
        ctx.refuse("You can't go that way.");
        return;
    };
    let action = crate::affordances::go_action(ctx.actor(), exit, destination);
    crate::affordances::perform_command(ctx, &action, "You can't go that way.");
}

/// Marks an exit that cannot be traversed: the minimal door/lock primitive and the
/// state the `go` affordance's guard refuses on. Zero-sized on purpose, it is the simple
/// always-impassable case (a sealed or one-way passage). Data-carrying locks (a
/// required key, a difficulty for a skill check) are a later design that adds its
/// own components that guard also reads, not fields bolted on here. Registered
/// (see [`crate::systems::register`]) so a locked exit survives a reload.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub(crate) struct Locked;

impl NamedComponent for Locked {
    const TAG: &'static str = "locked";
}
