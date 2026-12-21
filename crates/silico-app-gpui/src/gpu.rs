//! The viewport's GPU side (docs/design/gpui-port.md, section 3): a wgpu device and queue of
//! its own, never GPUI's, with silico-render's renderer on it. On macOS each frame is drawn
//! straight into the window's view, a surface on the `CAMetalLayer` GPUI shows as a native
//! view beneath its content ([`Gpu::show`]); without one (Linux, for now, and the headless
//! tests) into a texture of its own, which nothing shows. The picking reads back from this
//! device either way, so it works where no frame is shown.
//!
//! Nothing here waits for the GPU: the device is polled, never waited on, and a frame isn't
//! drawn while the one before it is still on the GPU. A lost device is kept as a fault, said
//! by the pane; nothing else of the window depends on it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crate::theme;
use silico_protocol::Mesh;
pub use silico_render::render::{
    Element, Frame, Outlines, Pick, Picking, PixelRect, RenderFailure, Renderer, Tint, Tinted,
};

/// Which GPU the viewport draws on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Adapter {
    /// The machine's GPU through Metal: the only one the window's view can be drawn by.
    Metal,
    /// A CPU rasterizer (lavapipe on Vulkan): the headless tests', which show no frame.
    Software,
}

/// Why the viewport can't draw: said in its pane, the rest of the window going on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// No device could be made.
    NoDevice(String),
    /// The device was lost (a GPU reset, a driver's fault, or its destruction).
    Lost(String),
    /// The window's view couldn't be made or drawn into.
    Surface(String),
    /// The renderer refused or failed a frame.
    Render(String),
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fault::NoDevice(why) => write!(f, "The viewport has no GPU device: {why}"),
            Fault::Lost(why) => write!(f, "The viewport's GPU device was lost: {why}"),
            Fault::Surface(why) => write!(f, "The viewport can't show its frames: {why}"),
            Fault::Render(why) => write!(f, "The viewport can't draw: {why}"),
        }
    }
}

/// The colour the viewport's frame is cleared to under the bodies ([`theme::VIEWPORT_BG`]),
/// as bytes.
pub const BACKGROUND: [u8; 3] = {
    let [_, r, g, b] = theme::VIEWPORT_BG.to_be_bytes();
    [r, g, b]
};

/// What became of a frame [`Gpu::draw`] was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drawn {
    /// Not drawn, nor its picking asked: the frame before it still on the GPU, or the
    /// renderer backing off. Drawn at a later paint.
    Deferred,
    /// Prepared and submitted, its picking with it, but not shown: the view's next drawable
    /// not to be had now (none free in time, the window not seen, or the surface outdated).
    /// Drawn again at a later paint.
    Unshown,
    /// Drawn whole.
    Shown,
}

/// What a frame is drawn into.
enum Output {
    /// A texture of the viewport's own, at the size it was made at: shown nowhere.
    Offscreen(Option<([u32; 2], wgpu::TextureView)>),
    /// The window's view, and the size its surface was configured at.
    Shown {
        surface: wgpu::Surface<'static>,
        configured: Option<[u32; 2]>,
    },
}

/// The viewport's device and what's drawn on it.
pub struct Gpu {
    instance: Option<wgpu::Instance>,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    format: wgpu::TextureFormat,
    output: Output,
    /// The last submission, set by the queue once it has finished.
    in_flight: Option<Arc<AtomicBool>>,
    lost: Arc<Mutex<Option<String>>>,
    /// How many times a surface has been configured ([`Gpu::configurations`]).
    configurations: u64,
    /// For the tests: the next frame shown read back ([`Gpu::capture_next_frame`]).
    capture: Capture,
}

/// For the tests, a frame shown read back from the view's drawable ([`Gpu::capture_next_frame`]).
enum Capture {
    /// None asked for; the surface drawable only.
    Off,
    /// The next frame shown to be read back, the surface copyable from its next configuration.
    Wanted,
    /// Its copy submitted, read once the buffer is mapped.
    Reading {
        size: [u32; 2],
        row: u32,
        buffer: wgpu::Buffer,
        mapped: Arc<AtomicBool>,
    },
    /// Read: its size and its pixels, 4 bytes each in the surface's format, row by row.
    Read([u32; 2], Vec<u8>),
}

