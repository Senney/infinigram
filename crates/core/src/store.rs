//! The open diagram, what is selected, and the undo history.

use std::collections::VecDeque;
use std::error::Error;
use std::sync::Arc;
use std::{fmt, mem};

use infinigram_draw::Pt;

use crate::model::{BoxId, Diagram, EdgeId, Id, Op, OpError};

/// Most undo steps kept.
pub const UNDO_LIMIT: usize = 500;

/// Whether a diagram has changes that are in no file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Changes {
    /// It is as its file has it.
    Saved,
    /// There are some.
    Unsaved,
}

/// What a call changed, so that the caller can react.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Another diagram was opened.
    Load,
    /// The diagram changed.
    Edit,
    /// The selection changed.
    Select,
    /// Suggested changes were shown or hidden: the diagram itself did not change.
    Swap,
}

/// Why an edit was not made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditError {
    /// Suggested changes are on screen, and nothing can be edited meanwhile.
    Blocked,
    /// The change does not fit the diagram.
    Op(OpError),
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Blocked => f.write_str("Accept or reject the suggested changes first."),
            Self::Op(e) => e.fmt(f),
        }
    }
}

impl Error for EditError {}

impl From<OpError> for EditError {
    fn from(e: OpError) -> Self {
        Self::Op(e)
    }
}

#[derive(Clone, Debug)]
struct Step {
    tag: Option<String>,
    ops: Vec<Op>,
}

#[derive(Debug)]
struct SelectedEdge {
    number: EdgeId,
    /// Kept to find the arrow again after a change, which can give it another number.
    id: Id,
}

/// One open diagram.
#[derive(Debug)]
pub struct Store {
    shown: Diagram,
    /// The person's own diagram, set only while suggested changes are shown.
    truth: Option<Diagram>,
    selected: Vec<BoxId>,
    edge: Option<SelectedEdge>,
    past: VecDeque<Step>,
    future: Vec<Step>,
    read_only: bool,
    dirty: bool,
}

impl Default for Store {
    fn default() -> Self {
        Self::new(Diagram::blank())
    }
}

impl Store {
    /// A store with this diagram open.
    pub fn new(diagram: Diagram) -> Self {
        Self {
            shown: diagram,
            truth: None,
            selected: Vec::new(),
            edge: None,
            past: VecDeque::new(),
            future: Vec::new(),
            read_only: false,
            dirty: false,
        }
    }

    /// The diagram on screen. While suggested changes are shown, this is a copy with those changes in it.
    pub fn diagram(&self) -> &Diagram {
        &self.shown
    }

    /// The person's own diagram, whatever is on screen.
    pub fn real(&self) -> &Diagram {
        self.truth.as_ref().unwrap_or(&self.shown)
    }

    /// Whether suggested changes are on screen.
    pub fn suggesting(&self) -> bool {
        self.truth.is_some()
    }

    /// The selected boxes.
    pub fn selected(&self) -> &[BoxId] {
        &self.selected
    }

    /// The selected arrow.
    pub fn selected_edge(&self) -> Option<EdgeId> {
        self.edge.as_ref().map(|edge| edge.number)
    }

    /// Whether the diagram can only be looked at.
    pub fn read_only(&self) -> bool {
        self.read_only
    }

    /// Sets that the diagram can only be looked at.
    pub fn set_read_only(&mut self, read_only: bool) {
        self.read_only = read_only;
    }

    /// Whether there are changes that are not in a file yet.
    pub fn dirty(&self) -> bool {
        self.dirty
    }

    /// Records that the diagram was saved, or needs saving.
    pub fn set_dirty(&mut self, dirty: bool) {
        self.dirty = dirty;
    }

    /// Whether there is something to undo.
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    /// Whether there is something to redo.
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// Opens another diagram. Read it with `Diagram::from_json` first, so that a bad file loses nothing.
    pub fn load(&mut self, diagram: Diagram, changes: Changes) -> Event {
        let read_only = self.read_only;
        *self = Self::new(diagram);
        (self.read_only, self.dirty) = (read_only, changes == Changes::Unsaved);
        Event::Load
    }

    fn after(&mut self) -> Event {
        let diagram = &self.shown;
        self.selected.retain(|&box_id| diagram.contains(box_id));
        self.edge = self.edge.take().and_then(|SelectedEdge { id, .. }| {
            let number = diagram.find_edge(&id)?;
            Some(SelectedEdge { number, id })
        });
        self.dirty = true;
        Event::Edit
    }

