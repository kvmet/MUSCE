use musce::affordance;

affordance! {
    sample(item: Entity) -> (outcome: Entity) {
        discover "give {item} to {unknown}";
        requires {}
        effects {}
        gate Open;
        resolution Deterministic;
        execute execute_sample;
    }
}

fn main() {}
