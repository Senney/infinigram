//! Outlines that are not simple shapes: flattening, rasterizing small ones, and triangles with soft edges for large ones.

use std::mem;

use lyon::geom::{self, CubicBezierSegment, QuadraticBezierSegment};
use lyon::path::Path;
use lyon::tessellation::{
    BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, VertexBuffers,
};
use zeno::Command;

use crate::atlas::Bitmap;

pub(crate) type Vec2 = [f32; 2];

/// One piece of an outline, as straight lines.
#[derive(Clone, Debug, Default)]
pub(crate) struct Contour {
    pub points: Vec<Vec2>,
    pub closed: bool,
}

pub(crate) fn add(a: Vec2, b: Vec2) -> Vec2 {
    [a[0] + b[0], a[1] + b[1]]
}
pub(crate) fn sub(a: Vec2, b: Vec2) -> Vec2 {
    [a[0] - b[0], a[1] - b[1]]
}
pub(crate) fn mul(a: Vec2, k: f32) -> Vec2 {
    [a[0] * k, a[1] * k]
}
pub(crate) fn dot(a: Vec2, b: Vec2) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}
pub(crate) fn cross(a: Vec2, b: Vec2) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}
pub(crate) fn len(a: Vec2) -> f32 {
    (a[0] * a[0] + a[1] * a[1]).sqrt()
}

/// The nearest whole number. `f32::round` is a slow call on processors without the newer instructions.
#[inline]
pub(crate) fn nearest(v: f32) -> i32 {
    let t = v + 0.5;
    let i = t as i32;
    i - i32::from(t < i as f32)
}
#[inline]
pub(crate) fn unit(a: Vec2) -> Vec2 {
    // Level and upright, as arrows are, needs no square root.
    if a[1] == 0.0 && a[0].abs() > 1e-6 {
        return [1.0f32.copysign(a[0]), 0.0];
    }
    if a[0] == 0.0 && a[1].abs() > 1e-6 {
        return [0.0, 1.0f32.copysign(a[1])];
    }
    let l = len(a);
    if l > 1e-6 {
        mul(a, 1.0 / l)
    } else {
        [0.0, 0.0]
    }
}

/// Adds a point, unless the last one is as good as there.
fn push(c: &mut Contour, v: Vec2) {
    if c.points.last().is_none_or(|&q| len(sub(v, q)) > 1e-4) {
        c.points.push(v);
    }
}
/// Ends a piece. One that is only a place, with no line, is left out.
fn finish(out: &mut Vec<Contour>, c: &mut Contour, bare: bool) {
    if bare {
        c.points.clear();
    } else if !c.points.is_empty() {
        out.push(mem::take(c));
    }
}

/// Straight lines that stay within `tolerance` of the curves. A line that goes nowhere comes out as one point, a
/// place without a line not at all.
pub(crate) fn flatten(commands: &[Command], tolerance: f32) -> Vec<Contour> {
    let mut out: Vec<Contour> = Vec::new();
    let mut c = Contour::default();
    // Whether the piece so far is only a place.
    let mut bare = true;
    let (mut at, mut start) = ([0.0f32; 2], [0.0f32; 2]);
    let p = |v: &zeno::Point| [v.x, v.y];
    let lp = |v: Vec2| geom::point(v[0], v[1]);
    for command in commands {
        // A segment after `Close` starts where that piece started.
        if c.points.is_empty() && !matches!(command, Command::MoveTo(_) | Command::Close) {
            c.points.push(at);
            start = at;
        }
        if !matches!(command, Command::MoveTo(_)) {
            bare = false;
        }
        match command {
            Command::MoveTo(v) => {
                finish(&mut out, &mut c, bare);
                at = p(v);
                start = at;
                c.points.push(at);
                bare = true;
            }
            Command::LineTo(v) => {
                at = p(v);
                push(&mut c, at);
            }
            Command::QuadTo(ctrl, to) => {
                let q = QuadraticBezierSegment {
                    from: lp(at),
                    ctrl: lp(p(ctrl)),
                    to: lp(p(to)),
                };
                q.for_each_flattened(tolerance, &mut |s| push(&mut c, [s.to.x, s.to.y]));
                at = p(to);
            }
            Command::CurveTo(c1, c2, to) => {
                let q = CubicBezierSegment {
                    from: lp(at),
                    ctrl1: lp(p(c1)),
                    ctrl2: lp(p(c2)),
                    to: lp(p(to)),
                };
                q.for_each_flattened(tolerance, &mut |s| push(&mut c, [s.to.x, s.to.y]));
                at = p(to);
            }
            Command::Close => {
                if let [first, .., last] = c.points[..] {
                    if len(sub(first, last)) <= 1e-4 {
                        c.points.pop();
                    }
                    c.closed = true;
                }
                finish(&mut out, &mut c, bare);
                at = start;
            }
        }
    }
    finish(&mut out, &mut c, bare);
    out
}

