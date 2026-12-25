//! CPU time per frame of layout, drawing and writing the frame for the graphics card:
//! `cargo run --release -p infinigram-scene --example bench`. Waiting for the card to draw is not counted.
//!
//! First the flights of `test/ui.mjs` over the speed test's 100,000 boxes, then one level of many boxes with arrows,
//! each frame worked out afresh, while panning and while zooming. "layout" is measured by itself with a second
//! layouter, and "paint" is what `Painter::paint` takes beyond it: the drawing calls into the canvas.
//!
//! Give a word to run only one part: `stress` or `grid`.

use std::time::Instant;

use infinigram_core::model::Diagram;
use infinigram_core::stress::stress;
use infinigram_gpu::Canvas;
use infinigram_scene::{Flight, Layouter, Painter, Style, Theme, View};

const SCALE: f64 = 1.0;
const FRAMES: usize = 60;

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

/// Milliseconds of each part of one frame.
#[derive(Clone, Copy, Default)]
struct Times {
    layout: f64,
    paint: f64,
    prepare: f64,
    total: f64,
}

/// What is kept from one frame to the next.
struct Screen {
    canvas: Canvas,
    painter: Painter,
    alone: Layouter,
}

impl Screen {
    fn new(gpu: &Gpu) -> Screen {
        Screen {
            canvas: Canvas::new(&gpu.device, wgpu::TextureFormat::Bgra8Unorm, 1, || {}),
            painter: Painter::default(),
            alone: Layouter::default(),
        }
    }

    fn forget(&mut self) {
        self.painter.forget();
        self.alone.forget();
    }

    fn frame(&mut self, gpu: &Gpu, d: &Diagram, view: &View, moving: bool) -> Times {
        let scene = view.scene(d, &[], None, None);
        let style = Style::new(Theme::Light);
        let ms = |since: Instant| since.elapsed().as_secs_f64() * 1000.0;

        let start = Instant::now();
        self.alone.layout(&scene, &mut self.canvas);
        let layout = ms(start);

        let start = Instant::now();
        self.canvas.begin(view.w, view.h, SCALE, moving);
        self.painter.paint(&mut self.canvas, &scene, &style);
        self.canvas.finish();
        let record = ms(start);

        let start = Instant::now();
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        self.canvas.prepare(&gpu.device, &gpu.queue, &mut encoder);
        let prepare = ms(start);
        gpu.queue.submit([encoder.finish()]);
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("the card answers");
        Times {
            layout,
            paint: (record - layout).max(0.0),
            prepare,
            total: record + prepare,
        }
    }
}

/// The value that `share` of the frames stay under.
fn at(all: &[Times], share: f64, pick: fn(&Times) -> f64) -> f64 {
    let mut v: Vec<f64> = all.iter().map(pick).collect();
    v.sort_by(f64::total_cmp);
    v[((v.len() as f64 * share) as usize).min(v.len() - 1)]
}

fn row(name: &str, all: &[Times]) {
    for (label, share) in [("typical", 0.5), ("slowest 5%", 0.95)] {
        println!(
            "{name:<22} {label:<11} {:>8.2} {:>8.2} {:>8.2} {:>8.2}",
            at(all, share, |t| t.layout),
            at(all, share, |t| t.paint),
            at(all, share, |t| t.prepare),
            at(all, share, |t| t.total),
        );
    }
}

fn heading() {
    println!(
        "{:<22} {:<11} {:>8} {:>8} {:>8} {:>8}",
        "", "frames", "layout", "paint", "prepare", "total"
    );
}