/// A device and its renderer, made off the UI thread: what a [`Gpu`] is made of.
pub struct Started {
    instance: Option<wgpu::Instance>,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    format: wgpu::TextureFormat,
    lost: Arc<Mutex<Option<String>>>,
}

impl From<Started> for Gpu {
    fn from(started: Started) -> Gpu {
        let Started {
            instance,
            adapter,
            device,
            queue,
            renderer,
            format,
            lost,
        } = started;
        Gpu {
            instance,
            adapter,
            device,
            queue,
            renderer,
            format,
            output: Output::Offscreen(None),
            in_flight: None,
            lost,
            configurations: 0,
            capture: Capture::Off,
        }
    }
}

impl Gpu {
    /// A device on `adapter` and a renderer on it. This waits for the device: call it off
    /// the UI thread, and make the [`Gpu`] of what it gives on that thread ([`Gpu::from`]).
    pub fn start(choice: Adapter, wake: Arc<dyn Fn() + Send + Sync>) -> Result<Started, Fault> {
        let _span = tracing::info_span!("viewport_gpu", adapter = ?choice).entered();
        let (instance, adapter) = pick(choice).map_err(Fault::NoDevice)?;
        let (device, queue) = silico_render::render::device(&adapter).map_err(Fault::NoDevice)?;
        let lost = Arc::new(Mutex::new(None));
        let told = Arc::clone(&lost);
        // The loss kept, and the window woken to say so: nothing else would paint it.
        device.set_device_lost_callback(move |reason, message| {
            tracing::warn!(?reason, %message, "the viewport's device was lost");
            *told.lock().unwrap_or_else(PoisonError::into_inner) = Some(loss(reason, &message));
            wake();
        });
        // Metal's layer takes BGRA; the offscreen texture is the renderer's usual RGBA. Both
        // sRGB, so the renderer's linear output is encoded as the window's own colours are.
        let format = match choice {
            Adapter::Metal => wgpu::TextureFormat::Bgra8UnormSrgb,
            Adapter::Software => wgpu::TextureFormat::Rgba8UnormSrgb,
        };
        let renderer = Renderer::new(&adapter, device.clone(), queue.clone(), format)
            .map_err(Fault::NoDevice)?;
        Ok(Started {
            instance,
            adapter,
            device,
            queue,
            renderer,
            format,
            lost,
        })
    }

    /// Frames drawn from now on into the surface `make` gives on the device's instance: the
    /// window's view. Not for the software rasterizer, which has no instance a view's
    /// surface is made on, and shows nothing.
    pub fn show(
        &mut self,
        make: impl FnOnce(&wgpu::Instance) -> Result<wgpu::Surface<'static>, String>,
    ) -> Result<(), String> {
        let Some(instance) = &self.instance else {
            return Ok(());
        };
        let surface = make(instance)?;
        self.output = Output::Shown {
            surface,
            configured: None,
        };
        Ok(())
    }

    /// Whether frames are drawn into the window's view.
    pub fn showing(&self) -> bool {
        matches!(self.output, Output::Shown { .. })
    }

    /// The size the view's surface is configured at, if frames are drawn into it and it is.
    pub fn configured(&self) -> Option<[u32; 2]> {
        match &self.output {
            Output::Shown { configured, .. } => *configured,
            Output::Offscreen(_) => None,
        }
    }

    /// How many times a surface has been configured on this device.
    pub fn configurations(&self) -> u64 {
        self.configurations
    }

    /// The view's surface said outdated, as its next drawable would say it when the
    /// window's screen changes: configured again at the next frame. For the tests, which
    /// can't make the system say it.
    #[doc(hidden)]
    pub fn surface_outdated(&mut self) {
        self.reconfigure();
    }

    /// The next frame shown read back from the view's drawable, its surface configured
    /// again to be copied from: for the tests, which read the pixels the window shows
    /// ([`Gpu::captured`]).
    #[doc(hidden)]
    pub fn capture_next_frame(&mut self) {
        self.capture = Capture::Wanted;
        self.reconfigure();
    }