fn area(points: &[Vec2]) -> f32 {
    let mut a = 0.0;
    for (i, &p) in points.iter().enumerate() {
        a += cross(p, points[(i + 1) % points.len()]);
    }
    a / 2.0
}

/// A triangle and how much of the pixel each corner covers, 0 to 255.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Triangle {
    pub p: [Vec2; 3],
    pub cover: [u8; 3],
}

/// Fills closed outlines with triangles, fading out over `soft` units across the edge (one pixel, for smooth edges).
/// Outlines inside other outlines must run the other way round to make holes, as in fonts.
pub(crate) fn fill_triangles(contours: &[Contour], soft: f32) -> Vec<Triangle> {
    let outer = contours
        .iter()
        .map(|c| area(&c.points))
        .max_by(|a, b| a.abs().total_cmp(&b.abs()));
    let side = match outer {
        Some(a) if a < 0.0 => -1.0,
        Some(_) => 1.0,
        None => return Vec::new(),
    };
    let half = soft / 2.0;
    // The tessellator is made for sizes around one pixel per unit, so it works in those.
    let unit_size = soft.max(1e-6);
    let px = |v: Vec2| geom::point(v[0] / unit_size, v[1] / unit_size);
    let mut out = Vec::new();
    let mut path = Path::builder();
    let areas = contours.iter().filter(|c| c.points.len() > 2);
    for c in areas {
        let n = c.points.len();
        let normals: Vec<Vec2> = (0..n)
            .map(|i| {
                let e = unit(sub(c.points[(i + 1) % n], c.points[i]));
                [e[1] * side, -e[0] * side]
            })
            .collect();
        // How far each corner moves, per unit of distance from the edges.
        let miters: Vec<Vec2> = (0..n)
            .map(|i| {
                let (a, b) = (normals[(i + n - 1) % n], normals[i]);
                let m = mul(add(a, b), 1.0 / (1.0 + dot(a, b)).max(0.25));
                let l = len(m);
                if l > 2.0 { mul(m, 2.0 / l) } else { m }
            })
            .collect();
        let inner: Vec<Vec2> = (0..n)
            .map(|i| sub(c.points[i], mul(miters[i], half)))
            .collect();
        let far: Vec<Vec2> = (0..n)
            .map(|i| add(c.points[i], mul(miters[i], half)))
            .collect();
        path.begin(px(inner[0]));
        for &v in &inner[1..] {
            path.line_to(px(v));
        }
        path.end(true);
        for i in 0..n {
            let j = (i + 1) % n;
            out.push(Triangle {
                p: [inner[i], inner[j], far[j]],
                cover: [255, 255, 0],
            });
            out.push(Triangle {
                p: [inner[i], far[j], far[i]],
                cover: [255, 0, 0],
            });
        }
    }
    let mut mesh: VertexBuffers<Vec2, u32> = VertexBuffers::new();
    let options = FillOptions::default()
        .with_fill_rule(FillRule::NonZero)
        .with_tolerance(0.1);
    let done = FillTessellator::new().tessellate_path(
        &path.build(),
        &options,
        &mut BuffersBuilder::new(&mut mesh, |v: FillVertex<'_>| {
            [v.position().x * unit_size, v.position().y * unit_size]
        }),
    );
    if done.is_ok() {
        for t in mesh.indices.as_chunks::<3>().0 {
            out.push(Triangle {
                p: [
                    mesh.vertices[t[0] as usize],
                    mesh.vertices[t[1] as usize],
                    mesh.vertices[t[2] as usize],
                ],
                cover: [255; 3],
            });
        }
    }
    out
}

