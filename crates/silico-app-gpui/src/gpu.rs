//! The viewport's GPU side (docs/design/gpui-port.md, section 3): a wgpu device and queue of
//! its own, never GPUI's, with silico-render's renderer on it. Each frame is drawn into a
//! texture of the viewport's own ([`nv12::FRAME_FORMAT`]); on macOS it's then written, by the
//! conversion pass, into the back one of two shared frames, and once that submission has
//! finished on this queue the back frame becomes the front, which GPUI draws. The picking
//! reads back from this device too, so it works where no frame is shown (Linux, for now, and
//! the headless tests).
//!
//! Nothing here waits for the GPU: the device is polled, never waited on, and a frame that
//! can't be drawn yet (the back frame still held) is drawn at a later paint. A lost device
//! is kept as a fault, said by the pane; nothing else of the window depends on it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use silico_protocol::Mesh;
pub use silico_render::render::{
    Element, Frame, Outlines, Pick, Picking, PixelRect, RenderFailure, Renderer, Tint, Tinted,
};

use crate::nv12::{self, Nv12Pass};

/// Which GPU the viewport draws on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Adapter {
    /// The machine's GPU through Metal: the only one a shared frame can be made on.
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
    /// A shared frame couldn't be made.
    Surface(String),
    /// The renderer refused or failed a frame.
    Render(String),
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fault::NoDevice(why) => write!(f, "The viewport has no GPU device: {why}"),
            Fault::Lost(why) => write!(f, "The viewport's GPU device was lost: {why}"),
            Fault::Surface(why) => write!(f, "The viewport can't share its frames: {why}"),
            Fault::Render(why) => write!(f, "The viewport can't draw: {why}"),
        }
    }
}

/// The colour the viewport's frame is cleared to under the bodies: the middle of the
/// prototype's viewport gradient (0x141517 to 0x2a2c30, `theme::VIEWPORT_BG_*`), which the
/// spike draws flat.
pub const BACKGROUND: [u8; 3] = [0x1f, 0x20, 0x23];

/// The frame texture, the size it's drawn at.
struct Target {
    size: [u32; 2],
    /// re_renderer composites into this view, sRGB.
    write: wgpu::TextureView,
    /// The conversion pass reads the same bytes through this one, as stored.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    read: wgpu::TextureView,
}

/// A submission not yet finished: set by the queue once it has.
struct InFlight {
    done: Arc<AtomicBool>,
    /// The shared frame it writes, if any.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    frame: Option<usize>,
}

/// The viewport's device and what's drawn on it.
pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    nv12: Nv12Pass,
    target: Option<Target>,
    in_flight: Option<InFlight>,
    lost: Arc<Mutex<Option<String>>>,
    #[cfg(target_os = "macos")]
    shared: Shared,
}

/// A device and its renderer, made off the UI thread: what a [`Gpu`] is made of, but the
/// shared frames, which stay on the thread that shows them.
pub struct Started {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    nv12: Nv12Pass,
    lost: Arc<Mutex<Option<String>>>,
}

impl From<Started> for Gpu {
    fn from(started: Started) -> Gpu {
        let Started {
            device,
            queue,
            renderer,
            nv12,
            lost,
        } = started;
        Gpu {
            device,
            queue,
            renderer,
            nv12,
            target: None,
            in_flight: None,
            lost,
            #[cfg(target_os = "macos")]
            shared: Shared::default(),
        }
    }
}

