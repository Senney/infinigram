//! Draws into memory and checks pixels.

use std::sync::mpsc;
use std::time::Duration;

use infinigram_draw::{
    Align, Color, Ends, Face, Fill, Ruler, Seg, Shape, Size, Stroke, Surface, Text, pt, rect,
};
use infinigram_gpu::{Canvas, Error, Handles, Image, Offscreen, Pace};

const BLACK: Color = Color { r: 0, g: 0, b: 0 };
const WHITE: Color = Color {
    r: 255,
    g: 255,
    b: 255,
};
const RED: Color = Color { r: 255, g: 0, b: 0 };

fn open() -> Offscreen {
    Offscreen::shared().expect("an adapter, if only a software one")
}

fn draw(w: f64, h: f64, f: impl FnOnce(&mut Canvas)) -> Image {
    open().render(w, h, 1.0, f).expect("a picture")
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "it is given where a fill may be left out"
)]
fn solid(color: Color) -> Option<Fill> {
    Some(Fill { color, alpha: 1.0 })
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "it is given where a fill may be left out"
)]
fn half(color: Color) -> Option<Fill> {
    Some(Fill { color, alpha: 0.5 })
}

fn pen(width: f64) -> Stroke {
    Stroke {
        color: BLACK,
        alpha: 1.0,
        width,
        ends: Ends::Butt,
        dash: None,
    }
}

fn label(text: &str, face: Face, px: f64, x: f64, y: f64) -> Text<'_> {
    Text {
        text,
        face,
        px,
        at: pt(x, y),
        align: Align::Left,
        up: false,
        fill: Fill {
            color: BLACK,
            alpha: 1.0,
        },
    }
}

fn alpha(p: &Image, x: u32, y: u32) -> u8 {
    p.pixel(x, y)[3]
}

/// Left, top, right and bottom of everything painted, the last two exclusive.
fn inked(p: &Image) -> Option<[u32; 4]> {
    let mut found: Option<[u32; 4]> = None;
    for y in 0..p.height {
        for x in 0..p.width {
            if alpha(p, x, y) > 8 {
                let f = found.get_or_insert([x, y, x + 1, y + 1]);
                *f = [f[0].min(x), f[1].min(y), f[2].max(x + 1), f[3].max(y + 1)];
            }
        }
    }
    found
}

fn ink(p: &Image) -> u64 {
    p.rgba
        .iter()
        .skip(3)
        .step_by(4)
        .map(|&a| u64::from(a))
        .sum()
}

fn lines(points: &[(f64, f64)]) -> Vec<Seg> {
    points
        .iter()
        .enumerate()
        .map(|(i, &(x, y))| match i {
            0 => Seg::Move(pt(x, y)),
            _ => Seg::Line(pt(x, y)),
        })
        .collect()
}

#[test]
fn canvas_can_be_shared_between_threads() {
    fn shared<T: Send + Sync + 'static>() {}
    shared::<Canvas>();
}

#[test]
fn fill_and_one_pixel_outline_are_exact() {
    for radius in [0.0, 6.0] {
        let p = draw(60.0, 50.0, |c| {
            c.shape(
                Shape::Round {
                    rect: rect(10.5, 10.5, 40.0, 30.0),
                    radius,
                },
                solid(WHITE),
                Some(pen(1.0)),
            );
        });
        assert_eq!(p.pixel(10, 25), [0, 0, 0, 255], "left edge");
        assert_eq!(p.pixel(50, 25), [0, 0, 0, 255], "right edge");
        assert_eq!(p.pixel(30, 10), [0, 0, 0, 255], "top edge");
        assert_eq!(p.pixel(30, 40), [0, 0, 0, 255], "bottom edge");
        assert_eq!(p.pixel(11, 25), [255, 255, 255, 255], "inside");
        assert_eq!(alpha(&p, 9, 25), 0, "outside");
        assert_eq!(alpha(&p, 51, 25), 0, "outside");
        assert_eq!(alpha(&p, 10, 10), if radius > 0.0 { 0 } else { 255 });
    }
}

