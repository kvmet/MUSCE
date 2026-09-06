use musce::affordance;

affordance! {
    sample(__musce_actor: Entity) {
        requires {}
        effects {}
        gate Open;
        resolution Deterministic;
        execute execute_sample;
    }
}

fn main() {}
