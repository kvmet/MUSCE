//! App rules for hearing, visibility and recognition.
use musce::world::{Containment, Description, EntityId, Locus, World};

use crate::exits::LeadsFrom;
use crate::kinds::{Creature, Player};
use crate::names::Aliases;

/// The listener and speaker already share a room.
pub(crate) struct Hearing(pub fn(&World, EntityId, EntityId) -> bool);
pub(crate) struct Visibility(pub fn(&World, EntityId, EntityId) -> bool);
pub(crate) struct Recognition(pub fn(&World, EntityId, EntityId) -> Appearance);

/// The resolver and the renderer must use the same observer's vocabulary.
#[derive(Default)]
pub(crate) struct Appearance {
    pub name: Option<String>,
    pub aliases: Vec<String>,
    pub description: Option<String>,
    pub share_id: bool,
}

impl Appearance {
    pub fn ordinary(world: &World, id: EntityId) -> Self {
        Self {
            name: world.name_of(id),
            aliases: world
                .get::<Aliases>(id)
                .map(|a| a.0.clone())
                .unwrap_or_default(),
            description: world.get::<Description>(id).map(|d| d.0.clone()),
            share_id: true,
        }
    }

    pub fn label(self) -> Option<String> {
        self.name.or(self.description)
    }
}

pub(crate) struct Sight<'a> {
    world: &'a World,
    actor: EntityId,
    room: Option<EntityId>,
    visibility: Option<&'a Visibility>,
    recognition: Option<&'a Recognition>,
}

impl<'a> Sight<'a> {
    pub fn new(world: &'a World, actor: EntityId) -> Self {
        Self {
            world,
            actor,
            room: world.enclosing_locus(actor),
            visibility: world.resource::<Visibility>(),
            recognition: world.resource::<Recognition>(),
        }
    }

    pub fn room(&self) -> Option<EntityId> {
        self.room
    }

    pub fn root(&self) -> EntityId {
        self.room.unwrap_or(self.actor)
    }

    /// The planner also watches places outside the current room.
    pub fn visible_in_place(&self, id: EntityId) -> bool {
        id == self.actor
            || id == self.root()
            || self
                .visibility
                .is_none_or(|rule| (rule.0)(self.world, self.actor, id))
    }

    fn in_scope(&self, id: EntityId, allowed: impl Fn(EntityId) -> bool) -> bool {
        if !self.world.contains(id) {
            return false;
        }
        if id == self.actor || id == self.root() {
            return true;
        }
        if !allowed(id) {
            return false;
        }
        // A relation can expose an exit without exposing its physical container.
        if self.room.is_some() && self.world.target_of::<LeadsFrom>(id) == self.room {
            return true;
        }
        for parent in self.world.ancestors::<Containment>(id) {
            if parent == self.root() {
                return true;
            }
            if self.world.has::<Locus>(parent) || !allowed(parent) {
                break;
            }
        }
        false
    }

    pub fn visible(&self, id: EntityId) -> bool {
        self.in_scope(id, |entity| self.visible_in_place(entity))
    }

    /// A child ID must not expose a private path through the snapshot tree.
    pub fn can_reference(&self, id: EntityId) -> bool {
        self.visible(id)
            && self.recognition.is_none_or(|rule| {
                self.in_scope(id, |entity| {
                    entity == self.actor || (rule.0)(self.world, self.actor, entity).share_id
                })
            })
    }

    pub fn is_being(&self, id: EntityId) -> bool {
        self.world.has::<Creature>(id) || self.world.has::<Player>(id)
    }

    pub fn appearance(&self, id: EntityId) -> Option<Appearance> {
        if !self.visible(id) {
            return None;
        }
        Some(match self.recognition {
            Some(rule) => (rule.0)(self.world, self.actor, id),
            None => Appearance::ordinary(self.world, id),
        })
    }

    pub fn label(&self, id: EntityId) -> Option<String> {
        self.appearance(id)?.label()
    }

    pub fn person(&self, id: EntityId) -> String {
        self.label(id).unwrap_or_else(|| "someone".into())
    }

    pub fn display_name(&self, id: EntityId) -> String {
        self.label(id).unwrap_or_else(|| "something".into())
    }
}