/// A path to stroke, as straight lines within `tolerance` of it. `zeno` shifts whole curves sideways, which goes far wrong
/// where a curve turns more sharply than the line is wide, and it leaves out what is shorter than a hundredth of a pixel:
/// the dots in icons. With `round` ends those are kept.
pub(crate) fn to_stroke(commands: &[Command], tolerance: f32, cap: zeno::Cap) -> Vec<Command> {
    const DOT: f32 = 0.05;
    let mut out = Vec::new();
    let to = |p: Vec2| zeno::Point::new(p[0], p[1]);
    for part in flatten(commands, tolerance) {
        let first = part.points[0];
        let short = part.points.iter().all(|&p| len(sub(p, first)) < DOT);
        if short {
            if matches!(cap, zeno::Cap::Round) {
                out.push(Command::MoveTo(to([first[0] - DOT, first[1]])));
                out.push(Command::LineTo(to([first[0] + DOT, first[1]])));
            }
            continue;
        }
        out.push(Command::MoveTo(to(first)));
        out.extend(part.points[1..].iter().map(|&p| Command::LineTo(to(p))));
        if part.closed {
            out.push(Command::Close);
        }
    }
    out
}

/// The coverage of a path, with its top left corner from the path's origin.
pub(crate) fn mask<'style>(commands: &[Command], style: impl Into<zeno::Style<'style>>) -> Bitmap {
    let (pixels, at) = zeno::Mask::new(commands).style(style).render();
    Bitmap {
        width: at.width,
        height: at.height,
        left: at.left,
        top: at.top,
        pixels,
    }
}

/// SVG path data, as absolute commands. Stops at the first thing that does not parse, as browsers do.
pub(crate) fn parse_svg(data: &str) -> Vec<Command> {
    use svgtypes::SimplePathSegment as S;
    let p = |x: f64, y: f64| zeno::Point::new(x as f32, y as f32);
    svgtypes::SimplifyingPathParser::from(data)
        .map_while(Result::ok)
        .map(|s| match s {
            S::MoveTo { x, y } => Command::MoveTo(p(x, y)),
            S::LineTo { x, y } => Command::LineTo(p(x, y)),
            S::Quadratic { x1, y1, x, y } => Command::QuadTo(p(x1, y1), p(x, y)),
            S::CurveTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => Command::CurveTo(p(x1, y1), p(x2, y2), p(x, y)),
            S::ClosePath => Command::Close,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f32, y: f32, s: f32) -> Contour {
        Contour {
            points: vec![[x, y], [x + s, y], [x + s, y + s], [x, y + s]],
            closed: true,
        }
    }

    #[test]
    fn soft_edges_keep_the_area() {
        let tris = fill_triangles(&[square(0.0, 0.0, 100.0)], 1.0);
        // Coverage is linear across a triangle, so its average is that of the corners.
        let total: f32 = tris
            .iter()
            .map(|t| {
                let a = cross(sub(t.p[1], t.p[0]), sub(t.p[2], t.p[0])).abs() / 2.0;
                a * t.cover.iter().map(|&c| f32::from(c) / 255.0).sum::<f32>() / 3.0
            })
            .sum();
        assert!((total - 10_000.0).abs() < 5.0, "{total}");
    }

    #[test]
    fn closing_returns_to_the_start() {
        let c = parse_svg("M2 2h4v4z l1 1");
        let parts = flatten(&c, 0.1);
        assert_eq!(parts.len(), 2);
        assert!(parts[0].closed);
        assert_eq!(parts[1].points[0], [2.0, 2.0]);
    }
}
