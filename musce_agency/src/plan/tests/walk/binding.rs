use super::*;
use crate::plan::x1::{self, Answer, Limits, Stop};
use std::cell::RefCell;

#[derive(Default)]
struct Labels(RefCell<Vec<PlannedAction>>);

impl x1::Costs for Labels {
    fn weight(
        &self,
        _: &Node<'_>,
        _: &[x1::Step],
        label: &x1::Label,
        _: &x1::Point<'_>,
        _: &x1::Point<'_>,
    ) -> Result<u64, String> {
        self.0.borrow_mut().push(label.planned.clone());
        Ok(1)
    }
}

#[test]
fn x1_go_preserves_exhaustive_order_and_beats_the_cost_of_admission_alone() {
    let mut m = map([0; 3]);
    m.world.remove::<Barred>(m.ac).unwrap();
    let root = Node::new(&m.world);
    let guest = Verdict::guest();
    let go = m.registry.schema(&id("go")).unwrap();
    let exits = [m.ac, m.bc, m.ab, m.ac];
    let mut rooms = vec![m.rooms[0]; 64];
    rooms.extend([m.rooms[2], m.rooms[1], m.rooms[1]]);
    for mask in [&m.rooms[..1], &m.rooms[1..]] {
        let labels = Labels::default();
        let q = x1::Query {
            registry: &m.registry,
            snapshot: &root,
            goal: x1::Goal::State(&m.goal),
            horizon: 1,
            costs: &labels,
            actor: m.actor,
            verdict: &guest,
            policy: BOTH,
            known: BTreeMap::from([
                ((id("go"), param("exit")), exits.to_vec()),
                ((id("go"), param("to")), rooms.clone()),
            ]),
            witness: WitnessDomain::LiveKnown(mask),
            excluded: vec![],
            rules: vec![],
            results: BTreeMap::new(),
            default_step_cost: 1,
            max_plans: None,
        };
        let mut meter = Meter::new(u64::MAX);
        let mut expected = Vec::new();
        for exit in exits {
            for &room in &rooms {
                let action = ground("go", m.actor, &[exit, room]);
                if m.registry
                    .blocked(go, &action, &guest, &root, q.witness, &mut meter)
                    .unwrap()
                    .is_none()
                {
                    expected.push(PlannedAction {
                        step: StepId(0),
                        affordance: id("go"),
                        inputs: [exit, room].map(PlanArgument::Known).into(),
                    });
                }
            }
        }
        assert_eq!(
            expected.len(),
            if mask.contains(&m.rooms[0]) { 4 } else { 0 }
        );
        let admission = u64::MAX - meter.remaining();
        let limits = Limits {
            search: admission - 1,
            engine: u64::MAX,
            improvement: 0,
        };
        assert_eq!(q.plan(limits), Ok(Answer::NoRoute));
        assert_eq!(*labels.0.borrow(), expected);

        let mut lo = 0;
        let mut hi = limits.search;
        while lo < hi {
            let search = (lo + hi) / 2;
            match q.plan(Limits { search, ..limits }).unwrap() {
                Answer::Exhausted(Stop::Search) => lo = search + 1,
                Answer::NoRoute => hi = search,
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(
            q.plan(Limits {
                engine: lo - 1,
                ..limits
            }),
            Ok(Answer::Exhausted(Stop::Engine))
        );
        assert_eq!(
            q.plan(Limits {
                engine: lo,
                ..limits
            }),
            Ok(Answer::NoRoute)
        );
    }
}
