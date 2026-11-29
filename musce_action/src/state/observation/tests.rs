use super::*;
use musce_core::{
    Containment, Controls, EntityBuilder, Id, Locus, NamedComponent, RelTarget, Relation,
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

/// Model `write` on a node over the fixture's world, then run `commit` on
/// the world and report which candidate the committed world supports.
fn support(
    fx: &mut Fixture,
    write: impl Fn(&mut Node<'_>),
    commit: impl FnOnce(&mut World),
) -> Option<usize> {
    let baseline = fx.state.observe(&fx.world).unwrap();
    let mut node = Node::new(&fx.world);
    write(&mut node);
    let expected = node.expected(&fx.state).unwrap();
    commit(&mut fx.world);
    fx.state
        .supporting(&baseline, &[&expected], &fx.world)
        .unwrap()
}

#[test]
fn an_unchanged_world_supports_an_empty_overlay() {
    let mut fx = fixture();
    assert_eq!(support(&mut fx, |_| {}, |_| {}), Some(0));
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
    let baseline = fx.state.observe(&fx.world).unwrap();
    let to = |target| {
        let mut node = Node::new(&fx.world);
        node.set_relation(coin, containment(), Some(target));
        node.expected(&fx.state).unwrap()
    };
    let (to_hall, to_hero) = (to(hall), to(hero));
    fx.world.move_entity(coin, hero).unwrap();
    let supporting = |candidates: &[&Expected]| {
        fx.state
            .supporting(&baseline, candidates, &fx.world)
            .unwrap()
    };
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
fn only_registered_primitive_reads_are_compared() {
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
