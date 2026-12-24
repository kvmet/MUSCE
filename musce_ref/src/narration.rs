//! Capture the evidence for each body before it can move or lose sight of the action.
use std::sync::Arc;

use musce::action::{Ctx, NarrationCtx, Present, RenderNode, Settings};
use musce::wire::EventKind;
use musce::world::{Containment, Controls, EntityId, Locus, Walk, World};

use crate::kinds::{Creature, Player};
use crate::perception::Sight;

pub(crate) fn visit_witnesses(world: &World, room: EntityId, mut visit: impl FnMut(EntityId)) {
    world.walk_descendants::<Containment>(room, |id| {
        if world.has::<Player>(id)
            || world.has::<Creature>(id)
            || world.target_of::<Controls>(id).is_some()
        {
            visit(id);
        }
        if world.has::<Locus>(id) {
            Walk::Prune
        } else {
            Walk::Descend
        }
    });
}

struct Witness<T> {
    body: EntityId,
    subject: String,
    evidence: T,
}

pub(crate) struct Witnesses<T>(Vec<Witness<T>>);

impl<T> Witnesses<T> {
    pub fn capture(
        world: &World,
        subject: EntityId,
        except: &[EntityId],
        evidence: impl Fn(&Sight<'_>) -> T,
    ) -> Self {
        let mut witnesses = Vec::new();
        if let Some(room) = world.enclosing_locus(subject) {
            visit_witnesses(world, room, |body| {
                if body == subject || except.contains(&body) {
                    return;
                }
                let sight = Sight::new(world, body);
                if let Some(view) = sight.appearance(subject) {
                    witnesses.push(Witness {
                        body,
                        subject: view.label().unwrap_or_else(|| "something".into()),
                        evidence: evidence(&sight),
                    });
                }
            });
        }
        Self(witnesses)
    }

    pub fn narrate(&self, ctx: &mut NarrationCtx<'_>, action: impl Fn(&T) -> Activity) {
        for witness in &self.0 {
            ctx.present_entity(
                witness.body,
                EventKind::Narration,
                Observation {
                    subject: witness.subject.clone(),
                    activity: action(&witness.evidence),
                },
            );
        }
    }
}

pub(crate) fn announce(
    ctx: &mut Ctx<'_>,
    subject: EntityId,
    except: &[EntityId],
    action: impl Fn(&Sight<'_>) -> Activity,
) {
    for witness in Witnesses::capture(ctx.world, subject, except, action).0 {
        ctx.present_entity(
            witness.body,
            EventKind::Narration,
            Observation {
                subject: witness.subject,
                activity: witness.evidence,
            },
        );
    }
}

struct Observation {
    subject: String,
    activity: Activity,
}

pub(crate) enum Activity {
    Said(Arc<str>),
    Waved(Option<String>),
    Gave { item: String, recipient: String },
    Put { item: String, container: String },
    Took(String),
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