    /// The frame [`Gpu::capture_next_frame`] asked for, once read: its size and its pixels,
    /// 4 bytes each in the surface's format (BGRA, sRGB), row by row.
    #[doc(hidden)]
    pub fn captured(&self) -> Option<([u32; 2], &[u8])> {
        match &self.capture {
            Capture::Read(size, pixels) => Some((*size, pixels)),
            _ => None,
        }
    }

    /// The shown frame's drawable copied into a buffer of its own, if a capture is wanted.
    fn capture_copy(&mut self, encoder: &mut wgpu::CommandEncoder, texture: &wgpu::Texture) {
        if !matches!(self.capture, Capture::Wanted) {
            return;
        }
        let size = [texture.width(), texture.height()];
        let row = (size[0] * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("viewport capture"),
            size: u64::from(row) * u64::from(size[1]),
            usage: wgpu::BufferUsages::COPY_DST.union(wgpu::BufferUsages::MAP_READ),
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(size[1]),
                },
            },
            texture.size(),
        );
        self.capture = Capture::Reading {
            size,
            row,
            buffer,
            mapped: Arc::new(AtomicBool::new(false)),
        };
    }

    /// A capture's buffer mapped once its copy has been submitted.
    fn capture_map(&self) {
        if let Capture::Reading { buffer, mapped, .. } = &self.capture {
            let told = Arc::clone(mapped);
            buffer
                .slice(..)
                .map_async(wgpu::MapMode::Read, move |done| {
                    told.store(done.is_ok(), Ordering::Release);
                });
        }
    }

    /// A capture's pixels taken once its buffer is mapped, its rows' padding left out.
    fn capture_read(&mut self) {
        let Capture::Reading {
            size,
            row,
            buffer,
            mapped,
        } = &self.capture
        else {
            return;
        };
        if !mapped.load(Ordering::Acquire) {
            return;
        }
        let width = size[0] as usize * 4;
        let pixels = match buffer.slice(..).get_mapped_range() {
            Ok(view) => view
                .chunks(*row as usize)
                .flat_map(|line| line.iter().take(width).copied())
                .collect(),
            Err(e) => {
                tracing::warn!(error = %e, "the capture's buffer couldn't be read");
                Vec::new()
            }
        };
        buffer.unmap();
        self.capture = Capture::Read(*size, pixels);
    }

    /// The device, for what the viewport's tests do to it (destroying it, as a GPU reset
    /// would lose it).
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// Why the device was lost, if it was.
    pub fn lost(&self) -> Option<String> {
        self.lost
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// `mesh` as body `body` ([`Renderer::upload`]).
    pub fn upload(&mut self, body: u32, mesh: &Arc<Mesh>) -> Result<(), Fault> {
        self.renderer
            .upload(body, mesh)
            .map_err(|e| Fault::Render(e.to_string()))
    }

    /// The renderer's look from now on ([`Renderer::set_look`]).
    pub fn set_look(&mut self, look: silico_render::render::Look) -> Result<(), Fault> {
        self.renderer
            .set_look(look)
            .map_err(|e| Fault::Render(e.message))
    }

    /// How the renderer draws the bodies, their edges, and the outlines ([`Gpu::set_look`]).
    pub fn look(&self) -> silico_render::render::Look {
        self.renderer.look()
    }

    /// Body `body` forgotten.
    pub fn forget(&mut self, body: u32) {
        self.renderer.forget(body);
    }

    /// Whether body `body` is uploaded ([`Renderer::holds`]).
    pub fn holds(&self, body: u32) -> bool {
        self.renderer.holds(body)
    }

    /// How much face-making a frame does ([`Renderer::set_upload_budget`]): for the tests,
    /// so a small model takes frames to make.
    #[doc(hidden)]
    pub fn set_upload_budget(&mut self, budget: u64) {
        self.renderer.set_upload_budget(budget);
    }

    /// The newest picking answered ([`Renderer::take_picking`]).
    pub fn take_picking(&mut self) -> Option<Picking> {
        self.renderer.take_picking()
    }

    /// Callbacks and readbacks moved on, never waiting.
    pub fn poll(&mut self) {
        if let Err(e) = self.device.poll(wgpu::PollType::Poll) {
            tracing::debug!(error = %e, "the viewport's device couldn't be polled");
        }
        if self
            .in_flight
            .as_ref()
            .is_some_and(|done| done.load(Ordering::Acquire))
        {
            self.in_flight = None;
        }
        self.capture_read();
    }

    /// `frame` drawn, if it can be now, and what became of it.
    pub fn draw(&mut self, frame: &Frame<'_>) -> Result<Drawn, Fault> {
        let _span = tracing::debug_span!(
            "viewport_frame",
            width = frame.size_px[0],
            height = frame.size_px[1]
        )
        .entered();
        self.poll();
        if let Some(why) = self.lost() {
            return Err(Fault::Lost(why));
        }
        if self.in_flight() {
            return Ok(Drawn::Deferred);
        }
        self.sized(frame.size_px)?;
        let prepared = match self.renderer.prepare(frame) {
            Ok(prepared) => prepared,
            Err(RenderFailure::BackingOff { .. }) => return Ok(Drawn::Deferred),
            Err(e) => return Err(Fault::Render(e.to_string())),
        };
        let (view, shown) = match &self.output {
            Output::Offscreen(Some((_, view))) => (view.clone(), None),
            Output::Offscreen(None) => {
                self.submit([prepared]);
                return Ok(Drawn::Unshown);
            }
            Output::Shown { surface, .. } => match surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(texture) => (
                    texture
                        .texture
                        .create_view(&wgpu::TextureViewDescriptor::default()),
                    Some(texture),
                ),
                wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                    self.reconfigure();
                    (
                        texture
                            .texture
                            .create_view(&wgpu::TextureViewDescriptor::default()),
                        Some(texture),
                    )
                }
                // Drawn at a later paint, its picking's readback submitted now.
                wgpu::CurrentSurfaceTexture::Timeout => {
                    self.submit([prepared]);
                    return Ok(Drawn::Unshown);
                }
                // The window isn't seen. Drawn again at a later paint all the same: GPUI
                // gives no paint when the window is seen again, and gives none at all while
                // it isn't (its display link stopped), so asking costs nothing.
                wgpu::CurrentSurfaceTexture::Occluded => {
                    self.submit([prepared]);
                    return Ok(Drawn::Unshown);
                }
                wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                    self.reconfigure();
                    self.submit([prepared]);
                    return Ok(Drawn::Unshown);
                }
                wgpu::CurrentSurfaceTexture::Validation => {
                    return Err(Fault::Surface(
                        "the view's next drawable was refused".to_owned(),
                    ));
                }
            },
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("viewport"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("viewport composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear_colour()),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            self.renderer.composite(&mut pass);
        }
        if let Some(texture) = &shown {
            self.capture_copy(&mut encoder, &texture.texture);
        }
        self.submit([prepared, encoder.finish()]);
        self.capture_map();
        if let Some(texture) = shown {
            self.queue.present(texture);
        }
        Ok(Drawn::Shown)
    }

    /// `buffers` submitted, and the submission kept in flight till the queue has finished
    /// it, so no frame is drawn over it and a surface is never configured while it runs
    /// (wgpu waits for the device to be idle to configure one).
    fn submit(&mut self, buffers: impl IntoIterator<Item = wgpu::CommandBuffer>) {
        self.queue.submit(buffers);
        let done = Arc::new(AtomicBool::new(false));
        let told = Arc::clone(&done);
        self.queue
            .on_submitted_work_done(move || told.store(true, Ordering::Release));
        self.in_flight = Some(done);
    }

    /// Whether a submission is still on the GPU.
    pub fn in_flight(&self) -> bool {
        self.in_flight.is_some()
    }

    /// Whether the renderer still has faces to make, which only frames drawn make.
    pub fn uploading(&self) -> bool {
        self.renderer.uploading()
    }

    /// The view's surface configured again at the next frame.
    fn reconfigure(&mut self) {
        if let Output::Shown { configured, .. } = &mut self.output {
            *configured = None;
        }
    }

    /// What's drawn into made `size` pixels, if it isn't: the offscreen texture made anew,
    /// or the view's surface configured at it ([`Gpu::shown_at`]).
    fn sized(&mut self, size: [u32; 2]) -> Result<(), Fault> {
        let largest = self.device.limits().max_texture_dimension_2d;
        if !drawable(size, largest) {
            return Err(Fault::Render(format!(
                "a frame of {} × {} pixels is past the device's largest, {largest}",
                size[0], size[1]
            )));
        }
        let Output::Offscreen(made) = &mut self.output else {
            return self.shown_at(size);
        };
        if made.as_ref().map(|(at, _)| *at) != Some(size) {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("viewport frame"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            *made = Some((size, view));
        }
        Ok(())
    }

    /// The view's surface configured at `size` pixels, if it isn't: its layer taking the
    /// renderer's format, drawn opaque.
    fn shown_at(&mut self, size: [u32; 2]) -> Result<(), Fault> {
        let Output::Shown {
            surface,
            configured,
        } = &mut self.output
        else {
            return Ok(());
        };
        if *configured == Some(size) {
            return Ok(());
        }
        let _span = tracing::debug_span!(
            "viewport_surface_configure",
            width = size[0],
            height = size[1]
        )
        .entered();
        let caps = surface.get_capabilities(&self.adapter);
        if !caps.formats.contains(&self.format) {
            return Err(Fault::Surface(format!(
                "its layer doesn't take {:?}, the renderer's format",
                self.format
            )));
        }
        if !caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            return Err(Fault::Surface("its layer can't be drawn opaque".to_owned()));
        }
        // Copied from too once a test has asked for a capture: never otherwise.
        let usage = if matches!(self.capture, Capture::Off) {
            wgpu::TextureUsages::RENDER_ATTACHMENT
        } else {
            wgpu::TextureUsages::RENDER_ATTACHMENT.union(wgpu::TextureUsages::COPY_SRC)
        };
        if !caps.usages.contains(usage) {
            return Err(Fault::Surface(format!(
                "its layer can't be used as {usage:?}"
            )));
        }
        let config = wgpu::SurfaceConfiguration {
            usage,
            format: self.format,
            color_space: wgpu::SurfaceColorSpace::Srgb,
            width: size[0],
            height: size[1],
            desired_maximum_frame_latency: 2,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: wgpu::CompositeAlphaMode::Opaque,
            view_formats: Vec::new(),
        };
        let validity = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        surface.configure(&self.device, &config);
        // On wgpu's native backends this is answered at once: no wait.
        if let Some(e) = pollster::block_on(validity.pop()) {
            return Err(Fault::Surface(e.to_string()));
        }
        *configured = Some(size);
        self.configurations += 1;
        Ok(())
    }
}

