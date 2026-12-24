use musce::action::{PerformCtx, TypedHandlerOutcome};
use musce::affordance;

affordance! {
    sample(r#__musce_actor: Entity) {
        requires {}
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
