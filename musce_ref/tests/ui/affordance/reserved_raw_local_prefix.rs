use musce::action::{PerformCtx, TypedHandlerOutcome};
use musce::affordance;

affordance! {
    sample() {
        requires {
            exists(r#__musce_actor: Entity) {
                r#__musce_actor.has_component(musce::world::Locus);
            } => "missing locus";
        }
        guarantees {}
        gate Open;
        resolution Deterministic;
        execute execute_sample;
    }
}

fn execute_sample(
    _ctx: &mut PerformCtx<'_>,
    _inputs: &SampleInputs,
) -> TypedHandlerOutcome<SampleResults> {
    TypedHandlerOutcome::committed(SampleResults {})
}

fn main() {}
