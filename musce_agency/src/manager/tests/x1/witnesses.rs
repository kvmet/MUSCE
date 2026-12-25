use super::*;
use musce_action::schema::{Guard, Local, LocalId};
use musce_action::state::WitnessDomain;

struct Perception {
    found: Found,
    item: EntityId,
    separate: bool,
}

impl pursuit::Policy for Perception {
    fn witnesses(&self, world: &World, actor: EntityId) -> Option<Vec<EntityId>> {
        Some(if world.has::<Locus>(self.item) {
            vec![]
        } else {
            vec![actor]
        })
    }

    fn inputs<'a>(&'a self, world: &'a World, actor: EntityId) -> pursuit::Inputs<'a> {
        let mut inputs = self.found.inputs(world, actor);
        if self.separate {
            inputs.perform_guards = Some(if world.has::<Locus>(actor) {
                WitnessDomain::LiveKnown(&[])
            } else {
                WitnessDomain::Live
            });
        }
        inputs
    }
}

fn setup(separate: bool) -> (ExecutionFixture, Manager) {
    let id_local = LocalId::new("helper").unwrap();
    let local = Local::new(id_local.clone(), ValueSort::Entity);
    let guard = Formula::new(
        vec![local.clone()],
        vec![Condition::Distinct {
            left: Term::Local(id_local.clone()),
            right: Term::Actor,
        }],
    );
    let fx = surprise_with_guards(false, vec![Guard::new(guard, "needs a helper")]);
    let goal = pursuit::Objective::Perform {
        action: PartialAction::new(id("use"), vec![]),
        constraint: Formula::new(
            vec![local],
            vec![Condition::Exists {
                entity: Term::Local(id_local),
                exists: true,
            }],
        ),
    };
    let policy = Perception {
        found: Found(fx.bad),
        item: fx.item,
        separate,
    };
    let mut m = Manager::new(ROOMY);
    m.pursue_x1(fx.actor, None, request(goal, policy));
    (fx, m)
}

#[test]
fn search_keeps_the_constraint_restricted_and_defaults_to_shared_witnesses() {
    let (mut fx, mut m) = setup(false);
    run(&mut m, &mut fx, 1);
    assert!(matches!(m.x1_updates(), [(_, Update::NoRoute)]));

    let (mut fx, mut m) = setup(true);
    fx.world.insert(fx.item, Locus).unwrap();
    run(&mut m, &mut fx, 1);
    assert!(matches!(m.x1_updates(), [(_, Update::NoRoute)]));
}

#[test]
fn replay_refreshes_both_domains_and_dispatch_uses_live_guards() {
    for change_before_replay in [true, false] {
        for restrict_guards in [true, false] {
            let (mut fx, mut m) = setup(true);
            run(&mut m, &mut fx, 1);
            assert!(matches!(m.x1_updates(), [(_, Update::Planned { .. })]));
            m.config.budget = 0;
            let marker = if restrict_guards { fx.actor } else { fx.item };
            if change_before_replay {
                fx.world.insert(marker, Locus).unwrap();
            }
            run(&mut m, &mut fx, 2);
            let [(_, Update::Committed { next, .. })] = m.x1_updates() else {
                panic!("{:?}", m.x1_updates());
            };
            if change_before_replay {
                assert_eq!(*next, Continuation::Unsupported);
                continue;
            }
            assert_eq!(*next, Continuation::Replayed);
            fx.world.insert(marker, Locus).unwrap();
            run(&mut m, &mut fx, 3);
            if restrict_guards {
                assert!(matches!(
                    m.x1_updates(),
                    [(
                        _,
                        Update::Committed {
                            next: Continuation::Achieved,
                            ..
                        }
                    )]
                ));
            } else {
                assert!(matches!(m.x1_updates(), [(_, Update::Blocked)]));
            }
        }
    }
}