/// The adapter `choice` names, and the instance it's of where a surface may be made on it,
/// or why there's none.
fn pick(choice: Adapter) -> Result<(Option<wgpu::Instance>, wgpu::Adapter), String> {
    match choice {
        Adapter::Software => silico_render::adapters(silico_protocol::RenderAdapter::Software)?
            .into_iter()
            .next()
            .map(|adapter| (None, adapter))
            .ok_or_else(|| "no software rasterizer was found".to_owned()),
        Adapter::Metal => {
            let instance = wgpu::Instance::new(metal_instance());
            let adapter = pollster::block_on(instance.request_adapter(&metal_adapter()))
                .map_err(|e| format!("no Metal adapter: {e}"))?;
            Ok((Some(instance), adapter))
        }
    }
}

/// The instance the Metal adapter is found on: Metal's backend alone.
fn metal_instance() -> wgpu::InstanceDescriptor {
    wgpu::InstanceDescriptor {
        backends: wgpu::Backends::METAL,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    }
}

/// How the Metal adapter is chosen: the faster GPU on a Mac with two (a discrete one over
/// the integrated).
fn metal_adapter() -> wgpu::RequestAdapterOptions<'static, 'static> {
    wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }
}

/// Whether a frame of `size` pixels can be drawn on a device whose largest texture side is
/// `largest`: neither side 0, nor past it.
fn drawable(size: [u32; 2], largest: u32) -> bool {
    size.iter().all(|&side| side != 0 && side <= largest)
}

