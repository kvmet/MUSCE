//! Drawn scenes: small registries over marks, containment, Controls, Focus,
//! `Bound`, created results, and destruction, each planned by
//! both searches.

use super::*;
use musce_action::state::bind_by_guards;

use crate::plan::estimate::Filter;
use crate::plan::walk::Walk;

/// xorshift64*, seeded, so every run draws the same scenes.
struct Draw(u64);

impl Draw {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn pick<T: Clone>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())].clone()
    }
}

fn effect(draw: &mut Draw, terms: &[Term]) -> Effect {
    let subject = draw.pick(terms);
    let other = draw.pick(terms);
    match draw.below(11) {
        0 => Effect::SetComponent {
            entity: subject,
            component: component_id::<Mark>(),
        },
        1 => Effect::RemoveComponent {
            entity: subject,
            component: component_id::<Mark>(),
        },
        2 => Effect::SetRelation {
            source: subject,
            relation: containment(),
            target: other,
        },
        3 => Effect::ClearRelation {
            source: subject,
            relation: containment(),
        },
        4 => Effect::SetRelation {
            source: subject,
            relation: relation::<Controls>(),
            target: other,
        },
        5 => Effect::ClearRelation {
            source: subject,
            relation: relation::<Controls>(),
        },
        6 => Effect::ClearRelation {
            source: subject,
            relation: relation::<Focus>(),
        },
        7 => Effect::SetRelation {
            source: subject,
            relation: relation::<Bound>(),
            target: other,
        },
        8 => Effect::Destroy { entity: subject },
        9 => Effect::RemoveComponent {
            entity: subject,
            component: component_id::<Id>(),
        },
        _ => Effect::RemoveComponent {
            entity: subject,
            component: component_id::<RelTarget<Containment>>(),
        },
    }
}

/// One condition over `terms`, for a guard or a goal.
fn condition(draw: &mut Draw, terms: &[Term]) -> Condition {
    let subject = draw.pick(terms);
    let other = draw.pick(terms);
    let target = match draw.below(3) {
        0 => OptionalEntity::Is(other.clone()),
        1 => OptionalEntity::IsNot(other.clone()),
        _ => OptionalEntity::IsUnset,
    };
    match draw.below(7) {
        0 => Condition::ComponentPresent {
            entity: subject,
            component: component_id::<Mark>(),
            present: draw.one_in(2),
        },
        1 => Condition::Exists {
            entity: subject,
            exists: false,
        },
        2 => Condition::RelationTarget {
            source: subject,
            relation: containment(),
            target,
        },
        3 => Condition::RelationTarget {
            source: subject,
            relation: relation::<Controls>(),
            target,
        },
        4 => Condition::RelationTarget {
            source: subject,
            relation: relation::<Focus>(),
            target,
        },
        5 => Condition::RelationTarget {
            source: subject,
            relation: relation::<Bound>(),
            target,
        },
        _ => Condition::Distinct {
            left: subject,
            right: other,
        },
    }
}

/// A formula of one or two conditions, some reading a local.
fn formula(draw: &mut Draw, terms: &[Term]) -> Formula {
    let local = LocalId::new("some").unwrap();
    let mut terms = terms.to_vec();
    let with_local = draw.one_in(3);
    if with_local {
        terms.push(Term::Local(local.clone()));
    }
    let conditions: Vec<Condition> = (0..1 + draw.below(3))
        .map(|_| condition(draw, &terms))
        .collect();
    let locals = if with_local {
        vec![Local::new(local, ValueSort::Entity)]
    } else {
        Vec::new()
    };
    Formula::new(locals, conditions)
}

