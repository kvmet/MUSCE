//! Private observations and the room view shared with movement.

use RenderNode::{Heading, Inline, Lines, List, Mention, Paragraphs, Text};
use musce::InteractionCtx;
use musce::action::schema::UsagePart;
use musce::action::{Ctx, OfferStatus, Present, RenderNode, SCREENREADER, Settings};
use musce::wire::EventKind;
use musce::world::{EntityId, Locus, World};

use crate::exits::ExitQueries;
use crate::kinds::Container;
use crate::names;
use crate::perception::Sight;

/// `look`, `look [at] <target>`, or `look in <container>`.
pub fn look(ctx: &mut Ctx, args: &str) {
    let args = args.trim();
    if args.is_empty() {
        match describe_room(ctx.world, ctx.actor()) {
            Some(room) => ctx.present_self(EventKind::Narration, room),
            None => ctx.feedback("You are nowhere."),
        }
        return;
    }

    let (first, rest) = args.split_once(char::is_whitespace).unwrap_or((args, ""));
    let inside = first.eq_ignore_ascii_case("in");
    let query = if inside || first.eq_ignore_ascii_case("at") {
        rest.trim_start()
    } else {
        args
    };
    if query.is_empty() {
        ctx.feedback(if inside {
            "Look in what?"
        } else {
            "Look at what?"
        });
        return;
    }
    let Some(target) = names::resolve_nearby(ctx.world, ctx.actor(), query) else {
        ctx.feedback("You don't see that here.");
        return;
    };
    let view = if inside {
        let Some(items) = visible_contents(ctx.world, ctx.actor(), target) else {
            ctx.feedback("You can't look inside that.");
            return;
        };
        Detail {
            actions: vec![],
            appearance: None,
            contents: Some(items),
        }
    } else {
        Detail {
            actions: vec![],
            appearance: Some(appearance(ctx.world, ctx.actor(), target)),
            contents: None,
        }
    };
    ctx.present_self(EventKind::Narration, view);
}

/// `examine <target>` / `x`: look closely at a nearby thing (an item, a creature,
/// an exit, or yourself, addressed as `me`) using the observer's description.
pub fn examine(ctx: &mut Ctx, args: &str) {
    let query = args.trim();
    if query.is_empty() {
        ctx.emit_self(EventKind::Feedback, "Examine what?");
        return;
    }
    let Some(target) = names::resolve_nearby(ctx.world, ctx.actor(), query) else {
        ctx.emit_self(EventKind::Feedback, "You don't see that here.");
        return;
    };
    ctx.present_self(
        EventKind::Narration,
        Detail {
            actions: commands(ctx, target, query),
            appearance: Some(appearance(ctx.world, ctx.actor(), target)),
            contents: visible_contents(ctx.world, ctx.actor(), target),
        },
    );
}

fn commands(ctx: &Ctx<'_>, target: EntityId, query: &str) -> Vec<RenderNode> {
    let interaction = InteractionCtx::new(ctx.world, ctx.affordances(), ctx.actor(), ctx.verdict());
    crate::pointing::policy()
        .classified_offers(&interaction, target)
        .into_iter()
        .map(|offer| {
            let partial = offer.proposal().partial();
            let usage = ctx
                .affordances()
                .schema(partial.affordance())
                .and_then(|s| s.discovery())
                .expect("reference offers come from discovery");
            let mut command = Vec::new();
            for part in usage {
                command.push(match part {
                    UsagePart::Literal(text) => Text((*text).into()),
                    UsagePart::Input(id) if id == partial.bindings()[0].parameter() => {
                        if partial.affordance().as_str() == crate::affordances::GO {
                            Mention(super::movement::exit_argument(query))
                        } else {
                            Mention(query.into())
                        }
                    }
                    UsagePart::Input(id) => Text(format!("<{id}>")),
                });
            }
            if let OfferStatus::Refused { reason } = offer.status() {
                command.push(Text(format!(" ({reason})")));
            }
            Inline(command)
        })
        .collect()
}

struct Detail {
    actions: Vec<RenderNode>,
    appearance: Option<String>,
    contents: Option<Vec<String>>,
}

impl Present for Detail {
    fn render(&self, settings: &Settings) -> RenderNode {
        let mut lines = Vec::new();
        if let Some(text) = &self.appearance {
            lines.push(Text(text.clone()));
        }
        if let Some(items) = &self.contents {
            lines.push(if items.is_empty() {
                Text("It is empty.".into())
            } else {
                let separator = if settings.get(&SCREENREADER) {
                    " and "
                } else {
                    ", "
                };
                named_list("It contains: ", items, separator, ".")
            });
        }
        if !self.actions.is_empty() {
            lines.push(Heading("Actions:".into()));
            lines.extend_from_slice(&self.actions);
        }
        Lines(lines)
    }
}

