//! Writes a PNG with every shape, line end, face and picture: `cargo run -p infinigram-gpu --example gallery [file] [scale]`.

use infinigram_draw::{
    Align, Color, Ends, Face, Fill, Pt, Rect, Seg, Shape, Stroke, Surface, Text, pt, rect,
};
use infinigram_gpu::Offscreen;

const INK: Color = Color::hex(0x171513);
const DIM: Color = Color::hex(0x5f5a54);
const LINE: Color = Color::hex(0xa39d94);
const HOT: Color = Color::hex(0xc8371e);
const WHITE: Color = Color::hex(0xffffff);
const DEEP: Color = Color::hex(0x12444d);
const BG: Color = Color::hex(0xe7e4df);

const DATABASE: &str =
    "M3 5a9 3 0 1 0 18 0a9 3 0 1 0 -18 0M3 5v14a9 3 0 0 0 18 0V5M3 12a9 3 0 0 0 18 0";
const CLOUD: &str = "M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9";

const SVG: &str = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 40 30'%3E%3Crect width='40' height='30' rx='5' fill='%232257c4'/%3E%3Ccircle cx='20' cy='15' r='10' fill='%23ffe08a'/%3E%3C/svg%3E";

#[expect(
    clippy::unnecessary_wraps,
    reason = "it is given where a fill may be left out"
)]
fn fill(color: Color) -> Option<Fill> {
    Some(Fill { color, alpha: 1.0 })
}

fn line(color: Color, width: f64) -> Stroke {
    Stroke {
        color,
        alpha: 1.0,
        width,
        ends: Ends::Butt,
        dash: None,
    }
}

fn words(s: &mut impl Surface, text: &str, face: Face, px: f64, at: Pt, color: Color) {
    s.text(Text {
        text,
        face,
        px,
        at,
        align: Align::Left,
        up: false,
        fill: Fill { color, alpha: 1.0 },
    });
}

fn path(s: &mut impl Surface, segs: &[Seg], f: Option<Fill>, st: Option<Stroke>) {
    s.shape(Shape::Path(segs), f, st);
}

fn cylinder(s: &mut impl Surface, r: Rect, f: Option<Fill>, st: Stroke) {
    use std::f64::consts::{PI, TAU};
    let (cx, e) = (r.x + r.w / 2.0, r.h * 0.09);
    let radii = pt(r.w / 2.0, e);
    path(
        s,
        &[
            Seg::Arc {
                center: pt(cx, r.y + e),
                radii,
                from: PI,
                to: TAU,
            },
            Seg::Line(pt(r.x + r.w, r.bottom() - e)),
            Seg::Arc {
                center: pt(cx, r.bottom() - e),
                radii,
                from: 0.0,
                to: PI,
            },
            Seg::Close,
        ],
        f,
        Some(st),
    );
    path(
        s,
        &[Seg::Arc {
            center: pt(cx, r.y + e),
            radii,
            from: 0.0,
            to: PI,
        }],
        None,
        Some(Stroke { color: DIM, ..st }),
    );
}

fn polygon(s: &mut impl Surface, points: &[Pt], f: Option<Fill>, st: Option<Stroke>) {
    let mut segs: Vec<Seg> = points.iter().map(|&p| Seg::Line(p)).collect();
    segs[0] = Seg::Move(points[0]);
    segs.push(Seg::Close);
    path(s, &segs, f, st);
}

fn open(s: &mut impl Surface, points: &[Pt], st: Stroke) {
    let mut segs: Vec<Seg> = points.iter().map(|&p| Seg::Line(p)).collect();
    segs[0] = Seg::Move(points[0]);
    path(s, &segs, None, Some(st));
}

/// The end of an arrow at `z`, pointing right.
fn tip(s: &mut impl Surface, kind: usize, z: Pt, size: f64, color: Color) {
    let at = |back: f64, side: f64| pt(z.x - back * size, z.y + side * size);
    let st = line(color, 1.6 * size);
    match kind {
        0 => polygon(s, &[z, at(10.0, 4.4), at(10.0, -4.4)], fill(color), None),
        1 => open(s, &[at(9.0, 5.0), z, at(9.0, -5.0)], st),
        2 => polygon(
            s,
            &[z, at(13.0, 7.0), at(13.0, -7.0)],
            fill(WHITE),
            Some(st),
        ),
        3 => polygon(
            s,
            &[z, at(9.0, 5.0), at(18.0, 0.0), at(9.0, -5.0)],
            fill(color),
            None,
        ),
        _ => {
            if kind == 5 || kind == 7 {
                open(s, &[at(0.0, 6.0), at(11.0, 0.0), at(0.0, -6.0)], st);
            } else {
                open(s, &[at(6.0, 6.0), at(6.0, -6.0)], st);
            }
            if kind == 6 || kind == 7 {
                let c = at(15.0, 0.0);
                s.shape(
                    Shape::Ellipse {
                        center: c,
                        radii: pt(3.8 * size, 3.8 * size),
                    },
                    fill(WHITE),
                    Some(st),
                );
            } else {
                let b = if kind == 4 { 10.0 } else { 14.0 };
                open(s, &[at(b, 6.0), at(b, -6.0)], st);
            }
        }
    }
}

