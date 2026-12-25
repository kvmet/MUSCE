use super::*;
use musce_core::{
    Cascade, Containment, Controls, Description, EntityBuilder, Id, Json, Locus, Name,
    NamedComponent, RelTarget, Relation,
};

struct Fixture {
    world: World,
    state: StateRegistry,
    hall: EntityId,
    hero: EntityId,
    coin: EntityId,
}

fn fixture() -> Fixture {
    let mut world = World::new();
    let hall = world
        .spawn({
            let mut builder = EntityBuilder::new();
            builder.add(Locus);
            builder
        })
        .unwrap();
    let hero = world.spawn(EntityBuilder::new()).unwrap();
    let coin = world.spawn(EntityBuilder::new()).unwrap();
    world.move_entity(hero, hall).unwrap();
    world.move_entity(coin, hall).unwrap();
    Fixture {
        world,
        state: StateRegistry::new(),
        hall,
        hero,
        coin,
    }
}

fn containment() -> RelationId {
    RelationId::new(Containment::TARGET_TAG).unwrap()
}

fn locus() -> ComponentId {
    ComponentId::new(Locus::TAG).unwrap()
}

/// The supporting candidate by the journal, checked against the full scan.
fn supporting(
    state: &StateRegistry,
    baseline: &Baseline,
    before: &Observation,
    candidates: &[&Expected],
    world: &World,
) -> Option<usize> {
    let by_journal = state.supporting(baseline, candidates, world).unwrap();
    let by_scan = state.supporting_by_scan(before, candidates, world).unwrap();
    assert_eq!(
        by_journal,
        by_scan,
        "the journal and the scan disagree\nchanges {:?}\ncandidates {:?}\nbefore {:?}\nafter {:?}",
        world.changes_since(baseline.0),
        candidates,
        before,
        state.observe(world).unwrap()
    );
    by_journal
}

