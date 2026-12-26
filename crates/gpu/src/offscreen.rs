//! Drawing without a window, for picture export, pictures for AI apps, and tests.

use std::sync::{Mutex, OnceLock, mpsc};

use crate::{Canvas, Error, Pace};

/// A drawn picture: straight (not premultiplied) RGBA, row by row from the top.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    /// In pixels.
    pub width: u32,
    /// In pixels.
    pub height: u32,
    /// Four bytes for each pixel.
    pub rgba: Vec<u8>,
}

impl Image {
    /// The four channels of one pixel.
    ///
    /// # Panics
    /// When the pixel is past the last row.
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ]
    }
}

/// The way to the graphics drivers without a window, opened once and kept. Vulkan's loader can crash when one is opened or
/// closed while another thread uses a device, and so can naming things for a debugger, which only the environment turns on.
pub fn instance() -> &'static wgpu::Instance {
    static INSTANCE: OnceLock<wgpu::Instance> = OnceLock::new();
    INSTANCE.get_or_init(|| {
        wgpu::Instance::new(wgpu::InstanceDescriptor {
            flags: wgpu::InstanceFlags::empty().with_env(),
            ..wgpu::InstanceDescriptor::new_without_display_handle_from_env()
        })
    })
}

/// An adapter's device, ready to use.
#[derive(Clone)]
struct Opened {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// The adapter's name and how it is reached.
    adapter: String,
}

/// What an [`Offscreen`] draws with, lent out.
#[derive(Clone, Copy, Debug)]
pub struct Handles<'offscreen> {
    /// The device.
    pub device: &'offscreen wgpu::Device,
    /// Its queue.
    pub queue: &'offscreen wgpu::Queue,
}

/// A device and a canvas that draws into memory.
pub struct Offscreen {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// What draws.
    pub canvas: Canvas,
    adapter: String,
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Any adapter there is, a software one if need be, asking for as little of it as will do.
fn open() -> Result<Opened, Error> {
    let instance = instance();
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .or_else(|_| {
                pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    force_fallback_adapter: true,
                    ..Default::default()
                }))
            })
            .map_err(|e| Error::NoAdapter(e.to_string()))?;
    let info = adapter.get_info();
    // What GL from 2015 can do, but textures as large as the adapter has.
    let limits = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("offscreen"),
        required_limits: limits,
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        ..Default::default()
    }))
    .map_err(|e| Error::Device(e.to_string()))?;
    let adapter = format!("{} ({:?})", info.name, info.backend);
    Ok(Opened {
        device,
        queue,
        adapter,
    })
}

impl Offscreen {
    /// Opens a device of its own.
    ///
    /// # Errors
    /// [`Error::NoAdapter`] or [`Error::Device`] when there is nothing to draw with.
    pub fn new() -> Result<Self, Error> {
        Ok(Self::from_opened(open()?))
    }

    /// Draws with one device that is opened once and kept, for tests, which draw many pictures at a time. The software
    /// renderer of Windows crashes when two devices prepare their first drawing at once. The app only ever has one.
    ///
    /// # Errors
    /// As [`Offscreen::new`]. Also [`Error::NoAdapter`] if an earlier call panicked while opening the device.
    pub fn shared() -> Result<Self, Error> {
        static OPEN: Mutex<Option<Opened>> = Mutex::new(None);
        let mut kept = OPEN
            .lock()
            .map_err(|_| Error::NoAdapter("opening one panicked earlier".into()))?;
        let opened = match &mut *kept {
            Some(opened) => opened,
            empty => empty.insert(open()?),
        };
        Ok(Self::from_opened(opened.clone()))
    }

    fn from_opened(
        Opened {
            device,
            queue,
            adapter,
        }: Opened,
    ) -> Self {
        Self::on(device, queue, adapter)
    }

    /// What it draws with.
    #[must_use]
    pub fn device(&self) -> Handles<'_> {
        Handles {
            device: &self.device,
            queue: &self.queue,
        }
    }

    /// Draws with a device that is already open, such as the window's. `adapter` names it, for [`Offscreen::adapter`].
    #[must_use]
    pub fn on(device: wgpu::Device, queue: wgpu::Queue, adapter: String) -> Self {
        let mut canvas = Canvas::new(&device, FORMAT, 1, || {});
        canvas.set_blocking_pictures(true);
        Self {
            device,
            queue,
            canvas,
            adapter,
        }
    }

    /// The name of the adapter and how it is reached.
    #[must_use]
    pub fn adapter(&self) -> &str {
        &self.adapter
    }

    /// Draws `width` by `height` points at `scale` pixels per point, on nothing: what is not painted stays clear.
    ///
    /// # Errors
    /// As [`Offscreen::read_back`].
    pub fn render(
        &mut self,
        width: f64,
        height: f64,
        scale: f64,
        draw: impl FnOnce(&mut Canvas),
    ) -> Result<Image, Error> {
        self.canvas.begin(width, height, scale, Pace::AtRest);
        draw(&mut self.canvas);
        self.canvas.finish();
        self.read_back()
    }

    /// The picture of the frame the canvas holds.
    ///
    /// # Errors
    /// [`Error::TooLarge`] when the frame is larger than the device can draw, and [`Error::Lost`] when the device runs
    /// out of memory or stops answering.
    pub fn read_back(&mut self) -> Result<Image, Error> {
        let (w, h) = self.canvas.pixel_size();
        let max = self.device.limits().max_texture_dimension_2d;
        if w > max || h > max {
            return Err(Error::TooLarge {
                width: w,
                height: h,
                max,
            });
        }
        let errors = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let size = wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("picture out"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let row = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("picture out"),
            size: u64::from(row) * u64::from(h),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if let Some(e) = pollster::block_on(errors.pop()) {
            return Err(Error::Lost(e.to_string()));
        }
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.canvas.prepare(&self.device, &self.queue, &mut encoder);
        {
            let view = target.create_view(&wgpu::TextureViewDescriptor::default());
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("picture out"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.canvas.paint(&mut pass);
        }
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            size,
        );
        self.queue.submit([encoder.finish()]);
        let (sender, receiver) = mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |r| {
            let _ = sender.send(r);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| Error::Lost(e.to_string()))?;
        receiver
            .recv()
            .map_err(|e| Error::Lost(e.to_string()))?
            .map_err(|e| Error::Lost(e.to_string()))?;
        let data = buffer
            .get_mapped_range(..)
            .map_err(|e| Error::Lost(e.to_string()))?;
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for line in data.chunks_exact(row as usize) {
            rgba.extend_from_slice(&line[..(w * 4) as usize]);
        }
        for p in rgba.as_chunks_mut::<4>().0 {
            let a = u32::from(p[3]);
            if a > 0 && a < 255 {
                for c in &mut p[..3] {
                    *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        Ok(Image {
            width: w,
            height: h,
            rgba,
        })
    }
}