impl Gpu {
    /// A device on `adapter` and a renderer on it. This waits for the device: call it off
    /// the UI thread, and make the [`Gpu`] of what it gives on that thread ([`Gpu::from`]).
    pub fn start(adapter: Adapter) -> Result<Started, Fault> {
        let _span = tracing::info_span!("viewport_gpu", ?adapter).entered();
        let adapter = pick(adapter).map_err(Fault::NoDevice)?;
        let (device, queue) = silico_render::render::device(&adapter).map_err(Fault::NoDevice)?;
        let lost = Arc::new(Mutex::new(None));
        let told = Arc::clone(&lost);
        device.set_device_lost_callback(move |reason, message| {
            tracing::warn!(?reason, %message, "the viewport's device was lost");
            *told.lock().unwrap_or_else(PoisonError::into_inner) =
                Some(format!("{reason:?}: {message}"));
        });
        let renderer = Renderer::new(&adapter, device.clone(), queue.clone(), nv12::FRAME_FORMAT)
            .map_err(Fault::NoDevice)?;
        let nv12 = Nv12Pass::new(&device);
        Ok(Started {
            device,
            queue,
            renderer,
            nv12,
            lost,
        })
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

    /// Body `body` forgotten.
    pub fn forget(&mut self, body: u32) {
        self.renderer.forget(body);
    }

    /// The newest picking answered ([`Renderer::take_picking`]).
    pub fn take_picking(&mut self) -> Option<Picking> {
        self.renderer.take_picking()
    }

    /// Callbacks and readbacks moved on, never waiting; and a submission that has finished
    /// made the front frame.
    pub fn poll(&mut self) {
        if let Err(e) = self.device.poll(wgpu::PollType::Poll) {
            tracing::debug!(error = %e, "the viewport's device couldn't be polled");
        }
        if let Some(flight) = &self.in_flight
            && flight.done.load(Ordering::Acquire)
        {
            #[cfg(target_os = "macos")]
            if let Some(index) = flight.frame {
                self.shared.front = Some(index);
            }
            self.in_flight = None;
        }
    }

    /// `frame` drawn, if it can be now: whether the pane should paint again soon (a
    /// submission in flight, faces still being made, or the frame put off because the back
    /// frame was still held).
    pub fn draw(&mut self, frame: &Frame<'_>) -> Result<bool, Fault> {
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
        if self.in_flight.is_some() {
            return Ok(true);
        }
        self.sized(frame.size_px)?;
        #[cfg(target_os = "macos")]
        let back = match self.shared.writable() {
            Some(back) => Some(back),
            // GPUI still holds both: drawn at a later paint.
            None => return Ok(true),
        };
        #[cfg(not(target_os = "macos"))]
        let back: Option<usize> = None;
        let prepared = match self.renderer.prepare(frame) {
            Ok(prepared) => prepared,
            Err(RenderFailure::BackingOff { .. }) => return Ok(true),
            Err(e) => return Err(Fault::Render(e.to_string())),
        };
        let Some(target) = &self.target else {
            return Ok(true);
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("viewport"),
            });
        {
            let [r, g, b] = BACKGROUND.map(|c| srgb_to_linear(f64::from(c) / 255.0));
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("viewport composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.write,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            self.renderer.composite(&mut pass);
        }
        #[cfg(target_os = "macos")]
        if let Some(index) = back
            && let Some(shared) = self.shared.frames.get(index)
        {
            let luma = shared
                .luma()
                .create_view(&wgpu::TextureViewDescriptor::default());
            let chroma = shared
                .chroma()
                .create_view(&wgpu::TextureViewDescriptor::default());
            self.nv12
                .encode(&self.device, &mut encoder, &target.read, &luma, &chroma);
        }
        #[cfg(not(target_os = "macos"))]
        let _ = &self.nv12;
        self.queue.submit([prepared, encoder.finish()]);
        let done = Arc::new(AtomicBool::new(false));
        let told = Arc::clone(&done);
        self.queue
            .on_submitted_work_done(move || told.store(true, Ordering::Release));
        self.in_flight = Some(InFlight { done, frame: back });
        Ok(true)
    }

    /// Whether the renderer still has faces to make, or a picking to answer, so the pane
    /// should paint again.
    pub fn busy(&self) -> bool {
        self.renderer.uploading() || self.in_flight.is_some()
    }

    /// The frame GPUI should draw now, if one is ready.
    #[cfg(target_os = "macos")]
    pub fn shown(&self) -> Option<silico_surface::CFRetained<silico_surface::CVPixelBuffer>> {
        let front = self.shared.front?;
        self.shared
            .frames
            .get(front)
            .map(silico_surface::Nv12Frame::pixel_buffer)
    }

    /// The frame texture, and on macOS both shared frames, made at `size` if they're not.
    fn sized(&mut self, size: [u32; 2]) -> Result<(), Fault> {
        if self.target.as_ref().map(|t| t.size) != Some(size) {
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
                format: nv12::FRAME_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[nv12::READ_FORMAT],
            });
            let write = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let read = texture.create_view(&wgpu::TextureViewDescriptor {
                format: Some(nv12::READ_FORMAT),
                ..Default::default()
            });
            self.target = Some(Target { size, write, read });
        }
        #[cfg(target_os = "macos")]
        self.shared
            .sized(&self.device, size)
            .map_err(|e| Fault::Surface(e.to_string()))?;
        Ok(())
    }
}

