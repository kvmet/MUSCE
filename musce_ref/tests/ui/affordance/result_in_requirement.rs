use musce::affordance;

affordance! {
    sample() {
        requires {
            product.has_component(Item) => "missing";
        }
        guarantees -> (product: Entity) {
            product.create();
        }
        gate Open;
        resolution Deterministic;
        execute execute_sample;
    }
}

fn main() {}
