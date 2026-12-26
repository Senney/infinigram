//! What each type and shape is.

use infinigram_core::kinds::{self, Opening, Tone};
use infinigram_core::library::{Category, KINDS, KindName, LIBRARY};
use infinigram_core::model::{Kind, Shape};
use infinigram_core::shapes::{self, NameAt, Outline, RectSide};
use infinigram_draw::{Pt, Rect, Seg, pt, rect};

#[test]
fn every_kind_has_its_entry() {
    for (
        &k,
        KindName {
            kind: listed,
            label,
        },
    ) in Kind::ALL.iter().zip(KINDS)
    {
        assert_eq!((k, kinds::label_of(k)), (listed, label));
        assert_ne!(label, "Box");
    }
    assert_eq!(Kind::ALL.len(), KINDS.len());
    assert_eq!(kinds::label_of(Kind::External), "External system");
    assert_eq!(kinds::label_of(Kind::Other), "Box");
    assert_eq!(kinds::next_in(Kind::Database), Kind::Table);
    assert_eq!(kinds::next_in(Kind::Queue), Kind::Component);
    assert!(kinds::is_row(Kind::Column) && !kinds::is_row(Kind::Table));
    assert!(kinds::is_leaf(Kind::Note) && !kinds::is_leaf(Kind::Group));
    assert!(
        !kinds::is_solid(Kind::Group)
            && !kinds::is_solid(Kind::Text)
            && kinds::is_solid(Kind::Other)
    );
    assert!(kinds::is_suggestable(Kind::Note) && !kinds::is_suggestable(Kind::Ink));
    assert_eq!(kinds::kind_of(Kind::Field).fill, Some(Tone::Row));
    assert_eq!(kinds::kind_of(Kind::Method).next, Some(Kind::Step));
    assert_eq!(
        kinds::kind_of(Kind::Class).opens,
        Opening {
            from: 165.0,
            over: 45.0,
            by_width: true
        }
    );
    assert_eq!(
        kinds::kind_of(Kind::Service).opens,
        Opening {
            from: 250.0,
            over: 170.0,
            by_width: false
        }
    );
}

const R: Rect = rect(10.0, 20.0, 300.0, 100.0);

/// The corners of an outline made of straight lines.
fn corners(shape: Shape) -> Vec<Pt> {
    let Outline::Path(segs) = (shapes::shape_of(Some(shape)).outline)(R) else {
        panic!("{shape:?} has no path");
    };
    segs.iter()
        .filter_map(|s| match *s {
            Seg::Move(p) | Seg::Line(p) => Some(p),
            _ => None,
        })
        .collect()
}

/// The point of the outline that `inset` speaks of.
fn met(shape: Shape, side: RectSide, at: f64) -> Pt {
    let inset = shapes::shape_of(Some(shape)).inset.expect("an inset")(R, side, at);
    let along = |start: f64, size: f64| start + size / 2.0 * (1.0 + at);
    match side {
        RectSide::Left => pt(R.x + inset, along(R.y, R.h)),
        RectSide::Right => pt(R.right() - inset, along(R.y, R.h)),
        RectSide::Top => pt(along(R.x, R.w), R.y + inset),
        RectSide::Bottom => pt(along(R.x, R.w), R.bottom() - inset),
    }
}

const SIDES: [RectSide; 4] = [
    RectSide::Left,
    RectSide::Right,
    RectSide::Top,
    RectSide::Bottom,
];

#[test]
fn arrows_go_on_to_the_outline() {
    for at in [-0.9, -0.5, 0.0, 0.3, 0.8] {
        for side in SIDES {
            // On one of the straight lines of the outline.
            for shape in [Shape::Diamond, Shape::Hexagon, Shape::Slant] {
                // The level sides of these two are shorter than their rectangle.
                let level = matches!(side, RectSide::Top | RectSide::Bottom);
                if level && shape != Shape::Diamond && f64::abs(at) > 0.7 {
                    continue;
                }
                let c = corners(shape);
                let p = met(shape, side, at);
                let off = (0..c.len())
                    .map(|i| {
                        let (a, b) = (c[i], c[(i + 1) % c.len()]);
                        let (dx, dy) = (b.x - a.x, b.y - a.y);
                        let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / (dx * dx + dy * dy))
                            .clamp(0.0, 1.0);
                        (p.x - a.x - t * dx).hypot(p.y - a.y - t * dy)
                    })
                    .fold(f64::INFINITY, f64::min);
                assert!(off < 1e-9, "{shape:?} {side:?} {at}: {off}");
            }
            let p = met(Shape::Ellipse, side, at);
            let c = R.center();
            let on = ((p.x - c.x) / (R.w / 2.0)).powi(2) + ((p.y - c.y) / (R.h / 2.0)).powi(2);
            assert!((on - 1.0).abs() < 1e-9);
            // A pill is a rectangle with round ends: its points are half its height from the middle line.
            let p = met(Shape::Pill, side, at);
            let spine = p.x.clamp(R.x + R.h / 2.0, R.right() - R.h / 2.0);
            assert!(((p.x - spine).hypot(p.y - c.y) - R.h / 2.0).abs() < 1e-9);
        }
    }
}

#[test]
fn what_is_not_known_is_a_rectangle() {
    for s in [None, Some(Shape::Other)] {
        let plain = shapes::shape_of(s);
        assert!(!plain.mid && plain.inset.is_none() && !plain.center);
        assert_eq!(
            (plain.outline)(R),
            Outline::Round {
                rect: R,
                radius: 9.0
            }
        );
        let icon = (plain.icon)(R, 20.0);
        assert!((icon.x - 31.0).abs() < 1e-9 && (icon.y - 31.0).abs() < 1e-9);
    }
    assert!(shapes::shape_of(Some(Shape::Icon)).bare);
    assert_eq!(shapes::shape_of(Some(Shape::Icon)).placed, Some(96.0));
    assert!(shapes::shape_of(Some(Shape::Cylinder)).detail.is_some());
    for Category { rows, .. } in LIBRARY {
        for row in *rows {
            let shape = shapes::shape_of(row.shape);
            let NameAt {
                pictured,
                described,
                alone,
            } = shape.name;
            for down in [pictured, described, alone] {
                assert!((0.0..1.0).contains(&down), "{}: {down}", row.label);
            }
        }
    }
}