#[test]
fn ellipse_covers_its_inside_only() {
    let p = draw(60.0, 40.0, |c| {
        c.shape(
            Shape::Ellipse {
                center: pt(30.0, 20.0),
                radii: pt(20.0, 10.0),
            },
            solid(RED),
            None,
        );
    });
    assert_eq!(p.pixel(30, 20), [255, 0, 0, 255]);
    assert_eq!(p.pixel(11, 20), [255, 0, 0, 255]);
    assert_eq!(alpha(&p, 8, 20), 0);
    assert_eq!(alpha(&p, 13, 12), 0);
}

#[test]
fn colours_blend_as_on_a_browser_canvas() {
    let p = draw(20.0, 20.0, |c| {
        c.shape(Shape::Rect(rect(0.0, 0.0, 20.0, 20.0)), solid(WHITE), None);
        c.shape(Shape::Rect(rect(0.0, 0.0, 20.0, 20.0)), half(BLACK), None);
    });
    let [r, g, b, a] = p.pixel(10, 10);
    assert!((127..=128).contains(&r), "{r}");
    assert_eq!((g, b, a), (r, r, 255));
}

#[test]
fn later_calls_paint_over_earlier_ones_across_kinds() {
    let p = draw(60.0, 40.0, |c| {
        c.text(label("MMMM", Face::SansBold, 30.0, 2.0, 20.0));
        c.shape(Shape::Rect(rect(0.0, 0.0, 30.0, 40.0)), solid(RED), None);
        c.shape(
            Shape::Path(&lines(&[(0.0, 20.0), (60.0, 20.0)])),
            None,
            Some(pen(4.0)),
        );
    });
    for y in 0..40 {
        let want = if (18..22).contains(&y) {
            [0, 0, 0, 255]
        } else {
            [255, 0, 0, 255]
        };
        assert_eq!(p.pixel(10, y), want, "row {y}");
    }
}

#[test]
fn dashes_keep_their_rhythm_around_a_corner() {
    let st = Stroke {
        dash: Some([6.0, 4.0]),
        ..pen(1.0)
    };
    let p = draw(50.0, 60.0, |c| {
        let segs = lines(&[(0.0, 10.5), (33.5, 10.5), (33.5, 60.0)]);
        c.shape(Shape::Path(&segs), None, Some(st));
    });
    for x in 0..30 {
        let want = if x % 10 < 6 { 255 } else { 0 };
        assert_eq!(alpha(&p, x, 10), want, "column {x}");
    }
    // Along the second piece the distance is 33.5 + (y + 0.5 - 10.5).
    for y in 14..55 {
        let along = 33.5 + f64::from(y) + 0.5 - 10.5;
        let in_dash = along % 10.0;
        if (in_dash - 6.0).abs() < 0.75 || !(0.75..=9.25).contains(&in_dash) {
            continue;
        }
        let want = if in_dash < 6.0 { 255 } else { 0 };
        assert_eq!(alpha(&p, 33, y), want, "row {y}");
    }
}

#[test]
fn see_through_lines_have_no_darker_joints() {
    let st = Stroke {
        alpha: 0.5,
        ..pen(9.0)
    };
    let cornered = [
        Seg::Move(pt(10.0, 80.0)),
        Seg::Corner {
            at: pt(60.0, 80.0),
            towards: pt(60.0, 120.0),
            radius: 12.0,
        },
        Seg::Line(pt(60.0, 120.0)),
    ];
    for ends in [Ends::Butt, Ends::Round] {
        let p = draw(160.0, 130.0, |c| {
            let zig = lines(&[(10.0, 50.0), (40.0, 10.0), (70.0, 50.0), (150.0, 20.0)]);
            c.shape(Shape::Path(&zig), None, Some(Stroke { ends, ..st }));
            c.shape(Shape::Path(&cornered), None, Some(Stroke { ends, ..st }));
        });
        let most = p.rgba.iter().skip(3).step_by(4).max().copied();
        assert!(most.is_some_and(|a| a <= 129), "{ends:?}: {most:?}");
        for (x, y) in [(40, 11), (69, 48), (30, 80), (60, 100)] {
            assert!(
                (126..=129).contains(&alpha(&p, x, y)),
                "{ends:?} at {x},{y}: {}",
                alpha(&p, x, y)
            );
        }
    }
}