/// Model `write` on a node over the fixture's world, then run `commit` on
/// the world and report which candidate the committed world supports.
fn support(
    fx: &mut Fixture,
    write: impl Fn(&mut Node<'_>),
    commit: impl FnOnce(&mut World),
) -> Option<usize> {
    let baseline = fx.state.baseline(&fx.world);
    let before = fx.state.observe(&fx.world).unwrap();
    let mut node = Node::new(&fx.world);
    write(&mut node);
    let expected = node.expected(&fx.state).unwrap();
    let mut meter = crate::Meter::new(10000);
    let retained = crate::state::Retention::new(&fx.state, &node)
        .capture(&node, &mut meter)
        .unwrap();
    commit(&mut fx.world);
    let support = supporting(&fx.state, &baseline, &before, &[&expected], &fx.world);
    let observed = crate::state::Observation::live(&fx.state, &fx.world, &mut meter).unwrap();
    assert_eq!(retained == observed, support.is_some());
    support
}

#[test]
fn an_unchanged_world_supports_an_empty_overlay() {
    let mut fx = fixture();
    assert_eq!(support(&mut fx, |_| {}, |_| {}), Some(0));
}

#[test]
fn a_temporary_allocation_exceeds_an_empty_successors_frontier() {
    let mut fx = fixture();
    assert_eq!(
        support(
            &mut fx,
            |_| {},
            |world| {
                let temp = world.spawn(EntityBuilder::new()).unwrap();
                world.despawn(temp);
            }
        ),
        None
    );
}

type Commit = Box<dyn FnOnce(&mut World)>;

/// A write on a node given the hall and the coin.
type Write = fn(&mut Node<'_>, EntityId, EntityId);

#[test]
fn a_commit_is_supported_exactly_when_it_matches_every_write() {
    let (hero, coin) = {
        let fx = fixture();
        (fx.hero, fx.coin)
    };
    let take = move |node: &mut Node<'_>| node.set_relation(coin, containment(), Some(hero));
    let cases: [(&str, Commit, bool); 4] = [
        (
            "the declared move",
            Box::new(move |world| world.move_entity(coin, hero).unwrap()),
            true,
        ),
        ("nothing", Box::new(|_| {}), false),
        (
            "the move and an undeclared marker",
            Box::new(move |world| {
                world.move_entity(coin, hero).unwrap();
                world.insert(hero, Locus).unwrap();
            }),
            false,
        ),
        (
            "the move and a spawn",
            Box::new(move |world| {
                world.move_entity(coin, hero).unwrap();
                world.spawn(EntityBuilder::new()).unwrap();
            }),
            false,
        ),
    ];
    for (name, commit, supported) in cases {
        let mut fx = fixture();
        assert_eq!(
            support(&mut fx, take, commit).is_some(),
            supported,
            "{name}"
        );
    }
}

#[test]
fn births_deaths_and_markers_are_checked() {
    let mut fx = fixture();
    let coin = fx.coin;
    let born = EntityId(fx.world.next_id());
    assert_eq!(
        support(
            &mut fx,
            |node| {
                node.allocate(1).unwrap();
            },
            |world| {
                world.spawn(EntityBuilder::new()).unwrap();
            },
        ),
        Some(0)
    );
    assert!(fx.world.contains(born));
    assert_eq!(
        support(&mut fx, |node| node.kill(coin), |world| world.despawn(coin)),
        Some(0)
    );
    let hero = fx.hero;
    for (insert, supported) in [(false, false), (true, true)] {
        let mut fx = fixture();
        let result = support(
            &mut fx,
            |node| node.set_component(hero, locus(), true),
            |world| {
                if insert {
                    world.insert(hero, Locus).unwrap();
                }
            },
        );
        assert_eq!(result.is_some(), supported, "insert {insert}");
    }
}

#[test]
fn a_death_clears_every_read_of_the_dead_entity() {
    let fx = fixture();
    let (hall, coin) = (fx.hall, fx.coin);
    let baseline = fx.state.observe(&fx.world).unwrap();
    assert!(baseline.targets.contains_key(&(coin, containment())));
    let mut node = Node::new(&fx.world);
    node.kill(coin);
    let expected = node.expected(&fx.state).unwrap();
    let modeled = baseline.with(&expected);
    assert!(!modeled.live.contains(&coin));
    assert!(!modeled.targets.contains_key(&(coin, containment())));
    assert!(modeled.present.contains(&(hall, locus())));
}

#[test]
fn the_first_supporting_candidate_is_reported() {
    let mut fx = fixture();
    let (hall, hero, coin) = (fx.hall, fx.hero, fx.coin);
    let baseline = fx.state.baseline(&fx.world);
    let before = fx.state.observe(&fx.world).unwrap();
    let to = |target| {
        let mut node = Node::new(&fx.world);
        node.set_relation(coin, containment(), Some(target));
        node.expected(&fx.state).unwrap()
    };
    let (to_hall, to_hero) = (to(hall), to(hero));
    fx.world.move_entity(coin, hero).unwrap();
    let supporting =
        |candidates: &[&Expected]| supporting(&fx.state, &baseline, &before, candidates, &fx.world);
    assert_eq!(supporting(&[&to_hero, &to_hall]), Some(0));
    assert_eq!(supporting(&[&to_hall, &to_hero]), Some(1));
    assert_eq!(supporting(&[&to_hall]), None);
}

#[test]
fn clears_and_removals_are_checked() {
    let (hall, coin) = {
        let fx = fixture();
        (fx.hall, fx.coin)
    };
    let cases: [(&str, Write, Commit); 2] = [
        (
            "a cleared container",
            |node, _, coin| node.set_relation(coin, containment(), None),
            Box::new(move |world| world.unrelate::<Containment>(coin)),
        ),
        (
            "a removed marker",
            |node, hall, _| node.set_component(hall, locus(), false),
            Box::new(move |world| {
                world.remove::<Locus>(hall).unwrap();
            }),
        ),
    ];
    for (name, write, commit) in cases {
        let mut fx = fixture();
        let supported = support(&mut fx, |node| write(node, hall, coin), commit);
        assert_eq!(supported, Some(0), "{name}");
        let mut fx = fixture();
        assert_eq!(
            support(&mut fx, |node| write(node, hall, coin), |_| {}),
            None,
            "{name} without the commit"
        );
    }
}

#[test]
fn a_dead_room_loses_its_marker() {
    let mut fx = fixture();
    let attic = fx
        .world
        .spawn({
            let mut builder = EntityBuilder::new();
            builder.add(Locus);
            builder
        })
        .unwrap();
    assert_eq!(
        support(
            &mut fx,
            |node| node.kill(attic),
            |world| world.despawn(attic)
        ),
        Some(0)
    );
}

#[test]
fn support_checks_native_relations_even_without_an_authored_reader() {
    for link in [false, true] {
        let mut fx = fixture();
        fx.world.register_relation::<Tether>();
        if link {
            fx.state.register_component::<RelTarget<Tether>>().unwrap();
        }
        fx.state.validate_world(&fx.world).unwrap();
        let (source, target) = (fx.coin, fx.hero);
        let commit = |world: &mut World| world.relate::<Tether>(source, target).unwrap();
        assert_eq!(support(&mut fx, |_| {}, commit), None);
        fx.world.unrelate::<Tether>(source);
        let relation = RelationId::new(Tether::TARGET_TAG).unwrap();
        assert_eq!(
            support(
                &mut fx,
                |node| node.set_relation(source, relation.clone(), Some(target)),
                commit
            ),
            Some(0)
        );
    }
}

#[test]
fn modeled_changes_to_native_relations_are_supported() {
    let mut fx = fixture();
    fx.state
        .register_component::<RelTarget<Containment>>()
        .unwrap();
    fx.state.register_component::<Id>().unwrap();
    let (hall, hero) = (fx.hall, fx.hero);
    let loose = fx.world.spawn(EntityBuilder::new()).unwrap();
    let controls = RelationId::new(Controls::TARGET_TAG).unwrap();
    let supported = support(
        &mut fx,
        |node| {
            node.set_relation(loose, containment(), Some(hall));
            node.set_relation(loose, controls.clone(), Some(hero));
            node.allocate(1).unwrap();
        },
        |world| {
            world.move_entity(loose, hall).unwrap();
            world.relate::<Controls>(loose, hero).unwrap();
            world.spawn(EntityBuilder::new()).unwrap();
        },
    );
    assert_eq!(supported, Some(0));
}

#[test]
#[should_panic(expected = "after the journal was cleared")]
fn a_baseline_from_an_earlier_tick_is_refused() {
    let mut fx = fixture();
    let baseline = fx.state.baseline(&fx.world);
    fx.world.clear_journal();
    let _ = fx.state.supporting(&baseline, &[], &fx.world);
}

/// A relation whose sources die with their target.
struct Tether;
impl Relation for Tether {
    const ACYCLIC: bool = false;
    const ON_TARGET_DESPAWN: Cascade = Cascade::DespawnSources;
    const TARGET_TAG: &'static str = "tether";
}

/// A relation the world holds and the state registry does not read.
struct Peer;
impl Relation for Peer {
    const ACYCLIC: bool = false;
    const ON_TARGET_DESPAWN: Cascade = Cascade::Detach;
    const TARGET_TAG: &'static str = "peer";
}

/// A xorshift generator: the same seed gives the same mutation sequence.
struct Rng(u64);

impl Rng {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound as u64) as usize
    }

    fn live(&mut self, world: &World) -> Option<EntityId> {
        let live = StateReads::live(world);
        (!live.is_empty()).then(|| live[self.below(live.len())])
    }
}

