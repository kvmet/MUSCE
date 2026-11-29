//! Optional canonical affordance planning, arbitration, and pursuit.

mod arbiter;
mod driver;
mod goal;
pub mod plan;

pub use arbiter::{Arbiter, Goal, Urgency};
pub use driver::{Driver, Next, Progress};
pub use goal::{GoalError, evaluate_goal};
