//! The sparse construction against a literal reading of C-D2.6 to C-D2.9 that
//! scans and revalidates the whole graph, over every small world and effect
//! list below.

use musce_core::{Cascade, Containment, Controls, Description, EntityBuilder, Focus, Id, Locus};
use musce_core::{NamedComponent, RelTarget, Relation, World};

use super::*;
use crate::schema::{AffordanceId, Parameter, ParameterMode, Resolution, Value, ValueSort};
use crate::{Abort, Gate, GaugeDirection, GaugeId, Meter};

mod create;
mod scenarios;

struct Likes;

impl Relation for Likes {
    const ACYCLIC: bool = false;
    const ON_TARGET_DESPAWN: Cascade = Cascade::Detach;
    const TARGET_TAG: &'static str = "likes";
}

/// A `DespawnSources` relation that permits cycles.
struct Holds;

impl Relation for Holds {
    const ACYCLIC: bool = false;
    const ON_TARGET_DESPAWN: Cascade = Cascade::DespawnSources;
    const TARGET_TAG: &'static str = "held_by";
}

/// An acyclic `DespawnSources` relation.
struct Part;

impl Relation for Part {
    const ACYCLIC: bool = true;
    const ON_TARGET_DESPAWN: Cascade = Cascade::DespawnSources;
    const TARGET_TAG: &'static str = "part_of";
}

/// Relation tags by index, with each relation's cascade.
const RELATIONS: [&str; R] = [
    Containment::TARGET_TAG,
    Controls::TARGET_TAG,
    Focus::TARGET_TAG,
    Likes::TARGET_TAG,
    Holds::TARGET_TAG,
    Part::TARGET_TAG,
];
const CASCADES: [Cascade; R] = [
    Cascade::Reparent,
    Cascade::Detach,
    Cascade::Detach,
    Cascade::Detach,
    Cascade::DespawnSources,
    Cascade::DespawnSources,
];
/// Relations whose acyclicity the construction validates.
const ACYCLIC: [usize; 3] = [CONTAINMENT, CONTROLS, PART];
const R: usize = 6;
const CONTAINMENT: usize = 0;
const CONTROLS: usize = 1;
const FOCUS: usize = 2;
const PART: usize = 5;
/// Stored component tags.
const COMPONENTS: [&str; 2] = [Description::TAG, <Locus as NamedComponent>::TAG];
/// Relations whose link component is registered.
const LINKED: [usize; 2] = [CONTAINMENT, 3];

/// Entities 0 to 2 are live and entity 3 is dead. Entities 4 and 5 are the
/// world's next two identities, unallocated until a Create binds them.
const N: usize = 6;
/// The entities the world allocated.
const WORLD: usize = 4;

#[derive(Clone, Copy, Debug)]
enum TestEffect {
    Set(usize, usize, usize),
    Clear(usize, usize),
    Add(usize, usize),
    Remove(usize, usize),
    Present(usize, usize),
    Absent(usize, usize),
    Live(usize),
    SetLocus(usize, usize),
    ClearLocus(usize),
    Destroy(usize),
    Kill(usize),
    /// Create the result parameter at this index. An entity index `WORLD + p`
    /// in another effect names result parameter `p`.
    Create(usize),
}

/// Every read of one state: liveness, each relation target, and each stored
/// component, by entity index.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Full {
    live: [bool; N],
    relations: [[Option<usize>; N]; R],
    components: [[bool; N]; 2],
}

struct Fixture {
    world: World,
    state: StateRegistry,
    ids: [EntityId; N],
}

fn rel(i: usize) -> RelationId {
    RelationId::new(RELATIONS[i]).unwrap()
}

fn comp(tag: &str) -> ComponentId {
    ComponentId::new(tag).unwrap()
}

/// A world over three live entities and one dead one, with the given
/// containment and Controls parents. Each controller with a Controls
/// descendant focuses its lowest-numbered one when `focus` is set.
fn fixture(containment: [Option<usize>; 3], controls: [Option<usize>; 3], focus: bool) -> Fixture {
    marked_fixture(containment, controls, focus, [false, true, false])
}

