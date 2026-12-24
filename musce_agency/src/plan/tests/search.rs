//! D4.8's search over the label fixture: goal, horizon, weights, created
//! results, and the outcomes that are not routes.

use std::cell::RefCell;

use super::*;

/// The goal that the actor holds something.
fn holds_something() -> Formula {
    let thing = LocalId::new("thing").unwrap();
    Formula::new(
        vec![Local::new(thing.clone(), ValueSort::Entity)],
        vec![Condition::RelationTarget {
            source: Term::Local(thing),
            relation: containment(),
            target: OptionalEntity::Is(Term::Actor),
        }],
    )
}

/// Take costs 10 with a Known item and 1 with a result reference; other
/// actions cost 1.
struct PreferResults;

impl Weights for PreferResults {
    fn weight(&self, _: &World, _: &[PlannedAction], action: &PlannedAction) -> u64 {
        match action.inputs.first() {
            Some(PlanArgument::Known(_)) => 10,
            _ => 1,
        }
    }
}

/// Every step costs `u64::MAX`.
struct Huge;

impl Weights for Huge {
    fn weight(&self, _: &World, _: &[PlannedAction], _: &PlannedAction) -> u64 {
        u64::MAX
    }
}

/// Take costs 100 less the item's raw id, so `second` is cheaper than
/// `first`, which the search reaches first.
struct ById;

impl Weights for ById {
    fn weight(&self, _: &World, _: &[PlannedAction], action: &PlannedAction) -> u64 {
        match action.inputs.first() {
            Some(PlanArgument::Known(entity)) => 100 - entity.0,
            _ => 1,
        }
    }
}

fn affordances(route: &Route) -> Vec<&str> {
    route
        .steps
        .iter()
        .map(|step| step.planned.affordance.as_str())
        .collect()
}

#[test]
fn a_goal_that_already_holds_is_a_route_of_no_actions() {
    let fx = fixture();
    let guest = Verdict::guest();
    let query = query(&fx, &guest);
    assert_eq!(
        query.search(&mut Meter::new(u64::MAX)),
        Ok(Some(Route {
            steps: Vec::new(),
            cost: 0
        }))
    );
}

#[test]
fn the_cheapest_route_wins() {
    let fx = fixture();
    let guest = Verdict::guest();
    let goal = holds_something();
    let mut query = query(&fx, &guest);
    query.goal = &goal;
    query.horizon = 1;
    query.weights = &ById;
    let route = query.search(&mut Meter::new(u64::MAX)).unwrap().unwrap();
    assert_eq!(route.cost, 100 - fx.second.0);
    assert_eq!(route.steps.len(), 1);
    assert_eq!(
        route.steps[0].action,
        ground("take", fx.actor, &[fx.second])
    );
}

#[test]
fn a_cheaper_longer_route_through_a_created_result_beats_a_shorter_one() {
    let fx = fixture();
    let guest = Verdict::guest();
    let goal = holds_something();
    let mut query = query(&fx, &guest);
    query.goal = &goal;
    query.horizon = 2;
    query.weights = &PreferResults;
    let route = query.search(&mut Meter::new(u64::MAX)).unwrap().unwrap();
    assert_eq!(affordances(&route), ["make", "take"]);
    assert_eq!(route.cost, 2);
    assert_eq!(
        route.steps[1].planned.inputs[..],
        [PlanArgument::ResultRef {
            step: StepId(0),
            result: param("made"),
        }]
    );
    assert_eq!(
        route.steps[0].results.bindings()[&param("made")],
        Value::Entity(EntityId(fx.world.next_id()))
    );
    assert_eq!(
        route.steps[1].action,
        ground("take", fx.actor, &[EntityId(fx.world.next_id())])
    );
}

#[test]
fn the_horizon_bounds_the_route_length() {
    let fx = fixture();
    let guest = Verdict::guest();
    let goal = holds_something();
    let mut query = query(&fx, &guest);
    query.goal = &goal;
    query.known.clear();
    query.horizon = 1;
    assert_eq!(query.search(&mut Meter::new(u64::MAX)), Ok(None));
    query.horizon = 2;
    let route = query.search(&mut Meter::new(u64::MAX)).unwrap().unwrap();
    assert_eq!(affordances(&route), ["make", "take"]);
}

#[test]
fn exhaustion_discards_a_route_already_found() {
    let fx = fixture();
    let guest = Verdict::guest();
    let goal = holds_something();
    let mut query = query(&fx, &guest);
    query.goal = &goal;
    query.horizon = 1;
    let mut full = Meter::new(u64::MAX);
    assert!(query.search(&mut full).unwrap().is_some());
    let spent = u64::MAX - full.remaining();
    assert_eq!(
        query.search(&mut Meter::new(spent - 1)),
        Err(Abort::Exhausted)
    );
}