fn drawn_schema(draw: &mut Draw, name: &str) -> AffordanceSchema {
    let mut parameters = Vec::new();
    let mut terms = vec![Term::Actor];
    for (slot, input) in ["x", "y"].into_iter().enumerate().take(draw.below(3)) {
        parameters.push(
            Parameter::new(
                param(input),
                input,
                ValueSort::Entity,
                ParameterMode::Input,
                slot as u16,
            )
            .unwrap(),
        );
        terms.push(Term::Input(param(input)));
    }
    let guard_terms = terms.clone();
    let mut effects = Vec::new();
    if draw.one_in(3) {
        parameters.push(
            Parameter::new(param("r"), "r", ValueSort::Entity, ParameterMode::Result, 0).unwrap(),
        );
        effects.push(Effect::Create { result: param("r") });
        terms.push(Term::Result(param("r")));
    }
    for _ in 0..1 + draw.below(2) {
        effects.push(effect(draw, &terms));
    }
    let guards = if draw.one_in(2) {
        vec![Guard::new(formula(draw, &guard_terms), "no")]
    } else {
        Vec::new()
    };
    schema(
        name,
        parameters,
        guards,
        effects,
        Gate::Open,
        Resolution::Deterministic,
    )
}

fn drawn_world(draw: &mut Draw, world: &mut World, [actor, first, second]: [EntityId; 3]) {
    for entity in [first, second] {
        if draw.one_in(2) {
            world.insert(entity, Mark).unwrap();
        }
    }
    if draw.one_in(2) {
        world.relate::<Containment>(first, actor).unwrap();
    }
    if draw.one_in(3) {
        world.relate::<Containment>(second, first).unwrap();
    }
    if draw.one_in(2) {
        world.relate::<Controls>(first, actor).unwrap();
        if draw.one_in(2) {
            world.relate::<Focus>(actor, first).unwrap();
        }
    }
    if draw.one_in(3) {
        world.relate::<Bound>(second, first).unwrap();
    }
}

/// Conditions over `terms` that hold at the end of a random walk of `steps`
/// labels, one for each walk step at which a condition first holds from then
/// on, so the walk reaches the goal and no proper prefix of it does.
fn walked_goal(
    draw: &mut Draw,
    query: &Query<'_>,
    terms: &[Term],
    steps: usize,
) -> Option<Formula> {
    let mut meter = Meter::new(u64::MAX);
    let holds = |condition: &Condition, node: &Node<'_>, meter: &mut Meter| {
        let formula = Formula::all(vec![condition.clone()]);
        goal_holds(
            query.registry,
            query.actor,
            &formula,
            node,
            query.witness,
            meter,
        )
        .unwrap()
    };
    let mut node = Node::new(query.world);
    let mut earlier = Vec::new();
    let mut prefix = Vec::new();
    let mut bindings = Bindings::default();
    for _ in 0..steps {
        let labels = query.labels(&node, &prefix, &bindings, &mut meter).unwrap();
        if labels.is_empty() {
            break;
        }
        let label = draw.pick(&labels);
        let schema = query.registry.schema(&label.planned.affordance).unwrap();
        let successors = query
            .registry
            .state()
            .successors(&node, schema, &label.action, &mut meter)
            .unwrap();
        if successors.is_empty() {
            break;
        }
        let at = draw.below(successors.len());
        let successor = successors.into_iter().nth(at).unwrap();
        bindings.record(label.planned.step, schema, &successor.outcome);
        prefix.push(label.planned);
        earlier.push(std::mem::replace(&mut node, successor.node));
    }
    let mut by_step: Vec<Option<Condition>> = vec![None; earlier.len()];
    for _ in 0..60 {
        let condition = condition(draw, terms);
        if !holds(&condition, &node, &mut meter) {
            continue;
        }
        let since = earlier
            .iter()
            .rposition(|before| !holds(&condition, before, &mut meter));
        if let Some(step) = since {
            by_step[step].get_or_insert(condition);
        }
    }
    let conditions: Vec<Condition> = by_step.into_iter().flatten().collect();
    (!conditions.is_empty()).then(|| Formula::all(conditions))
}