fn arrow(s: &mut impl Surface, points: &[Pt], radius: f64, st: Stroke) {
    let half = |p: Pt, q: Pt| (p.x - q.x).hypot(p.y - q.y) / 2.0;
    let mut segs = vec![Seg::Move(points[0])];
    for i in 1..points.len() - 1 {
        segs.push(Seg::Corner {
            at: points[i],
            towards: points[i + 1],
            radius: radius
                .min(half(points[i], points[i + 1]))
                .min(half(points[i], points[i - 1])),
        });
    }
    segs.push(Seg::Line(points[points.len() - 1]));
    path(s, &segs, None, Some(st));
}

fn png_address(w: u32, h: u32) -> String {
    use base64::Engine as _;
    use base64::engine::general_purpose;

    let img = image::RgbaImage::from_fn(w, h, |x, y| {
        let on = (x / 8 + y / 8) % 2 == 0;
        let a = if x > w / 2 { 128 } else { 255 };
        image::Rgba(if on {
            [200, 55, 30, a]
        } else {
            [15, 107, 118, a]
        })
    });
    let mut bytes = Vec::new();
    img.write_to(
        &mut std::io::Cursor::new(&mut bytes),
        image::ImageFormat::Png,
    )
    .expect("a small png");
    format!(
        "data:image/png;base64,{}",
        general_purpose::STANDARD.encode(bytes)
    )
}

const SIZE: (f64, f64) = (900.0, 640.0);