/// `fixture` with a Locus marker on each entity `marked` sets.
fn marked_fixture(
    containment: [Option<usize>; 3],
    controls: [Option<usize>; 3],
    focus: bool,
    marked: [bool; 3],
) -> Fixture {
    let mut world = World::new();
    world.register_relation::<Likes>();
    world.register_relation::<Holds>();
    world.register_relation::<Part>();
    let ids: [EntityId; N] = std::array::from_fn(|i| {
        if i >= WORLD {
            return EntityId(world.next_id() + (i - WORLD) as u64);
        }
        let mut builder = EntityBuilder::new();
        if i == 0 {
            builder.add(Description("zero".into()));
        }
        if i < 3 && marked[i] {
            builder.add(Locus);
        }
        world.spawn(builder).unwrap()
    });
    world.despawn(ids[3]);
    for s in 0..3 {
        if let Some(t) = containment[s] {
            world.relate::<Containment>(ids[s], ids[t]).unwrap();
        }
        if let Some(t) = controls[s] {
            world.relate::<Controls>(ids[s], ids[t]).unwrap();
        }
    }
    world.relate::<Likes>(ids[0], ids[1]).unwrap();
    world.relate::<Likes>(ids[1], ids[0]).unwrap();
    world.relate::<Holds>(ids[0], ids[2]).unwrap();
    world.relate::<Holds>(ids[2], ids[0]).unwrap();
    if focus {
        for controller in 0..3 {
            let below = (0..3).find(|&t| {
                std::iter::successors(controls[t], |&p| controls[p]).any(|p| p == controller)
            });
            if let Some(t) = below {
                world.relate::<Focus>(ids[controller], ids[t]).unwrap();
            }
        }
    }

    let mut state = StateRegistry::new();
    state.register_relation::<Controls>().unwrap();
    state.register_relation::<Focus>().unwrap();
    state.register_relation::<Likes>().unwrap();
    state.register_relation::<Holds>().unwrap();
    state.register_relation::<Part>().unwrap();
    state.register_component::<Description>().unwrap();
    state.register_component::<Id>().unwrap();
    state
        .register_component::<RelTarget<Containment>>()
        .unwrap();
    state.register_component::<RelTarget<Likes>>().unwrap();
    state.validate_world(&world).unwrap();
    Fixture { world, state, ids }
}

fn read(fx: &Fixture, node: &Node<'_>) -> Full {
    let index = |id: Option<EntityId>| id.map(|id| fx.ids.iter().position(|&e| e == id).unwrap());
    let mut full = Full {
        live: [false; N],
        relations: [[None; N]; R],
        components: [[false; N]; 2],
    };
    for (e, &id) in fx.ids.iter().enumerate() {
        full.live[e] = node.contains(id);
        for r in 0..R {
            full.relations[r][e] = index(node.relation_target(&fx.state, &rel(r), id).unwrap());
        }
        for (c, tag) in COMPONENTS.iter().enumerate() {
            full.components[c][e] = node.component_present(&fx.state, &comp(tag), id).unwrap();
        }
    }
    full
}

fn made(p: usize) -> ParameterId {
    ParameterId::new(format!("made{p}")).unwrap()
}

fn schema_effect(fx: &Fixture, effect: TestEffect) -> Effect {
    let term = |e: usize| match e.checked_sub(WORLD) {
        Some(p) => Term::Result(made(p)),
        None => Term::Constant(Value::Entity(fx.ids[e])),
    };
    match effect {
        TestEffect::Set(r, s, t) => Effect::SetRelation {
            source: term(s),
            relation: rel(r),
            target: term(t),
        },
        TestEffect::Clear(r, s) => Effect::ClearRelation {
            source: term(s),
            relation: rel(r),
        },
        TestEffect::Add(c, e) => Effect::SetComponent {
            entity: term(e),
            component: comp(COMPONENTS[c]),
        },
        TestEffect::Remove(c, e) => Effect::RemoveComponent {
            entity: term(e),
            component: comp(COMPONENTS[c]),
        },
        TestEffect::Present(r, s) => Effect::SetComponent {
            entity: term(s),
            component: comp(RELATIONS[r]),
        },
        TestEffect::Absent(r, s) => Effect::RemoveComponent {
            entity: term(s),
            component: comp(RELATIONS[r]),
        },
        TestEffect::Live(e) => Effect::SetComponent {
            entity: term(e),
            component: comp(Id::TAG),
        },
        TestEffect::SetLocus(e, t) => Effect::SetLocus {
            entity: term(e),
            locus: term(t),
        },
        TestEffect::ClearLocus(e) => Effect::ClearLocus { entity: term(e) },
        TestEffect::Destroy(e) => Effect::Destroy { entity: term(e) },
        TestEffect::Kill(e) => Effect::RemoveComponent {
            entity: term(e),
            component: comp(Id::TAG),
        },
        TestEffect::Create(p) => Effect::Create { result: made(p) },
    }
}

