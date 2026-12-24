use musce::affordance;

affordance! {
    sample(item: Entity) {
        requires {}
        guarantees -> (item: Entity) {}
        gate Open;
        resolution Deterministic;
        execute execute_sample;
    }
}

fn main() {}