    /// Makes a change that can be undone. Edits that share a tag (typing in one field) undo as one step.
    /// `Ok(None)` when there was nothing to do.
    ///
    /// # Errors
    ///
    /// [`EditError::Blocked`] while suggested changes are shown, and [`EditError::Op`] when a change does not fit, which
    /// leaves the diagram as it was.
    pub fn change(&mut self, ops: Vec<Op>, tag: Option<&str>) -> Result<Option<Event>, EditError> {
        if ops.is_empty() || self.read_only {
            return Ok(None);
        }
        if self.truth.is_some() {
            return Err(EditError::Blocked);
        }
        let mut back = self.shown.apply(ops)?;
        match self.past.back_mut() {
            Some(last) if tag.is_some() && last.tag.as_deref() == tag => {
                back.append(&mut last.ops);
                last.ops = back;
            }
            _ => self.past.push_back(Step {
                tag: tag.map(str::to_owned),
                ops: back,
            }),
        }
        if self.past.len() > UNDO_LIMIT {
            self.past.pop_front();
        }
        self.future.clear();
        Ok(Some(self.after()))
    }

    /// Changes the diagram without a place in the undo history, to show a gesture while it is made.
    /// Returns the changes that take it back again, which the caller gives to this method before it
    /// does anything with the history.
    ///
    /// # Errors
    ///
    /// As for [`Store::change`].
    pub fn preview(&mut self, ops: Vec<Op>) -> Result<Vec<Op>, EditError> {
        if self.read_only {
            return Ok(Vec::new());
        }
        if self.truth.is_some() {
            return Err(EditError::Blocked);
        }
        Ok(self.shown.apply(ops)?)
    }

    /// Takes the last change back.
    ///
    /// # Errors
    ///
    /// [`EditError::Blocked`] while suggested changes are shown, and [`EditError::Op`] when the step no longer fits.
    pub fn undo(&mut self) -> Result<Option<Event>, EditError> {
        if self.truth.is_some() {
            return Err(EditError::Blocked);
        }
        let Some(step) = self.past.pop_back() else {
            return Ok(None);
        };
        let ops = self.shown.apply(step.ops)?;
        self.future.push(Step { tag: None, ops });
        Ok(Some(self.after()))
    }

    /// Makes an undone change again.
    ///
    /// # Errors
    ///
    /// As for [`Store::undo`].
    pub fn redo(&mut self) -> Result<Option<Event>, EditError> {
        if self.truth.is_some() {
            return Err(EditError::Blocked);
        }
        let Some(step) = self.future.pop() else {
            return Ok(None);
        };
        let ops = self.shown.apply(step.ops)?;
        self.past.push_back(Step { tag: None, ops });
        Ok(Some(self.after()))
    }

    /// Selects boxes and, or, an arrow. The outermost box and boxes that are gone are left out.
    /// Does nothing while suggested changes are shown, because there is nothing to edit.
    pub fn select(&mut self, boxes: &[BoxId], edge: Option<EdgeId>) -> Option<Event> {
        if self.truth.is_some() {
            return None;
        }
        let diagram = &self.shown;
        self.selected = boxes
            .iter()
            .copied()
            .filter(|&box_id| diagram.up(box_id).is_some())
            .collect();
        self.edge = edge.and_then(|number| {
            let id = Arc::clone(&diagram.edge(number)?.id);
            Some(SelectedEdge { number, id })
        });
        Some(Event::Select)
    }

    /// Puts a diagram with suggested changes on screen. The person's own is kept aside until `hide`.
    pub fn show(&mut self, suggestion: Diagram) -> Event {
        let was = mem::replace(&mut self.shown, suggestion);
        self.truth.get_or_insert(was);
        self.selected.clear();
        self.edge = None;
        Event::Swap
    }

    /// Goes back to the person's own diagram. `None` when it is on screen already.
    pub fn hide(&mut self) -> Option<Event> {
        self.shown = self.truth.take()?;
        self.selected.clear();
        self.edge = None;
        Some(Event::Swap)
    }

    /// `Diagram::set_geometry_direct`, for dragging. Ignored when nothing can be edited.
    pub fn set_geometry_direct(&mut self, box_id: BoxId, x: f64, y: f64, w: f64, h: f64) {
        if self.editable() {
            self.shown.set_geometry_direct(box_id, x, y, w, h);
        }
    }

    /// `Diagram::set_font_size_direct`, for dragging.
    pub fn set_font_size_direct(&mut self, box_id: BoxId, font_size: Option<f64>) {
        if self.editable() {
            self.shown.set_font_size_direct(box_id, font_size);
        }
    }

    /// `Diagram::set_via_direct`, for dragging.
    pub fn set_via_direct(&mut self, e: EdgeId, via: Option<Arc<[Pt]>>) {
        if self.editable() {
            self.shown.set_via_direct(e, via);
        }
    }

    fn editable(&self) -> bool {
        !self.read_only && self.truth.is_none()
    }
}