/// Each created parameter's entity index: `WORLD` and up, in the order of the
/// parameter's last Create effect.
fn binding(effects: &[TestEffect]) -> Vec<(usize, usize)> {
    let mut order: Vec<usize> = Vec::new();
    for (at, &effect) in effects.iter().enumerate() {
        if let TestEffect::Create(p) = effect
            && !effects[at + 1..]
                .iter()
                .any(|&later| matches!(later, TestEffect::Create(q) if q == p))
        {
            order.push(p);
        }
    }
    order
        .into_iter()
        .enumerate()
        .map(|(at, p)| (p, WORLD + at))
        .collect()
}

/// The schema of `effects`, with one result parameter per created parameter,
/// in slots by parameter index.
fn schema_of(fx: &Fixture, effects: &[TestEffect]) -> AffordanceSchema {
    let mut created: Vec<usize> = binding(effects).iter().map(|&(p, _)| p).collect();
    created.sort();
    let results: Vec<Parameter> = created
        .iter()
        .enumerate()
        .map(|(slot, &p)| {
            Parameter::new(
                made(p),
                "made",
                ValueSort::Entity,
                ParameterMode::Result,
                slot as u16,
            )
            .unwrap()
        })
        .collect();
    AffordanceSchema::new(
        AffordanceId::new("test").unwrap(),
        "Test",
        results,
        Vec::new(),
        effects
            .iter()
            .map(|&e| schema_effect(fx, e))
            .collect::<Vec<_>>(),
        Gate::Open,
        Resolution::Deterministic,
    )
}

/// The successors the sparse construction builds, after checking that each
/// binds every created parameter as `binding` does.
fn sparse(fx: &Fixture, effects: &[TestEffect]) -> Vec<Full> {
    let schema = schema_of(fx, effects);
    let action = GroundAction::new(schema.id().clone(), fx.ids[0], Vec::new());
    let mut expected = binding(effects);
    expected.sort();
    let expected: Vec<Value> = expected
        .into_iter()
        .map(|(_, e)| Value::Entity(fx.ids[e]))
        .collect();
    let root = Node::new(&fx.world);
    let mut out: Vec<Full> = fx
        .state
        .successors(&root, &schema, &action, &mut Meter::new(u64::MAX))
        .unwrap()
        .iter()
        .map(|successor| {
            assert_eq!(
                successor.outcome.results(),
                &expected[..],
                "effects {effects:?}"
            );
            read(fx, &successor.node)
        })
        .collect();
    out.sort();
    out
}

/// Whether following relation `r` from any live entity repeats an entity.
fn has_cycle(full: &Full, r: usize) -> bool {
    (0..N).any(|start| {
        let mut current = full.relations[r][start];
        (0..=N).all(|_| match current {
            Some(e) => {
                current = full.relations[r][e];
                true
            }
            None => false,
        })
    })
}

fn clauses_hold(full: &Full, effects: &[TestEffect]) -> bool {
    effects.iter().all(|&effect| match effect {
        TestEffect::Set(r, s, t) => full.relations[r][s] == Some(t),
        TestEffect::Clear(r, s) | TestEffect::Absent(r, s) => full.relations[r][s].is_none(),
        TestEffect::Present(r, s) => full.relations[r][s].is_some(),
        TestEffect::Add(c, e) => full.components[c][e],
        TestEffect::Remove(c, e) => !full.components[c][e],
        TestEffect::Live(e) => full.live[e],
        TestEffect::SetLocus(e, t) => area(full, e).iter().all(|&m| locus(full, m) == Some(t)),
        TestEffect::ClearLocus(e) => area(full, e).iter().all(|&m| locus(full, m).is_none()),
        TestEffect::Destroy(e) | TestEffect::Kill(e) => !full.live[e],
        TestEffect::Create(_) => unreachable!("`literal` binds each Create to `Live`"),
    })
}

const MARKER: usize = 1;