/// A drawn scene, its horizon, the goal's terms, and a drawn goal, or `None`
/// when the drawn schemas do not register.
fn drawn_scene(draw: &mut Draw) -> Option<(Scene, usize, Vec<Term>, Formula)> {
    let schemas: Vec<AffordanceSchema> = (0..1 + draw.below(3))
        .map(|n| drawn_schema(draw, &format!("s{n}")))
        .collect();
    let horizon = if schemas.len() < 3 { 3 } else { 2 };
    let mut world = World::new();
    world.register_relation::<Bound>();
    world.register_component::<Mark>();
    let ids = std::array::from_fn(|_| world.spawn(EntityBuilder::new()).unwrap());
    drawn_world(draw, &mut world, ids);
    let goal_terms: Vec<Term> = [Term::Actor]
        .into_iter()
        .chain(ids.iter().map(|&entity| constant(entity)))
        .collect();
    let goal = formula(draw, &goal_terms);
    let registry = registry(&world, schemas)?;
    let [actor, first, second] = ids;
    let scene = Scene {
        world,
        registry,
        actor,
        first,
        second,
    };
    Some((scene, horizon, goal_terms, goal))
}

#[test]
fn drawn_scenes_agree_with_the_reference_search() {
    let mut draw = Draw(0x9E37_79B9_7F4A_7C15);
    let (mut scenes, mut none) = (0, 0);
    let mut lengths = [0; 4];
    let mut relevance = Relevance::default();
    for _ in 0..1000 {
        let Some((scene, horizon, goal_terms, mut goal)) = drawn_scene(&mut draw) else {
            continue;
        };
        let guest = Verdict::guest();
        if !draw.one_in(4) {
            let walk = guided_query(&scene, &goal, horizon, &guest);
            if let Some(walked) = walked_goal(&mut draw, &walk, &goal_terms, horizon) {
                goal = walked;
            }
        }
        let query = guided_query(&scene, &goal, horizon, &guest);
        if query
            .registry
            .state()
            .validate_formula(&goal, &crate::goal::goal_schema())
            .is_err()
        {
            continue;
        }
        scenes += 1;
        match agrees(&query) {
            Some(route) => lengths[route.steps.len()] += 1,
            None => none += 1,
        }
        relevance.add(relevance_agrees(&query, &mut Draw(scenes as u64)));
    }
    let shown = format!(
        "{scenes} scenes, {none} without a route, routes by length {lengths:?}, {relevance:?}"
    );
    assert!(scenes >= 900 && none >= 100, "{shown}");
    assert!(
        lengths[1] >= 100 && lengths[2] >= 20 && lengths[3] >= 1,
        "{shown}"
    );
    assert!(
        relevance.smaller >= 300
            && relevance.cut >= 300
            && relevance.bound >= 100
            && relevance.nodes >= 2000,
        "{shown}"
    );
}

/// What the relevance checks covered.
#[derive(Debug, Default)]
struct Relevance {
    /// Scenes whose relevant table is smaller than the full one.
    smaller: usize,
    /// Nodes at which rejection by prefix rejected at least one prefix.
    cut: usize,
    /// Nodes at which a guard bound a first input to fewer values than its
    /// Known list.
    bound: usize,
    nodes: usize,
}

impl Relevance {
    fn add(&mut self, other: Relevance) {
        self.smaller += other.smaller;
        self.cut += other.cut;
        self.bound += other.bound;
        self.nodes += other.nodes;
    }
}