#[test]
fn large_see_through_lines_are_no_darker_where_they_cross() {
    // A loop of pen strokes, as a highlighter makes them: too large for the masks kept at full size, or for the atlas.
    for size in [500.0, 1500.0] {
        let k = size / 500.0;
        let p = draw(size, size, |c| {
            let at = |x: f64, y: f64| pt(x * k, y * k);
            let path = [
                Seg::Move(at(50.0, 50.0)),
                Seg::Quad {
                    control: at(450.0, 450.0),
                    to: at(450.0, 250.0),
                },
                Seg::Quad {
                    control: at(450.0, 50.0),
                    to: at(50.0, 450.0),
                },
            ];
            let st = Stroke {
                alpha: 0.5,
                ends: Ends::Round,
                ..pen(30.0 * k)
            };
            c.shape(Shape::Path(&path), None, Some(st));
        });
        let most = p.rgba.iter().skip(3).step_by(4).max().copied();
        assert!(most.is_some_and(|a| a <= 129), "{size}: {most:?}");
        let near = (50.0 * k) as u32;
        assert!(alpha(&p, near, near) >= 126, "{size}: the line is there");
    }
}

#[test]
fn shapes_made_of_parts_have_no_seams() {
    let p = draw(200.0, 80.0, |c| {
        let mut hexagon = lines(&[
            (20.0, 10.0),
            (80.0, 10.0),
            (95.0, 40.3),
            (80.0, 70.0),
            (20.0, 70.0),
            (5.0, 40.3),
        ]);
        hexagon.push(Seg::Close);
        c.shape(Shape::Path(&hexagon), half(BLACK), None);
        c.shape(
            Shape::Rect(rect(110.0, 10.0, 80.0, 60.0)),
            half(BLACK),
            None,
        );
    });
    for y in 12..68 {
        for x in [25, 50, 75, 150] {
            assert!(
                (127..=128).contains(&alpha(&p, x, y)),
                "{x},{y}: {}",
                alpha(&p, x, y)
            );
        }
    }
}

#[test]
fn clips_nest_and_end() {
    let everything = Shape::Rect(rect(-10.0, -10.0, 200.0, 200.0));
    let p = draw(80.0, 60.0, |c| {
        c.clip(rect(10.0, 10.0, 40.0, 40.0));
        c.clip(rect(30.0, 0.0, 100.0, 25.0));
        c.shape(everything, solid(RED), None);
        c.unclip();
        c.unclip();
    });
    assert_eq!(inked(&p), Some([30, 10, 50, 25]));
    assert_eq!(alpha(&p, 30, 10), 255);
    assert_eq!(alpha(&p, 49, 24), 255);
    let p = draw(80.0, 60.0, |c| {
        c.clip(rect(10.0, 10.0, 20.0, 20.0));
        c.unclip();
        c.shape(everything, solid(RED), None);
    });
    assert_eq!(inked(&p), Some([0, 0, 80, 60]));
}

#[test]
fn text_is_as_wide_as_it_says() {
    let mut off = open();
    for (face, px) in [
        (Face::Sans, 13.0),
        (Face::SansBold, 47.0),
        (Face::Mono, 11.0),
    ] {
        let text = "HIHIHIHIHIHIHIH";
        let width = off.canvas.width(text, face, px);
        let unit = off.canvas.width(text, face, 1.0);
        assert!((width - unit * px).abs() < 1e-9);
        let p = off
            .render(600.0, 80.0, 1.0, |c| {
                c.text(label(text, face, px, 10.0, 40.0));
            })
            .expect("a picture");
        let [left, _, right, _] = inked(&p).expect("letters");
        // Ink starts and ends a side bearing inside the advance.
        assert!(
            f64::from(left) >= 10.0 && f64::from(left) < 10.0 + 0.2 * px,
            "{left}"
        );
        let end = 10.0 + width;
        assert!(
            f64::from(right) <= end + 1.0 && f64::from(right) > end - 0.2 * px,
            "{right} {end}"
        );
    }
}