/// `Area(O', e)` as C-D2.3 states it: `e`, then its containment children
/// recursively, including each visited child but not descending from a marked
/// one. A marked or dead root contributes only itself.
fn area(full: &Full, e: usize) -> Vec<usize> {
    let mut members = vec![e];
    let mut frontier = vec![e];
    while let Some(x) = frontier.pop() {
        if !full.live[x] || full.components[MARKER][x] {
            continue;
        }
        for child in (0..N).filter(|&c| full.live[c] && full.relations[CONTAINMENT][c] == Some(x)) {
            members.push(child);
            frontier.push(child);
        }
    }
    members
}

/// The nearest marked strict containment ancestor (C-D1.3).
fn locus(full: &Full, e: usize) -> Option<usize> {
    let mut up = full.relations[CONTAINMENT][e];
    while let Some(p) = up {
        if full.components[MARKER][p] {
            return Some(p);
        }
        up = full.relations[CONTAINMENT][p];
    }
    None
}

/// C-D2.6 to C-D2.9 read literally: each created parameter is bound as
/// `binding` states and its identity starts live and empty, an exact
/// assignment pins its slot, a presence-only slot ranges over all live
/// targets, then the whole graph is scanned for deaths and validated, every
/// Focus edge is rechecked, and every clause is rechecked.
fn literal(parent: &Full, effects: &[TestEffect]) -> Vec<Full> {
    let bound = binding(effects);
    let at = |e: usize| match e.checked_sub(WORLD) {
        Some(p) => bound.iter().find(|&&(q, _)| q == p).unwrap().1,
        None => e,
    };
    let effects: Vec<TestEffect> = effects
        .iter()
        .map(|&effect| match effect {
            TestEffect::Set(r, s, t) => TestEffect::Set(r, at(s), at(t)),
            TestEffect::Clear(r, s) => TestEffect::Clear(r, at(s)),
            TestEffect::Add(c, e) => TestEffect::Add(c, at(e)),
            TestEffect::Remove(c, e) => TestEffect::Remove(c, at(e)),
            TestEffect::Present(r, s) => TestEffect::Present(r, at(s)),
            TestEffect::Absent(r, s) => TestEffect::Absent(r, at(s)),
            TestEffect::Live(e) => TestEffect::Live(at(e)),
            TestEffect::SetLocus(e, t) => TestEffect::SetLocus(at(e), at(t)),
            TestEffect::ClearLocus(e) => TestEffect::ClearLocus(at(e)),
            TestEffect::Destroy(e) => TestEffect::Destroy(at(e)),
            TestEffect::Kill(e) => TestEffect::Kill(at(e)),
            TestEffect::Create(p) => TestEffect::Live(at(WORLD + p)),
        })
        .collect();
    let effects = &effects[..];
    let mut parent = parent.clone();
    for &(_, e) in &bound {
        parent.live[e] = true;
    }
    let parent = &parent;
    let mut positive: Vec<(usize, usize)> = Vec::new();
    for &effect in effects {
        if let TestEffect::Present(r, s) = effect
            && !positive.contains(&(r, s))
            && !effects
                .iter()
                .any(|e| matches!(e, TestEffect::Set(r2, s2, _) if (*r2, *s2) == (r, s)))
        {
            positive.push((r, s));
        }
    }
    let live: Vec<usize> = (0..N).filter(|&e| parent.live[e]).collect();
    let mut out = Vec::new();
    let mut choice = vec![0usize; positive.len()];
    loop {
        let mut full = parent.clone();
        for &effect in effects {
            match effect {
                TestEffect::Clear(r, s) | TestEffect::Absent(r, s) => full.relations[r][s] = None,
                TestEffect::Set(r, s, t) => full.relations[r][s] = Some(t),
                TestEffect::Add(c, e) => full.components[c][e] = true,
                TestEffect::Remove(c, e) => full.components[c][e] = false,
                _ => {}
            }
        }
        for (at, &(r, s)) in positive.iter().enumerate() {
            full.relations[r][s] = live.get(choice[at]).copied();
        }

        let mut dead: Vec<usize> = Vec::new();
        for &effect in effects {
            if let TestEffect::Destroy(e) | TestEffect::Kill(e) = effect
                && full.live[e]
                && !dead.contains(&e)
            {
                dead.push(e);
            }
        }
        let mut pending = dead.clone();
        while let Some(target) = pending.pop() {
            for source in 0..N {
                let cascades = (0..R).any(|r| {
                    CASCADES[r] == Cascade::DespawnSources
                        && full.relations[r][source] == Some(target)
                });
                if full.live[source] && cascades && !dead.contains(&source) {
                    dead.push(source);
                    pending.push(source);
                }
            }
        }
        let patched = full.clone();
        for source in (0..N).filter(|&e| patched.live[e] && !dead.contains(&e)) {
            for (r, cascade) in CASCADES.iter().enumerate() {
                if let Some(target) = patched.relations[r][source]
                    && dead.contains(&target)
                {
                    full.relations[r][source] = match cascade {
                        Cascade::Detach => None,
                        Cascade::Reparent => reparent_literal(&patched, r, target, &dead),
                        Cascade::DespawnSources => panic!("the closure missed {source}"),
                    };
                }
            }
        }
        for &e in &dead {
            full.live[e] = false;
        }

        for e in (0..N).filter(|&e| !full.live[e]) {
            for r in 0..R {
                full.relations[r][e] = None;
            }
            for c in 0..2 {
                full.components[c][e] = false;
            }
        }
        let endpoints =
            (0..N).all(|s| (0..R).all(|r| full.relations[r][s].is_none_or(|t| full.live[t])));
        if endpoints && !ACYCLIC.iter().any(|&r| has_cycle(&full, r)) {
            for s in 0..N {
                if let Some(t) = full.relations[FOCUS][s] {
                    let mut up = full.relations[CONTROLS][t];
                    let mut valid = false;
                    while let Some(p) = up {
                        valid |= p == s;
                        up = full.relations[CONTROLS][p];
                    }
                    if t == s || !valid {
                        full.relations[FOCUS][s] = None;
                    }
                }
            }
            if clauses_hold(&full, effects) {
                out.push(full);
            }
        }
        if !advance(&mut choice, live.len().max(1)) {
            break;
        }
    }
    out.sort();
    out
}

