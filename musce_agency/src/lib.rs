//! Optional canonical affordance planning, arbitration, and pursuit.

mod arbiter;
mod driver;
mod goal;
pub mod manager;
pub mod plan;

pub use arbiter::{Arbiter, Goal, Urgency};
pub use driver::{Driver, Next, Progress};
pub use goal::{GoalError, evaluate_goal};
pub use manager::{Manager, PursuitState};
