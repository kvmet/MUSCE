//! The reads an evaluation makes (C-D1.3), from the live world or from a modeled
//! node. A node is the world plus a sparse delta, so a planning step copies only
//! the slots it changes.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use musce_core::{Containment, EntityId, Id, Locus, Relation, RelationError, World};

use super::{ComponentKind, EvaluationError, GaugeResult, StateRegistry};
use crate::GaugeId;
use crate::schema::GaugeRegionId;
use crate::schema::{ComponentId, RelationId};
use crate::{Abort, Meter};

mod sealed {
    pub trait Sealed {}
    impl Sealed for musce_core::World {}
    impl Sealed for super::Node<'_> {}
}

/// The state an evaluation reads: liveness, relation targets, component
/// presence, locus, and gauge readings. Registered tags are resolved through
/// `state`.
pub trait StateReads: sealed::Sealed {
    fn contains(&self, entity: EntityId) -> bool;

    /// Cost of scanning the backing identities, including node edits.
    fn live_scan_cost(&self) -> u64;

    /// Every live entity.
    fn live(&self) -> Vec<EntityId>;

    fn relation_target(
        &self,
        state: &StateRegistry,
        relation: &RelationId,
        source: EntityId,
    ) -> Result<Option<EntityId>, EvaluationError>;

    fn component_present(
        &self,
        state: &StateRegistry,
        component: &ComponentId,
        entity: EntityId,
    ) -> Result<bool, EvaluationError>;

    /// The nearest Locus-marked containment ancestor.
    fn locus(
        &self,
        state: &StateRegistry,
        entity: EntityId,
    ) -> Result<Option<EntityId>, EvaluationError> {
        match self.locus_metered(state, entity, &mut Meter::new(u64::MAX)) {
            Ok(result) => Ok(result),
            Err(Abort::Error(error)) => Err(error),
            Err(Abort::Exhausted) => unreachable!("a containment chain fits in the identity space"),
        }
    }

    /// The caller charges the slot read. Each ancestor costs one more unit.
    fn locus_metered(
        &self,
        state: &StateRegistry,
        entity: EntityId,
        meter: &mut Meter,
    ) -> Result<Option<EntityId>, Abort<EvaluationError>> {
        let containment = RelationId::new(Containment::TARGET_TAG).expect("static id");
        let marker =
            ComponentId::new(<Locus as musce_core::Component>::STORED_AS).expect("static id");
        let parent = |source| {
            self.relation_target(state, &containment, source)
                .map_err(Abort::Error)
        };
        let mut current = parent(entity)?;
        while let Some(ancestor) = current {
            meter.charge()?;
            if self
                .component_present(state, &marker, ancestor)
                .map_err(Abort::Error)?
            {
                return Ok(Some(ancestor));
            }
            current = parent(ancestor)?;
        }
        Ok(None)
    }

    fn gauge(&self, state: &StateRegistry, gauge: &GaugeId, entity: EntityId) -> GaugeResult {
        match self.gauge_metered(state, gauge, entity, &mut Meter::new(u64::MAX)) {
            Ok(result) => Ok(result),
            Err(Abort::Error(error)) => Err(error),
            Err(Abort::Exhausted) => Err(EvaluationError::Reader("gauge work overflow".into())),
        }
    }

    fn gauge_metered(
        &self,
        state: &StateRegistry,
        gauge: &GaugeId,
        entity: EntityId,
        meter: &mut Meter,
    ) -> Result<Option<GaugeRegionId>, Abort<EvaluationError>>;
}

impl StateReads for World {
    fn contains(&self, entity: EntityId) -> bool {
        World::contains(self, entity)
    }

    fn live_scan_cost(&self) -> u64 {
        self.entity_count() as u64
    }

    fn live(&self) -> Vec<EntityId> {
        self.query::<&Id>().iter().map(|id| id.0).collect()
    }

    fn relation_target(
        &self,
        state: &StateRegistry,
        relation: &RelationId,
        source: EntityId,
    ) -> Result<Option<EntityId>, EvaluationError> {
        state.read_relation(relation, self, source)
    }

