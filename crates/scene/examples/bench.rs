//! CPU time per frame of layout, drawing and writing the frame for the graphics card:
//! `cargo run --release -p infinigram-scene --example bench`. Waiting for the card to draw is not counted.
//!
//! First the flights of `test/ui.mjs` over the speed test's 100,000 boxes, then one level of many boxes with arrows,
//! each frame worked out afresh, while panning and while zooming. "layout" is measured by itself with a second
//! layouter, and "paint" is what `Painter::paint` takes beyond it: the drawing calls into the canvas.
//!
//! Give a word to run only one part: `stress` or `grid`. `lines` is the guard against getting slower: one line for each
//! case that has a target in `ARCHITECTURE.md`, and a failing exit code when one is missed. `memory` draws the sample once
//! into memory and says what the program then holds, and `memory driver` the same for the graphics driver alone.

use std::error::Error;
use std::time::{Duration, Instant};
use std::{env, fs, process, thread};

use infinigram_core::model::Diagram;
use infinigram_core::stress;
use infinigram_draw::{Face, Ruler};
use infinigram_gpu::{Canvas, Offscreen, Pace};
use infinigram_scene::{Flight, Layouter, Motion, Painter, Style, Theme, View};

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
    fn new(gpu: &Gpu) -> Self {
        Self {
            canvas: Canvas::new(&gpu.device, wgpu::TextureFormat::Bgra8Unorm, 1, || {}),
            painter: Painter::default(),
            alone: Layouter::default(),
        }
    }

    fn forget(&mut self) {
        self.painter.forget();
        self.alone.forget();
    }

    fn frame(&mut self, gpu: &Gpu, d: &Diagram, view: &View, pace: Pace) -> Times {
        let scene = view.scene(d, &[], None, None);
        let style = Style::new(Theme::Light);
        let ms = |since: Instant| since.elapsed().as_secs_f64() * 1000.0;

        let start = Instant::now();
        self.alone.layout(&scene, &mut self.canvas);
        let layout = ms(start);

        let start = Instant::now();
        self.canvas.begin(view.w, view.h, SCALE, pace);
        self.painter.paint(&mut self.canvas, &scene, &style);
        self.canvas.finish();
        let record = ms(start);

        let start = Instant::now();
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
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

/// Every frame of the flights over the speed test's boxes, in a window of `w` by `h`.
fn fly(gpu: &Gpu, d: &Diagram, w: f64, h: f64) -> Vec<Times> {
    let mut screen = Screen::new(gpu);
    let mut view = View::new(d, w, h);
    let mut t = 0.0;
    let mut all = Vec::new();
    for pass in 0..4 {
        // The first time round warms up: fonts are shaped and glyphs drawn once.
        if pass == 1 {
            all.clear();
        }
        for id in ["b1", "b5", "b30", "root", "b90000", "root"] {
            let to = d.find(id).expect("a box of the speed test");
            let mut flight = Flight::new(d, &mut view, to, Motion::Animated);
            while !flight.done() {
                t += 1000.0 / 60.0;
                flight.tick(d, &mut view, t);
                all.push(screen.frame(gpu, d, &view, Pace::Moving));
            }
        }
    }
    all
}

fn flights(gpu: &Gpu) {
    let start = Instant::now();
    let d = stress::stress();
    println!(
        "\nspeed test: {} boxes, made in {:.0} ms; flights of test/ui.mjs at 60 frames a second",
        d.len(),
        start.elapsed().as_secs_f64() * 1000.0
    );
    heading();
    for (w, h) in [(1280.0, 800.0), (1920.0, 1200.0)] {
        let all = fly(gpu, &d, w, h);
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

/// Frames of one level, and what drew them.
struct Level {
    frames: Vec<Times>,
    screen: Screen,
    /// Milliseconds that the very first frame took.
    first: f64,
}

/// Frames of one level, after a few to warm up.
fn level(gpu: &Gpu, d: &Diagram, w: f64, h: f64, what: &str) -> Level {
    let mut screen = Screen::new(gpu);
    let mut view = View::new(d, w, h);
    view.look(d, view.frame(d, d.root()));
    let home = view.camera;
    let first = screen.frame(gpu, d, &view, Pace::AtRest).total;
    let mut all = Vec::new();
    for i in 0..FRAMES + 3 {
        match what {
            "fresh" => screen.forget(),
            "panning" => view.pan(d, if i % 40 < 20 { 3.0 } else { -3.0 }, 1.0),
            _ => {
                view.camera = home;
                view.zoom_at(d, w / 2.0, h / 2.0, 1.0 + (i % 40) as f64 * 0.004);
            }
        }
        let pace = if what == "fresh" {
            Pace::AtRest
        } else {
            Pace::Moving
        };
        let t = screen.frame(gpu, d, &view, pace);
        if i >= 3 {
            all.push(t);
        }
    }
    Level {
        frames: all,
        screen,
        first,
    }
}

/// One line for each case, and whether every one is within its target.
fn lines(gpu: &Gpu) -> bool {
    let mut good = true;
    let mut line = |name: String, all: &[Times], most: Option<(f64, f64)>| {
        let typical = at(all, 0.5, |t| t.total);
        let slow = at(all, 0.95, |t| t.total);
        let over = most.is_some_and(|(a, b)| typical >= a || slow >= b);
        good &= !over;
        let target = match most {
            Some((a, b)) if b.is_finite() => format!("under {a} and {b}"),
            Some((a, _)) => format!("under {a}"),
            None => "no target".into(),
        };
        println!(
            "{name:<34} typical {typical:>6.2} ms  slowest 5% {slow:>6.2} ms  {target}{}",
            if over { "  OVER" } else { "" }
        );
    };
    let d = stress::stress();
    for (w, h) in [(1280.0, 800.0), (1920.0, 1200.0)] {
        let all = fly(gpu, &d, w, h);
        line(format!("flights {w} x {h}"), &all, Some((1.0, 2.0)));
    }
    for n in [100, 1_000, 3_000, 10_000] {
        let d = grid(n);
        for what in ["panning", "zooming"] {
            let all = level(gpu, &d, 1920.0, 1200.0, what).frames;
            let most = (n == 10_000).then_some((8.0, f64::INFINITY));
            line(format!("{n} boxes and arrows, {what}"), &all, most);
        }
    }
    good
}

/// The memory this program holds now and the most it has held, in MB. Only Linux says.
fn held(when: &str) {
    let text = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let mb = |key: &str| {
        let line = text.lines().find_map(|l| l.strip_prefix(key));
        let kb = line.and_then(|l| l.split_whitespace().next()?.parse::<f64>().ok());
        kb.map_or(f64::NAN, |kb| kb / 1024.0)
    };
    println!(
        "{when:<44} {:>7.1} MB now {:>7.1} MB peak",
        mb("VmRSS:"),
        mb("VmHWM:")
    );
}

/// What the graphics driver takes by itself: a device, one pipeline as plain as can be, one frame and its read back.
fn driver_alone() -> Result<(), Box<dyn Error>> {
    held("start");
    let gpu = open()?;
    held("device");
    let shader = gpu
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(
                "@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
                 return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
             }
             @fragment fn fs() -> @location(0) vec4f { return vec4f(1.0); }"
                    .into(),
            ),
        });
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let pipeline = gpu
        .device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: None,
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: None,
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
    let size = wgpu::Extent3d {
        width: 1280,
        height: 800,
        depth_or_array_layers: 1,
    };
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 1280 * 4 * 800,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations::default(),
            })],
            ..Default::default()
        });
        pass.set_pipeline(&pipeline);
        pass.draw(0..3, 0..1);
    }
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(1280 * 4),
                rows_per_image: Some(800),
            },
        },
        size,
    );
    gpu.queue.submit([encoder.finish()]);
    buffer.map_async(wgpu::MapMode::Read, .., |_| {});
    gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
    held("one frame drawn and read back");
    Ok(())
}

