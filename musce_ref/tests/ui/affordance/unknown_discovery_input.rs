use musce::affordance;

affordance! {
    sample(item: Entity) {
        discover "give {item} to {unknown}";
        requires {}
        guarantees -> (outcome: Entity) {}
        gate Open;
        resolution Deterministic;
        execute execute_sample;
    }
}

fn main() {}