/// C-D2.8's `reparent`, read from the patched map.
fn reparent_literal(patched: &Full, r: usize, mut target: usize, dead: &[usize]) -> Option<usize> {
    let mut seen = Vec::new();
    while dead.contains(&target) {
        if seen.contains(&target) {
            return None;
        }
        seen.push(target);
        target = patched.relations[r][target]?;
    }
    Some(target)
}

fn single_effects() -> Vec<TestEffect> {
    effects_over(WORLD)
}

/// Every single effect over entity indices below `entities`.
fn effects_over(entities: usize) -> Vec<TestEffect> {
    let mut all = Vec::new();
    for r in 0..R {
        for s in 0..entities {
            for t in 0..entities {
                all.push(TestEffect::Set(r, s, t));
            }
            all.push(TestEffect::Clear(r, s));
        }
    }
    for e in 0..entities {
        for c in 0..2 {
            all.push(TestEffect::Add(c, e));
            all.push(TestEffect::Remove(c, e));
        }
        for r in LINKED {
            all.push(TestEffect::Present(r, e));
            all.push(TestEffect::Absent(r, e));
        }
        all.push(TestEffect::Live(e));
        for t in 0..entities {
            all.push(TestEffect::SetLocus(e, t));
        }
        all.push(TestEffect::ClearLocus(e));
        all.push(TestEffect::Destroy(e));
        all.push(TestEffect::Kill(e));
    }
    all
}

/// Every parent assignment over three entities with no cycle.
fn forests() -> Vec<[Option<usize>; 3]> {
    let choices = [None, Some(0), Some(1), Some(2)];
    let mut out = Vec::new();
    for a in choices {
        for b in choices {
            for c in choices {
                let parents = [a, b, c];
                let acyclic = (0..3).all(|start| {
                    let mut current = parents[start];
                    (0..=3).any(|_| match current {
                        Some(p) => {
                            current = parents[p];
                            false
                        }
                        None => true,
                    })
                });
                if acyclic {
                    out.push(parents);
                }
            }
        }
    }
    out
}

fn assert_agrees(fx: &Fixture, effects: &[TestEffect]) {
    let parent = read(fx, &Node::new(&fx.world));
    assert_eq!(
        sparse(fx, effects),
        literal(&parent, effects),
        "effects {effects:?} on {parent:?}"
    );
}

#[test]
fn every_single_effect_agrees_with_the_literal_construction_on_every_world() {
    let forests = forests();
    assert_eq!(forests.len(), 16);
    let effects = single_effects();
    for &containment in &forests {
        for &controls in &forests {
            for focus in [false, true] {
                let fx = fixture(containment, controls, focus);
                for &effect in &effects {
                    assert_agrees(&fx, &[effect]);
                }
            }
        }
    }
}

