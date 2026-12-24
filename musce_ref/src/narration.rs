//! Capture the evidence for each body before it can move or lose sight of the action.
use std::sync::Arc;

use musce::action::{Ctx, EventBatch, NarrationCtx, Present, RenderNode, Settings};
use musce::wire::EventKind;
use musce::world::{Controls, EntityId, Locus, World};

use crate::kinds::{Creature, Player};
use crate::perception::{Hearing, Sight};

pub(crate) fn visit_witnesses(
    world: &World,
    room: EntityId,
    mut visit: impl FnMut(EntityId) -> bool,
) {
    // Keep one cursor per depth so a crowded room never copies the entire audience.
    let mut stack = vec![world.contents(room).iter().rev()];
    while let Some(children) = stack.last_mut() {
        let Some(&id) = children.next() else {
            stack.pop();
            continue;
        };
        if (world.has::<Player>(id)
            || world.has::<Creature>(id)
            || world.target_of::<Controls>(id).is_some())
            && !visit(id)
        {
            return;
        }
        if !world.has::<Locus>(id) && !world.contents(id).is_empty() {
            stack.push(world.contents(id).iter().rev());
        }
    }
}

struct Witness<T> {
    body: EntityId,
    subject: String,
    evidence: T,
}

pub(crate) struct Witnesses<T>(Vec<Witness<T>>);

impl Witnesses<()> {
    pub fn listeners(world: &World, speaker: EntityId) -> Self {
        let hearing = world.resource::<Hearing>();
        Self::capture_with_limit(world, speaker, EventBatch::LIMIT, |body| {
            if hearing.is_some_and(|rule| !(rule.0)(world, body, speaker)) {
                return None;
            }
            let label = Sight::new(world, body)
                .label(speaker)
                .unwrap_or_else(|| "Someone".into());
            Some((label, ()))
        })
    }
}

