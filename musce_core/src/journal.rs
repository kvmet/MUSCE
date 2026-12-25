//! The write journal: each slot-level write with the value its slot held
//! before it, so a reader compares the world across a span of writes by
//! reading only the slots the span touched.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::EntityId;

/// One write and the prior value of the slot it wrote. A component slot is its
/// presence: a write that keeps a component present records nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The entity was not live before. Every one of its slots was absent.
    Born(EntityId),
    /// The entity was live before.
    Died(EntityId),
    Component {
        entity: EntityId,
        tag: &'static str,
        was: bool,
    },
    /// The forward link of the relation whose target tag is `tag`.
    Relation {
        source: EntityId,
        tag: &'static str,
        was: Option<EntityId>,
    },
}

/// A position valid only in the journal that issued it, until the next clear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    journal_id: u64,
    generation: u64,
    at: usize,
}

pub(crate) struct Journal {
    id: u64,
    generation: u64,
    changes: Vec<Change>,
}

static NEXT_JOURNAL_ID: AtomicU64 = AtomicU64::new(1);

impl Default for Journal {
    fn default() -> Self {
        Self {
            id: NEXT_JOURNAL_ID
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
                .expect("journal IDs exhausted"),
            generation: 0,
            changes: Vec::new(),
        }
    }
}

impl Journal {
    pub(crate) fn push(&mut self, change: Change) {
        self.changes.push(change);
    }

    pub(crate) fn mark(&self) -> Mark {
        Mark {
            journal_id: self.id,
            generation: self.generation,
            at: self.changes.len(),
        }
    }

    pub(crate) fn since(&self, mark: Mark) -> &[Change] {
        assert_eq!(
            mark.journal_id, self.id,
            "mark belongs to a different journal"
        );
        assert_eq!(
            mark.generation, self.generation,
            "a journal mark was read after the journal was cleared"
        );
        &self.changes[mark.at..]
    }

    pub(crate) fn clear(&mut self) {
        self.generation += 1;
        self.changes.clear();
    }
}

#[cfg(test)]
mod tests {
    use crate::{EntityBuilder, World};

    #[test]
    #[should_panic(expected = "different journal")]
    fn another_world_rejects_a_mark_at_the_same_generation_and_offset() {
        let mut first = World::new();
        let mut second = World::new();
        first.spawn(EntityBuilder::new()).unwrap();
        second.spawn(EntityBuilder::new()).unwrap();
        second.changes_since(first.journal_mark());
    }
}
