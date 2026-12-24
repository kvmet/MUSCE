//! Private observations and the room view shared with movement.

use RenderNode::{Heading, Inline, Lines, List, Mention, Paragraphs, Text};
use musce::action::{Ctx, Present, RenderNode, SCREENREADER, Settings};
use musce::wire::EventKind;
use musce::world::{Description, EntityId, Locus, World};

use crate::exits::ExitQueries;
use crate::kinds::{Container, Creature, Player};
use crate::names::{self, display_name, short_name};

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
            appearance: None,
            contents: Some(items),
        }
    } else {
        Detail {
            appearance: Some(appearance(ctx.world, target)),
            contents: None,
        }
    };
    ctx.present_self(EventKind::Narration, view);
}

/// `examine <target>` / `x`: look closely at a nearby thing (an item, a creature,
/// an exit, or yourself, addressed as `me`). Reveals its `Description`; a thing
/// carrying only a name gets a plain acknowledgement.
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
            appearance: Some(appearance(ctx.world, target)),
            contents: visible_contents(ctx.world, ctx.actor(), target),
        },
    );
}

struct Detail {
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
        Lines(lines)
    }
}

fn appearance(world: &World, target: EntityId) -> String {
    description(world, target).unwrap_or_else(|| {
        format!(
            "You see nothing special about {}.",
            display_name(world, target)
        )
    })
}

fn visible_contents(world: &World, viewer: EntityId, container: EntityId) -> Option<Vec<String>> {
    if !world.has::<Container>(container)
        || world.has::<Locus>(container)
        || world.enclosing_locus(container) != world.enclosing_locus(viewer)
    {
        return None;
    }
    Some(
        world
            .contents(container)
            .iter()
            .filter_map(|&e| short_name(world, e))
            .collect(),
    )
}

/// `inventory` / `i`: list what the actor is holding.
pub fn inventory(ctx: &mut Ctx, _args: &str) {
    let items: Vec<String> = ctx
        .world
        .contents(ctx.actor())
        .iter()
        .copied()
        .filter_map(|e| short_name(ctx.world, e))
        .collect();
    if items.is_empty() {
        ctx.emit_self(EventKind::Feedback, "You are carrying nothing.");
    } else {
        ctx.emit_self(
            EventKind::Feedback,
            format!("You are carrying: {}.", items.join(", ")),
        );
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
    let room = world.enclosing_locus(viewer)?;
    let mut objects = Vec::new();
    let mut beings = Vec::new();
    for &entity in world.contents(room) {
        if entity == viewer {
            continue;
        }
        let Some(name) = short_name(world, entity) else {
            continue;
        };
        if world.has::<Creature>(entity) || world.has::<Player>(entity) {
            beings.push(name);
        } else {
            objects.push(name);
        }
    }
    Some(RoomView {
        name: world.name_of(room),
        description: description(world, room),
        objects,
        beings,
        exits: world
            .exits_of(room)
            .iter()
            .filter_map(|&e| world.name_of(e))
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

fn description(world: &World, entity: EntityId) -> Option<String> {
    world.get::<Description>(entity).map(|d| d.0.clone())
}
