//! Why a change is refused, in words that a model can act on.

use std::error::Error;
use std::fmt;

use crate::ask::LocateError;
use crate::model::{LoadError, OpError};

/// Why one change, or all of them, cannot be made. Boxes are held as the words that name them.
#[derive(Debug)]
pub(super) enum Refusal {
    ChangesNotAList,
    NoChanges,
    ChangeNotAnObject,
    /// What `do` says.
    UnknownChange(String),
    NotText(String),
    NotTrueOrFalse(String),
    Missing(String),
    PathNotAList,
    BadPoint,
    NotASide(String),
    UnknownType(String),
    UnknownColour {
        given: String,
        known: String,
    },
    UnknownIcon(String),
    UnknownEnd {
        given: String,
        known: String,
    },
    /// What looking up a box or an arrow said.
    Lookup(LocateError),
    BeingDeleted(String),
    CannotHold {
        name: String,
        type_label: String,
    },
    NotBeside {
        beside: String,
        home: String,
    },
    NameNeeded,
    EmptyName,
    KeyTwice(String),
    NotAdded,
    CannotChange(String),
    CannotBecome {
        name: String,
        type_name: String,
    },
    NothingToChange(String),
    InsideItself(String),
    OneHoldsTheOther {
        from: String,
        to: String,
    },
    ArrowTwice {
        from: String,
        to: String,
    },
    NothingToChangeOnArrow,
    ArrowLostAnEnd,
    BoxOrArrow,
    OutermostBox,
    HoldsAdded(String),
    OutsideArrow {
        name: String,
        top: String,
    },
    /// The diagram did not take the change.
    NotApplied(OpError),
    /// The copy of the diagram could not be made.
    NotCopied(LoadError),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ChangesNotAList => f.write_str("The changes have to be a list."),
            Self::NoChanges => f.write_str("There are no changes in that."),
            Self::ChangeNotAnObject => f.write_str("A change has to be an object."),
            Self::UnknownChange(what) => write!(f, "\"{what}\" is not a kind of change."),
            Self::NotText(key) => write!(f, "\"{key}\" has to be text."),
            Self::NotTrueOrFalse(key) => write!(f, "\"{key}\" has to be true or false."),
            Self::Missing(key) => write!(f, "\"{key}\" is missing."),
            Self::PathNotAList => f.write_str("\"path\" has to be a list of places."),
            Self::BadPoint => {
                f.write_str("A point on a path needs either x and y, or beside and side.")
            }
            Self::NotASide(side) => {
                write!(
                    f,
                    "\"{side}\" is not a side. Use above, below, left or right."
                )
            }
            Self::UnknownType(text) => {
                write!(f, "\"{text}\" is not a type of box. The tool lists them.")
            }
            Self::UnknownColour { given, known } => {
                write!(f, "\"{given}\" is not a colour. Use {known} or none.")
            }
            Self::UnknownIcon(icon) => write!(
                f,
                "There is no icon \"{icon}\". Icons are named as in Lucide, such as \"shield-check\"."
            ),
            Self::UnknownEnd { given, known } => {
                write!(f, "\"{given}\" is not an arrow end. Use {known}.")
            }
            Self::Lookup(error) => error.fmt(f),
            Self::BeingDeleted(name) => {
                write!(f, "{name} is being deleted, so nothing else can use it.")
            }
            Self::CannotHold { name, type_label } => {
                write!(f, "{name} is a {type_label}, which cannot hold boxes.")
            }
            Self::NotBeside { beside, home } => write!(
                f,
                "{beside} is not in {home}, so nothing in there can go next to it."
            ),
            Self::NameNeeded => f.write_str("Every new box needs a name."),
            Self::EmptyName => f.write_str("A name cannot be empty."),
            Self::KeyTwice(key) => write!(f, "Two new boxes have the key \"{key}\"."),
            Self::NotAdded => f.write_str("The new box was not added."),
            Self::CannotChange(name) => write!(f, "{name} cannot be changed this way."),
            Self::CannotBecome { name, type_name } => {
                write!(f, "{name} cannot become a {type_name}.")
            }
            Self::NothingToChange(name) => write!(f, "Nothing to change on {name}."),
            Self::InsideItself(name) => write!(f, "{name} cannot go inside itself."),
            Self::OneHoldsTheOther { from, to } => write!(
                f,
                "{from} and {to} cannot be joined, because one holds the other."
            ),
            Self::ArrowTwice { from, to } => write!(f, "{from} already has that arrow to {to}."),
            Self::NothingToChangeOnArrow => f.write_str("Nothing to change on that arrow."),
            Self::ArrowLostAnEnd => f.write_str("That arrow has lost an end."),
            Self::BoxOrArrow => f.write_str("Delete needs either a box or an arrow."),
            Self::OutermostBox => f.write_str("The outermost box cannot be deleted."),
            Self::HoldsAdded(name) => {
                write!(f, "{name} holds something this same suggestion adds.")
            }
            Self::OutsideArrow { name, top } => write!(
                f,
                "{name} is not in {top}, which holds both ends of the arrow, so it cannot pass beside it."
            ),
            Self::NotApplied(error) => error.fmt(f),
            Self::NotCopied(error) => error.fmt(f),
        }
    }
}

impl Error for Refusal {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Lookup(error) => Some(error),
            Self::NotApplied(error) => Some(error),
            Self::NotCopied(error) => Some(error),
            _ => None,
        }
    }
}

/// Why nothing was suggested. The message says what a model can do about it.
#[derive(Debug)]
pub struct ProposeError {
    /// The change that does not work, counting from 0, and what it was to do. `None` when it is no one change.
    change: Option<(usize, String)>,
    why: Refusal,
}

impl ProposeError {
    /// For a whole suggestion, when the change at `index`, counting from 0, is why it fails.
    pub(super) fn change(index: usize, action: &str, why: Refusal) -> Self {
        Self {
            change: Some((index, action.to_owned())),
            why,
        }
    }
}

impl From<Refusal> for ProposeError {
    fn from(why: Refusal) -> Self {
        Self { change: None, why }
    }
}

impl fmt::Display for ProposeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some((index, action)) = &self.change {
            write!(
                f,
                "Change {} ({action}) does not work, so nothing was suggested. ",
                index + 1
            )?;
        }
        self.why.fmt(f)
    }
}

impl Error for ProposeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        // The reason is part of the text, so the chain goes on from it.
        self.why.source()
    }
}