    fn component_present(
        &self,
        state: &StateRegistry,
        component: &ComponentId,
        entity: EntityId,
    ) -> Result<bool, EvaluationError> {
        state.read_component(component, self, entity)
    }

    fn locus(
        &self,
        _state: &StateRegistry,
        entity: EntityId,
    ) -> Result<Option<EntityId>, EvaluationError> {
        Ok(self.enclosing_locus(entity))
    }

    fn gauge_metered(
        &self,
        state: &StateRegistry,
        gauge: &GaugeId,
        entity: EntityId,
        meter: &mut Meter,
    ) -> Result<Option<GaugeRegionId>, Abort<EvaluationError>> {
        state.project(gauge, entity, self, self, None, meter)
    }
}

/// A modeled state: `world` with a sparse set of changed slots. A slot the
/// delta does not name reads from `world`. A dead entity reads as absent,
/// with no relation targets and no components. A born entity has an id at or
/// above the world's frontier, so the world holds no state for it and it
/// takes its initial values from its template, if present.
#[derive(Clone)]
pub struct Node<'w> {
    world: &'w World,
    /// The next identity this node allocates (C-D3.4).
    pub(super) frontier: u64,
    pub(super) projections: Option<Arc<super::gauges::Projections<'w>>>,
    pub(super) gauge_edits: HashMap<(EntityId, GaugeId), Option<GaugeRegionId>>,
    pub(super) believed: HashMap<(EntityId, ComponentId), Arc<dyn std::any::Any + Send + Sync>>,
    pub(super) templates: HashMap<EntityId, Arc<super::RegisteredTemplate>>,
    pub(super) born: BTreeSet<EntityId>,
    pub(super) died: HashSet<EntityId>,
    pub(super) relations: HashMap<(EntityId, RelationId), Option<EntityId>>,
    pub(super) components: HashMap<(EntityId, ComponentId), bool>,
}

impl<'w> Node<'w> {
    pub(crate) fn set_relation(
        &mut self,
        source: EntityId,
        relation: RelationId,
        target: Option<EntityId>,
    ) {
        self.relations.insert((source, relation), target);
    }

    pub(crate) fn set_component(
        &mut self,
        entity: EntityId,
        component: ComponentId,
        present: bool,
    ) {
        self.components.insert((entity, component), present);
    }

    pub(crate) fn kill(&mut self, entity: EntityId) {
        self.died.insert(entity);
    }

    /// Allocate `count` live, empty identities from the frontier, or `None`
    /// when the identity space cannot hold them.
    pub(crate) fn allocate(&mut self, count: usize) -> Option<Vec<EntityId>> {
        let end = self.frontier.checked_add(u64::try_from(count).ok()?)?;
        let ids: Vec<EntityId> = (self.frontier..end).map(EntityId).collect();
        self.born.extend(&ids);
        self.frontier = end;
        Some(ids)
    }

    pub(crate) fn world(&self) -> &'w World {
        self.world
    }

    /// `target`'s live sources in the relation stored under `tag`: the world's
    /// sources that no override moves away, plus the overrides that point at
    /// `target`.
    pub(crate) fn sources_by_tag(
        &self,
        tag: &RelationId,
        target: EntityId,
        meter: &mut Meter,
    ) -> Result<Vec<EntityId>, Abort<RelationError>> {
        let indexed = self
            .world
            .sources_by_tag(target, tag.as_str())
            .map_err(Abort::Error)?;
        meter.charge_n(indexed.len() as u64)?;
        meter.charge_n(self.relations.len() as u64)?;
        let mut sources: Vec<EntityId> = indexed
            .iter()
            .copied()
            .filter(|&source| {
                self.contains(source) && self.relation_override(source, tag).is_none()
            })
            .collect();
        sources.extend(
            self.relations
                .iter()
                .filter(|((source, relation), new)| {
                    relation == tag && **new == Some(target) && self.contains(*source)
                })
                .map(|((source, _), _)| *source),
        );
        sources.sort();
        Ok(sources)
    }

    /// Whether `entity` is live and carries the Locus marker.
    pub(crate) fn marked(&self, entity: EntityId) -> bool {
        if !self.contains(entity) {
            return false;
        }
        let marker =
            ComponentId::new(<Locus as musce_core::Component>::STORED_AS).expect("static id");
        self.components
            .get(&(entity, marker))
            .copied()
            .unwrap_or_else(|| self.world.has::<Locus>(entity))
    }

    /// The target of `source` in the relation stored under `tag`, for any
    /// relation the world registers.
    pub(crate) fn target_by_tag(
        &self,
        tag: &RelationId,
        source: EntityId,
    ) -> Result<Option<EntityId>, RelationError> {
        let base = self.world.target_by_tag(source, tag.as_str())?;
        if !self.contains(source) {
            return Ok(None);
        }
        Ok(self.relation_override(source, tag).unwrap_or(base))
    }
}