/// The colour the frame is cleared to, [`BACKGROUND`] in linear light.
fn clear_colour() -> wgpu::Color {
    let [r, g, b] = BACKGROUND.map(|c| srgb_to_linear(f64::from(c) / 255.0));
    wgpu::Color { r, g, b, a: 1.0 }
}

/// An sRGB-encoded component in linear light, as wgpu's clear colour takes it.
fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        libm::pow((c + 0.055) / 1.055, 2.4)
    }
}

/// The frame's size in pixels for a pane `size` pixels: each side rounded up, and at least 1
/// and at most 16,384 (Metal's largest texture side on every Mac GPU Silico runs on).
pub fn frame_size(size: [f32; 2]) -> [u32; 2] {
    size.map(|side| {
        let whole = if side.is_finite() {
            // Within u32: from 0 to 16,384.
            libm::ceilf(side.clamp(0.0, 16_384.0)) as u32
        } else {
            0
        };
        whole.max(1)
    })
}

/// Why a device was lost, in words: its reason, and wgpu's message if it gave one (a
/// destroyed device's gives none).
fn loss(reason: wgpu::DeviceLostReason, message: &str) -> String {
    if message.is_empty() {
        format!("{reason:?}")
    } else {
        format!("{reason:?}: {message}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loss_is_its_reason_and_its_message_if_any() {
        assert_eq!(loss(wgpu::DeviceLostReason::Destroyed, ""), "Destroyed");
        assert_eq!(
            loss(wgpu::DeviceLostReason::Unknown, "the driver reset"),
            "Unknown: the driver reset"
        );
    }

    #[test]
    fn a_frame_covers_its_pane_and_is_never_empty() {
        assert_eq!(frame_size([800.0, 600.0]), [800, 600]);
        assert_eq!(frame_size([801.0, 599.0]), [801, 599]);
        assert_eq!(frame_size([800.5, 0.4]), [801, 1]);
        assert_eq!(frame_size([0.0, -3.0]), [1, 1]);
        assert_eq!(frame_size([f32::NAN, f32::INFINITY]), [1, 1]);
        assert_eq!(frame_size([1e9, 1.0]), [16_384, 1]);
    }

    #[test]
    fn srgb_black_and_white_are_their_own_linear() {
        assert_eq!(srgb_to_linear(0.0), 0.0);
        assert!((srgb_to_linear(1.0) - 1.0).abs() < 1e-12);
        // 0x1f (31/255): (0.1216 + 0.055) / 1.055 to the 2.4, about 0.01370.
        assert!((srgb_to_linear(31.0 / 255.0) - 0.013_702).abs() < 1e-5);
        // Under 0.04045 the curve is a line: 0.04 / 12.92.
        assert!((srgb_to_linear(0.04) - 0.003_095_975_232).abs() < 1e-12);
    }

    #[test]
    fn the_frame_is_cleared_to_the_viewports_background_in_linear_light() {
        // #1f2023: 31, 32, and 35 of 255, by sRGB's curve (worked in Python).
        let colour = clear_colour();
        for (got, want) in [
            (colour.r, 0.013_702_083),
            (colour.g, 0.014_443_844),
            (colour.b, 0.016_807_376),
        ] {
            assert!((got - want).abs() < 1e-9, "{got} for {want}");
        }
        assert_eq!(colour.a, 1.0);
    }

    #[test]
    fn a_frame_is_drawn_only_with_neither_side_empty_nor_past_the_largest() {
        assert!(drawable([1, 1], 16));
        assert!(drawable([16, 16], 16));
        assert!(!drawable([0, 5], 16));
        assert!(!drawable([5, 0], 16));
        assert!(!drawable([17, 1], 16));
        assert!(!drawable([1, 17], 16));
    }

    #[test]
    fn the_metal_adapter_is_found_on_metal_alone_and_the_faster_gpu_is_asked_for() {
        assert_eq!(metal_instance().backends, wgpu::Backends::METAL);
        let options = metal_adapter();
        assert_eq!(
            options.power_preference,
            wgpu::PowerPreference::HighPerformance
        );
        assert!(!options.force_fallback_adapter);
        assert!(options.compatible_surface.is_none());
    }
}