#[test]
fn a_cost_past_u64_is_an_error() {
    let fx = fixture();
    let guest = Verdict::guest();
    let goal = holds_something();
    let mut query = query(&fx, &guest);
    query.goal = &goal;
    query.known.clear();
    query.horizon = 2;
    query.weights = &Huge;
    assert_eq!(
        query.search(&mut Meter::new(u64::MAX)),
        Err(Abort::Error(PlanError::CostOverflow))
    );
}

#[test]
fn an_ordinary_result_does_not_abort_search_for_another_action() {
    let find = schema(
        "find",
        vec![parameter("found", ValueSort::Entity, ParameterMode::Result)],
        Vec::new(),
        Vec::new(),
        Gate::Open,
        Resolution::Deterministic,
    );
    let fx = fixture_with(vec![find]);
    let guest = Verdict::guest();
    let goal = holds_something();
    let mut query = query(&fx, &guest);
    query.goal = &goal;
    query.horizon = 1;
    for route in [
        query.search(&mut Meter::new(u64::MAX)),
        query.plan(&mut Meter::new(u64::MAX)),
    ] {
        let route = route.unwrap().unwrap();
        assert_eq!(route.steps[0].action.affordance(), &id("take"));
    }
}

/// Records the prefix length and action of each weight call.
#[derive(Default)]
struct Log(RefCell<Vec<(usize, PlannedAction)>>);

impl Weights for Log {
    fn weight(&self, _: &World, prefix: &[PlannedAction], action: &PlannedAction) -> u64 {
        self.0.borrow_mut().push((prefix.len(), action.clone()));
        1
    }
}

#[test]
fn a_weight_sees_its_prefix_and_its_unresolved_references() {
    let fx = fixture();
    let guest = Verdict::guest();
    let goal = holds_something();
    let log = Log::default();
    let mut query = query(&fx, &guest);
    query.goal = &goal;
    query.known.clear();
    query.horizon = 2;
    query.weights = &log;
    query.search(&mut Meter::new(u64::MAX)).unwrap().unwrap();
    assert!(log.0.borrow().contains(&(
        1,
        PlannedAction {
            step: StepId(1),
            affordance: id("take"),
            inputs: Box::new([PlanArgument::ResultRef {
                step: StepId(0),
                result: param("made"),
            }]),
        }
    )));
}

#[test]
fn the_goal_reads_the_query_witness_domain() {
    let fx = fixture();
    let guest = Verdict::guest();
    let goal = holds_something();
    let second = [fx.second];
    let mut query = query(&fx, &guest);
    query.goal = &goal;
    query.horizon = 1;
    query.witness = WitnessDomain::LiveKnown(&second);
    let route = query.search(&mut Meter::new(u64::MAX)).unwrap().unwrap();
    assert_eq!(
        route.steps[0].action,
        ground("take", fx.actor, &[fx.second])
    );
}

/// The goal that some witness does not exist.
fn a_missing_witness() -> Formula {
    let witness = LocalId::new("witness").unwrap();
    Formula::new(
        vec![Local::new(witness.clone(), ValueSort::Entity)],
        vec![Condition::Exists {
            entity: Term::Local(witness),
            exists: false,
        }],
    )
}

#[test]
fn a_dead_or_destroyed_entity_never_witnesses_the_goal() {
    let probe = fixture();
    let destroy = schema(
        "destroy",
        Vec::new(),
        Vec::new(),
        vec![Effect::Destroy {
            entity: Term::Constant(Value::Entity(probe.first)),
        }],
        Gate::Open,
        Resolution::Deterministic,
    );
    let fx = fixture_with(vec![destroy]);
    let guest = Verdict::guest();
    let goal = a_missing_witness();
    let witnesses = [fx.actor, fx.first, fx.dead];
    let mut query = query(&fx, &guest);
    query.goal = &goal;
    query.horizon = 1;
    query.witness = WitnessDomain::LiveKnown(&witnesses);
    assert_eq!(query.search(&mut Meter::new(u64::MAX)), Ok(None));
}

#[test]
fn an_unused_goal_local_still_needs_a_live_known_witness() {
    let fx = fixture();
    let guest = Verdict::guest();
    let goal = Formula::new(
        vec![Local::new(
            LocalId::new("witness").unwrap(),
            ValueSort::Entity,
        )],
        Vec::new(),
    );
    let none = [];
    let dead = [fx.dead];
    let alive = [fx.dead, fx.actor];
    for (witnesses, holds) in [(&none[..], false), (&dead[..], false), (&alive[..], true)] {
        let mut query = query(&fx, &guest);
        query.goal = &goal;
        query.witness = WitnessDomain::LiveKnown(witnesses);
        assert_eq!(
            query.search(&mut Meter::new(u64::MAX)).unwrap().is_some(),
            holds,
            "witnesses {witnesses:?}"
        );
    }
}