#[test]
fn middle_of_the_line_is_the_middle_of_the_em_box() {
    // The baseline is the middle plus the ascent less half the size, on a whole pixel.
    for (face, lowest) in [(Face::Sans, 55), (Face::Mono, 54)] {
        let p = draw(60.0, 80.0, |c| c.text(label("H", face, 20.0, 10.0, 50.0)));
        assert_eq!(inked(&p).map(|b| b[3] - 1), Some(lowest), "{face:?}");
    }
}

#[expect(clippy::manual_midpoint, reason = "far from overflowing")]
#[test]
fn large_letters_are_filled() {
    let p = draw(200.0, 300.0, |c| {
        c.text(label("I", Face::SansBold, 240.0, 20.0, 150.0));
    });
    let [left, top, right, bottom] = inked(&p).expect("a letter");
    let x = (left + right) / 2;
    for y in top + 1..bottom - 1 {
        assert_eq!(alpha(&p, x, y), 255, "row {y}");
    }
}

#[test]
fn a_full_frame_keeps_every_letter() {
    let letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let early = |c: &mut Canvas| c.text(label("first words", Face::Sans, 14.0, 4.0, 12.0));
    let mut off = open();
    let alone = off.render(600.0, 200.0, 1.0, early).expect("a picture");
    let crowded = off
        .render(600.0, 200.0, 1.0, |c| {
            early(c);
            for i in 0..160 {
                let px = 60.0 + f64::from(i) * 0.25;
                c.text(label(letters, Face::Sans, px, 0.0, 130.0));
            }
        })
        .expect("a picture");
    assert!(
        off.canvas.stats().atlas_layers > 12,
        "{:?}",
        off.canvas.stats()
    );
    let top = |p: &Image| p.rgba[..(600 * 24 * 4)].to_vec();
    assert_eq!(top(&alone), top(&crowded));
    // The frames after it start over with old layers and still show everything.
    for _ in 0..3 {
        let again = off.render(600.0, 200.0, 1.0, early).expect("a picture");
        assert_eq!(top(&alone), top(&again));
    }
}

#[test]
fn moving_frames_look_nearly_the_same() {
    let scene = |c: &mut Canvas| {
        c.text(label("Orders service", Face::SansMedium, 17.0, 4.0, 20.0));
        c.icon("M4 4h16v16H4z M4 12h16", pt(150.0, 4.0), 33.0, BLACK, 1.0);
    };
    let mut off = open();
    let rest = off.render(200.0, 40.0, 1.0, scene).expect("a picture");
    off.canvas.begin(200.0, 40.0, 1.0, Pace::Moving);
    scene(&mut off.canvas);
    off.canvas.finish();
    let moving = off.read_back().expect("a picture");
    let (a, b) = (ink(&rest) as f64, ink(&moving) as f64);
    assert!((a - b).abs() < 0.12 * a, "{a} {b}");
    let (a, b) = (inked(&rest).expect("ink"), inked(&moving).expect("ink"));
    assert!(
        a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 2),
        "{a:?} {b:?}"
    );
}

#[test]
fn a_scale_factor_multiplies_the_pixels() {
    let p = open()
        .render(40.0, 30.0, 2.0, |c| {
            c.shape(Shape::Rect(rect(5.0, 5.0, 10.0, 10.0)), solid(RED), None);
        })
        .expect("a picture");
    assert_eq!((p.width, p.height), (80, 60));
    assert_eq!(inked(&p), Some([10, 10, 30, 30]));
}

