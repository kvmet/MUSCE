use musce::affordance;

affordance! {
    sample(item: Entity) -> (outcome: Entity) {
        discover "give {item";
        requires {}
        effects {}
        gate Open;
        resolution Deterministic;
        execute execute_sample;
    }
}

fn main() {}