/// The two shared frames, and which is shown.
#[cfg(target_os = "macos")]
#[derive(Default)]
struct Shared {
    frames: Vec<silico_surface::Nv12Frame>,
    front: Option<usize>,
}

#[cfg(target_os = "macos")]
impl Shared {
    /// Both made anew at `size` if they're another size (GPUI keeps its own hold on any it
    /// was drawing, until it's done).
    fn sized(
        &mut self,
        device: &wgpu::Device,
        size: [u32; 2],
    ) -> Result<(), silico_surface::SurfaceError> {
        if self.frames.first().map(silico_surface::Nv12Frame::size) == Some(size) {
            return Ok(());
        }
        self.frames = vec![
            silico_surface::Nv12Frame::new(device, size)?,
            silico_surface::Nv12Frame::new(device, size)?,
        ];
        self.front = None;
        Ok(())
    }

    /// The frame to draw into: not the front, and held by nothing of GPUI's (neither its
    /// scene nor a command buffer of its still sampling it).
    fn writable(&self) -> Option<usize> {
        (0..self.frames.len()).find(|&i| {
            Some(i) != self.front && self.frames.get(i).is_some_and(|f| !f.held_elsewhere())
        })
    }
}

/// The adapter `choice` names, or why there's none.
fn pick(choice: Adapter) -> Result<wgpu::Adapter, String> {
    match choice {
        Adapter::Software => silico_render::adapters(silico_protocol::RenderAdapter::Software)?
            .into_iter()
            .next()
            .ok_or_else(|| "no software rasterizer was found".to_owned()),
        Adapter::Metal => {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::METAL,
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            });
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..Default::default()
            }))
            .map_err(|e| format!("no Metal adapter: {e}"))
        }
    }
}

/// An sRGB-encoded component in linear light, as wgpu's clear colour takes it.
fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        libm::pow((c + 0.055) / 1.055, 2.4)
    }
}

/// The frame's size in pixels for a pane `size` pixels: each side rounded up to even (the
/// shared frame's chroma is half each way) and at least 2.
pub fn frame_size(size: [f32; 2]) -> [u32; 2] {
    size.map(|side| {
        let whole = if side.is_finite() && side > 0.0 {
            // Within u32 for any window: the largest is the device's texture limit, well
            // under it.
            libm::ceilf(side.min(16_384.0)) as u32
        } else {
            0
        };
        (whole.max(2) + 1) & !1
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_is_even_each_way_and_never_empty() {
        assert_eq!(frame_size([800.0, 600.0]), [800, 600]);
        assert_eq!(frame_size([801.0, 599.0]), [802, 600]);
        assert_eq!(frame_size([800.5, 0.4]), [802, 2]);
        assert_eq!(frame_size([0.0, -3.0]), [2, 2]);
        assert_eq!(frame_size([f32::NAN, f32::INFINITY]), [2, 2]);
        assert_eq!(frame_size([1e9, 1.0]), [16_384, 2]);
    }

    #[test]
    fn srgb_black_and_white_are_their_own_linear() {
        assert_eq!(srgb_to_linear(0.0), 0.0);
        assert!((srgb_to_linear(1.0) - 1.0).abs() < 1e-12);
        // 0x1f (31/255): (0.1216 + 0.055) / 1.055 to the 2.4, about 0.01370.
        assert!((srgb_to_linear(31.0 / 255.0) - 0.013_702).abs() < 1e-5);
    }
}