#[expect(
    clippy::manual_midpoint,
    reason = "the picture is compared by eye with earlier ones"
)]
fn scene(s: &mut impl Surface) {
    s.shape(Shape::Rect(rect(0.0, 0.0, SIZE.0, SIZE.1)), fill(BG), None);

    // Boxes and other shapes.
    let outline = line(LINE, 1.25);
    let cell = |i: usize| rect(16.0 + i as f64 * 110.0, 16.0, 96.0, 64.0);
    s.shape(Shape::Rect(cell(0)), fill(WHITE), Some(outline));
    s.shape(
        Shape::Round {
            rect: cell(1),
            radius: 10.0,
        },
        fill(WHITE),
        Some(outline),
    );
    let c = cell(2);
    s.shape(
        Shape::Ellipse {
            center: c.center(),
            radii: pt(c.w / 2.0, c.h / 2.0),
        },
        fill(WHITE),
        Some(outline),
    );
    let diamond = |r: Rect| {
        let c = r.center();
        [
            pt(c.x, r.y),
            pt(r.right(), c.y),
            pt(c.x, r.bottom()),
            pt(r.x, c.y),
        ]
    };
    let hexagon = |r: Rect| {
        let (d, cy) = ((r.w * 0.16).min(r.h * 0.4), r.center().y);
        [
            pt(r.x + d, r.y),
            pt(r.right() - d, r.y),
            pt(r.right(), cy),
            pt(r.right() - d, r.bottom()),
            pt(r.x + d, r.bottom()),
            pt(r.x, cy),
        ]
    };
    let slant = |r: Rect| {
        let d = (r.w * 0.12).min(r.h * 0.4);
        [
            pt(r.x + d, r.y),
            pt(r.right(), r.y),
            pt(r.right() - d, r.bottom()),
            pt(r.x, r.bottom()),
        ]
    };
    polygon(s, &diamond(cell(3)), fill(WHITE), Some(outline));
    polygon(s, &hexagon(cell(4)), fill(WHITE), Some(outline));
    polygon(s, &slant(cell(5)), fill(WHITE), Some(outline));
    s.shape(
        Shape::Round {
            rect: cell(6),
            radius: 32.0,
        },
        fill(DEEP),
        Some(outline),
    );
    cylinder(s, cell(7), fill(WHITE), outline);

    // The same dashed.
    let dashed = Stroke {
        dash: Some([6.0, 4.0]),
        ..outline
    };
    let row = |i: usize| rect(16.0 + i as f64 * 110.0, 96.0, 96.0, 64.0);
    s.shape(Shape::Rect(row(0)), None, Some(dashed));
    s.shape(
        Shape::Round {
            rect: row(1),
            radius: 10.0,
        },
        fill(WHITE),
        Some(dashed),
    );
    let c = row(2);
    s.shape(
        Shape::Ellipse {
            center: c.center(),
            radii: pt(c.w / 2.0, c.h / 2.0),
        },
        None,
        Some(dashed),
    );
    polygon(s, &diamond(row(3)), None, Some(dashed));
    polygon(s, &hexagon(row(4)), fill(WHITE), Some(dashed));
    s.shape(
        Shape::Round {
            rect: row(5),
            radius: 8.0,
        },
        None,
        Some(Stroke {
            dash: Some([8.0, 5.0]),
            width: 2.5,
            color: Color::hex(0x2f7a1f),
            ..outline
        }),
    );
    s.shape(
        Shape::Round {
            rect: row(6),
            radius: 10.0,
        },
        fill(WHITE),
        Some(line(HOT, 2.5)),
    );
    // Thin outlines at half a pixel, and a see-through fill over another.
    s.shape(
        Shape::Rect(rect(786.0, 96.5, 40.0, 64.0)),
        fill(WHITE),
        Some(line(INK, 0.5)),
    );
    s.shape(
        Shape::Rect(rect(836.0, 96.0, 40.0, 40.0)),
        Some(Fill {
            color: HOT,
            alpha: 0.5,
        }),
        None,
    );
    s.shape(
        Shape::Rect(rect(856.0, 120.0, 40.0, 40.0)),
        Some(Fill {
            color: DEEP,
            alpha: 0.5,
        }),
        None,
    );

    // Arrows with corners: plain, dashed, thick and see-through.
    let pts = |x: f64| {
        [
            pt(x, 180.0),
            pt(x + 60.0, 180.0),
            pt(x + 60.0, 240.0),
            pt(x + 130.0, 240.0),
        ]
    };
    arrow(s, &pts(20.0), 10.0, line(INK, 1.6));
    tip(s, 0, pt(150.0, 240.0), 1.0, INK);
    arrow(
        s,
        &pts(170.0),
        10.0,
        Stroke {
            dash: Some([7.0, 5.0]),
            ..line(INK, 1.6)
        },
    );
    arrow(
        s,
        &pts(320.0),
        16.0,
        Stroke {
            alpha: 0.4,
            ..line(HOT, 9.0)
        },
    );
    open(
        s,
        &[
            pt(470.0, 240.0),
            pt(500.0, 180.0),
            pt(530.0, 240.0),
            pt(600.0, 200.0),
        ],
        Stroke {
            alpha: 0.4,
            ..line(DEEP, 9.0)
        },
    );
    open(
        s,
        &[
            pt(620.0, 240.0),
            pt(650.0, 180.0),
            pt(680.0, 240.0),
            pt(750.0, 200.0),
        ],
        Stroke {
            alpha: 0.4,
            ends: Ends::Round,
            ..line(DEEP, 9.0)
        },
    );

    // Every end, at twice the size and at its usual size.
    for kind in 0..8 {
        let x = 100.0 + kind as f64 * 105.0;
        open(s, &[pt(x - 70.0, 270.0), pt(x, 270.0)], line(INK, 3.2));
        tip(s, kind, pt(x, 270.0), 2.0, INK);
        open(s, &[pt(x - 40.0, 298.0), pt(x, 298.0)], line(INK, 1.6));
        tip(s, kind, pt(x, 298.0), 1.0, INK);
    }

    // Faces and sizes.
    let faces = [
        Face::Sans,
        Face::SansMedium,
        Face::SansBold,
        Face::Mono,
        Face::MonoSemi,
    ];
    for (i, face) in faces.into_iter().enumerate() {
        let y = 320.0 + i as f64 * 20.0;
        words(
            s,
            "Payments API → 4,096 != 0 -> fi AVAT",
            face,
            14.0,
            pt(16.0, y),
            INK,
        );
    }
    for (i, px) in [10.0, 11.0, 12.0, 13.0, 16.0].into_iter().enumerate() {
        let y = 322.0 + i as f64 * 19.0;
        words(s, "Kept for 30 days. Wj", Face::Sans, px, pt(340.0, y), DIM);
    }
    s.shape(
        Shape::Rect(rect(560.0, 312.0, 170.0, 100.0)),
        fill(DEEP),
        None,
    );
    words(
        s,
        "Light on dark 10px",
        Face::Sans,
        10.0,
        pt(568.0, 326.0),
        WHITE,
    );
    words(
        s,
        "Light on dark 13px",
        Face::SansMedium,
        13.0,
        pt(568.0, 346.0),
        WHITE,
    );
    words(
        s,
        "Orders database",
        Face::SansBold,
        16.0,
        pt(568.0, 370.0),
        WHITE,
    );
    words(
        s,
        "created_at  timestamptz",
        Face::Mono,
        11.0,
        pt(568.0, 394.0),
        WHITE,
    );
    for (i, align) in [Align::Left, Align::Center, Align::Right]
        .into_iter()
        .enumerate()
    {
        s.text(Text {
            text: ["left", "center", "right"][i],
            face: Face::Sans,
            px: 12.0,
            at: pt(800.0, 320.0 + i as f64 * 16.0),
            align,
            up: false,
            fill: Fill {
                color: INK,
                alpha: 1.0,
            },
        });
    }
    open(s, &[pt(800.0, 310.0), pt(800.0, 366.0)], line(HOT, 0.5));
    for (x, label) in [(760.0, "reads from"), (880.0, "writes to")] {
        s.text(Text {
            text: label,
            face: Face::SansMedium,
            px: 12.0,
            at: pt(x, 410.0),
            align: Align::Center,
            up: true,
            fill: Fill {
                color: INK,
                alpha: 1.0,
            },
        });
    }

    // Large letters are outlines; other scripts and emoji come from the system.
    words(s, "Ag8", Face::SansBold, 130.0, pt(16.0, 486.0), INK);
    words(
        s,
        "日本語 한글 Ωπ ✓ 🚀🙂",
        Face::Sans,
        22.0,
        pt(340.0, 426.0),
        INK,
    );

    // Icons.
    let mut x = 340.0;
    for size in [12.0, 16.0, 24.0, 40.0, 64.0] {
        s.icon(DATABASE, pt(x, 450.0), size, INK, 1.0);
        s.icon(CLOUD, pt(x, 520.0), size, HOT, 1.0);
        x += size + 14.0;
    }
    s.icon(CLOUD, pt(560.0, 440.0), 140.0, DEEP, 0.5);

    // Pictures.
    let png = png_address(64, 48);
    for (id, src, at) in [
        ("png", png.as_str(), rect(720.0, 440.0, 64.0, 48.0)),
        ("png", png.as_str(), rect(796.0, 440.0, 32.0, 24.0)),
        ("svg", SVG, rect(720.0, 500.0, 120.0, 90.0)),
    ] {
        if s.picture_size(id, src).is_some() {
            s.picture(id, src, at, 1.0);
        }
    }

    // A pen drawing.
    let pen: Vec<(f64, f64)> = (0..40)
        .map(|i| {
            let t = f64::from(i) / 39.0;
            (
                20.0 + t * 280.0,
                590.0 + (t * 14.0).sin() * 24.0 * (1.0 - t * 0.5),
            )
        })
        .collect();
    let mut segs = vec![Seg::Move(pt(pen[0].0, pen[0].1))];
    for w in pen[1..].windows(2) {
        segs.push(Seg::Quad {
            control: pt(w[0].0, w[0].1),
            to: pt((w[0].0 + w[1].0) / 2.0, (w[0].1 + w[1].1) / 2.0),
        });
    }
    segs.push(Seg::Line(pt(pen[39].0, pen[39].1)));
    path(
        s,
        &segs,
        None,
        Some(Stroke {
            ends: Ends::Round,
            ..line(Color::hex(0x8a3a9c), 3.0)
        }),
    );

    // Clipping, nested.
    s.clip(rect(340.0, 590.0, 200.0, 36.0));
    s.shape(
        Shape::Ellipse {
            center: pt(440.0, 608.0),
            radii: pt(130.0, 40.0),
        },
        fill(WHITE),
        Some(line(INK, 2.0)),
    );
    s.clip(rect(400.0, 560.0, 100.0, 60.0));
    words(
        s,
        "clipped twice, this line is long",
        Face::SansBold,
        18.0,
        pt(350.0, 608.0),
        INK,
    );
    s.unclip();
    s.unclip();
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let file = args.next().unwrap_or_else(|| "gallery.png".into());
    let scale: f64 = args.next().map_or(Ok(1.0), |s| s.parse())?;
    let mut off = Offscreen::new()?;
    let picture = off.render(SIZE.0, SIZE.1, scale, scene)?;
    image::save_buffer(
        &file,
        &picture.rgba,
        picture.width,
        picture.height,
        image::ExtendedColorType::Rgba8,
    )?;
    println!("{file}: {}, {:?}", off.adapter(), off.canvas.stats());
    Ok(())
}