#[test]
fn system_fonts_wait_for_a_character_that_needs_them() {
    let mut off = open();
    off.render(200.0, 40.0, 1.0, |c| {
        c.text(label("Plain words -> 42 éü", Face::Sans, 14.0, 4.0, 20.0));
    })
    .expect("a picture");
    assert!(!off.canvas.has_system_fonts());
    off.canvas.width("日本", Face::Sans, 14.0);
    assert!(off.canvas.has_system_fonts());
}

#[test]
fn system_fonts_are_read_elsewhere_and_announced() {
    let (device, _queue) = device();
    let (tx, rx) = mpsc::channel();
    let mut c = Canvas::new(&device, wgpu::TextureFormat::Bgra8Unorm, 1, move || {
        let _ = tx.send(());
    });
    let frame = |c: &mut Canvas| {
        c.begin(100.0, 100.0, 1.0, Pace::AtRest);
        c.text(label("日本", Face::Sans, 14.0, 4.0, 20.0));
        c.finish();
        c.stats().instances
    };
    // Nothing is drawn for them yet, and the frame did not wait for the fonts.
    assert_eq!(frame(&mut c), 0);
    assert!(!c.has_system_fonts());
    let before = c.revision();
    rx.recv_timeout(Duration::from_secs(60))
        .expect("told that they arrived");
    let drawn = frame(&mut c);
    assert!(c.has_system_fonts());
    assert_ne!(c.revision(), before);
    // Two letters, or two boxes on a machine without a font for them.
    assert_eq!(drawn, 2);
}

/// 2 by 2 pixels of red.
const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAEUlEQVR4nGP4z8DwH4QZYAwAR8oH+WdZbrcAAAAASUVORK5CYII=";
const SVG: &str = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='30' height='20'%3E%3Crect width='30' height='20' fill='%230000ff'/%3E%3C/svg%3E";

#[test]
fn pictures_show_their_pixels() {
    let p = draw(80.0, 40.0, |c| {
        assert_eq!(c.picture_size("a", PNG), Some(Size { w: 2.0, h: 2.0 }));
        assert_eq!(c.picture_size("b", SVG), Some(Size { w: 30.0, h: 20.0 }));
        assert_eq!(c.picture_size("c", "data:image/png;base64,AAAA"), None);
        assert_eq!(c.picture_size("d", "not a data address"), None);
        c.picture("a", PNG, rect(4.0, 4.0, 20.0, 20.0), 1.0);
        c.picture("b", SVG, rect(40.0, 4.0, 30.0, 20.0), 0.5);
        c.picture(
            "c",
            "data:image/png;base64,AAAA",
            rect(0.0, 0.0, 80.0, 40.0),
            1.0,
        );
    });
    assert_eq!(p.pixel(14, 14), [255, 0, 0, 255]);
    assert_eq!(alpha(&p, 2, 14), 0);
    let [r, g, b, a] = p.pixel(55, 14);
    assert_eq!((r, g, b), (0, 0, 255));
    assert!((127..=128).contains(&a), "{a}");
}

fn device() -> (wgpu::Device, wgpu::Queue) {
    let off = open();
    let Handles { device, queue } = off.device();
    (device.clone(), queue.clone())
}

#[test]
fn a_picture_is_read_elsewhere_and_announced() {
    let (device, _queue) = device();
    let (tx, rx) = mpsc::channel();
    let mut c = Canvas::new(&device, wgpu::TextureFormat::Bgra8Unorm, 1, move || {
        let _ = tx.send(());
    });
    c.begin(100.0, 100.0, 1.0, Pace::AtRest);
    assert_eq!(c.picture_size("a", SVG), None);
    c.finish();
    rx.recv_timeout(Duration::from_secs(20))
        .expect("told that it arrived");
    c.begin(100.0, 100.0, 1.0, Pace::AtRest);
    assert_eq!(c.picture_size("a", SVG), Some(Size { w: 30.0, h: 20.0 }));
    c.finish();
}

