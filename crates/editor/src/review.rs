//! Changes suggested by an AI app: shown in place, then accepted or rejected by the person. Nothing else can apply
//! them.

use infinigram_core::model::{BoxId, Diagram};
use infinigram_core::propose;
use infinigram_core::propose::{Edit, Marks, Proposal, ProposeError};
use infinigram_core::store::Store;
use infinigram_scene::Camera;

use crate::field::Typed;
use crate::gesture::Gesture;
use crate::{Editor, Effect};

/// What became of a suggestion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Waiting,
    Accepted,
    Rejected,
    Dropped,
}

/// Which copy of the diagram to have on screen.
#[derive(Clone, Copy)]
enum Onscreen {
    /// The one with the suggested changes in it.
    Suggestion,
    /// The person's own.
    Own,
}

#[derive(Debug)]
pub(crate) struct Suggestion {
    pub id: u64,
    who: String,
    why: String,
    edits: Vec<Edit>,
    /// The ids that new things get, the same each time it is worked out again.
    ids: Vec<String>,
    /// Worked out against this state of the diagram.
    rev: u64,
    pub plan: Proposal,
    pub state: State,
    /// Why it was dropped.
    pub fate: String,
}

#[derive(Default, Debug)]
pub(crate) struct Review {
    pub last: Option<Suggestion>,
    count: u64,
    /// Which of the places was flown to last.
    place: Option<usize>,
    /// What is pointed out, while the suggestion is shown.
    shown: Option<Marks>,
    /// The height of the bar at the bottom.
    height: Option<f64>,
}

/// Until the window says how tall its bar is.
const BAR: f64 = 150.0;

impl Review {
    pub(crate) fn marks(&self, store: &Store) -> Option<&Marks> {
        self.shown.as_ref().filter(|_| store.suggesting())
    }

    pub(crate) fn waiting(&self) -> Option<&Suggestion> {
        self.last.as_ref().filter(|s| s.state == State::Waiting)
    }
}

/// The bar that a waiting suggestion has at the bottom of the window.
#[derive(Clone, Debug, PartialEq)]
pub struct ReviewBar {
    /// Such as "Claude Code suggests changes".
    pub title: String,
    /// The reason that was given.
    pub why: String,
    /// Such as "3 changes".
    pub count: String,
    /// One line for each change.
    pub lines: Vec<String>,
    /// Whether "Next" is offered.
    pub next: bool,
    /// The changes are on screen: the button says "Hide", and otherwise "Show".
    pub shown: bool,
}

