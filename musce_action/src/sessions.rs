//! What a system may read about the session floor during a tick. The host
//! supplies it, so a system acting for a player's body keeps the one action per
//! tick a typed command spends and runs under the player's authority.

use musce_core::EntityId;
use musce_proto::ConnectionId;

use crate::caps::Verdict;

/// The session floor as systems see it for one tick.
pub trait SessionView {
    /// Whether `actor` performed an action through command dispatch this tick.
    fn acted(&self, actor: EntityId) -> bool;
    /// The verdict `conn` runs under now; `None` when the connection is closed.
    fn verdict_of(&self, conn: ConnectionId) -> Option<Verdict>;
}

/// A floor with no connections: no actor acted and no connection is open.
pub struct NoSessions;

impl SessionView for NoSessions {
    fn acted(&self, _actor: EntityId) -> bool {
        false
    }

    fn verdict_of(&self, _conn: ConnectionId) -> Option<Verdict> {
        None
    }
}
