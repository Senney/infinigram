//! Imported pictures: read from their data addresses on another thread, so that a frame never waits for one.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::{mem, thread};

use infinigram_draw::Size;
use resvg::{tiny_skia, usvg};
use rustc_hash::FxHashMap;

/// Told that something arrived that was not ready when asked for, so that another frame is worth drawing.
pub(crate) type Notify = Arc<dyn Fn() + Send + Sync>;

/// SVG pictures are never drawn larger than this, in either direction.
const MAX_SVG: u32 = 4096;

/// One size of a picture: premultiplied RGBA.
#[derive(Debug)]
pub(crate) struct Level {
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}

struct Source {
    id: Arc<str>,
    signature: u64,
    max: u32,
}

/// Decoding recurses as deep as a picture's elements are nested, so it gets as much stack as a main thread has.
const DECODE_STACK: usize = 8 << 20;

struct Job {
    source: Source,
    task: Task,
}

enum Task {
    /// Read the picture at this data address.
    Read(String),
    /// Draw an SVG picture again at a new size.
    Draw {
        tree: Arc<usvg::Tree>,
        width: u32,
        height: u32,
    },
    /// Stands for a decoder that panics.
    #[cfg(test)]
    Panic,
}

struct Done {
    source: Source,
    result: Option<Made>,
}

struct Made {
    /// Width and height as the file gives them.
    size: Size,
    levels: Vec<Level>,
    tree: Option<Arc<usvg::Tree>>,
}

#[derive(Debug)]
pub(crate) struct Picture {
    signature: u64,
    pub size: Option<Size>,
    tree: Option<Arc<usvg::Tree>>,
    /// The largest size made, or being made.
    asked: (u32, u32),
    drawing: bool,
    /// The size of what `pending` or `texture` holds.
    pub raster: (u32, u32),
    pending: Option<Vec<Level>>,
    pub texture: Option<wgpu::BindGroup>,
}

pub(crate) struct Pictures {
    slots: Vec<Picture>,
    ids: FxHashMap<Arc<str>, u32>,
    notify: Notify,
    jobs: Option<Sender<Job>>,
    done: Option<Mutex<Receiver<Done>>>,
    /// Do the work on the calling thread, for pictures that are wanted now.
    pub blocking: bool,
    max: u32,
}

fn signature(src: &str) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    // Some of it, so that a large picture is not read through for every frame.
    let b = src.as_bytes();
    let mut h = rustc_hash::FxHasher::default();
    b.len().hash(&mut h);
    b[..b.len().min(64)].hash(&mut h);
    b[b.len().saturating_sub(64)..].hash(&mut h);
    for i in 1..32 {
        b.get(b.len() * i / 32).hash(&mut h);
    }
    h.finish()
}

impl Pictures {
    pub(crate) fn new(notify: Notify, max: u32) -> Self {
        Self {
            slots: Vec::new(),
            ids: FxHashMap::default(),
            notify,
            jobs: None,
            done: None,
            blocking: false,
            max,
        }
    }

    pub(crate) fn clear(&mut self) {
        self.slots.clear();
        self.ids.clear();
    }

    pub(crate) fn get(&self, slot: u32) -> &Picture {
        &self.slots[slot as usize]
    }

    /// The slot for a picture, asking for it to be read if it is new or has changed.
    pub(crate) fn slot(&mut self, id: &str, src: &str) -> u32 {
        let signature = signature(src);
        let slot = self.ids.get(id).copied();
        if let Some(i) = slot
            && self.slots[i as usize].signature == signature
        {
            return i;
        }
        let fresh = Picture {
            signature,
            size: None,
            tree: None,
            asked: (0, 0),
            drawing: true,
            raster: (0, 0),
            pending: None,
            texture: None,
        };
        let id: Arc<str> = id.into();
        let i = if let Some(i) = slot {
            self.slots[i as usize] = fresh;
            i
        } else {
            self.slots.push(fresh);
            let i = self.slots.len() as u32 - 1;
            self.ids.insert(Arc::clone(&id), i);
            i
        };
        let source = Source {
            id,
            signature,
            max: self.max,
        };
        self.run(Job {
            source,
            task: Task::Read(src.to_owned()),
        });
        i
    }

