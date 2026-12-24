//! Create effects against the literal construction, and the frontier that
//! canonical binding allocates from.

use super::*;

#[test]
fn a_create_with_every_effect_agrees_with_the_literal_construction() {
    let forests = forests();
    let effects = effects_over(WORLD + 1);
    for &containment in &forests {
        for &controls in &forests {
            let fx = fixture(containment, controls, true);
            for &effect in &effects {
                assert_agrees(&fx, &[TestEffect::Create(0), effect]);
                assert_agrees(&fx, &[effect, TestEffect::Create(0)]);
            }
        }
    }
}

#[test]
fn creates_bind_in_the_order_of_their_last_create() {
    use TestEffect::Create;
    assert_eq!(
        binding(&[Create(0), Create(1)]),
        [(0, WORLD), (1, WORLD + 1)]
    );
    assert_eq!(
        binding(&[Create(0), Create(1), Create(0)]),
        [(1, WORLD), (0, WORLD + 1)]
    );
    let worlds = [
        ([None, Some(0), Some(1)], [None, Some(0), Some(1)]),
        ([Some(1), None, Some(1)], [Some(2), Some(2), None]),
    ];
    let prefixes: [&[TestEffect]; 3] = [
        &[Create(0), Create(1)],
        &[Create(1), Create(0)],
        &[Create(0), Create(1), Create(0)],
    ];
    let effects = effects_over(WORLD + 2);
    for (containment, controls) in worlds {
        let fx = fixture(containment, controls, true);
        for prefix in prefixes {
            for &effect in &effects {
                assert_agrees(&fx, &[prefix, &[effect]].concat());
            }
        }
    }
}

fn create_schema(fx: &Fixture, count: usize) -> AffordanceSchema {
    schema_of(fx, &(0..count).map(TestEffect::Create).collect::<Vec<_>>())
}

#[test]
fn a_child_allocates_from_its_advanced_frontier() {
    let fx = fixture([None; 3], [None; 3], false);
    let schema = create_schema(&fx, 1);
    let action = Action::new(schema.id().clone(), fx.ids[0], Vec::new());
    fn only<'w>(out: Vec<Successor<'w>>) -> Successor<'w> {
        assert_eq!(out.len(), 1);
        out.into_iter().next().unwrap()
    }
    let step = |node| {
        fx.state
            .successors(node, &schema, &action, &mut Meter::new(u64::MAX))
            .unwrap()
    };
    let root = Node::new(&fx.world);
    let child = only(step(&root));
    assert_eq!(
        child.results.bindings()[&made(0)],
        Value::Entity(fx.ids[WORLD])
    );
    let grandchild = only(step(&child.node));
    assert_eq!(
        grandchild.results.bindings()[&made(0)],
        Value::Entity(fx.ids[WORLD + 1])
    );
    assert_eq!(
        read(&fx, &grandchild.node).live,
        [true, true, true, false, true, true]
    );
}

#[test]
fn the_identity_space_bounds_allocation() {
    let fx = fixture([None; 3], [None; 3], false);
    let mut node = Node::new(&fx.world);
    node.frontier = u64::MAX - 1;
    let count = |creates: usize| {
        let schema = create_schema(&fx, creates);
        let action = Action::new(schema.id().clone(), fx.ids[0], Vec::new());
        fx.state
            .successors(&node, &schema, &action, &mut Meter::new(u64::MAX))
            .unwrap()
            .iter()
            .map(|successor| successor.results.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        count(1),
        [ActionResults::new(
            [(made(0), Value::Entity(EntityId(u64::MAX - 1)))].into()
        )]
    );
    assert_eq!(count(2), []);
}

#[test]
fn an_ordinary_result_without_a_provider_has_no_successor() {
    let fx = fixture([None; 3], [None; 3], false);
    let result = Parameter::new(made(0), "made", ValueSort::Entity, None).unwrap();
    let schema = AffordanceSchema::guaranteed(
        AffordanceId::new("test").unwrap(),
        "Test",
        vec![result],
        Vec::new(),
        Vec::new(),
        Gate::Open,
        Resolution::Deterministic,
    );
    let action = Action::new(schema.id().clone(), fx.ids[0], Vec::new());
    assert_eq!(
        fx.state
            .successors(
                &Node::new(&fx.world),
                &schema,
                &action,
                &mut Meter::new(u64::MAX)
            )
            .map(|nodes| nodes.len()),
        Ok(0)
    );
}

#[test]
fn destroying_an_unallocated_identity_leaves_the_next_birth_intact() {
    let fx = fixture([None; 3], [None; 3], false);
    let root = Node::new(&fx.world);
    let future = EntityId(fx.world.next_id());
    let destroy = AffordanceSchema::guaranteed(
        AffordanceId::new("destroy").unwrap(),
        "Destroy",
        vec![],
        vec![],
        vec![Effect::Destroy {
            entity: Term::Constant(future.into()),
        }],
        Gate::Open,
        Resolution::Deterministic,
    );
    let run = |node, schema: &AffordanceSchema| {
        let action = Action::new(schema.id().clone(), fx.ids[0], vec![]);
        fx.state
            .successors(node, schema, &action, &mut Meter::new(500))
            .unwrap()
            .pop()
            .unwrap()
    };
    let removed = run(&root, &destroy);
    let create = create_schema(&fx, 1);
    let expected = run(&root, &create);
    let actual = run(&removed.node, &create);
    assert_eq!(actual.results, expected.results);
    assert_eq!(actual.node.frontier, expected.node.frontier);
    assert!(actual.node.contains(future));
}
