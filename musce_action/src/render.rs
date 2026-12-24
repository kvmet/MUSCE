use crate::Settings;
pub use musce_proto::{RenderError, RenderNode};

/// The view owns only what this observer can perceive at the time of the event.
pub trait Present: Send + Sync + 'static {
    fn render(&self, settings: &Settings) -> RenderNode;
}