#[test]
fn every_effect_pair_agrees_with_the_literal_construction() {
    let worlds = [
        ([None, Some(0), Some(1)], [None, Some(0), Some(1)]),
        ([Some(1), None, Some(1)], [Some(2), Some(2), None]),
        ([None, None, None], [Some(1), None, Some(1)]),
    ];
    let effects = single_effects();
    for (containment, controls) in worlds {
        let fx = fixture(containment, controls, true);
        for &first in &effects {
            for &second in &effects {
                assert_agrees(&fx, &[first, second]);
            }
        }
    }
}

#[test]
fn a_successor_leaves_its_parent_and_world_unchanged() {
    let fx = fixture([None, Some(0), Some(1)], [None, Some(0), Some(1)], true);
    let root = Node::new(&fx.world);
    let before = read(&fx, &root);
    let after = sparse(&fx, &[TestEffect::Clear(CONTROLS, 1)]);
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].relations[FOCUS][0], None);
    assert_eq!(read(&fx, &root), before);
}

#[test]
fn unmodeled_effects_are_errors() {
    let fx = fixture([None; 3], [None; 3], false);
    let effect = Effect::ShiftGauge {
        entity: Term::Actor,
        gauge: GaugeId::new("length"),
        direction: GaugeDirection::Up,
    };
    let schema = AffordanceSchema::new(
        AffordanceId::new("test").unwrap(),
        "Test",
        Vec::new(),
        Vec::new(),
        vec![effect.clone()],
        Gate::Open,
        Resolution::Deterministic,
    );
    let action = GroundAction::new(schema.id().clone(), fx.ids[0], Vec::new());
    assert_eq!(
        fx.state
            .successors(
                &Node::new(&fx.world),
                &schema,
                &action,
                &mut Meter::new(u64::MAX)
            )
            .map(|nodes| nodes.len()),
        Err(Abort::Error(SuccessorError::UnmodeledEffect(effect)))
    );
}

#[test]
fn a_budget_too_small_for_the_construction_is_exhausted() {
    let fx = fixture([None, Some(0), Some(1)], [None; 3], false);
    let schema = AffordanceSchema::new(
        AffordanceId::new("test").unwrap(),
        "Test",
        Vec::new(),
        Vec::new(),
        vec![schema_effect(&fx, TestEffect::Present(CONTAINMENT, 0))],
        Gate::Open,
        Resolution::Deterministic,
    );
    let action = GroundAction::new(schema.id().clone(), fx.ids[0], Vec::new());
    let root = Node::new(&fx.world);
    let mut full = Meter::new(u64::MAX);
    let done = fx
        .state
        .successors(&root, &schema, &action, &mut full)
        .unwrap();
    let spent = u64::MAX - full.remaining();
    assert_eq!(
        done.len(),
        0,
        "every target of entity 0 closes a containment cycle"
    );
    assert_eq!(
        fx.state
            .successors(&root, &schema, &action, &mut Meter::new(spent - 1))
            .map(|nodes| nodes.len()),
        Err(Abort::Exhausted)
    );
}

#[test]
fn locus_clauses_agree_with_the_literal_area_under_every_marker_layout() {
    let markers = [
        [false, false, false],
        [true, false, false],
        [false, true, false],
        [true, true, false],
        [false, true, true],
    ];
    let effects = single_effects();
    let loci: Vec<TestEffect> = effects
        .iter()
        .copied()
        .filter(|e| matches!(e, TestEffect::SetLocus(..) | TestEffect::ClearLocus(_)))
        .collect();
    let moves: Vec<TestEffect> = effects
        .iter()
        .copied()
        .filter(|e| {
            matches!(
                e,
                TestEffect::Set(CONTAINMENT, ..)
                    | TestEffect::Clear(CONTAINMENT, _)
                    | TestEffect::Add(MARKER, _)
                    | TestEffect::Remove(MARKER, _)
            )
        })
        .collect();
    for containment in forests() {
        for marked in markers {
            let fx = marked_fixture(containment, [None; 3], false, marked);
            for &clause in &loci {
                assert_agrees(&fx, &[clause]);
                for &change in &moves {
                    assert_agrees(&fx, &[change, clause]);
                }
            }
        }
    }
}