    fn run(&mut self, job: Job) {
        if self.blocking {
            let done = work(job);
            self.apply(done);
            return;
        }
        if self.jobs.is_none() {
            let (jobs, todo) = mpsc::channel::<Job>();
            let (ready, done) = mpsc::channel();
            let notify = Arc::clone(&self.notify);
            let thread = thread::Builder::new().name("pictures".into());
            let started = thread.spawn(move || {
                for job in todo {
                    if ready.send(work(job)).is_err() {
                        break;
                    }
                    notify();
                }
            });
            if started.is_err() {
                self.blocking = true;
                return self.run(job);
            }
            self.jobs = Some(jobs);
            self.done = Some(Mutex::new(done));
        }
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }

    /// Takes in what the other thread has finished.
    pub(crate) fn collect(&mut self) {
        loop {
            let next = self
                .done
                .as_ref()
                .and_then(|d| d.lock().ok()?.try_recv().ok());
            let Some(done) = next else { break };
            self.apply(done);
        }
    }

    fn apply(&mut self, done: Done) {
        let Some(&i) = self.ids.get(&done.source.id) else {
            return;
        };
        let picture = &mut self.slots[i as usize];
        if picture.signature != done.source.signature {
            return;
        }
        picture.drawing = false;
        let Some(made) = done.result else {
            return;
        };
        picture.size = Some(made.size);
        if made.tree.is_some() {
            picture.tree = made.tree;
        }
        if let Some(top) = made.levels.first() {
            picture.raster = (top.w, top.h);
            picture.asked = (picture.asked.0.max(top.w), picture.asked.1.max(top.h));
            picture.pending = Some(made.levels);
        }
    }

    /// Asks for an SVG picture to be drawn again if it is shown larger than it was drawn.
    pub(crate) fn want(&mut self, slot: u32, id: &str, w: f64, h: f64) {
        let max = self.max.min(MAX_SVG);
        let picture = &mut self.slots[slot as usize];
        let (Some(tree), Some(Size { w: tw, h: th })) = (picture.tree.clone(), picture.size) else {
            return;
        };
        if picture.drawing
            || (w <= f64::from(picture.asked.0) * 1.05 && h <= f64::from(picture.asked.1) * 1.05)
        {
            return;
        }
        // Steps, so that zooming does not draw it again every frame.
        let k = (w / tw).max(h / th);
        let step = 2f64.powf((k.log2() * 2.0).ceil() / 2.0);
        let step = step.min(f64::from(max) / tw.max(th));
        let size = (
            (tw * step).ceil().max(1.0) as u32,
            (th * step).ceil().max(1.0) as u32,
        );
        if size.0 <= picture.asked.0 && size.1 <= picture.asked.1 {
            return;
        }
        picture.asked = size;
        picture.drawing = true;
        let source = Source {
            id: id.into(),
            signature: picture.signature,
            max,
        };
        self.run(Job {
            source,
            task: Task::Draw {
                tree,
                width: size.0,
                height: size.1,
            },
        });
    }

    /// Puts what has arrived on the graphics card.
    pub(crate) fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
    ) {
        for picture in &mut self.slots {
            let Some(levels) = picture.pending.take() else {
                continue;
            };
            let Some(top) = levels.first() else {
                continue;
            };
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("picture"),
                size: wgpu::Extent3d {
                    width: top.w,
                    height: top.h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: levels.len() as u32,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            for (i, level) in levels.iter().enumerate() {
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &texture,
                        mip_level: i as u32,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &level.data,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(level.w * 4),
                        rows_per_image: Some(level.h),
                    },
                    wgpu::Extent3d {
                        width: level.w,
                        height: level.h,
                        depth_or_array_layers: 1,
                    },
                );
            }
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            picture.texture = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("picture"),
                layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                }],
            }));
        }
    }
}