impl<T> Witnesses<T> {
    pub fn capture(
        world: &World,
        subject: EntityId,
        except: &[EntityId],
        evidence: impl Fn(&Sight<'_>) -> T,
    ) -> Self {
        Self::capture_with_limit(world, subject, EventBatch::LIMIT, |body| {
            if except.contains(&body) {
                return None;
            }
            let sight = Sight::new(world, body);
            let label = sight
                .appearance(subject)?
                .label()
                .unwrap_or_else(|| "something".into());
            Some((label, evidence(&sight)))
        })
    }

    fn capture_with_limit(
        world: &World,
        subject: EntityId,
        limit: usize,
        view: impl Fn(EntityId) -> Option<(String, T)>,
    ) -> Self {
        let mut witnesses = Vec::new();
        if let Some(room) = world.enclosing_locus(subject) {
            visit_witnesses(world, room, |body| {
                if body != subject
                    && let Some((subject, evidence)) = view(body)
                {
                    witnesses.push(Witness {
                        body,
                        subject,
                        evidence,
                    });
                }
                // The first excess view triggers the same staging error as any other event.
                witnesses.len() <= limit
            });
        }
        Self(witnesses)
    }

    pub fn narrate(&self, ctx: &mut NarrationCtx<'_>, action: impl Fn(&T) -> Activity) {
        for witness in &self.0 {
            narrate_to(
                ctx,
                witness.body,
                witness.subject.clone(),
                action(&witness.evidence),
            );
        }
    }
}

pub(crate) fn narrate_to(
    ctx: &mut NarrationCtx<'_>,
    body: EntityId,
    subject: String,
    activity: Activity,
) {
    let view = Observation { subject, activity };
    if ctx.world.has::<Creature>(body) {
        ctx.observe_entity(body, EventKind::Narration, view);
    } else {
        ctx.present_entity(body, EventKind::Narration, view);
    }
}

pub(crate) fn announce_to(ctx: &mut Ctx<'_>, body: EntityId, subject: String, activity: Activity) {
    let view = Observation { subject, activity };
    if ctx.world.has::<Creature>(body) {
        ctx.observe_entity(body, EventKind::Narration, view);
    } else {
        ctx.present_entity(body, EventKind::Narration, view);
    }
}

pub(crate) fn announce(
    ctx: &mut Ctx<'_>,
    subject: EntityId,
    except: &[EntityId],
    action: impl Fn(&Sight<'_>) -> Activity,
) {
    for witness in Witnesses::capture(ctx.world, subject, except, action).0 {
        announce_to(ctx, witness.body, witness.subject, witness.evidence);
    }
}

pub(crate) struct Observation {
    pub subject: String,
    pub activity: Activity,
}

pub(crate) enum Activity {
    Said(Arc<str>),
    Told(String),
    WavedAtYou,
    Received(String),
    Struck(u16),
    StruckDown,
    Waved(Option<String>),
    Gave { item: String, recipient: String },
    Put { item: String, container: String },
    Took(String),
    TookFrom { item: String, container: String },
    Dropped(String),
    Ate(String),
    Hit { target: String, fatal: bool },
    Left(Option<String>),
    Arrived,
    WentStill,
    Stirred,
}

impl Present for Observation {
    fn render(&self, _: &Settings) -> RenderNode {
        use Activity::*;
        use RenderNode::{Inline, Mention, Text};
        let mut nodes = vec![Mention(self.subject.clone())];
        let text = |s: &str| Text(s.into());
        let mention = |s: &String| Mention(s.clone());
        match &self.activity {
            Said(words) => nodes.push(Text(format!(" says, \"{words}\""))),
            Told(words) => nodes.push(Text(format!(" tells you, \"{words}\""))),
            WavedAtYou => nodes.push(text(" waves at you.")),
            Received(item) => nodes.extend([text(" gives you "), mention(item), text(".")]),
            StruckDown => nodes.push(text(" strikes you down.")),
            Struck(damage) => nodes.push(Text(format!(" hits you for {damage} damage."))),
            Waved(None) => nodes.push(text(" waves.")),
            Waved(Some(target)) => nodes.extend([text(" waves at "), mention(target), text(".")]),
            Gave { item, recipient } => nodes.extend([
                text(" gives "),
                mention(item),
                text(" to "),
                mention(recipient),
                text("."),
            ]),
            Put { item, container } => nodes.extend([
                text(" puts "),
                mention(item),
                text(" in "),
                mention(container),
                text("."),
            ]),
            TookFrom { item, container } => nodes.extend([
                text(" takes "),
                mention(item),
                text(" from "),
                mention(container),
                text("."),
            ]),
            Took(item) => nodes.extend([text(" takes "), mention(item), text(".")]),
            Dropped(item) => nodes.extend([text(" drops "), mention(item), text(".")]),
            Ate(item) => nodes.extend([text(" eats "), mention(item), text(".")]),
            Hit {
                target,
                fatal: true,
            } => nodes.extend([text(" strikes "), mention(target), text(" down.")]),
            Hit {
                target,
                fatal: false,
            } => nodes.extend([text(" hits "), mention(target), text(".")]),
            Left(Some(direction)) => {
                nodes.extend([text(" leaves "), mention(direction), text(".")])
            }
            Left(None) => nodes.push(text(" leaves.")),
            Arrived => nodes.push(text(" arrives.")),
            WentStill => nodes.push(text(" goes still, eyes distant.")),
            Stirred => nodes.push(text(" stirs and looks around.")),
        }
        Inline(nodes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use musce::world::EntityBuilder;

    #[test]
    fn crowded_rooms_stop_at_the_first_excess_witness() {
        let mut world = World::new();
        crate::systems::register(&mut world);
        let mut room = EntityBuilder::new();
        room.add(Locus);
        let room = world.spawn(room).unwrap();
        let subject = crate::witness(&mut world, room);
        for _ in 0..5 {
            crate::witness(&mut world, room);
        }
        let witnesses =
            Witnesses::capture_with_limit(&world, subject, 1, |_| Some(("speaker".into(), ())));
        assert_eq!(witnesses.0.len(), 2);
    }
}
