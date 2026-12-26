//! Changes to a diagram, and why one can fail.

use std::error::Error;
use std::fmt;

use super::data::{Asset, EdgeData, Id, Tree};
use super::patch::{BoxPatch, EdgePatch};

/// One change. `Diagram::apply` gives back the changes that undo it.
///
/// In JSON these have the same form as in the TypeScript app: `{"t":"set","id":"a","v":{"name":"x"}}`.
/// A field that is taken away is written as null.
#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    /// Puts a box, with all that is in it, into the box `parent`, at place `index` among its boxes or at the end.
    Add {
        /// Id of the box it goes into.
        parent: Id,
        /// Place among its boxes.
        index: Option<usize>,
        /// What is added.
        tree: Box<Tree>,
    },
    /// Takes a box out, with all that is in it. Arrows to it stay, so remove those first.
    Delete {
        /// Id of the box.
        id: Id,
    },
    /// Changes fields of a box.
    Set {
        /// Id of the box.
        id: Id,
        /// New values.
        patch: BoxPatch,
    },
    /// Moves a box into the box `parent`, which can be the one it is in, to change its order.
    Move {
        /// Id of the box.
        id: Id,
        /// Id of the box it goes into.
        parent: Id,
        /// Place among its boxes, counted without the moved one.
        index: Option<usize>,
        /// New values, usually its place and size.
        patch: BoxPatch,
    },
    /// Adds an arrow.
    AddEdge {
        /// The arrow.
        edge: Box<EdgeData>,
        /// Place in the list of arrows.
        index: Option<usize>,
    },
    /// Takes an arrow out.
    DeleteEdge {
        /// Id of the arrow.
        id: Id,
    },
    /// Changes fields of an arrow.
    SetEdge {
        /// Id of the arrow.
        id: Id,
        /// New values.
        patch: EdgePatch,
    },
    /// Adds or replaces a picture, or removes it when there is no `asset`.
    Asset {
        /// Id of the picture.
        id: Id,
        /// The picture.
        asset: Option<Box<Asset>>,
    },
}

impl Op {
    /// Adds `tree` at the end of the box `parent`.
    pub fn add(parent: impl Into<Id>, tree: Tree) -> Self {
        Self::Add {
            parent: parent.into(),
            index: None,
            tree: Box::new(tree),
        }
    }

    /// Takes a box out.
    pub fn delete(id: impl Into<Id>) -> Self {
        Self::Delete { id: id.into() }
    }

    /// Changes fields of a box.
    pub fn set(id: impl Into<Id>, patch: BoxPatch) -> Self {
        Self::Set {
            id: id.into(),
            patch,
        }
    }

    /// Moves a box.
    pub fn move_into(
        id: impl Into<Id>,
        parent: impl Into<Id>,
        index: Option<usize>,
        patch: BoxPatch,
    ) -> Self {
        Self::Move {
            id: id.into(),
            parent: parent.into(),
            index,
            patch,
        }
    }

    /// Adds an arrow at the end of the list.
    #[must_use]
    pub fn add_edge(edge: EdgeData) -> Self {
        Self::AddEdge {
            edge: Box::new(edge),
            index: None,
        }
    }

    /// Takes an arrow out.
    pub fn delete_edge(id: impl Into<Id>) -> Self {
        Self::DeleteEdge { id: id.into() }
    }

    /// Changes fields of an arrow.
    pub fn set_edge(id: impl Into<Id>, patch: EdgePatch) -> Self {
        Self::SetEdge {
            id: id.into(),
            patch,
        }
    }

    /// Adds, replaces or removes a picture.
    pub fn asset(id: impl Into<Id>, asset: Option<Asset>) -> Self {
        Self::Asset {
            id: id.into(),
            asset: asset.map(Box::new),
        }
    }
}

/// Why a file, or a box being added, was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// The text is not JSON. The app says "name is not a diagram file." for this.
    Json,
    /// It is JSON, but not a diagram.
    NotADiagram,
    /// A box without a usable size or position. Holds its name.
    NoSize(String),
    /// Two boxes with one id. Holds the id.
    SharedId(String),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json | Self::NotADiagram => f.write_str("This is not a diagram file."),
            Self::NoSize(name) => write!(f, "Box \"{name}\" has no usable size or position."),
            Self::SharedId(id) => write!(f, "Two boxes share the id {id}"),
        }
    }
}

impl Error for LoadError {}

/// Why a change could not be made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpError {
    /// No box has this id.
    NoBox(Id),
    /// No arrow has this id.
    NoArrow(Id),
    /// The outermost box stays.
    DeleteRoot,
    /// A box was moved into itself.
    IntoItself,
    /// An arrow with this id is there already.
    SharedArrow(Id),
    /// What was to be added is not usable.
    Box(LoadError),
}

impl fmt::Display for OpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoBox(id) => write!(f, "No box with id {id}"),
            Self::NoArrow(id) => write!(f, "No arrow with id {id}"),
            Self::DeleteRoot => f.write_str("The outermost box cannot be deleted."),
            Self::IntoItself => f.write_str("A box cannot go inside itself."),
            Self::SharedArrow(id) => write!(f, "Two arrows share the id {id}"),
            Self::Box(e) => e.fmt(f),
        }
    }
}

impl Error for OpError {}