impl<'w> Node<'w> {
    /// The first unallocated identity in this modeled state.
    pub fn frontier(&self) -> u64 {
        self.frontier
    }

    /// Replay charges cumulative edits, so even a redundant belief changes its work.
    pub fn is_live_root(&self) -> bool {
        self.frontier == self.world.next_id()
            && self.born.is_empty()
            && self.died.is_empty()
            && self.templates.is_empty()
            && self.relations.is_empty()
            && self.components.is_empty()
            && self.believed.is_empty()
            && self.gauge_edits.is_empty()
    }

    /// The node that reads exactly as `world`.
    pub fn new(world: &'w World) -> Self {
        Node {
            world,
            frontier: world.next_id(),
            projections: None,
            gauge_edits: HashMap::new(),
            believed: HashMap::new(),
            templates: HashMap::new(),
            born: BTreeSet::new(),
            died: HashSet::new(),
            relations: HashMap::new(),
            components: HashMap::new(),
        }
    }

    fn relation_override(
        &self,
        source: EntityId,
        relation: &RelationId,
    ) -> Option<Option<EntityId>> {
        self.relations.get(&(source, relation.clone())).copied()
    }
}

impl StateReads for Node<'_> {
    fn contains(&self, entity: EntityId) -> bool {
        (self.world.contains(entity) || self.born.contains(&entity)) && !self.died.contains(&entity)
    }

    fn live_scan_cost(&self) -> u64 {
        self.world.live_scan_cost() + self.born.len() as u64
    }

    fn live(&self) -> Vec<EntityId> {
        let mut live = self.world.live();
        live.extend(&self.born);
        live.retain(|entity| !self.died.contains(entity));
        live
    }

    fn relation_target(
        &self,
        state: &StateRegistry,
        relation: &RelationId,
        source: EntityId,
    ) -> Result<Option<EntityId>, EvaluationError> {
        let base = state.read_relation(relation, self.world, source)?;
        if !self.contains(source) {
            return Ok(None);
        }
        Ok(self.relation_override(source, relation).unwrap_or(base))
    }

    fn component_present(
        &self,
        state: &StateRegistry,
        component: &ComponentId,
        entity: EntityId,
    ) -> Result<bool, EvaluationError> {
        let base = state.read_component(component, self.world, entity)?;
        if !self.contains(entity) {
            return Ok(false);
        }
        Ok(match state.component_kind(component)? {
            ComponentKind::Identity => true,
            ComponentKind::RelationLink(tag) => {
                let relation = RelationId::new(tag).expect("a registered link tag is a valid id");
                match self.relation_override(entity, &relation) {
                    Some(target) => target.is_some(),
                    None => base,
                }
            }
            ComponentKind::Stored => self
                .components
                .get(&(entity, component.clone()))
                .copied()
                .unwrap_or(base),
        })
    }

    fn gauge_metered(
        &self,
        state: &StateRegistry,
        gauge: &GaugeId,
        entity: EntityId,
        meter: &mut Meter,
    ) -> Result<Option<GaugeRegionId>, Abort<EvaluationError>> {
        state.project(gauge, entity, self, self.world, Some(self), meter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use musce_core::{Description, EntityBuilder, NamedComponent, RelTarget};

    use crate::Gate;
    use crate::schema::{
        Action, AffordanceId, AffordanceSchema, Condition, Formula, Local, LocalId, OptionalEntity,
        Resolution, Term, Value, ValueSort,
    };
    use crate::state::{GaugeKind, WitnessDomain};

    struct Fixture {
        world: World,
        state: StateRegistry,
        hall: EntityId,
        cellar: EntityId,
        bag: EntityId,
        coin: EntityId,
        hero: EntityId,
        gone: EntityId,
    }

    fn spawn(world: &mut World, locus: bool, description: Option<&str>) -> EntityId {
        let mut builder = EntityBuilder::new();
        if locus {
            builder.add(Locus);
        }
        if let Some(text) = description {
            builder.add(Description(text.into()));
        }
        world.spawn(builder).unwrap()
    }

    fn fixture() -> Fixture {
        let mut world = World::new();
        let hall = spawn(&mut world, true, None);
        let cellar = spawn(&mut world, true, None);
        let bag = spawn(&mut world, false, None);
        let coin = spawn(&mut world, false, None);
        let hero = spawn(&mut world, false, Some("hero"));
        let gone = spawn(&mut world, false, None);
        world.move_entity(bag, hall).unwrap();
        world.move_entity(coin, bag).unwrap();
        world.move_entity(hero, hall).unwrap();
        world.despawn(gone);

        let mut state = StateRegistry::new();
        state.register_component::<Description>().unwrap();
        state.register_component::<Id>().unwrap();
        state
            .register_component::<RelTarget<Containment>>()
            .unwrap();
        state
            .register_gauge(
                GaugeId::new("length"),
                GaugeKind::Measure,
                [GaugeRegionId::new("any").unwrap()],
                |world, entity| {
                    Ok(world
                        .get::<Description>(entity)
                        .map(|_| GaugeRegionId::new("any").unwrap()))
                },
            )
            .unwrap();
        Fixture {
            world,
            state,
            hall,
            cellar,
            bag,
            coin,
            hero,
            gone,
        }
    }

    fn containment() -> RelationId {
        RelationId::new(Containment::TARGET_TAG).unwrap()
    }

    fn component(tag: &str) -> ComponentId {
        ComponentId::new(tag).unwrap()
    }

    fn sorted(mut ids: Vec<EntityId>) -> Vec<EntityId> {
        ids.sort();
        ids
    }

    /// Every read the evaluator makes, at `reads`, for each entity in `fx`.
    fn all_reads<S: StateReads>(fx: &Fixture, reads: &S) -> Vec<String> {
        let entities = [fx.hall, fx.cellar, fx.bag, fx.coin, fx.hero, fx.gone];
        let mut out = vec![format!("{:?}", sorted(reads.live()))];
        for entity in entities {
            out.push(format!(
                "{entity:?} live={} in={:?} locus={:?}",
                reads.contains(entity),
                reads.relation_target(&fx.state, &containment(), entity),
                reads.locus(&fx.state, entity),
            ));
            for id in fx.state.component_ids() {
                out.push(format!(
                    "{entity:?} {id}={:?}",
                    reads.component_present(&fx.state, id, entity)
                ));
            }
        }
        out
    }

    #[test]
    fn a_node_without_changes_reads_as_its_world() {
        let fx = fixture();
        assert_eq!(
            all_reads(&fx, &Node::new(&fx.world)),
            all_reads(&fx, &fx.world)
        );
    }

    #[test]
    fn a_changed_slot_reads_from_the_delta_and_the_world_is_unchanged() {
        let fx = fixture();
        let before = all_reads(&fx, &fx.world);
        let mut node = Node::new(&fx.world);
        node.set_relation(fx.bag, containment(), Some(fx.cellar));
        node.set_relation(fx.hero, containment(), None);
        node.set_component(fx.hero, component(Description::TAG), false);

        assert_eq!(node.locus(&fx.state, fx.coin), Ok(Some(fx.cellar)));
        assert_eq!(node.locus(&fx.state, fx.hero), Ok(None));
        let link = component(Containment::TARGET_TAG);
        assert_eq!(node.component_present(&fx.state, &link, fx.hero), Ok(false));
        assert_eq!(node.component_present(&fx.state, &link, fx.bag), Ok(true));
        assert_eq!(
            node.component_present(&fx.state, &component(Description::TAG), fx.hero),
            Ok(false)
        );
        assert_eq!(all_reads(&fx, &fx.world), before);
    }

    #[test]
    fn a_dead_entity_reads_as_absent_with_no_state() {
        let fx = fixture();
        let mut node = Node::new(&fx.world);
        node.kill(fx.hero);

        assert!(!node.contains(fx.hero));
        assert!(!node.live().contains(&fx.hero));
        assert_eq!(
            node.relation_target(&fx.state, &containment(), fx.hero),
            Ok(None)
        );
        for id in fx.state.component_ids() {
            assert_eq!(node.component_present(&fx.state, id, fx.hero), Ok(false));
        }
        assert_eq!(node.locus(&fx.state, fx.hero), Ok(None));
    }

    #[test]
    fn unknown_vocabulary_is_an_error_at_a_node_even_for_a_dead_entity() {
        let fx = fixture();
        let mut node = Node::new(&fx.world);
        node.kill(fx.hero);
        let missing = RelationId::new("missing").unwrap();
        assert_eq!(
            node.relation_target(&fx.state, &missing, fx.hero),
            Err(EvaluationError::UnknownRelation(missing))
        );
        let missing = component("missing");
        assert_eq!(
            node.component_present(&fx.state, &missing, fx.hero),
            Err(EvaluationError::UnknownComponent(missing))
        );
    }

    #[test]
    fn an_opaque_reader_requires_a_projection_at_a_node() {
        let fx = fixture();
        let length = GaugeId::new("length");
        assert!(
            fx.world
                .gauge(&fx.state, &length, fx.hero)
                .unwrap()
                .is_some()
        );
        assert_eq!(
            Node::new(&fx.world).gauge(&fx.state, &length, fx.hero),
            Err(EvaluationError::GaugeAtModeledState(length))
        );
    }

    #[test]
    fn a_guard_evaluates_at_a_node_through_the_same_evaluator() {
        let fx = fixture();
        let schema = AffordanceSchema::guaranteed(
            AffordanceId::new("test").unwrap(),
            "Test",
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Gate::Open,
            Resolution::Deterministic,
        );
        let action = Action::new(schema.id().clone(), fx.hero, Vec::new());
        let thing = LocalId::new("thing").unwrap();
        let something_in_cellar = Formula::new(
            vec![Local::new(thing.clone(), ValueSort::Entity)],
            vec![Condition::LocusOf {
                entity: Term::Local(thing),
                locus: OptionalEntity::Is(Term::Constant(Value::Entity(fx.cellar))),
            }],
        );
        let evaluate = |reads: &dyn StateReads, domain| {
            fx.state.evaluate_metered(
                &something_in_cellar,
                &schema,
                &action,
                None,
                reads,
                domain,
                &mut Meter::new(u64::MAX),
            )
        };
        let mut node = Node::new(&fx.world);
        node.set_relation(fx.bag, containment(), Some(fx.cellar));

        assert_eq!(evaluate(&fx.world, WitnessDomain::Live), Ok(false));
        assert_eq!(evaluate(&node, WitnessDomain::Live), Ok(true));
        let known = [fx.coin];
        assert_eq!(evaluate(&node, WitnessDomain::LiveKnown(&known)), Ok(true));
        node.kill(fx.coin);
        node.kill(fx.bag);
        assert_eq!(evaluate(&node, WitnessDomain::LiveKnown(&known)), Ok(false));
        assert!(!matches!(
            evaluate(&node, WitnessDomain::Live),
            Err(Abort::Exhausted)
        ));
    }
}