/// One random write through a world mutator. Refused writes, such as a
/// containment cycle, change nothing.
fn mutate(world: &mut World, rng: &mut Rng) {
    let (Some(a), Some(b)) = (rng.live(world), rng.live(world)) else {
        world.spawn(EntityBuilder::new()).unwrap();
        return;
    };
    match rng.below(15) {
        0 => {
            world.spawn(EntityBuilder::new()).unwrap();
        }
        1 => {
            let mut builder = EntityBuilder::new();
            builder.add(Locus);
            world.spawn(builder).unwrap();
        }
        2 => world.despawn(a),
        3 => {
            let _ = world.move_entity(a, b);
        }
        4 => world.unrelate::<Containment>(a),
        5 if a != b => {
            world.relate::<Tether>(a, b).unwrap();
        }
        6 => world.unrelate::<Tether>(a),
        7 if a != b => {
            world.relate::<Peer>(a, b).unwrap();
        }
        8 => world.insert(a, Locus).unwrap(),
        9 => {
            world.remove::<Locus>(a).unwrap();
        }
        10 => world
            .set_component(a, Description::TAG, Json::from("seen"))
            .unwrap(),
        11 => {
            world.remove_component(a, Description::TAG).unwrap();
        }
        12 => {
            world
                .modify::<Description>(a, |description| description.0.push('!'))
                .unwrap();
        }
        13 => {
            // A write the span later undoes: the slot ends where it started.
            if let Some(container) = world.container_of(a)
                && world.move_entity(a, b).is_ok()
            {
                world.move_entity(a, container).unwrap();
            }
        }
        _ => world.insert(a, Name("unread".into())).unwrap(),
    }
}