fn flights(gpu: &Gpu) {
    let start = Instant::now();
    let d = stress();
    println!(
        "\nspeed test: {} boxes, made in {:.0} ms; flights of test/ui.mjs at 60 frames a second",
        d.len(),
        start.elapsed().as_secs_f64() * 1000.0
    );
    heading();
    for (w, h) in [(1280.0, 800.0), (1920.0, 1200.0)] {
        let mut screen = Screen::new(gpu);
        let mut view = View::new(&d, w, h);
        let mut t = 0.0;
        let mut all = Vec::new();
        for pass in 0..4 {
            // The first time round warms up: fonts are shaped and glyphs drawn once.
            if pass == 1 {
                all.clear();
            }
            for id in ["b1", "b5", "b30", "root", "b90000", "root"] {
                let to = d.find(id).expect("a box of the speed test");
                let mut flight = Flight::new(&d, &mut view, to, false);
                while !flight.done() {
                    t += 1000.0 / 60.0;
                    flight.tick(&d, &mut view, t);
                    all.push(screen.frame(gpu, &d, &view, true));
                }
            }
        }
        row(&format!("{w} x {h}"), &all);
        println!(
            "{:<22} {:<11} {:>35.2}",
            "",
            "slowest one",
            at(&all, 1.0, |t| t.total)
        );
    }
}

/// `n` services in rows on one level, each with an arrow to the next in its row.
fn grid(n: usize) -> Diagram {
    let across = (n as f64 * 1.6).sqrt().ceil() as usize;
    let cell = 1000.0 / across as f64;
    let (w, h) = (cell * 0.72, cell * 0.5);
    let mut kids = Vec::with_capacity(n);
    let mut edges = Vec::new();
    for i in 0..n {
        let (col, row) = (i % across, i / across);
        kids.push(format!(
            r#"{{"id":"s{i}","kind":"service","name":"Service {i}","desc":"","code":"","x":{},"y":{},"w":{w},"h":{h},"kids":[]}}"#,
            col as f64 * cell + cell * 0.14,
            row as f64 * cell * 0.75 + cell * 0.12,
        ));
        if col + 1 < across && i + 1 < n {
            edges.push(format!(
                r#"{{"id":"e{i}","from":"s{i}","to":"s{}","label":""}}"#,
                i + 1
            ));
        }
    }
    let tall = n.div_ceil(across) as f64 * cell * 0.75;
    let text = format!(
        r#"{{"version":3,"root":{{"id":"root","kind":"system","name":"Grid","desc":"","code":"","x":0,"y":0,"w":1000,"h":{tall},"kids":[{}]}},"edges":[{}],"assets":{{}}}}"#,
        kids.join(","),
        edges.join(",")
    );
    Diagram::from_json(&text).expect("the grid is a valid diagram")
}

fn grids(gpu: &Gpu) {
    for n in [1_000, 3_000, 10_000] {
        let d = grid(n);
        // Fitted, so all boxes are on screen, at a size where they are tiny, and on a large screen where all but
        // the largest grid have their names.
        for (w, h) in [(1920.0, 1200.0), (3840.0, 2400.0)] {
            println!("\n{n} boxes, {w} x {h}");
            heading();
            for what in ["fresh", "panning", "zooming"] {
                let mut screen = Screen::new(gpu);
                let mut view = View::new(&d, w, h);
                view.look(&d, view.frame(&d, d.root()));
                let home = view.cam;
                let start = screen.frame(gpu, &d, &view, false).total;
                let mut all = Vec::new();
                for i in 0..FRAMES + 3 {
                    match what {
                        "fresh" => screen.forget(),
                        "panning" => view.pan(&d, if i % 40 < 20 { 3.0 } else { -3.0 }, 1.0),
                        _ => {
                            view.cam = home;
                            view.zoom_at(&d, w / 2.0, h / 2.0, 1.0 + (i % 40) as f64 * 0.004);
                        }
                    }
                    let t = screen.frame(gpu, &d, &view, what != "fresh");
                    if i >= 3 {
                        all.push(t);
                    }
                }
                row(what, &all);
                if what == "fresh" {
                    let layout = screen.alone.last();
                    println!(
                        "{:<22} {} boxes, {} arrows, {} drawn things; first frame {start:.1} ms",
                        "",
                        layout.seen.len(),
                        layout.arrows.len(),
                        screen.canvas.stats().instances,
                    );
                }
            }
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
    println!("{}, times in ms", adapter.get_info().name);
    let gpu = Gpu { device, queue };
    let only = std::env::args().nth(1);
    if only.as_deref() != Some("grid") {
        flights(&gpu);
    }
    if only.as_deref() != Some("stress") {
        grids(&gpu);
    }
    Ok(())
}
