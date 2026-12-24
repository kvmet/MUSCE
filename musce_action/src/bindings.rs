//! The audience index: which actor each live connection drives. This is a
//! derived, transient view, not session truth. The host owns the conn->actor
//! attachment as session state (see `musce_host`'s session floor) and builds one
//! of these per dispatch from it; the audience resolver consumes the reverse
//! direction to turn in-world actors back into the connections that perceive
//! them. The world never holds it. See
//! `docs/architecture/networking-and-sessions.md`.

use std::collections::HashMap;
use std::sync::OnceLock;

use musce_core::EntityId;
use musce_proto::ConnectionId;

/// Which actor each connection currently drives. One connection drives at most
/// one actor; several connections may drive the same actor. The only directions
/// needed are building it (`bind`) and iterating or searching the bindings for
/// audience resolution.
#[derive(Default)]
pub struct Actors {
    by_conn: HashMap<ConnectionId, EntityId>,
    by_actor: OnceLock<HashMap<EntityId, Vec<ConnectionId>>>,
}

impl Actors {
    pub fn bind(&mut self, conn: ConnectionId, actor: EntityId) {
        self.by_conn.insert(conn, actor);
        self.by_actor.take();
    }

    /// Every live `(connection, actor)` binding. Locus audience resolution uses
    /// this direction because perception is defined by each actor's enclosing
    /// locus, not by a locus's direct contents.
    pub fn bindings(&self) -> impl Iterator<Item = (ConnectionId, EntityId)> + '_ {
        self.by_conn.iter().map(|(&conn, &actor)| (conn, actor))
    }

    /// Build the reverse index once for all witnesses. Connection-only replies skip it.
    pub fn conns_for(&self, actor: EntityId) -> impl Iterator<Item = ConnectionId> + '_ {
        let index = self.by_actor.get_or_init(|| {
            let mut index = HashMap::<_, Vec<_>>::new();
            for (conn, entity) in self.bindings() {
                index.entry(entity).or_default().push(conn);
            }
            index
        });
        index.get(&actor).into_iter().flatten().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rebinding_only_moves_the_changed_connection() {
        let mut actors = Actors::default();
        let a = EntityId(1);
        let b = EntityId(2);
        let one = ConnectionId(1);
        let two = ConnectionId(2);
        actors.bind(one, a);
        actors.bind(two, a);
        assert_eq!(actors.conns_for(a).count(), 2);
        actors.bind(one, b);
        actors.bind(one, b);
        assert_eq!(actors.conns_for(a).collect::<Vec<_>>(), [two]);
        assert_eq!(actors.conns_for(b).collect::<Vec<_>>(), [one]);
        actors.bind(two, b);
        assert_eq!(actors.conns_for(a).count(), 0);
        assert_eq!(actors.conns_for(b).count(), 2);
    }
}
