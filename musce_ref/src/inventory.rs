//! Load counts the mass of items held directly by a being or container.

use musce::action::schema::GaugeRegionId;
use musce::action::state::{
    Dependency, FixedField, GaugeKind, StateRegistrationError, StateRegistry,
};
use musce::world::{Containment, NamedComponent};
use serde::{Deserialize, Serialize};

use crate::kinds::{Container, Creature, Item, Player};

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Mass(pub u32);

impl NamedComponent for Mass {
    const TAG: &'static str = "mass";
}

impl FixedField for Mass {
    type Component = Mass;
    type Value = u32;

    fn project(component: &Mass) -> u32 {
        component.0
    }
}

fn region(name: &str) -> GaugeRegionId {
    GaugeRegionId::new(name).expect("static load region")
}

pub(crate) fn register(state: &mut StateRegistry) -> Result<(), StateRegistrationError> {
    let holders = [
        state.register_component::<Player>()?,
        state.register_component::<Creature>()?,
        state.register_component::<Container>()?,
    ];
    let item = state.register_component::<Item>()?;
    state.register_component::<Mass>()?;
    let inside = state.register_relation::<Containment>()?;
    let mut deps = vec![
        Dependency::Live,
        Dependency::Relation(inside.clone()),
        Dependency::Component(item.clone()),
        Dependency::fixed::<Mass>(),
    ];
    deps.extend(holders.iter().cloned().map(Dependency::Component));
    state.register_derived(
        "load".into(),
        GaugeKind::Measure,
        ["empty", "light", "heavy"].map(region),
        deps,
        move |inputs, subject| {
            let mut holder = false;
            for kind in &holders {
                holder |= inputs.present(kind, subject)?;
            }
            if !holder {
                return Ok(None);
            }
            let mut load = 0u32;
            for id in inputs.live()? {
                if inputs.target(&inside, id)? == Some(subject) && inputs.present(&item, id)? {
                    load = load.saturating_add(inputs.fixed::<Mass>(id)?.unwrap_or(1));
                }
            }
            Ok(Some(region(match load {
                0 => "empty",
                1..=2 => "light",
                _ => "heavy",
            })))
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use musce::action::schema::{Comparison, ComponentId, Condition, Formula, GaugeTest, Term};
    use musce::action::state::{BeliefError, Node, Reading, Slot, StateReads, WitnessDomain};
    use musce::action::{CapRegistry, EventBatch, Meter, PerformOutcome, SystemCtx, Verdict};
    use musce::world::{EntityBuilder, Locus, World};
    use std::time::SystemTime;

    use musce::action::schema::{ParameterId, TemplateId};
    use musce::action::state::EntityTemplate;
    use musce::action::{AffordanceRegistryBuilder, PerformCtx, TypedHandlerOutcome};

    musce::affordance! {
        make_book() {
            intent -> (book: Entity) {
                book.create("book");
                book.set_relation(Containment, Actor);
                Actor.shift_gauge("load", Up);
            }
            outcomes { bound = intent; }
            gate Open;
            resolution Deterministic;
            execute make_book;
        }
    }

    fn make_book(
        ctx: &mut PerformCtx<'_>,
        _: &MakeBookInputs,
    ) -> TypedHandlerOutcome<MakeBookResults> {
        let book = match ctx.spawn_result("book") {
            Ok(book) => book,
            Err(e) => return TypedHandlerOutcome::failed(e.to_string()),
        };
        if let Err(e) = ctx.world.move_entity(book, ctx.actor()) {
            return TypedHandlerOutcome::failed(e.to_string());
        }
        TypedHandlerOutcome::committed(MakeBookResults::Bound { book })
    }

    #[test]
    fn a_book_template_supplies_the_same_mass_to_planning_and_creation() {
        let mut world = World::new();
        crate::systems::register(&mut world);
        let mut b = EntityBuilder::new();
        b.add(Creature);
        let actor = world.spawn(b).unwrap();
        let mut state = StateRegistry::new();
        register(&mut state).unwrap();
        let mass = musce::action::GaugeId::new("book_mass");
        state
            .register_derived(
                mass.clone(),
                GaugeKind::Attribute,
                [region("two")],
                vec![Dependency::fixed::<Mass>()],
                |inputs, id| Ok((inputs.fixed::<Mass>(id)? == Some(2)).then(|| region("two"))),
            )
            .unwrap();
        state
            .register_template(
                TemplateId::new("book").unwrap(),
                EntityTemplate::new().with(Item).with(Mass(2)),
            )
            .unwrap();
        let def = MakeBook::register(&mut state).unwrap();
        let mut builder = AffordanceRegistryBuilder::new(state);
        builder.register_typed(def).unwrap();
        let registry = builder.build(&world).unwrap();
        let state = registry.state();
        let action = make_book_action(actor);
        let schema = registry.schema(action.affordance()).unwrap();
        let book = ParameterId::new("book").unwrap();
        let load = "load".into();
        let mut meter = Meter::new(500);
        let root = Node::observed(&world, state, &mut meter).unwrap();
        let step = |node| {
            let mut out = state
                .successors(node, schema, &action, &mut Meter::new(500))
                .unwrap();
            assert_eq!(out.len(), 1);
            out.pop().unwrap()
        };
        let first = step(&root);
        let second = step(&first.node);
        // A third book cannot raise the qualitative reading above heavy.
        assert!(
            state
                .successors(&second.node, schema, &action, &mut meter)
                .unwrap()
                .is_empty()
        );
        assert_eq!(root.gauge(state, &load, actor), Ok(Some(region("empty"))));
        assert_eq!(
            first.node.gauge(state, &load, actor),
            Ok(Some(region("light")))
        );
        assert_eq!(
            second.node.gauge(state, &load, actor),
            Ok(Some(region("heavy")))
        );
        let expected = [&first, &second].map(|step| {
            let id = step.results.bindings()[&book].as_entity().unwrap();
            assert_eq!(step.node.gauge(state, &mass, id), Ok(Some(region("two"))));
            id
        });
        let mut events = EventBatch::default();
        let mut ctx = SystemCtx::new(
            &mut world,
            &registry,
            1,
            SystemTime::UNIX_EPOCH,
            &[],
            &mut events,
        );
        for id in expected {
            let Ok(PerformOutcome::Committed(results)) = ctx.perform(&Verdict::guest(), &action)
            else {
                panic!("expected a book")
            };
            assert_eq!(results.bindings()[&book].as_entity(), Some(id));
            assert_eq!(ctx.world.get::<Mass>(id).unwrap().0, 2);
        }
        assert_eq!(world.gauge(state, &load, actor), Ok(Some(region("heavy"))));
    }

    #[test]
    fn moving_one_item_changes_both_loads_only_in_the_observation_that_moved_it() {
        let mut world = World::new();
        crate::systems::register(&mut world);
        let mut spawn = |fill: fn(&mut EntityBuilder)| {
            let mut b = EntityBuilder::new();
            fill(&mut b);
            world.spawn(b).unwrap()
        };
        let room = spawn(|b| {
            b.add(Locus);
        });
        let actor = spawn(|b| {
            b.add(Creature);
        });
        let chest = spawn(|b| {
            b.add(Container);
        });
        let book = spawn(|b| {
            b.add(Item);
            b.add(Mass(2));
        });
        let coin = spawn(|b| {
            b.add(Item);
        });
        world.move_entity(chest, room).unwrap();
        world.move_entity(actor, room).unwrap();
        world.move_entity(book, actor).unwrap();
        world.move_entity(coin, actor).unwrap();
        let registry = crate::affordances::build(&world, &CapRegistry::new()).unwrap();
        let state = registry.state();
        let load = "load".into();
        let check = |reads: &dyn StateReads, a, b| {
            assert_eq!(reads.gauge(state, &load, actor), Ok(Some(region(a))));
            assert_eq!(reads.gauge(state, &load, chest), Ok(Some(region(b))));
            assert_eq!(reads.gauge(state, &load, coin), Ok(None));
        };
        check(&world, "heavy", "empty");
        let mut meter = Meter::new(500);
        let root = Node::observed(&world, state, &mut meter).unwrap();
        let action = crate::affordances::put_action(actor, book, chest);
        let schema = registry.schema(action.affordance()).unwrap();
        let successors = state
            .successors(&root, schema, &action, &mut meter)
            .unwrap();
        let [step] = successors.as_slice() else {
            panic!("expected one put successor")
        };
        check(&step.node, "light", "light");
        check(&root, "heavy", "empty");
        let mass = ComponentId::new(Mass::TAG).unwrap();
        let mut edited = root.clone();
        edited
            .believe(
                state,
                Slot::Component(book, mass.clone()),
                Reading::Present(false),
                &mut meter,
            )
            .unwrap();
        check(&edited, "light", "empty");
        assert!(matches!(
            edited.believe(
                state,
                Slot::Component(coin, mass),
                Reading::Present(true),
                &mut meter
            ),
            Err(musce::action::Abort::Error(BeliefError::MissingValue(..)))
        ));
        check(&edited, "light", "empty");
        edited
            .believe_component(state, coin, Mass(5), &mut meter)
            .unwrap();
        check(&edited, "heavy", "empty");
        let mut mistaken = root.clone();
        mistaken
            .believe_component(state, book, Mass(5), &mut meter)
            .unwrap();
        let moved = state
            .successors(&mistaken, schema, &action, &mut meter)
            .unwrap();
        check(&moved[0].node, "light", "heavy");
        check(&step.node, "light", "light");
        assert_eq!(world.get::<Mass>(book).unwrap().0, 2);
        assert!(world.get::<Mass>(coin).is_none());
        let formula = Formula::all(vec![
            Condition::Gauge {
                entity: Term::Actor,
                gauge: load.clone(),
                test: GaugeTest::AtMost(region("light")),
            },
            Condition::Gauge {
                entity: Term::Actor,
                gauge: load.clone(),
                test: GaugeTest::Compare(Comparison::Eq, Term::Constant(chest.into())),
            },
        ]);
        let holds = |reads: &dyn StateReads| {
            state.evaluate_metered(
                &formula,
                schema,
                &action,
                None,
                reads,
                WitnessDomain::LiveKnown(&[actor]),
                &mut Meter::new(500),
            )
        };
        assert_eq!(holds(&step.node), Ok(true));
        assert_eq!(holds(&world), Ok(false));
        let mut events = EventBatch::default();
        let mut ctx = SystemCtx::new(
            &mut world,
            &registry,
            1,
            SystemTime::UNIX_EPOCH,
            &[],
            &mut events,
        );
        assert!(matches!(
            ctx.perform(&Verdict::guest(), &action),
            Ok(PerformOutcome::Committed(_))
        ));
        check(&world, "light", "light");
        assert_eq!(holds(&world), Ok(true));
    }
}
