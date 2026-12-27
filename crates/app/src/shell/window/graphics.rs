//! The graphics card: a device, and the window's surface with the canvas and then egui drawn in one pass.

use egui::{ClippedPrimitive, TexturesDelta};
use egui_wgpu::{RendererOptions, ScreenDescriptor};
use image::RgbaImage;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use wgpu::{CommandEncoderDescriptor, TextureViewDescriptor};

use super::error::Error;
use infinigram_gpu::Canvas;
use winit::event_loop::OwnedDisplayHandle;
use winit::window::Window;

/// The system's own way to the card. Trying only this first leaves the other drivers unloaded.
const NATIVE: wgpu::Backends = if cfg!(windows) {
    wgpu::Backends::DX12
} else if cfg!(target_os = "macos") {
    wgpu::Backends::METAL
} else {
    wgpu::Backends::VULKAN
};

/// An adapter and its device.
pub(super) struct Gpu {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// The adapter's name and how it is reached.
    pub name: String,
    lost: Arc<AtomicBool>,
}

impl Gpu {
    /// Opens an adapter, the thriftiest there is, or one in software when there is no other. With a window, it is
    /// one that can show in it. `display` is needed for OpenGL to show anything.
    pub(crate) fn open(
        display: &OwnedDisplayHandle,
        window: Option<&Arc<Window>>,
    ) -> Result<(Self, Option<wgpu::Surface<'static>>), Error> {
        let mut why = None;
        for backends in [NATIVE, wgpu::Backends::all() - NATIVE] {
            let mut descriptor =
                wgpu::InstanceDescriptor::new_with_display_handle(Box::new(display.clone()));
            descriptor.backends = backends;
            let instance = wgpu::Instance::new(descriptor.with_env());
            let surface = match window.map(|w| instance.create_surface(Arc::clone(w))) {
                Some(Ok(surface)) => Some(surface),
                Some(Err(e)) => {
                    why = Some(Error::Surface(e));
                    continue;
                }
                None => None,
            };
            for fallback in [false, true] {
                let options = wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::LowPower,
                    force_fallback_adapter: fallback,
                    compatible_surface: surface.as_ref(),
                    ..Default::default()
                };
                let adapter = match pollster::block_on(instance.request_adapter(&options)) {
                    Ok(adapter) => adapter,
                    Err(e) => {
                        why = Some(Error::Adapter(e));
                        continue;
                    }
                };
                match device(&adapter) {
                    Ok((device, queue)) => {
                        let info = adapter.get_info();
                        let lost = Arc::new(AtomicBool::new(false));
                        let flag = Arc::clone(&lost);
                        device.set_device_lost_callback(move |reason, _| {
                            if reason != wgpu::DeviceLostReason::Destroyed {
                                flag.store(true, Ordering::Relaxed);
                            }
                        });
                        // The default is to panic, which would take the work with it.
                        device.on_uncaptured_error(Arc::new(|e: wgpu::Error| {
                            eprintln!("Graphics: {e}");
                        }));
                        let gpu = Self {
                            name: format!("{} ({:?})", info.name, info.backend),
                            instance,
                            adapter,
                            device,
                            queue,
                            lost,
                        };
                        return Ok((gpu, surface));
                    }
                    Err(e) => why = Some(Error::Device(e)),
                }
            }
        }
        Err(why.unwrap_or(Error::Undrawable))
    }

    /// Whether the device went away, so that a new one is needed.
    pub(crate) fn is_lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
    }

    /// The surface of a window, if this adapter can show in it.
    pub(crate) fn surface(&self, window: &Arc<Window>) -> Option<wgpu::Surface<'static>> {
        let surface = self.instance.create_surface(Arc::clone(window)).ok()?;
        self.adapter
            .is_surface_supported(&surface)
            .then_some(surface)
    }
}

fn device(
    adapter: &wgpu::Adapter,
) -> Result<(wgpu::Device, wgpu::Queue), wgpu::RequestDeviceError> {
    // What GL from 2015 can do, but textures as large as the adapter has.
    let limits = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("window"),
        required_limits: limits,
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        ..Default::default()
    }))
}

/// What became of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Drawn {
    Shown,
    /// Nothing can be seen now; the next event draws.
    Skipped,
    /// The surface was made again: draw once more.
    Again,
}

/// A window's surface and what draws into it.
pub(super) struct Screen {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    /// The format drawn in, which is never an sRGB one: colours are blended as a browser blends them.
    view: wgpu::TextureFormat,
    pub canvas: Canvas,
    egui: egui_wgpu::Renderer,
}

impl Screen {
    pub(crate) fn new(
        gpu: &Gpu,
        surface: wgpu::Surface<'static>,
        size: (u32, u32),
        notify: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, Error> {
        let caps = surface.get_capabilities(&gpu.adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| {
                matches!(
                    f,
                    wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
                )
            })
            .or_else(|| caps.formats.first().copied())
            .ok_or(Error::Undrawable)?;
        let view = format.remove_srgb_suffix();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: size.0.max(1),
            height: size.1.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 1,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: if view == format { vec![] } else { vec![view] },
        };
        surface.configure(&gpu.device, &config);
        Ok(Self {
            canvas: Canvas::new(&gpu.device, view, 1, notify),
            egui: egui_wgpu::Renderer::new(&gpu.device, view, RendererOptions::default()),
            surface,
            config,
            view,
        })
    }

