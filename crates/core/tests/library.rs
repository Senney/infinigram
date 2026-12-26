//! The built-in shapes, icons and the speed test.

use infinigram_core::library::{self, Category, LIBRARY};
use infinigram_core::model::{Diagram, Kind};
use infinigram_core::{icons, kinds, stress};

#[test]
fn icons_are_found_by_name() {
    assert_eq!(icons::all().len(), 2199);
    for icon in icons::all() {
        assert_eq!(icons::get(icon.name), Some(icon));
    }
    assert_eq!(icons::all()[0].name, "a-arrow-down");
    assert_eq!(icons::get("no-such-icon"), None);
}

#[test]
fn shapes_use_icons_that_exist() {
    for Category { rows, .. } in LIBRARY {
        for row in *rows {
            assert!(icons::get(row.icon).is_some(), "{}", row.icon);
        }
    }
}

#[test]
fn words() {
    let cases = [
        ("box", "boxes"),
        ("class", "classes"),
        ("person", "people"),
        ("boundary", "boundaries"),
        ("line", "lines"),
    ];
    for (one, many) in cases {
        assert_eq!(library::plural(one, 2), many);
        assert_eq!(library::plural(one, 1), one);
    }
    assert_eq!(kinds::label_of(Kind::Actor), "Person");
    assert_eq!(kinds::kind_of(Kind::Service).next, Some(Kind::Component));
    assert!(kinds::is_leaf(Kind::Ink));
    for &k in Kind::ALL {
        assert_eq!(Kind::parse(k.as_str()), k);
    }
}

#[test]
fn the_speed_test_has_its_boxes() {
    let d = stress::stress();
    assert_eq!(d.len(), 102_051);
    assert_eq!(d.edges().len(), 50 * 35 + 45);
    let text = d.to_json();
    assert!(text.starts_with(concat!(
        r#"{"version":3,"root":{"id":"root","kind":"system","name":"Speed test","desc":"","code":"","#,
        r#""x":0,"y":0,"w":1000,"h":800,"kids":[{"id":"b1","kind":"service","name":"Service 1","#,
        r#""desc":"","code":"","x":20,"y":85,"w":78,"h":62.400000000000006,"kids":[{"id":"b2""#
    )));
    assert_eq!(
        Diagram::from_json(&text)
            .expect("what was saved loads")
            .to_json(),
        text
    );
}
