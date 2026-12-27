//! Boxes, rings, shadows and small shapes.

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shadow, Shape, Stroke, StrokeKind, vec2};

/// A filled box with a border inside its edge, as CSS draws one.
pub(crate) fn boxed(
    painter: &Painter,
    rect: Rect,
    radius: u8,
    fill: Color32,
    border: Color32,
    width: f32,
) {
    painter.rect(
        rect,
        CornerRadius::same(radius),
        fill,
        Stroke::new(width, border),
        StrokeKind::Inside,
    );
}

/// The outline of focus: 3 pixels of the accent colour, 2 pixels off.
pub(crate) fn ring(painter: &Painter, rect: Rect, radius: u8, color: Color32) {
    painter.rect_stroke(
        rect.expand(2.0),
        CornerRadius::same(if radius == 0 { 2 } else { radius + 2 }),
        Stroke::new(3.0, color),
        StrokeKind::Outside,
    );
}

/// `box-shadow: 0 12px 40px #0004`.
pub(crate) fn drop_shadow(painter: &Painter, rect: Rect, radius: u8) {
    let shadow = Shadow {
        offset: [0, 12],
        blur: 44,
        spread: 0,
        color: Color32::from_black_alpha(0x44),
    };
    painter.add(shadow.as_shape(rect, CornerRadius::same(radius)));
}

/// The little triangle that opens and closes: pointing down or right, `size` across, about `at`.
pub(crate) fn triangle(painter: &Painter, at: Pos2, size: f32, down: bool, color: Color32) {
    let (h, w) = (size / 2.0, size * 0.43);
    let points = if down {
        vec![at + vec2(-h, -w), at + vec2(h, -w), at + vec2(0.0, w)]
    } else {
        vec![at + vec2(-w, -h), at + vec2(w, 0.0), at + vec2(-w, h)]
    };
    painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
}