/// The sample, loaded and painted once without a window.
fn sample_once() -> Result<(), Box<dyn Error>> {
    held("start");
    let mut off = Offscreen::new()?;
    held("device, canvas and bundled fonts");
    let d = Diagram::from_json(infinigram_core::sample())?;
    held("sample loaded");
    let mut view = View::new(&d, 1280.0, 800.0);
    view.look(&d, view.frame(&d, d.root()));
    let mut painter = Painter::default();
    let style = Style::new(Theme::Light);
    let image = off.render(1280.0, 800.0, SCALE, |canvas| {
        painter.paint(canvas, &view.scene(&d, &[], None, None), &style);
    })?;
    held("painted and read back");
    drop(image);
    held("resting");
    let stats = off.canvas.stats();
    println!(
        "{} drawn things, {} kept pictures of letters and icons, {} atlas layers, system fonts {}",
        stats.instances,
        stats.glyphs_cached,
        stats.atlas_layers,
        if off.canvas.has_system_fonts() {
            "read"
        } else {
            "not read"
        }
    );
    // What the first character from outside the bundled fonts costs, in time and memory.
    off.canvas.set_blocking_pictures(false);
    for text in ["→ ⌘ ✓", "日本語"] {
        let start = Instant::now();
        off.canvas.begin(100.0, 100.0, SCALE, Pace::AtRest);
        off.canvas.width(text, Face::Sans, 14.0);
        off.canvas.finish();
        println!(
            "a frame that first meets {text}: {:.2} ms",
            start.elapsed().as_secs_f64() * 1000.0
        );
        thread::sleep(Duration::from_secs(3));
    }
    off.canvas.begin(100.0, 100.0, SCALE, Pace::AtRest);
    off.canvas.width("日本語", Face::Sans, 14.0);
    held("with the system's fonts");
    Ok(())
}

fn open() -> Result<Gpu, Box<dyn Error>> {
    let instance = infinigram_gpu::instance();
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))?;
    // Ask for as little as `Offscreen` does.
    let limits = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: limits,
        ..Default::default()
    }))?;
    Ok(Gpu { device, queue })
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
                let Level {
                    frames,
                    screen,
                    first,
                } = level(gpu, &d, w, h, what);
                row(what, &frames);
                if what == "fresh" {
                    let layout = screen.alone.last();
                    println!(
                        "{:<22} {} boxes, {} arrows, {} drawn things; first frame {first:.1} ms",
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

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let only = args.next();
    if only.as_deref() == Some("memory") {
        return match args.next().as_deref() {
            Some("driver") => driver_alone(),
            _ => sample_once(),
        };
    }
    let instance = infinigram_gpu::instance();
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))?;
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;
    println!("{}, times in ms", adapter.get_info().name);
    let gpu = Gpu { device, queue };
    if only.as_deref() == Some("lines") {
        if !lines(&gpu) {
            process::exit(1);
        }
        return Ok(());
    }
    if only.as_deref() != Some("grid") {
        flights(&gpu);
    }
    if only.as_deref() != Some("stress") {
        grids(&gpu);
    }
    Ok(())
}