/// A line without the ids in it.
fn without_ids(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(i) = rest.find(" #") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        let end = after.find(char::is_whitespace).unwrap_or(after.len());
        if end == 0 {
            out.push_str(" #");
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

impl Editor {
    pub(crate) fn waiting_suggestion(&self) -> bool {
        self.review.waiting().is_some()
    }

    /// The bar to show for a suggestion that is waiting.
    pub fn review_bar(&self) -> Option<ReviewBar> {
        let suggestion = self.review.waiting()?;
        let changes = suggestion.plan.lines.len();
        Some(ReviewBar {
            title: format!("{} suggests changes", suggestion.who),
            why: suggestion.why.chars().take(600).collect(),
            count: if changes == 1 {
                "1 change".into()
            } else {
                format!("{changes} changes")
            },
            lines: suggestion
                .plan
                .lines
                .iter()
                .map(|l| without_ids(l))
                .collect(),
            next: suggestion.plan.places.len() > 1,
            shown: self.store.suggesting(),
        })
    }

    /// Says how tall the bar is, so that flying leaves room for it.
    pub fn set_review_height(&mut self, height: f64) {
        if self.review.height == Some(height) {
            return;
        }
        self.review.height = Some(height);
        if self.waiting_suggestion() {
            self.view.foot = height + 8.0;
            self.redraw();
        }
    }

    /// Offers changes for the person to accept. An error leaves everything as it is.
    pub(crate) fn suggest(
        &mut self,
        edits: Vec<Edit>,
        why: &str,
        who: &str,
    ) -> Result<(), ProposeError> {
        let mut ids = Vec::new();
        let plan = propose::propose(self.store.real(), &edits, &mut ids)?;
        if self.waiting_suggestion() {
            self.finish_review(State::Dropped, "It was replaced by a newer suggestion.");
        }
        self.review.count += 1;
        self.review.last = Some(Suggestion {
            id: self.review.count,
            who: who.to_owned(),
            why: why.to_owned(),
            edits,
            ids,
            rev: self.store.real().rev(),
            plan,
            state: State::Waiting,
            fate: String::new(),
        });
        self.review.place = None;
        self.view.foot = self.review.height.unwrap_or(BAR) + 8.0;
        self.redraw();
        // Not in the middle of something: then it waits behind the Show button.
        if self.drag.is_none() && !self.dialog && self.field.is_none() {
            self.show_suggestion();
            self.next_change();
        }
        Ok(())
    }

    /// Works the suggestion out again if the diagram changed since. False when there is none left.
    fn current_plan(&mut self) -> bool {
        let rev = self.store.real().rev();
        let Some(suggestion) = self
            .review
            .last
            .as_mut()
            .filter(|suggestion| suggestion.state == State::Waiting)
        else {
            return false;
        };
        if suggestion.rev == rev {
            return true;
        }
        match propose::propose(self.store.real(), &suggestion.edits, &mut suggestion.ids) {
            Ok(plan) => {
                (suggestion.plan, suggestion.rev) = (plan, rev);
                true
            }
            Err(error) => {
                let why = format!("The diagram changed, and it no longer fits. {error}");
                self.finish_review(State::Dropped, &why);
                self.notice("That suggestion no longer fits the diagram, so it was removed.");
                false
            }
        }
    }

    /// The same view, on the other copy of the diagram.
    fn swap(&mut self, to: Onscreen) {
        self.stop();
        self.take_back();
        // What was picked up belongs to the copy that goes away.
        if self
            .drag
            .as_ref()
            .is_some_and(|press| !matches!(press.gesture, Gesture::Panning { .. }))
        {
            self.cancel_press();
        }
        let Some(plan) = self.review.waiting().map(|suggestion| &suggestion.plan) else {
            if matches!(to, Onscreen::Suggestion) {
                return;
            }
            return self.swap_to(None);
        };
        let suggestion = match to {
            Onscreen::Suggestion => Some((plan.diagram.clone(), plan.marks.clone())),
            Onscreen::Own => None,
        };
        self.swap_to(suggestion);
    }

    fn swap_to(&mut self, suggestion: Option<(Diagram, Marks)>) {
        let was = self.store.diagram();
        let to = match &suggestion {
            Some((copy, _)) => copy,
            None => self.store.real(),
        };
        let mut node = self.view.camera.box_id;
        let mut kept = true;
        let same: BoxId = loop {
            if let Some(same) = to.find(&was[node].id) {
                break same;
            }
            kept = false;
            let Some(parent) = was.up(node) else {
                break to.root();
            };
            node = parent;
        };
        let camera = if kept {
            Camera {
                box_id: same,
                ..self.view.camera
            }
        } else {
            Camera {
                box_id: same,
                x: 0.0,
                y: 0.0,
                scale: 1.0,
            }
        };
        let lost = camera.scale == 1.0 && camera.x == 0.0 && camera.y == 0.0;
        let event = match suggestion {
            Some((copy, marks)) => {
                self.review.shown = Some(marks);
                Some(self.store.show(copy))
            }
            None => self.store.hide(),
        };
        let Some(event) = event else { return };
        self.view.camera = camera;
        self.painter.forget();
        self.icon_for = None;
        self.effect(Effect::ClosePopups);
        self.changed(event);
        if lost {
            self.view.camera = self.view.frame(self.store.diagram(), same);
            self.redraw();
        }
    }

    pub(crate) fn show_suggestion(&mut self) {
        if self.store.suggesting() || !self.current_plan() {
            return;
        }
        self.close_edit(Typed::Keep);
        // Closing the text field may have changed something.
        if self.current_plan() {
            self.swap(Onscreen::Suggestion);
        }
    }

    pub(crate) fn hide_suggestion(&mut self) {
        if self.store.suggesting() {
            self.close_edit(Typed::Keep);
            self.swap(Onscreen::Own);
        }
    }

    /// Flies to the next place where something changes.
    pub(crate) fn next_change(&mut self) {
        if !self.waiting_suggestion() {
            return;
        }
        if !self.store.suggesting() {
            self.show_suggestion();
        }
        if !self.store.suggesting() {
            return;
        }
        let Some(suggestion) = self.review.waiting() else {
            return;
        };
        let places = &suggestion.plan.places;
        if places.is_empty() {
            return;
        }
        let place = self.review.place.map_or(0, |p| (p + 1) % places.len());
        let node = self.store.diagram().find(&places[place]);
        self.review.place = Some(place);
        if let Some(node) = node {
            self.fly_to(node);
        }
    }

    fn finish_review(&mut self, state: State, fate: &str) {
        if self.review.last.is_none() {
            return;
        }
        self.hide_suggestion();
        if let Some(suggestion) = &mut self.review.last {
            suggestion.state = state;
            fate.clone_into(&mut suggestion.fate);
        }
        self.review.shown = None;
        self.view.foot = 0.0;
        self.redraw();
        self.answer_decided();
    }

    pub(crate) fn load_ends_review(&mut self) {
        if self.waiting_suggestion() {
            self.finish_review(State::Dropped, "Another diagram was opened.");
        }
    }

    pub(crate) fn accept(&mut self) {
        if !self.current_plan() {
            return;
        }
        let Some(ops) = self
            .review
            .waiting()
            .map(|suggestion| suggestion.plan.ops.clone())
        else {
            return;
        };
        self.finish_review(State::Accepted, "");
        self.change(ops, None);
        self.notice("Changes accepted. Undo takes them all back.");
    }

    pub(crate) fn reject(&mut self) {
        if self.waiting_suggestion() {
            self.finish_review(State::Rejected, "");
        }
    }
}