    /// The size in pixels.
    pub(crate) fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub(crate) fn resize(&mut self, gpu: &Gpu, width: u32, height: u32) {
        if width == 0 || height == 0 || (width, height) == self.size() {
            return;
        }
        (self.config.width, self.config.height) = (width, height);
        self.surface.configure(&gpu.device, &self.config);
    }

    /// Sends the panels' new pictures to the card. Do it for every frame, shown or not.
    pub(crate) fn textures(&mut self, gpu: &Gpu, delta: &TexturesDelta) {
        for (id, images) in &delta.set {
            for image in images {
                self.egui
                    .update_texture(&gpu.device, &gpu.queue, *id, image);
            }
        }
    }

    /// Lets go of the pictures the panels are done with, after the frame that last used them.
    pub(crate) fn free(&mut self, delta: &TexturesDelta) {
        for id in &delta.free {
            self.egui.free_texture(id);
        }
    }

    /// Draws the canvas, which has its frame recorded, and the panels over it, and shows the result.
    pub(crate) fn draw(
        &mut self,
        gpu: &Gpu,
        window: &Arc<Window>,
        panels: &[ClippedPrimitive],
        pixels_per_point: f32,
        ground: [f64; 3],
    ) -> Drawn {
        use wgpu::CurrentSurfaceTexture as Got;
        let (frame, stale) = match self.surface.get_current_texture() {
            Got::Success(frame) => (frame, false),
            Got::Suboptimal(frame) => (frame, true),
            Got::Timeout | Got::Occluded | Got::Validation => return Drawn::Skipped,
            Got::Outdated => {
                self.surface.configure(&gpu.device, &self.config);
                return Drawn::Again;
            }
            Got::Lost => {
                return match gpu.surface(window) {
                    Some(surface) => {
                        self.surface = surface;
                        self.surface.configure(&gpu.device, &self.config);
                        Drawn::Again
                    }
                    None => Drawn::Skipped,
                };
            }
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.view),
            ..Default::default()
        });
        self.record(gpu, &view, panels, pixels_per_point, ground);
        window.pre_present_notify();
        gpu.queue.present(frame);
        if stale {
            self.surface.configure(&gpu.device, &self.config);
        }
        Drawn::Shown
    }

    /// Renders the canvas, which has its frame recorded, and the panels over it.
    fn record(
        &mut self,
        gpu: &Gpu,
        view: &wgpu::TextureView,
        panels: &[ClippedPrimitive],
        pixels_per_point: f32,
        ground: [f64; 3],
    ) {
        let screen = ScreenDescriptor {
            size_in_pixels: [self.config.width, self.config.height],
            pixels_per_point,
        };
        let mut encoder = gpu
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        self.canvas.prepare(&gpu.device, &gpu.queue, &mut encoder);
        let mut commands =
            self.egui
                .update_buffers(&gpu.device, &gpu.queue, &mut encoder, panels, &screen);
        {
            let [r, g, b] = ground;
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("window"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                })
                .forget_lifetime();
            // The canvas's frame can be a pixel off the window's while it is being resized.
            if self.canvas.pixel_size() == self.size() {
                self.canvas.paint(&mut pass);
            }
            self.egui.render(&mut pass, panels, &screen);
        }
        commands.push(encoder.finish());
        gpu.queue.submit(commands);
    }

    /// What [`Screen::draw`] would show, as a picture.
    pub(crate) fn picture(
        &mut self,
        gpu: &Gpu,
        panels: &[ClippedPrimitive],
        pixels_per_point: f32,
        ground: [f64; 3],
    ) -> Result<RgbaImage, Error> {
        let (width, height) = self.size();
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("picture"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.view,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&TextureViewDescriptor::default());
        self.record(gpu, &view, panels, pixels_per_point, ground);
        // Rows in a buffer start at multiples of 256 bytes.
        let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("picture"),
            size: u64::from(row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            size,
        );
        gpu.queue.submit([encoder.finish()]);
        buffer.map_async(wgpu::MapMode::Read, .., |_| {});
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(Error::Poll)?;
        let mapped = buffer.get_mapped_range(..).map_err(Error::Map)?;
        let mut pixels: Vec<u8> = mapped
            .chunks(row as usize)
            .flat_map(|r| &r[..width as usize * 4])
            .copied()
            .collect();
        let blue_first = matches!(
            self.view,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        );
        for p in pixels.as_chunks_mut::<4>().0 {
            if blue_first {
                p.swap(0, 2);
            }
            p[3] = 255;
        }
        RgbaImage::from_raw(width, height, pixels).ok_or(Error::NoPixels)
    }
}
