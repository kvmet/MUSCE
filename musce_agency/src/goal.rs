//! Goal truth: the whole goal is validated, then evaluated over the live known
//! witnesses. A goal that cannot be checked or read is an error, never false.

use std::fmt;

use musce_action::schema::{AffordanceId, AffordanceSchema, Formula, GroundAction, Resolution};
use musce_action::state::{EvaluationError, StateReads, WitnessDomain};
use musce_action::{Abort, AffordanceRegistry, Gate, Meter};
use musce_core::{EntityId, World};

/// Why a goal could not be decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoalError {
    /// The goal fails the vocabulary check registration runs on guards.
    Invalid(String),
    /// A read failed while evaluating a valid goal.
    Evaluation(EvaluationError),
}

impl fmt::Display for GoalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GoalError::Invalid(reason) => write!(f, "invalid goal: {reason}"),
            GoalError::Evaluation(error) => write!(f, "goal evaluation failed: {error}"),
        }
    }
}

impl std::error::Error for GoalError {}

/// Whether `goal` holds for `actor`, with its Entity locals ranging over the
/// live members of `known`. The goal has no inputs or results, so only the
/// actor, constants, and locals may appear in it.
pub fn evaluate_goal(
    registry: &AffordanceRegistry,
    actor: EntityId,
    goal: &Formula,
    known: &[EntityId],
    world: &World,
    meter: &mut Meter,
) -> Result<bool, Abort<GoalError>> {
    registry
        .state()
        .validate_formula(goal, &goal_schema())
        .map_err(|reason| Abort::Error(GoalError::Invalid(reason)))?;
    goal_holds(
        registry,
        actor,
        goal,
        world,
        WitnessDomain::LiveKnown(known),
        meter,
    )
    .map_err(|abort| match abort {
        Abort::Exhausted => Abort::Exhausted,
        Abort::Error(error) => Abort::Error(GoalError::Evaluation(error)),
    })
}

/// Whether an already validated `goal` holds for `actor` at `reads`, with its
/// Entity locals ranging over `domain`.
pub(crate) fn goal_holds<S: StateReads + ?Sized>(
    registry: &AffordanceRegistry,
    actor: EntityId,
    goal: &Formula,
    reads: &S,
    domain: WitnessDomain<'_>,
    meter: &mut Meter,
) -> Result<bool, Abort<EvaluationError>> {
    let schema = goal_schema();
    let action = GroundAction::new(schema.id().clone(), actor, Vec::new());
    registry
        .state()
        .evaluate_metered(goal, &schema, &action, None, reads, domain, meter)
}

/// The empty signature a goal is checked and evaluated against.
pub(crate) fn goal_schema() -> AffordanceSchema {
    AffordanceSchema::new(
        AffordanceId::new("agency:goal").expect("static id"),
        "agency goal",
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Gate::Open,
        Resolution::Opaque,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use musce_action::schema::{ComponentId, Condition, Local, LocalId, Term, Value, ValueSort};
    use musce_core::EntityBuilder;

    use crate::plan::Knowledge;
    use crate::plan::Unit;
    use crate::{Driver, Next, Progress};
    use musce_action::Verdict;

    fn unknown_component(actor_term: Term) -> Condition {
        Condition::ComponentPresent {
            entity: actor_term,
            component: ComponentId::new("missing").unwrap(),
            present: true,
        }
    }

    #[test]
    fn a_goal_naming_an_unregistered_component_fails_the_pursuit() {
        let mut world = World::new();
        let actor = world.spawn(EntityBuilder::new()).unwrap();
        let registry = AffordanceRegistry::empty(&world).unwrap();
        let mut driver = Driver::new(
            actor,
            Formula::all(vec![unknown_component(Term::Actor)]),
            0,
            u64::MAX,
        );

        assert!(matches!(
            driver.next(
                &registry,
                &Verdict::guest(),
                &Unit,
                &Knowledge::here([actor].to_vec()),
                &world
            ),
            Next::Complete(Progress::GoalError(GoalError::Invalid(_)))
        ));
        assert_eq!(
            driver.next(
                &registry,
                &Verdict::guest(),
                &Unit,
                &Knowledge::here([actor].to_vec()),
                &world
            ),
            Next::Complete(Progress::Failed)
        );
    }

    #[test]
    fn validation_reaches_conditions_after_a_false_one() {
        let mut world = World::new();
        let actor = world.spawn(EntityBuilder::new()).unwrap();
        let registry = AffordanceRegistry::empty(&world).unwrap();
        let goal = Formula::all(vec![
            Condition::Exists {
                entity: Term::Actor,
                exists: false,
            },
            unknown_component(Term::Actor),
        ]);

        assert!(matches!(
            evaluate_goal(
                &registry,
                actor,
                &goal,
                &[actor],
                &world,
                &mut Meter::new(u64::MAX)
            ),
            Err(Abort::Error(GoalError::Invalid(_)))
        ));
    }

    #[test]
    fn an_entity_local_needs_a_live_known_witness() {
        let mut world = World::new();
        let actor = world.spawn(EntityBuilder::new()).unwrap();
        let dead = world.spawn(EntityBuilder::new()).unwrap();
        world.despawn(dead);
        let registry = AffordanceRegistry::empty(&world).unwrap();
        let holds = |goal: &Formula, known: &[EntityId]| {
            evaluate_goal(
                &registry,
                actor,
                goal,
                known,
                &world,
                &mut Meter::new(u64::MAX),
            )
            .unwrap()
        };
        let unused = Formula::new(
            vec![Local::new(
                LocalId::new("witness").unwrap(),
                ValueSort::Entity,
            )],
            Vec::new(),
        );
        assert!(!holds(&unused, &[]));
        assert!(!holds(&unused, &[dead]));
        assert!(holds(&unused, &[dead, actor]));
        let dead_constant = Formula::all(vec![Condition::Exists {
            entity: Term::Constant(Value::Entity(dead)),
            exists: false,
        }]);
        assert!(holds(&dead_constant, &[]));
    }
}
