//! Which boxes and arrows a suggestion touches, and how.

use std::collections::HashMap;
use std::sync::Arc;

use crate::model::Id;

/// What a suggestion does to one box or arrow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// It is new.
    Add,
    /// Its words or looks change.
    Change,
    /// It goes elsewhere.
    Move,
    /// It goes.
    Delete,
}

impl Mark {
    /// `"add"`, `"change"`, `"move"` or `"delete"`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Change => "change",
            Self::Move => "move",
            Self::Delete => "delete",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    id: Id,
    mark: Mark,
}

/// Marks by the text id of a box or arrow, in the order they were first given.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    list: Vec<Entry>,
    at: HashMap<Id, usize>,
}

impl Marks {
    /// The mark on this box or arrow.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<Mark> {
        self.at.get(id).map(|&i| self.list[i].mark)
    }

    /// Gives a mark, in place of any there is.
    pub fn set(&mut self, id: Id, mark: Mark) {
        if let Some(&i) = self.at.get(&id) {
            self.list[i].mark = mark;
        } else {
            self.at.insert(Arc::clone(&id), self.list.len());
            self.list.push(Entry { id, mark });
        }
    }

    /// Ids and marks, in order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, Mark)> {
        self.list.iter().map(|entry| (&*entry.id, entry.mark))
    }

    /// How many there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}
