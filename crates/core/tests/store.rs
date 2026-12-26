//! The rules of the open diagram: undo steps, selection, suggestions.

use infinigram_core::model::{BoxPatch, Diagram, Kind, Op, Tree};
use infinigram_core::store::{Changes, EditError, Event, Store, UNDO_LIMIT};

fn add(id: &str) -> Op {
    Op::add("root", Tree::new(id, Kind::Service, 0.0, 0.0, 10.0, 10.0))
}

fn name(s: &Store, id: &str) -> String {
    let d = s.diagram();
    d[d.find(id).expect("the box is in the diagram")]
        .name
        .clone()
}

#[test]
fn edits_with_one_tag_undo_together() {
    let mut s = Store::default();
    assert_eq!(s.change(vec![], None), Ok(None));
    assert_eq!(s.change(vec![add("a")], None), Ok(Some(Event::Edit)));
    for text in ["h", "he", "hey"] {
        let op = Op::set("a", BoxPatch::new().name(text));
        s.change(vec![op], Some("aname"))
            .expect("the change is allowed");
    }
    assert!(s.dirty());
    assert_eq!(s.undo(), Ok(Some(Event::Edit)));
    assert_eq!(name(&s, "a"), "");
    assert_eq!(s.redo(), Ok(Some(Event::Edit)));
    assert_eq!(name(&s, "a"), "hey");
    s.undo().expect("undo is allowed");
    s.undo().expect("undo is allowed");
    assert!(s.diagram().find("a").is_none());
    assert_eq!(s.undo(), Ok(None));
    assert!(s.can_redo() && !s.can_undo());
}

#[test]
fn selection_drops_what_is_gone_and_the_outermost_box() {
    let mut s = Store::default();
    s.change(vec![add("a"), add("b")], None)
        .expect("the change is allowed");
    let d = s.diagram();
    let (root, a, b) = (
        d.root(),
        d.find("a").expect("the box is in the diagram"),
        d.find("b").expect("the box is in the diagram"),
    );
    assert_eq!(s.select(&[root, a, b], None), Some(Event::Select));
    assert_eq!(s.selected(), [a, b]);
    s.change(vec![Op::delete("a")], None)
        .expect("the change is allowed");
    assert_eq!(s.selected(), [b]);
}

#[test]
fn only_so_many_steps_are_kept() {
    let mut s = Store::default();
    for i in 0..UNDO_LIMIT + 5 {
        s.change(vec![add(&format!("n{i}"))], None)
            .expect("the change is allowed");
    }
    let mut steps = 0;
    while s.undo().expect("undo is allowed").is_some() {
        steps += 1;
    }
    assert_eq!(steps, UNDO_LIMIT);
}

#[test]
fn nothing_changes_while_suggestions_show() {
    let mut s = Store::default();
    s.change(vec![add("a")], None)
        .expect("the change is allowed");
    let mut shown = s.diagram().clone();
    shown
        .apply(vec![add("b")])
        .expect("the changes fit the diagram");
    let a = s.diagram().find("a").expect("the box is in the diagram");
    assert_eq!(s.show(shown), Event::Swap);
    assert!(s.suggesting() && s.real().find("b").is_none());
    assert_eq!(s.select(&[a], None), None);
    assert_eq!(s.change(vec![add("c")], None), Err(EditError::Blocked));
    assert_eq!(s.undo(), Err(EditError::Blocked));
    assert_eq!(s.hide(), Some(Event::Swap));
    assert_eq!(s.hide(), None);
    assert!(s.diagram().find("b").is_none());
    s.undo().expect("undo is allowed");

    s.set_read_only(true);
    assert_eq!(s.change(vec![add("c")], None), Ok(None));
    assert_eq!(s.load(Diagram::blank(), Changes::Saved), Event::Load);
    assert!(s.read_only() && !s.can_redo() && !s.dirty());
}