/// T4.8's Lemmas D through F and their corollary against the full table: the
/// relevant table is the closure of the full one in table order, the guided
/// search returns the same route over either, and at each node of a drawn
/// walk the estimates agree and rejection by prefix yields the labels the
/// full table does not reject, in order.
fn relevance_agrees(query: &Query<'_>, draw: &mut Draw) -> Relevance {
    let mut meter = Meter::new(u64::MAX);
    let full = query.table_full(&mut meter).unwrap();
    let relevant = query.table(&mut meter).unwrap();
    assert!(relevant.contents() == full.closure(), "Lemma E");
    let (kept, _) = relevant.contents();
    let order: Vec<_> = full
        .order()
        .into_iter()
        .filter(|key| kept.contains(key))
        .collect();
    assert_eq!(relevant.order(), order, "table order");
    assert_eq!(
        query
            .guided(&relevant, Walk::root(query.world), &mut meter)
            .unwrap(),
        query
            .guided(&full, Walk::root(query.world), &mut meter)
            .unwrap(),
        "the table changes no route"
    );
    let mut covered = Relevance {
        smaller: usize::from(kept.len() < full.order().len()),
        ..Relevance::default()
    };
    let mut node = Node::new(query.world);
    let mut prefix = Vec::new();
    let mut bindings = Bindings::default();
    loop {
        covered.nodes += 1;
        let remaining = query.horizon - prefix.len();
        let by_full = query.estimate(&full, &node, remaining, &mut meter).unwrap();
        let mut by_relevant = query
            .estimate(&relevant, &node, remaining, &mut meter)
            .unwrap();
        assert_eq!(by_relevant.dead, by_full.dead, "Lemma D: dead");
        assert_eq!(by_relevant.key, by_full.key, "Lemma D: key");
        let labels = query.labels(&node, &prefix, &bindings, &mut meter).unwrap();
        assert_eq!(
            labels,
            unbound_labels(query, &node, &prefix, &bindings),
            "binding by guard"
        );
        covered.bound += usize::from(binds_a_first_input(query, &node));
        for label in &labels {
            assert_eq!(
                by_relevant.helpful(&relevant, &label.planned),
                by_full.helpful(&full, &label.planned),
                "Lemma D: helpful {label:?}"
            );
        }
        let unrejected: Vec<Label> = labels
            .iter()
            .filter(|label| !by_full.rejects_by_table(&full, &label.planned))
            .cloned()
            .collect();
        let filtered = query
            .filtered_labels(
                &relevant,
                &mut Filter::default(),
                &mut by_relevant,
                &node,
                &prefix,
                &bindings,
                &mut meter,
            )
            .unwrap();
        assert_eq!(filtered, unrejected, "Lemma F");
        let mut cuts = 0;
        let mut filter = Filter::default();
        query
            .labels_where(
                &node,
                &prefix,
                &bindings,
                |schema, arguments, meter| {
                    let cut = query.cut(
                        &relevant,
                        &mut filter,
                        &mut by_relevant,
                        &node,
                        schema,
                        arguments,
                        meter,
                    )?;
                    cuts += usize::from(cut);
                    Ok(cut)
                },
                &mut meter,
            )
            .unwrap();
        covered.cut += usize::from(cuts > 0);
        if prefix.len() == query.horizon || labels.is_empty() {
            return covered;
        }
        let label = draw.pick(&labels);
        let schema = query.registry.schema(&label.planned.affordance).unwrap();
        let successors = query
            .registry
            .state()
            .successors(&node, schema, &label.action, &mut meter)
            .unwrap();
        if successors.is_empty() {
            return covered;
        }
        let at = draw.below(successors.len());
        let successor = successors.into_iter().nth(at).unwrap();
        bindings.record(label.planned.step, schema, &successor.outcome);
        prefix.push(label.planned);
        node = successor.node;
    }
}

/// Whether some guard binds some admitted schema's first input to fewer
/// values than its Known list.
fn binds_a_first_input(query: &Query<'_>, node: &Node<'_>) -> bool {
    query.registry.schemas().any(|schema| {
        let Some(first) = schema.inputs().min_by_key(|parameter| parameter.slot()) else {
            return false;
        };
        let known = query
            .known
            .get(&(schema.id().clone(), first.id().clone()))
            .map_or(0, Vec::len);
        bind_by_guards(
            query.registry.state(),
            node,
            schema,
            query.actor,
            &[],
            first.id(),
            &mut Meter::new(u64::MAX),
        )
        .unwrap()
        .is_some_and(|bound| bound.len() < known)
    })
}