#[test]
fn paints_into_a_multisampled_pass_that_someone_else_owns() {
    let (device, queue) = device();
    let format = wgpu::TextureFormat::Bgra8Unorm;
    let mut c = Canvas::new(&device, format, 4, || {});
    let make = |samples| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: 64,
                    height: 64,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default())
    };
    let (many, one) = (make(4), make(1));
    // An empty frame, then a full one.
    for full in [false, true] {
        c.begin(64.0, 64.0, 1.0, Pace::AtRest);
        if full {
            c.shape(Shape::Rect(rect(1.0, 1.0, 9.0, 9.0)), solid(RED), None);
            c.text(label("Hi 🙂", Face::Sans, 14.0, 4.0, 30.0));
        }
        c.finish();
        let errors = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        c.prepare(&device, &queue, &mut encoder);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &many,
                    depth_slice: None,
                    resolve_target: Some(&one),
                    ops: wgpu::Operations::default(),
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            c.paint(&mut pass);
        }
        queue.submit([encoder.finish()]);
        assert!(pollster::block_on(errors.pop()).is_none());
    }
}

#[test]
fn odd_numbers_and_empty_things_are_harmless() {
    let mut off = open();
    let odd = [
        f64::NAN,
        f64::INFINITY,
        -f64::INFINITY,
        1e30,
        -1e30,
        0.0,
        -5.0,
    ];
    off.render(50.0, 50.0, 1.0, |c| {
        for v in odd {
            c.shape(Shape::Rect(rect(v, 1.0, v, v)), solid(RED), Some(pen(v)));
            c.shape(
                Shape::Round {
                    rect: rect(1.0, v, 9.0, 9.0),
                    radius: v,
                },
                solid(RED),
                Some(pen(1.0)),
            );
            c.shape(
                Shape::Ellipse {
                    center: pt(v, v),
                    radii: pt(v, 3.0),
                },
                solid(RED),
                Some(pen(1.0)),
            );
            let segs = lines(&[(v, 1.0), (20.0, v), (30.0, 30.0)]);
            let dashed = Stroke {
                dash: Some([6.0, 4.0]),
                ..pen(2.0)
            };
            c.shape(Shape::Path(&segs), solid(RED), Some(dashed));
            c.text(label("x", Face::Sans, v, 10.0, 10.0));
            c.text(label("x", Face::Sans, 12.0, v, v));
            c.icon("M4 4h16v16", pt(v, v), v, BLACK, 1.0);
            c.picture("a", PNG, rect(v, v, v, v), 1.0);
        }
        c.shape(Shape::Path(&[]), solid(RED), Some(pen(1.0)));
        c.shape(
            Shape::Path(&lines(&[(5.0, 5.0)])),
            solid(RED),
            Some(pen(1.0)),
        );
        c.shape(Shape::Path(&[Seg::Close]), solid(RED), Some(pen(1.0)));
        c.text(label("", Face::Sans, 12.0, 1.0, 1.0));
        c.text(label("a\nb\tc", Face::Sans, 12.0, 1.0, 1.0));
        c.unclip();
        c.clip(rect(0.0, 0.0, -5.0, f64::NAN));
    })
    .expect("a picture");
}

#[test]
fn a_triangle_with_no_area_paints_nothing() {
    let p = draw(20.0, 20.0, |c| {
        for points in [[(5.0, 5.0); 3], [(2.0, 2.0), (9.0, 9.0), (15.0, 15.0)]] {
            let mut segs = lines(&points);
            segs.push(Seg::Close);
            c.shape(Shape::Path(&segs), solid(RED), None);
        }
    });
    assert_eq!(inked(&p), None);
}

#[test]
fn a_picture_too_large_is_an_error() {
    let out = open().render(1e6, 4.0, 1.0, |_| {});
    assert!(matches!(out, Err(Error::TooLarge { .. })));
}