fn appearance(world: &World, viewer: EntityId, target: EntityId) -> String {
    let view = Sight::new(world, viewer)
        .appearance(target)
        .expect("resolved visible target");
    view.description.unwrap_or_else(|| {
        let label = view.name.unwrap_or_else(|| "something".into());
        format!("You see nothing special about {label}.")
    })
}

fn visible_contents(world: &World, viewer: EntityId, container: EntityId) -> Option<Vec<String>> {
    if !world.has::<Container>(container)
        || world.has::<Locus>(container)
        || world.enclosing_locus(container) != world.enclosing_locus(viewer)
    {
        return None;
    }
    let sight = Sight::new(world, viewer);
    Some(
        world
            .contents(container)
            .iter()
            .filter_map(|&e| sight.label(e))
            .collect(),
    )
}

/// `inventory` / `i`: list what the actor is holding.
pub fn inventory(ctx: &mut Ctx, _args: &str) {
    let sight = Sight::new(ctx.world, ctx.actor());
    let items: Vec<String> = ctx
        .world
        .contents(ctx.actor())
        .iter()
        .filter_map(|&e| sight.label(e))
        .collect();
    ctx.present_self(EventKind::Feedback, Inventory(items));
}

struct Inventory(Vec<String>);

impl Present for Inventory {
    fn render(&self, settings: &Settings) -> RenderNode {
        if self.0.is_empty() {
            Text("You are carrying nothing.".into())
        } else if settings.get(&SCREENREADER) {
            named_list("You are carrying ", &self.0, " and ", ".")
        } else {
            named_list("You are carrying: ", &self.0, ", ", ".")
        }
    }
}

pub(crate) struct RoomView {
    name: Option<String>,
    description: Option<String>,
    objects: Vec<String>,
    beings: Vec<String>,
    exits: Vec<String>,
}

pub(crate) fn describe_room(world: &World, viewer: EntityId) -> Option<RoomView> {
    let sight = Sight::new(world, viewer);
    let room = sight.room()?;
    let mut objects = Vec::new();
    let mut beings = Vec::new();
    for &entity in world.contents(room) {
        if entity == viewer {
            continue;
        }
        let Some(name) = sight.label(entity) else {
            continue;
        };
        if sight.is_being(entity) {
            beings.push(name);
        } else {
            objects.push(name);
        }
    }
    let view = sight.appearance(room)?;
    Some(RoomView {
        name: view.name,
        description: view.description,
        objects,
        beings,
        exits: world
            .exits_of(room)
            .iter()
            .filter_map(|&e| sight.appearance(e)?.name)
            .collect(),
    })
}

fn named_list(
    prefix: &str,
    items: &[String],
    last_separator: &'static str,
    suffix: &str,
) -> RenderNode {
    Inline(vec![
        Text(prefix.into()),
        List {
            items: items.to_vec(),
            last_separator,
        },
        Text(suffix.into()),
    ])
}

impl Present for RoomView {
    fn render(&self, settings: &Settings) -> RenderNode {
        let spoken = settings.get(&SCREENREADER);
        let mut intro = Vec::new();
        if let Some(name) = &self.name {
            let mut title = name.clone();
            if spoken && !title.ends_with(['.', '?', '!']) {
                title.push('.');
            }
            intro.push(Heading(title));
        }
        if let Some(description) = &self.description {
            intro.push(Text(description.clone()));
        }
        if intro.is_empty() {
            intro.push(Text("An indistinct space.".into()));
        }
        let mut sections = vec![Lines(intro)];
        let mut contents = Vec::new();
        if !self.objects.is_empty() {
            let label = if spoken { "Objects: " } else { "You see " };
            contents.push(named_list(label, &self.objects, " and ", "."));
        }
        if spoken && !self.beings.is_empty() {
            contents.push(named_list("Present: ", &self.beings, " and ", "."));
        } else {
            for name in &self.beings {
                let mut chars = name.chars();
                if let Some(first) = chars.next() {
                    let name = format!("{}{}", first.to_uppercase(), chars.as_str());
                    contents.push(Inline(vec![Mention(name), Text(" stands here.".into())]));
                }
            }
        }
        if !contents.is_empty() {
            sections.push(Lines(contents));
        }
        sections.push(if self.exits.is_empty() {
            Text(
                if spoken {
                    "Exits: none."
                } else {
                    "Exits: none"
                }
                .into(),
            )
        } else if spoken {
            named_list("Exits: ", &self.exits, " and ", ".")
        } else {
            named_list("Exits: ", &self.exits, ", ", "")
        });
        if spoken {
            Lines(sections)
        } else {
            Paragraphs(sections)
        }
    }
}
