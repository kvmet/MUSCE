//! The write journal: each slot-level write with the value its slot held
//! before it, so a reader compares the world across a span of writes by
//! reading only the slots the span touched.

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
/// The generation detects clears, but cannot identify a different journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    generation: u64,
    at: usize,
}

#[derive(Default)]
pub(crate) struct Journal {
    generation: u64,
    changes: Vec<Change>,
}

impl Journal {
    pub(crate) fn push(&mut self, change: Change) {
        self.changes.push(change);
    }

    pub(crate) fn mark(&self) -> Mark {
        Mark {
            generation: self.generation,
            at: self.changes.len(),
        }
    }

    pub(crate) fn since(&self, mark: Mark) -> &[Change] {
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