/// Does a job on a thread of its own. A decoder that panics takes that thread with it and nothing else, so only its
/// picture is lost. Without room for another thread, the job is done on this one.
fn work(Job { source, task }: Job) -> Done {
    let max = source.max;
    let result = thread::scope(|scope| {
        let decoding = thread::Builder::new()
            .name("decode".into())
            .stack_size(DECODE_STACK)
            .spawn_scoped(scope, || task.make(max));
        match decoding {
            Ok(decoding) => decoding.join().ok().flatten(),
            Err(_) => task.make(max),
        }
    });
    Done { source, result }
}

impl Task {
    fn make(&self, max: u32) -> Option<Made> {
        match self {
            Self::Read(src) => read(src, max),
            Self::Draw {
                tree,
                width,
                height,
            } => Some(Made {
                size: size_of(tree),
                levels: draw(tree, *width, *height, max)?,
                tree: None,
            }),
            #[cfg(test)]
            Self::Panic => panic!("a decoder that panics"),
        }
    }
}

/// What a `data:` address holds.
struct DataAddress<'src> {
    mime: &'src str,
    bytes: Vec<u8>,
}

fn data_address(src: &str) -> Option<DataAddress<'_>> {
    use base64::Engine as _;

    let rest = src.strip_prefix("data:")?;
    let (head, body) = rest.split_once(',')?;
    let mime = head.split(';').next().unwrap_or("");
    let mut bytes = percent_decode(body.as_bytes());
    if head
        .split(';')
        .any(|p| p.trim().eq_ignore_ascii_case("base64"))
    {
        bytes.retain(|b| !b.is_ascii_whitespace() && *b != b'=');
        let engine = base64::engine::GeneralPurpose::new(
            &base64::alphabet::STANDARD,
            base64::engine::GeneralPurposeConfig::new()
                .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent)
                .with_decode_allow_trailing_bits(true),
        );
        bytes = engine.decode(&bytes).ok()?;
    }
    Some(DataAddress { mime, bytes })
}

fn percent_decode(b: &[u8]) -> Vec<u8> {
    let hex = |c: u8| (c as char).to_digit(16);
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2]))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

fn read(src: &str, max: u32) -> Option<Made> {
    use image::ImageDecoder as _;

    let DataAddress { mime, bytes } = data_address(src)?;
    if mime.eq_ignore_ascii_case("image/svg+xml") {
        return read_svg(&bytes, max);
    }
    let mut decoder = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    // Photos say which way up they are, and browsers listen.
    let turned = decoder.orientation().ok();
    let mut img = image::DynamicImage::from_decoder(decoder).ok()?;
    if let Some(o) = turned {
        img.apply_orientation(o);
    }
    let size = Size {
        w: f64::from(img.width()),
        h: f64::from(img.height()),
    };
    if img.width() > max || img.height() > max {
        img = img.resize(max, max, image::imageops::FilterType::Triangle);
    }
    let mut rgba = img.into_rgba8();
    for p in rgba.pixels_mut() {
        let a = u32::from(p[3]);
        for c in 0..3 {
            p[c] = ((u32::from(p[c]) * a + 127) / 255) as u8;
        }
    }
    let (w, h) = rgba.dimensions();
    Some(Made {
        size,
        levels: with_smaller(Level {
            w,
            h,
            data: rgba.into_raw(),
        }),
        tree: None,
    })
}

fn read_svg(bytes: &[u8], max: u32) -> Option<Made> {
    // The system's fonts are read only when a picture has text.
    static FONTS: std::sync::LazyLock<usvg::FontdbResolver> =
        std::sync::LazyLock::new(usvg::FontdbResolver::system);

    // As in a browser, a picture cannot bring in other files.
    let image_href = usvg::ImageHrefResolver {
        resolve_string: Box::new(|_, _, _| None),
        ..Default::default()
    };
    let resolvers = usvg::Resolvers {
        image_href,
        font: &*FONTS,
    };
    let tree = Arc::new(usvg::Tree::from_data(bytes, &usvg::Options::default(), &resolvers).ok()?);
    let size = size_of(&tree);
    let k = (f64::from(max.min(MAX_SVG)) / size.w.max(size.h)).min(1.0);
    let (w, h) = ((size.w * k).ceil() as u32, (size.h * k).ceil() as u32);
    Some(Made {
        size,
        levels: draw(&tree, w.max(1), h.max(1), max)?,
        tree: Some(tree),
    })
}