/// The successor that writes exactly the slots that differ between `before`
/// and `after`.
fn exact(before: &Observation, after: &Observation) -> Expected {
    let mut slots = BTreeMap::new();
    for &entity in before.live.symmetric_difference(&after.live) {
        slots.insert(
            Slot::Live(entity),
            Reading::Present(after.live.contains(&entity)),
        );
    }
    for key in before.targets.keys().chain(after.targets.keys()) {
        let target = after.targets.get(key).copied();
        if after.live.contains(&key.0) && before.targets.get(key).copied() != target {
            slots.insert(
                Slot::Relation(key.0, key.1.clone()),
                Reading::Target(target),
            );
        }
    }
    for key in before.present.symmetric_difference(&after.present) {
        if after.live.contains(&key.0) {
            slots.insert(
                Slot::Component(key.0, key.1.clone()),
                Reading::Present(after.present.contains(key)),
            );
        }
    }
    Expected {
        frontier: after.frontier,
        slots,
    }
}

/// A slot over `entity` of each kind the registry reads, chosen by `rng`.
fn any_slot(rng: &mut Rng, entity: EntityId, target: EntityId) -> (Slot, Reading) {
    let present = Reading::Present(rng.below(2) == 0);
    match rng.below(5) {
        0 => (Slot::Live(entity), present),
        1 => (Slot::Component(entity, locus()), present),
        2 => (
            Slot::Component(entity, ComponentId::new(Description::TAG).unwrap()),
            present,
        ),
        3 => (Slot::Relation(entity, containment()), Reading::Target(None)),
        _ => (
            Slot::Relation(entity, RelationId::new(Tether::TARGET_TAG).unwrap()),
            Reading::Target(Some(target)),
        ),
    }
}

/// `exact` with one change of the kind `rng` picks: a slot dropped, flipped,
/// added at random, or added at its committed value, or the frontier moved.
fn perturbed(rng: &mut Rng, exact: &Expected, entities: &[EntityId], world: &World) -> Expected {
    let mut out = exact.clone();
    let entity = entities[rng.below(entities.len())];
    let target = entities[rng.below(entities.len())];
    let chosen = (!exact.slots.is_empty()).then(|| {
        exact
            .slots
            .keys()
            .nth(rng.below(exact.slots.len()))
            .unwrap()
            .clone()
    });
    match (rng.below(5), chosen) {
        (0, Some(slot)) => {
            out.slots.remove(&slot);
        }
        (1, Some(slot)) => {
            let flipped = match out.slots[&slot] {
                Reading::Present(present) => Reading::Present(!present),
                Reading::Target(Some(_)) => Reading::Target(None),
                Reading::Target(None) => Reading::Target(Some(target)),
            };
            out.slots.insert(slot, flipped);
        }
        (2, _) => {
            let (slot, reading) = any_slot(rng, entity, target);
            out.slots.insert(slot, reading);
        }
        (3, _) => {
            let (slot, _) = any_slot(rng, entity, target);
            let state = StateRegistry::new();
            let reading = state.reading(&slot, world).unwrap_or(slot.absent());
            out.slots.insert(slot, reading);
        }
        _ => out.frontier += 1,
    }
    out
}

#[test]
fn the_journal_agrees_with_the_full_scan() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let (mut supported, mut refused) = (0, 0);
    for _ in 0..400 {
        let mut world = World::new();
        world.register_relation::<Tether>();
        world.register_relation::<Peer>();
        let mut state = StateRegistry::new();
        state.register_relation::<Tether>().unwrap();
        state.register_component::<Description>().unwrap();
        for _ in 0..rng.below(30) {
            mutate(&mut world, &mut rng);
        }
        if rng.below(2) == 0 {
            world.clear_journal();
        }
        let baseline = state.baseline(&world);
        let before = state.observe(&world).unwrap();
        for _ in 0..rng.below(8) {
            mutate(&mut world, &mut rng);
        }
        let after = state.observe(&world).unwrap();
        let exact = exact(&before, &after);
        let mut entities: Vec<EntityId> = before.live.union(&after.live).copied().collect();
        entities.push(EntityId(world.next_id() + 1));
        let mut candidates = vec![exact.clone()];
        for _ in 0..6 {
            candidates.push(perturbed(&mut rng, &exact, &entities, &world));
        }
        for candidate in &candidates {
            match supporting(&state, &baseline, &before, &[candidate], &world) {
                Some(_) => supported += 1,
                None => refused += 1,
            }
        }
        let all: Vec<&Expected> = candidates.iter().rev().collect();
        assert!(supporting(&state, &baseline, &before, &all, &world).is_some());
    }
    assert!(
        supported > 400 && refused > 400,
        "{supported} supported, {refused} refused"
    );
}