/// `goal` with each `entity` term replaced by the local `w`, which the goal
/// declares.
fn abstracted(goal: &Formula, entity: EntityId) -> Formula {
    let witness = LocalId::new("w").unwrap();
    let swap = |term: &Term| {
        if *term == constant(entity) {
            Term::Local(witness.clone())
        } else {
            term.clone()
        }
    };
    let target = |target: &OptionalEntity| match target {
        OptionalEntity::Is(term) => OptionalEntity::Is(swap(term)),
        OptionalEntity::IsNot(term) => OptionalEntity::IsNot(swap(term)),
        OptionalEntity::IsUnset => OptionalEntity::IsUnset,
    };
    let conditions: Vec<Condition> = goal
        .conditions()
        .iter()
        .map(|condition| match condition {
            Condition::ComponentPresent {
                entity,
                component,
                present,
            } => Condition::ComponentPresent {
                entity: swap(entity),
                component: component.clone(),
                present: *present,
            },
            Condition::RelationTarget {
                source,
                relation,
                target: read,
            } => Condition::RelationTarget {
                source: swap(source),
                relation: relation.clone(),
                target: target(read),
            },
            Condition::Exists { entity, exists } => Condition::Exists {
                entity: swap(entity),
                exists: *exists,
            },
            Condition::Distinct { left, right } => Condition::Distinct {
                left: swap(left),
                right: swap(right),
            },
            other => other.clone(),
        })
        .collect();
    Formula::new(vec![Local::new(witness, ValueSort::Entity)], conditions)
}

/// A goal that holds at the end of a drawn walk with one of its named
/// entities made a local, planned over a drawn witness domain: under a
/// `LiveKnown` domain, the estimate grounds the goal once per witness, so a
/// root with no witness in reach is dead.
#[test]
fn drawn_witness_goals_agree_with_the_reference_search() {
    let mut draw = Draw(0x2545_F491_4F6C_DD1D);
    let (mut scenes, mut routed, mut dead, mut sharper) = (0, 0, 0, 0);
    let mut relevance = Relevance::default();
    for _ in 0..4000 {
        let Some((scene, horizon, goal_terms, goal)) = drawn_scene(&mut draw) else {
            continue;
        };
        let guest = Verdict::guest();
        let walk = guided_query(&scene, &goal, horizon, &guest);
        let Some(walked) = walked_goal(&mut draw, &walk, &goal_terms, horizon) else {
            continue;
        };
        let named: Vec<EntityId> = [scene.first, scene.second]
            .into_iter()
            .filter(|&entity| abstracted(&walked, entity).conditions() != walked.conditions())
            .collect();
        if named.is_empty() {
            continue;
        }
        let mut goal = abstracted(&walked, draw.pick(&named));
        if draw.one_in(2) {
            let excluded = draw.pick(&[scene.first, scene.second]);
            let mut conditions = goal.conditions().to_vec();
            conditions.push(Condition::Distinct {
                left: Term::Local(LocalId::new("w").unwrap()),
                right: constant(excluded),
            });
            goal = Formula::new(goal.locals().to_vec(), conditions);
        }
        let witnesses = match draw.below(4) {
            0 => vec![scene.actor, scene.first, scene.second],
            1 => vec![scene.first],
            2 => vec![scene.second, scene.first, scene.second],
            _ => vec![scene.second],
        };
        let live = guided_query(&scene, &goal, horizon, &guest);
        let mut query = guided_query(&scene, &goal, horizon, &guest);
        query.witness = WitnessDomain::LiveKnown(&witnesses);
        scenes += 1;
        if agrees(&query).is_some() {
            routed += 1;
        }
        let root = |query: &Query<'_>| {
            let mut meter = Meter::new(u64::MAX);
            let table = query.table(&mut meter).unwrap();
            query
                .estimate(&table, &Node::new(query.world), horizon, &mut meter)
                .unwrap()
        };
        let (known, unknown) = (root(&query), root(&live));
        assert!(known.dead || !unknown.dead, "{goal:?} over {witnesses:?}");
        assert!(known.key >= unknown.key, "{goal:?} over {witnesses:?}");
        dead += usize::from(known.dead && !unknown.dead);
        sharper += usize::from(!known.dead && known.key > unknown.key);
        relevance.add(relevance_agrees(&query, &mut Draw(scenes as u64)));
    }
    let shown =
        format!("{scenes} scenes, {routed} routed, {dead} dead, {sharper} sharper, {relevance:?}");
    assert!(
        scenes >= 500 && routed >= 300 && dead >= 50 && sharper >= 200,
        "{shown}"
    );
}
