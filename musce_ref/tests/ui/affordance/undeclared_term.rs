use musce::affordance;

affordance! {
    sample(item: Entity) {
        requires {
            missing.has_component(Item) => "missing";
        }
        guarantees {}
        gate Open;
        resolution Deterministic;
        execute execute_sample;
    }
}

fn main() {}
