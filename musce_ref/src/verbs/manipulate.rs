//! Object manipulation commands. Parsing and name resolution live here; the
//! app-owned canonical affordances own rules, mutation, and narration.

use musce::action::Ctx;

use crate::names::{self, Scope};

/// `take <item> [from <container>]` and `get` search one level only.
pub fn take(ctx: &mut Ctx, args: &str) {
    let args = args.trim();
    if args.is_empty() {
        ctx.refuse("Take what?");
        return;
    }
    let actor = ctx.actor();
    let action = if let Some((item, source)) = split_from(args) {
        if item.is_empty() || source.is_empty() {
            ctx.refuse("Take what from where? (take <item> from <container>)");
            return;
        }
        let Some(container) = names::reachable(ctx.world, actor, source) else {
            ctx.refuse("You don't see that here.");
            return;
        };
        if !crate::affordances::take_source(ctx.world, container) {
            ctx.refuse("You can't take things from that.");
            return;
        }
        let Some(item) = names::resolve(ctx.world, actor, Scope::Inside(container), item) else {
            ctx.refuse("You don't see that inside.");
            return;
        };
        crate::affordances::take_from_action(actor, item, container)
    } else {
        let Some(item) = names::resolve(ctx.world, actor, Scope::Room, args) else {
            ctx.refuse("You don't see that here.");
            return;
        };
        crate::affordances::take_action(actor, item)
    };
    crate::affordances::perform_command(ctx, &action, "You can't take that.");
}

fn split_from(args: &str) -> Option<(&str, &str)> {
    args.to_ascii_lowercase()
        .match_indices("from")
        .find_map(|(i, word)| {
            let item = &args[..i];
            let source = &args[i + word.len()..];
            ((item.is_empty() || item.ends_with(char::is_whitespace))
                && (source.is_empty() || source.starts_with(char::is_whitespace)))
            .then_some((item.trim(), source.trim()))
        })
}

/// `drop <item>`: put a held thing down into the current room. The verb owns the
/// parse and inventory-scoped resolution. Its destination is explicit in the
/// canonical action even though text derives it from the actor's locus.
pub fn drop(ctx: &mut Ctx, args: &str) {
    if args.trim().is_empty() {
        ctx.refuse("Drop what?");
        return;
    }
    let Some(target) = names::resolve(ctx.world, ctx.actor(), Scope::Inventory, args) else {
        ctx.refuse("You aren't carrying that.");
        return;
    };
    let Some(destination) = ctx.world.enclosing_locus(ctx.actor()) else {
        ctx.refuse("There is nowhere to drop it.");
        return;
    };
    let action = crate::affordances::drop_action(ctx.actor(), target, destination);
    crate::affordances::perform_command(ctx, &action, "You can't drop that.");
}