fn size_of(tree: &usvg::Tree) -> Size {
    Size {
        w: f64::from(tree.size().width()),
        h: f64::from(tree.size().height()),
    }
}

fn draw(tree: &usvg::Tree, w: u32, h: u32, max: u32) -> Option<Vec<Level>> {
    let (w, h) = (w.min(max), h.min(max));
    let mut pixmap = tiny_skia::Pixmap::new(w, h)?;
    let Size { w: tw, h: th } = size_of(tree);
    let fit = tiny_skia::Transform::from_scale(w as f32 / tw as f32, h as f32 / th as f32);
    resvg::render(tree, fit, &mut pixmap.as_mut());
    Some(with_smaller(Level {
        w,
        h,
        data: pixmap.take(),
    }))
}

/// Adds each half size, so that a picture shown small stays smooth.
fn with_smaller(first: Level) -> Vec<Level> {
    let mut levels = Vec::new();
    let mut last = first;
    loop {
        if last.w <= 1 && last.h <= 1 {
            levels.push(last);
            return levels;
        }
        let (w, h) = ((last.w / 2).max(1), (last.h / 2).max(1));
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let rows = [(y * 2).min(last.h - 1), (y * 2 + 1).min(last.h - 1)];
            for x in 0..w {
                let cols = [(x * 2).min(last.w - 1), (x * 2 + 1).min(last.w - 1)];
                for c in 0..4 {
                    let sum: u32 = rows
                        .iter()
                        .flat_map(|&r| cols.iter().map(move |&col| (r, col)))
                        .map(|(r, col)| u32::from(last.data[((r * last.w + col) * 4 + c) as usize]))
                        .sum();
                    data.push(((sum + 2) / 4) as u8);
                }
            }
        }
        levels.push(mem::replace(&mut last, Level { w, h, data }));
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn a_decoder_that_panics_loses_only_its_own_picture() {
        const GOOD: &str =
            "data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' width='30' height='20'/>";
        for blocking in [true, false] {
            let mut pictures = Pictures::new(Arc::new(|| {}), 4096);
            pictures.blocking = blocking;
            let bad = pictures.slot("bad", "data:,");
            pictures.run(Job {
                source: Source {
                    id: "bad".into(),
                    signature: signature("data:,"),
                    max: 4096,
                },
                task: Task::Panic,
            });
            let good = pictures.slot("good", GOOD);
            let start = Instant::now();
            while pictures.get(good).size.is_none() {
                assert!(start.elapsed() < Duration::from_secs(30), "no picture");
                thread::sleep(Duration::from_millis(1));
                pictures.collect();
            }
            assert_eq!(
                pictures.get(good).size,
                Some(Size { w: 30.0, h: 20.0 }),
                "{blocking}"
            );
            assert_eq!(pictures.get(bad).size, None, "{blocking}");
            assert_eq!(pictures.blocking, blocking);
        }
    }

    #[test]
    fn data_addresses() {
        let DataAddress { mime, bytes } =
            data_address("data:text/plain;base64,aGk=").expect("a data address");
        assert_eq!((mime, bytes.as_slice()), ("text/plain", &b"hi"[..]));
        let DataAddress { bytes, .. } =
            data_address("data:image/svg+xml;utf8,%3Csvg%3E 100%").expect("a data address");
        assert_eq!(bytes, b"<svg> 100%");
        assert!(data_address("https://example.com/a.png").is_none());
    }

    #[test]
    fn svg_has_its_own_size() {
        let src =
            "data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' width='30' height='20'/>";
        let made = read(src, 4096).expect("a picture");
        assert_eq!(made.size, Size { w: 30.0, h: 20.0 });
        assert_eq!((made.levels[0].w, made.levels[0].h), (30, 20));
        assert_eq!(made.levels.len(), 5);
    }
}
