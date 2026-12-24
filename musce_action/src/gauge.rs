//! Gauge identity and direction.

/// The stable symbolic name of a gauge in app vocabulary.
///
/// The representation is private so callers depend on symbolic identity rather
/// than allocation strategy; a later registry may intern names without changing
/// this API.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GaugeId(String);

impl GaugeId {
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for GaugeId {
    fn from(name: &str) -> Self {
        Self::new(name)
    }
}

impl From<String> for GaugeId {
    fn from(name: String) -> Self {
        Self::new(name)
    }
}

/// Which way a gauge must move. Direction carries no magnitude or desirability;
/// those belong to the affordance and goal that use it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GaugeDirection {
    Down,
    Up,
}
