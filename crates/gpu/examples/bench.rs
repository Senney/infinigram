//! CPU time per frame for boxes with labels and arrows: `cargo run --release -p infinigram-gpu --example bench`.
//!
//! "record" is the drawing calls, "prepare" is writing the frame for the graphics card. Waiting for the card to draw
//! is not counted.

use std::time::{Duration, Instant};

use infinigram_draw::{
    Align, Color, Ends, Face, Fill, Seg, Shape, Stroke, Surface, Text, pt, rect,
};
use infinigram_gpu::{Canvas, Pace};

const SIZE: (f64, f64) = (1920.0, 1200.0);
const FRAMES: usize = 60;

fn scene(c: &mut Canvas, n: usize, labels: &[String], zoom: f64) {
    let across = (n as f64 * SIZE.0 / SIZE.1).sqrt().ceil() as usize;
    let cell = (SIZE.0 / across as f64, SIZE.1 / n.div_ceil(across) as f64);
    let white = Fill {
        color: Color {
            r: 255,
            g: 255,
            b: 255,
        },
        alpha: 1.0,
    };
    let line = Stroke {
        color: Color {
            r: 163,
            g: 157,
            b: 148,
        },
        alpha: 1.0,
        width: 1.25,
        ends: Ends::Butt,
        dash: None,
    };
    // Zooming about the middle moves and resizes everything a little each frame.
    let z = |x: f64, y: f64| {
        pt(
            SIZE.0 / 2.0 + (x - SIZE.0 / 2.0) * zoom,
            SIZE.1 / 2.0 + (y - SIZE.1 / 2.0) * zoom,
        )
    };
    let place = |i: usize| ((i % across) as f64 * cell.0, (i / across) as f64 * cell.1);
    for i in 0..n {
        let (x, y) = place(i);
        let p = z(x + 2.0, y + 2.0);
        let (w, h) = ((cell.0 - 6.0) * zoom, (cell.1 - 6.0) * zoom);
        c.shape(
            Shape::Round {
                rect: rect(p.x, p.y, w, h),
                radius: 3.0 * zoom,
            },
            Some(white),
            Some(line),
        );
    }
    let ink = Fill {
        color: Color {
            r: 23,
            g: 21,
            b: 19,
        },
        alpha: 1.0,
    };
    for i in 0..n {
        let (x, y) = place(i);
        let (a, m, b) = (
            z(x + cell.0 - 4.0, y + 4.0),
            z(x + cell.0 - 1.0, y + 4.0),
            z(x + cell.0 - 1.0, y + cell.1 - 2.0),
        );
        let e = z(x + cell.0 + 3.0, y + cell.1 - 2.0);
        let segs = [
            Seg::Move(a),
            Seg::Corner {
                at: m,
                towards: b,
                radius: 2.0 * zoom,
            },
            Seg::Corner {
                at: b,
                towards: e,
                radius: 2.0 * zoom,
            },
            Seg::Line(e),
        ];
        c.shape(
            Shape::Path(&segs),
            None,
            Some(Stroke { width: 1.0, ..line }),
        );
        let back = e.x - 3.0 * zoom;
        let head = [
            Seg::Move(e),
            Seg::Line(pt(back, e.y + 1.5 * zoom)),
            Seg::Line(pt(back, e.y - 1.5 * zoom)),
            Seg::Close,
        ];
        c.shape(Shape::Path(&head), Some(ink), None);
    }
    for (i, label) in labels.iter().enumerate().take(n) {
        let (x, y) = place(i);
        c.text(Text {
            text: label,
            face: Face::SansMedium,
            px: 9.0 * zoom,
            at: z(x + 4.0, y + cell.1 / 2.0),
            align: Align::Left,
            up: false,
            fill: ink,
        });
    }
}

fn median(mut v: Vec<Duration>) -> f64 {
    v.sort();
    v[v.len() / 2].as_secs_f64() * 1000.0
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let instance = infinigram_gpu::instance();
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))?;
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;
    println!(
        "{}, {FRAMES} frames each, medians in ms",
        adapter.get_info().name
    );
    // Names of nine to eleven letters, many different.
    let kinds = ["Orders", "Payment", "Search", "Billing", "Users", "Mail"];
    let labels: Vec<String> = (0..10_000)
        .map(|i| format!("{} {:03}", kinds[i % kinds.len()], i % 997))
        .collect();
    println!(
        "{:>7} {:>8} {:>8} {:>8} {:>8} {:>10}",
        "boxes", "view", "record", "prepare", "total", "instances"
    );
    for n in [1_000, 3_000, 10_000] {
        for moving in [true, false] {
            let mut canvas = Canvas::new(&device, wgpu::TextureFormat::Bgra8Unorm, 1, || {});
            let (mut record, mut prepare, mut total) = (Vec::new(), Vec::new(), Vec::new());
            let mut first = 0.0;
            for frame in 0..FRAMES + 3 {
                // At rest the same frame again; moving, a fresh zoom each time.
                let zoom = if moving {
                    1.0 + (frame % 40) as f64 * 0.004
                } else {
                    1.0
                };
                let start = Instant::now();
                canvas.begin(
                    SIZE.0,
                    SIZE.1,
                    1.0,
                    if moving { Pace::Moving } else { Pace::AtRest },
                );
                scene(&mut canvas, n, &labels, zoom);
                canvas.finish();
                let recorded = Instant::now();
                let mut encoder =
                    device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                canvas.prepare(&device, &queue, &mut encoder);
                let done = Instant::now();
                queue.submit([encoder.finish()]);
                device.poll(wgpu::PollType::wait_indefinitely())?;
                if frame == 0 {
                    first = (done - start).as_secs_f64() * 1000.0;
                } else if frame >= 3 {
                    record.push(recorded - start);
                    prepare.push(done - recorded);
                    total.push(done - start);
                }
            }
            println!(
                "{n:>7} {:>8} {:>8.2} {:>8.2} {:>8.2} {:>10}   first frame {first:.1}",
                if moving { "moving" } else { "at rest" },
                median(record),
                median(prepare),
                median(total),
                canvas.stats().instances,
            );
        }
    }
    Ok(())
}
