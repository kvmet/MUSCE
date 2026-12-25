//! App templates supply initial values. Explicit clauses constrain the final state.

use super::*;
use crate::ApplyError;
use crate::schema::{Effect, TemplateId};
use musce_core::{EntityBuilder, Focus, NamedComponent, RelationError, RelationRole};
use std::any::Any;
use std::collections::BTreeMap;
use std::sync::Arc;

trait Seed: Any + Send + Sync {
    fn add(&self, builder: &mut EntityBuilder);
}

impl<C: NamedComponent + Clone> Seed for C {
    fn add(&self, builder: &mut EntityBuilder) {
        builder.add(self.clone());
    }
}

#[derive(Default)]
pub struct EntityTemplate {
    components: Vec<(&'static str, Box<dyn Seed>)>,
    links: Vec<(&'static str, TypeId, EntityId)>,
    opaque: Vec<(GaugeId, GaugeRegionId)>,
}

impl EntityTemplate {
    pub fn new() -> Self {
        Self::default()
    }

    /// Each clone must be independent of the prototype and other instances.
    pub fn with<C: NamedComponent + Clone>(mut self, value: C) -> Self {
        self.components.push((C::TAG, Box::new(value)));
        self
    }

    pub fn link<R: Relation>(mut self, target: EntityId) -> Self {
        self.links.push((R::TARGET_TAG, TypeId::of::<R>(), target));
        self
    }

    /// The live reader uses the spawned components. Only prediction uses this default.
    pub fn opaque(mut self, gauge: GaugeId, value: GaugeRegionId) -> Self {
        self.opaque.push((gauge, value));
        self
    }
}

pub(super) struct Link {
    pub(super) target: EntityId,
    registered: WorldCheck,
}

#[derive(Default)]
pub struct RegisteredTemplate {
    components: BTreeMap<ComponentId, Box<dyn Seed>>,
    pub(super) links: BTreeMap<RelationId, Link>,
    pub(super) opaque: HashMap<GaugeId, GaugeRegionId>,
}

impl RegisteredTemplate {
    pub fn link_targets(&self) -> impl Iterator<Item = (&RelationId, EntityId)> {
        self.links
            .iter()
            .map(|(relation, link)| (relation, link.target))
    }

    pub(super) fn components(&self) -> impl Iterator<Item = &ComponentId> {
        self.components.keys()
    }

    pub(super) fn component<C: NamedComponent>(&self, id: &ComponentId) -> Option<&C> {
        let seed: &dyn Any = self.components.get(id)?.as_ref();
        seed.downcast_ref()
    }

    pub fn spawn(&self, world: &mut World) -> Result<EntityId, ApplyError> {
        // All targets predate the source, so a new outgoing link cannot close a cycle.
        for (relation, link) in &self.links {
            if !(link.registered)(world) {
                return Err(RelationError::UnknownKind(relation.to_string()).into());
            }
            let target = link.target;
            if !world.contains(target) {
                return Err(RelationError::NoSuchEntity {
                    kind: relation.to_string(),
                    role: RelationRole::Target,
                    entity: target,
                }
                .into());
            }
        }
        let mut builder = EntityBuilder::new();
        for component in self.components.values() {
            component.add(&mut builder);
        }
        let entity = world.spawn(builder)?;
        for (relation, link) in &self.links {
            world.relate_tag(entity, link.target, relation.as_str())?;
        }
        Ok(entity)
    }
}

impl StateRegistry {
    pub fn register_template(
        &mut self,
        id: TemplateId,
        template: EntityTemplate,
    ) -> Result<(), StateRegistrationError> {
        let invalid = |reason: String| StateRegistrationError::InvalidTemplate {
            id: id.clone(),
            reason,
        };
        if self.templates.contains_key(&id) {
            return Err(invalid("duplicate template".into()));
        }
        let mut compiled = RegisteredTemplate::default();
        for (tag, seed) in template.components {
            let key = ComponentId::new(tag)?;
            if self
                .components
                .get(&key)
                .is_none_or(|entry| entry.rust_type != seed.as_ref().type_id())
            {
                return Err(invalid(format!("unregistered component type {tag}")));
            }
            if compiled.components.insert(key, seed).is_some() {
                return Err(invalid(format!("duplicate component {tag}")));
            }
        }
        for (tag, ty, target) in template.links {
            let key = RelationId::new(tag)?;
            let Some(entry) = self
                .relations
                .get(&key)
                .filter(|entry| entry.rust_type == ty)
            else {
                return Err(invalid(format!("unregistered relation type {tag}")));
            };
            if ty == TypeId::of::<Focus>() {
                return Err(invalid(
                    "a new controller has no controlled descendants to focus".into(),
                ));
            }
            let link = Link {
                target,
                registered: entry.registered,
            };
            if compiled.links.insert(key, link).is_some() {
                return Err(invalid(format!("duplicate link {tag}")));
            }
        }
        for (gauge, value) in template.opaque {
            self.value_index(&gauge, &value)
                .map_err(|e| invalid(e.to_string()))?;
            if !self.gauges[&gauge].is_opaque() {
                return Err(invalid(format!(
                    "cannot initialize derived gauge {}",
                    gauge.as_str()
                )));
            }
            if compiled.opaque.insert(gauge.clone(), value).is_some() {
                return Err(invalid(format!("duplicate gauge {}", gauge.as_str())));
            }
        }
        self.templates.insert(id, Arc::new(compiled));
        Ok(())
    }

    pub fn template(&self, id: &TemplateId) -> Option<&RegisteredTemplate> {
        self.templates.get(id).map(Arc::as_ref)
    }

    pub(super) fn missing_fixed_input(
        &self,
        component: &ComponentId,
        template: Option<&RegisteredTemplate>,
    ) -> bool {
        self.components
            .get(component)
            .is_some_and(|entry| !entry.fields.is_empty())
            && !template.is_some_and(|t| t.components.contains_key(component))
    }

    pub(crate) fn validate_templates(&self, schema: &AffordanceSchema) -> Result<(), String> {
        let contract = schema.contract();
        let created: HashSet<_> = contract
            .prediction()
            .effects()
            .filter_map(|e| match e {
                Effect::Create { result } => Some(result),
                _ => None,
            })
            .collect();
        let mut roles = HashSet::new();
        for (role, id) in &contract.templates {
            if !roles.insert(role) {
                return Err(format!("duplicate template for {role}"));
            }
            if !created.contains(role) {
                return Err(format!("template {id} needs a predicted Create for {role}"));
            }
            if self.template(id).is_none() {
                return Err(format!("unknown template {id}"));
            }
        }
        for effect in contract.prediction().effects() {
            if let Effect::SetComponent {
                entity: Term::Result(role),
                component,
            } = effect
                && created.contains(role)
                && self.missing_fixed_input(
                    component,
                    contract
                        .template_for(role.as_str())
                        .and_then(|id| self.template(id)),
                )
            {
                return Err(format!("missing fixed input {component} for {role}"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
