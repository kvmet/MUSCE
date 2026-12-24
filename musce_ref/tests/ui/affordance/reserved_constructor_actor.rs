use musce::affordance;

affordance! {
    sample(__musce_actor: Entity) {
        requires {}
        guarantees {}
        gate Open;
        resolution Deterministic;
        execute execute_sample;
    }
}

fn main() {}
