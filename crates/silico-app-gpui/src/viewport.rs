//! The viewport pane (docs/design/gpui-port.md, section 3): the model's display meshes, read
//! through the command API (`meshes`), drawn by [`crate::gpu`] on the viewport's own device,
//! straight into the window's view on macOS; a click or a hover picked from the frame's ID
//! buffer on that device and resolved at once to the element's name, from the mesh read that
//! drew it. The shown sketches' lines (`sketch`) are drawn among the bodies in their state's
//! colour. The camera is the pane's own once it's moved ([`Viewport::navigate`]).
//!
//! Every command runs off the UI thread ([`Running`]), polled at each paint; the device is
//! started off it too. Nothing here waits.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::mpsc;

use silico_core::command::meshes::{Meshes, MeshesRead};
use silico_core::command::sketch::SketchRead;
use silico_core::command::{ModelChoice, Running, SessionId, Sessions};
use silico_core::document::FeatureId;
use silico_core::kernel::Clients;
use silico_core::views::NamedView;
use silico_protocol::{Camera, MAX_RENDER_SIDE};
use silico_render::render::{Lines, Look, Strips};

use crate::gpu::{
    self, Adapter, Element, Fault, Frame, Gpu, Outlines, Picking, PixelRect, Tint, Tinted,
};
use crate::theme;

/// How far from the pointer a click takes an edge, in pixels, each way: the picking
/// rectangle's half side.
pub const PICK_REACH: i32 = 3;

/// A face, edge, or vertex the viewport has selected: its body and element, and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selected {
    pub body: u32,
    pub element: Element,
    pub name: String,
}

/// A body as the last mesh read gave it: its elements' names in the mesh's order, which the
/// ID buffer numbers from 1.
struct Body {
    faces: Vec<String>,
    edges: Vec<String>,
    vertices: Vec<String>,
}

/// A frame's elements, each of a body.
type Elements = Vec<(u32, Element)>;

/// What a picking was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Purpose {
    /// A click: what it finds is selected.
    Click,
    /// The pointer resting over the pane: what it finds is hovered (pre-selected).
    Hover,
}

/// The device, as it stands.
enum Device {
    /// Being made, off the UI thread.
    Starting(mpsc::Receiver<Result<gpu::Started, Fault>>),
    Ready(Box<Gpu>),
    Failed(Fault),
}

/// The viewport's state: what it reads, what it holds, and what it's been asked.
pub struct Viewport {
    view: NamedView,
    device: Device,
    reading: Option<Running<MeshesRead>>,
    /// Whether the model changed since the last read was asked.
    stale: bool,
    camera: Option<Camera>,
    /// The camera the last read gave for the pane's named view: Home's.
    home: Option<Camera>,
    /// Whether the camera has been moved from the read's since Home.
    navigated: bool,
    bodies: BTreeMap<u32, Body>,
    /// Meshes read but not yet uploaded (the device still starting).
    waiting: Vec<(u32, Arc<silico_protocol::Mesh>)>,
    sketches: Vec<(FeatureId, Running<SketchRead>)>,
    lines: Vec<(Strips, [u8; 4])>,
    /// The pixel last clicked, whose picking is asked for at the next frame.
    click: Option<[i32; 2]>,
    /// The pixel the pointer rests on, if it's over the pane, and whether it has moved
    /// since its picking was last asked.
    hover_at: Option<[i32; 2]>,
    hover_moved: bool,
    /// The rectangle asked for, once a frame has asked, and why: its answer selects or
    /// hovers.
    asked: Option<(PixelRect, Purpose)>,
    serial: u64,
    selected: Option<Selected>,
    hovered: Option<Selected>,
    /// What the last read or rebuild said that keeps the bodies from being drawn.
    problem: Option<String>,
    /// The frame's size in pixels last drawn, and the pane's scale.
    size: [u32; 2],
}

impl Viewport {
    /// A viewport of `view`, its device started on `adapter` off this thread, telling `wake`
    /// once it has (or has failed).
    pub fn new(view: NamedView, adapter: Adapter, wake: impl Fn() + Send + 'static) -> Viewport {
        let (send, receive) = mpsc::channel();
        let started = std::thread::Builder::new()
            .name("silico-viewport-gpu".to_owned())
            .spawn(move || {
                let _ = send.send(Gpu::start(adapter));
                wake();
            });
        let device = match started {
            Ok(_) => Device::Starting(receive),
            Err(e) => Device::Failed(Fault::NoDevice(format!(
                "the thread to start it couldn't be made: {e}"
            ))),
        };
        Viewport {
            view,
            device,
            reading: None,
            stale: true,
            camera: None,
            home: None,
            navigated: false,
            bodies: BTreeMap::new(),
            waiting: Vec::new(),
            sketches: Vec::new(),
            lines: Vec::new(),
            click: None,
            hover_at: None,
            hover_moved: false,
            asked: None,
            serial: 0,
            selected: None,
            hovered: None,
            problem: None,
            size: [0, 0],
        }
    }

    /// The model changed: read it again at the next paint.
    pub fn model_changed(&mut self) {
        self.stale = true;
    }

    /// What's selected.
    pub fn selected(&self) -> Option<&Selected> {
        self.selected.as_ref()
    }

    /// What's under the pointer (pre-selected).
    pub fn hovered(&self) -> Option<&Selected> {
        self.hovered.as_ref()
    }

    /// The selection cleared.
    pub fn clear_selection(&mut self) {
        self.selected = None;
    }

    /// Why the viewport can't draw, if it can't: its device's fault or the read's.
    pub fn fault(&self) -> Option<String> {
        match &self.device {
            Device::Failed(fault) => Some(fault.to_string()),
            Device::Ready(gpu) => gpu.lost().map(|why| Fault::Lost(why).to_string()),
            Device::Starting(_) => None,
        }
        .or_else(|| self.problem.clone())
    }

    /// Whether the device is ready.
    pub fn ready(&self) -> bool {
        matches!(self.device, Device::Ready(_))
    }

    /// The camera the pane draws with: the one the meshes were read for, once one has
    /// been, or where the pane has moved it since.
    pub fn camera(&self) -> Option<&Camera> {
        self.camera.as_ref()
    }

    /// The camera `step` makes of the pane's, taken if it makes a view of the frame's size
    /// ([`Camera::check`]); otherwise the view stays as it was. Whether it was taken.
    pub fn navigate(&mut self, step: impl FnOnce(&Camera) -> Option<Camera>) -> bool {
        let Some(moved) = self.camera.as_ref().and_then(step) else {
            return false;
        };
        let [width, height] = self.size;
        if moved.check(width.max(1), height.max(1)).is_err() {
            return false;
        }
        self.camera = Some(moved);
        self.navigated = true;
        // What's under the pointer has moved under it.
        self.hover_moved = self.hover_at.is_some();
        true
    }

    /// The pane's named view again, as the last read gave it (the ViewCube's Home).
    pub fn home(&mut self) {
        if let Some(home) = &self.home {
            self.camera = Some(home.clone());
            self.navigated = false;
            self.hover_moved = self.hover_at.is_some();
        }
    }

    /// How many bodies it holds.
    pub fn bodies(&self) -> usize {
        self.bodies.len()
    }

    /// The device, for the tests that lose it.
    pub fn gpu(&self) -> Option<&Gpu> {
        match &self.device {
            Device::Ready(gpu) => Some(gpu),
            _ => None,
        }
    }

    /// The frame's size in pixels last drawn.
    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    /// A click at `pixel` in the frame (its top-left the pane's): the element there selected
    /// once a frame's picking answers.
    pub fn click(&mut self, pixel: [i32; 2]) {
        self.click = Some(pixel);
    }

    /// The pointer at `pixel` in the frame, or off the pane: what's there hovered once a
    /// frame's picking answers.
    pub fn hover(&mut self, pixel: Option<[i32; 2]>) {
        if pixel != self.hover_at {
            self.hover_at = pixel;
            self.hover_moved = pixel.is_some();
            if pixel.is_none() {
                self.hovered = None;
            }
        }
    }

    /// The window's view made the device's output, once the device is ready and while it
    /// isn't already: `make` gives a surface on the device's instance. A view that can't be
    /// made is the pane's fault. Whether the device now draws into the window.
    pub fn show_with(
        &mut self,
        make: impl FnOnce(&wgpu::Instance) -> Result<wgpu::Surface<'static>, String>,
    ) -> bool {
        let Device::Ready(gpu) = &mut self.device else {
            return false;
        };
        if gpu.showing() {
            return true;
        }
        let Some(instance) = gpu.instance() else {
            return false;
        };
        match make(instance) {
            Ok(surface) => {
                gpu.show(surface);
                true
            }
            Err(why) => {
                self.device = Device::Failed(Fault::Surface(why));
                false
            }
        }
    }

    /// Whether the pane draws into the window's view: its device ready, not lost, and
    /// drawing there.
    pub fn showing(&self) -> bool {
        matches!(&self.device, Device::Ready(gpu) if gpu.lost().is_none() && gpu.showing())
    }

    /// A paint of the pane at `size` pixels: the device's start taken, the reads moved on,
    /// and a frame drawn. Whether to paint again soon: for the GPU's work alone (a
    /// submission in flight, faces still being made, a picking awaited), since a command's
    /// answer wakes the window itself (`Sessions::on_change`).
    pub fn paint<P: Clients + 'static>(
        &mut self,
        sessions: &Arc<Sessions<P>>,
        session: Option<&SessionId>,
        size: [u32; 2],
        sketch_ids: &[FeatureId],
        pixels_per_point: f32,
    ) -> bool {
        let mut again = self.started();
        self.size = size;
        if let Some(session) = session {
            self.read(sessions, session, sketch_ids);
        }
        let Device::Ready(gpu) = &mut self.device else {
            return again;
        };
        // A lost device is asked nothing more: the pane says so (`fault`), and the rest of
        // the window goes on.
        if gpu.lost().is_some() {
            return false;
        }
        for (body, mesh) in self.waiting.drain(..) {
            if let Err(e) = gpu.upload(body, &mesh) {
                self.problem = Some(e.to_string());
            }
        }
        let Some(camera) = self.camera.clone() else {
            return again;
        };
        if let Some(picking) = gpu.take_picking() {
            again |= self.picked(&picking);
        }
        let Device::Ready(gpu) = &mut self.device else {
            return again;
        };
        // A click's picking first; the hover's only once none is awaited, and only where
        // the pointer has moved (or the view under it).
        let asking = match self.click.take() {
            Some(pixel) => Some((pixel, Purpose::Click)),
            None if self.asked.is_none() && self.hover_moved => {
                self.hover_moved = false;
                self.hover_at.map(|pixel| (pixel, Purpose::Hover))
            }
            None => None,
        };
        let picking = asking.map(|([x, y], purpose)| {
            let rect = PixelRect {
                min: [x - PICK_REACH, y - PICK_REACH],
                size: [(2 * PICK_REACH + 1) as u32; 2],
            };
            self.asked = Some((rect, purpose));
            rect
        });
        let bodies: Vec<u32> = self.bodies.keys().copied().collect();
        let (highlights, selected_faces) = split(self.selected.as_ref());
        let (hovered, hovered_faces) = split(self.hovered.as_ref());
        let mut groups = Vec::new();
        // The selection's tint first, so a face both selected and hovered shows selected.
        if !selected_faces.is_empty() {
            groups.push(Tinted {
                faces: &selected_faces,
                tint: Tint {
                    colour: theme::VIEWPORT_SELECTION_TINT,
                    amount: theme::VIEWPORT_SELECTION_TINT_AMOUNT,
                },
            });
        }
        if !hovered_faces.is_empty() {
            groups.push(Tinted {
                faces: &hovered_faces,
                tint: Tint {
                    colour: theme::VIEWPORT_HOVER_TINT,
                    amount: theme::VIEWPORT_HOVER_TINT_AMOUNT,
                },
            });
        }
        let lines: Vec<Lines<'_>> = self
            .lines
            .iter()
            .map(|(strips, colour)| Lines {
                strips,
                colour: *colour,
                width: theme::VIEWPORT_SKETCH_WIDTH,
            })
            .collect();
        self.serial += 1;
        let frame = Frame {
            serial: self.serial,
            camera: &camera,
            size_px: size,
            pixels_per_point,
            bodies: &bodies,
            highlights: &highlights,
            hovered: &hovered,
            outlines: Outlines {
                selected: theme::VIEWPORT_SELECTION_EDGE,
                hovered: theme::VIEWPORT_HOVER_EDGE,
            },
            tinted: &groups,
            picking,
            edges: true,
            vertices: None,
            background: None,
            lines: &lines,
            planes: &[],
            dim: 1.0,
        };
        match gpu.draw(&frame) {
            Ok(more) => {
                again |= more || self.asked.is_some() || gpu.busy();
                if self
                    .problem
                    .as_deref()
                    .is_some_and(|p| p.starts_with("The viewport can't draw"))
                {
                    self.problem = None;
                }
            }
            Err(Fault::Lost(why)) => {
                // Kept by the device; said by `fault`.
                tracing::warn!(%why, "the viewport stopped: its device was lost");
            }
            Err(fault) => self.problem = Some(fault.to_string()),
        }
        again
    }

    /// The device taken once it has started: whether to paint again.
    fn started(&mut self) -> bool {
        let Device::Starting(receive) = &self.device else {
            return false;
        };
        match receive.try_recv() {
            Ok(Ok(started)) => {
                let mut gpu = Gpu::from(started);
                if let Err(e) = gpu_look(&mut gpu) {
                    self.device = Device::Failed(e);
                    return true;
                }
                self.device = Device::Ready(Box::new(gpu));
                true
            }
            Ok(Err(fault)) => {
                self.device = Device::Failed(fault);
                true
            }
            Err(mpsc::TryRecvError::Empty) => false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.device =
                    Device::Failed(Fault::NoDevice("its start ended without a word".to_owned()));
                true
            }
        }
    }

    /// The mesh and sketch reads asked and taken.
    fn read<P: Clients + 'static>(
        &mut self,
        sessions: &Arc<Sessions<P>>,
        session: &SessionId,
        sketch_ids: &[FeatureId],
    ) {
        if self.stale && self.reading.is_none() && self.size[0] > 0 && self.size[1] > 0 {
            self.stale = false;
            self.reading = Some(sessions.meshes(
                session,
                ModelChoice::Current,
                Meshes {
                    view: Some(self.view),
                    camera: None,
                    width: read_size(self.size)[0],
                    height: read_size(self.size)[1],
                    features: None,
                    held: Vec::new(),
                },
            ));
            self.sketches = sketch_ids
                .iter()
                .map(|id| {
                    (
                        id.clone(),
                        sessions.sketch(session, ModelChoice::Current, id.clone()),
                    )
                })
                .collect();
            self.lines.clear();
        }
        if let Some(running) = self.reading.take() {
            match running.try_take() {
                Ok(response) => match response.result {
                    Ok(read) => self.took(read),
                    Err(problems) => {
                        self.problem = problems.errors().first().map(|e| e.message().to_owned());
                    }
                },
                Err(running) => self.reading = Some(running),
            }
        }
        let mut still = Vec::new();
        for (id, running) in std::mem::take(&mut self.sketches) {
            match running.try_take() {
                Ok(response) => {
                    if let Ok(read) = response.result
                        && let Some(lines) = sketch_lines(&read)
                    {
                        self.lines.push(lines);
                    }
                }
                Err(running) => still.push((id, running)),
            }
        }
        self.sketches = still;
    }

    /// A mesh read taken: its camera, Home's, and the pane's unless it has been moved; and
    /// each body's mesh to upload and its names.
    fn took(&mut self, read: MeshesRead) {
        let camera = read.camera.camera();
        if !self.navigated || self.camera.is_none() {
            self.camera = Some(camera.clone());
        }
        self.home = Some(camera);
        let mut bodies = BTreeMap::new();
        for meshed in read.bodies {
            let Some(body) = meshed.body else {
                continue;
            };
            if let Some(mesh) = &meshed.mesh {
                self.waiting.push((body, Arc::clone(mesh)));
            }
            let names = |elements: &[silico_core::command::meshes::MeshElement]| {
                elements.iter().map(|e| e.name.to_string()).collect()
            };
            bodies.insert(
                body,
                Body {
                    faces: names(&meshed.faces),
                    edges: names(&meshed.edges),
                    vertices: names(&meshed.vertices),
                },
            );
        }
        if let Device::Ready(gpu) = &mut self.device {
            for gone in self.bodies.keys().filter(|b| !bodies.contains_key(b)) {
                gpu.forget(*gone);
            }
        }
        self.bodies = bodies;
        self.problem = None;
        // A selection or hover of a body no longer drawn goes; a hover of one that is is
        // picked again, the body perhaps changed under it.
        if let Some(selected) = &self.selected
            && !self.bodies.contains_key(&selected.body)
        {
            self.selected = None;
        }
        self.hovered = None;
        self.hover_moved = self.hover_at.is_some();
    }

    /// A picking answered: what it found (an edge within the reach before the face under
    /// the pointer), or nothing, selected if a click asked for it and hovered if the pointer
    /// did. Whether to paint again (a stale answer asks again).
    fn picked(&mut self, picking: &Picking) -> bool {
        let Some((rect, purpose)) = self.asked else {
            return false;
        };
        if rect != picking.rect {
            return false;
        }
        self.asked = None;
        if picking.stale {
            match purpose {
                Purpose::Click => {
                    let [x, y] = picking.rect.min;
                    self.click = Some([x + PICK_REACH, y + PICK_REACH]);
                }
                Purpose::Hover => self.hover_moved = self.hover_at.is_some(),
            }
            return true;
        }
        let hit = picking.edge.or(picking.hit);
        let found = hit.and_then(|pick| {
            let body = self.bodies.get(&pick.body)?;
            let (list, n) = match pick.hit {
                Element::Face(n) => (&body.faces, n),
                Element::Edge(n) => (&body.edges, n),
                Element::Vertex(n) => (&body.vertices, n),
            };
            let name = list.get(usize::try_from(n).ok()?.checked_sub(1)?)?.clone();
            Some(Selected {
                body: pick.body,
                element: pick.hit,
                name,
            })
        });
        match purpose {
            Purpose::Click => {
                if let Some(found) = &found {
                    tracing::info!(name = %found.name, "selected");
                }
                self.selected = found;
            }
            // A hover answered after the pointer left the pane is let go.
            Purpose::Hover if self.hover_at.is_none() => self.hovered = None,
            Purpose::Hover => self.hovered = found,
        }
        true
    }
}

/// What `element` is drawn as: an edge or a vertex outlined, a face tinted.
fn split(element: Option<&Selected>) -> (Elements, Elements) {
    match element {
        Some(Selected {
            body,
            element: element @ Element::Face(_),
            ..
        }) => (Vec::new(), vec![(*body, *element)]),
        Some(Selected { body, element, .. }) => (vec![(*body, *element)], Vec::new()),
        None => (Vec::new(), Vec::new()),
    }
}

/// The renderer's look, the egui app's (`renderer::look`).
fn gpu_look(gpu: &mut Gpu) -> Result<(), Fault> {
    gpu.set_look(Look {
        body: theme::VIEWPORT_BODY,
        edge: theme::VIEWPORT_EDGE,
        edge_width: theme::VIEWPORT_EDGE_WIDTH,
        outline_reach: (theme::VIEWPORT_SELECTION_EDGE_WIDTH - theme::VIEWPORT_EDGE_WIDTH) / 2.0,
    })
}

/// A sketch's lines and circles as strips in 3D, in its state's colour, or none if its
/// plane isn't placed or it draws nothing. Arcs are left out: the spike shows the lines its
/// pads and pockets are made of (the port takes the egui app's `sketch::lines`, chords and
/// dashes and all).
fn sketch_lines(read: &SketchRead) -> Option<(Strips, [u8; 4])> {
    let plane = *read.plane.as_ref().ok()?;
    let points: BTreeMap<_, _> = read
        .members
        .points
        .iter()
        .map(|p| (&p.id, [p.x.mm(), p.y.mm()]))
        .collect();
    let mut strips = Vec::new();
    for line in read.members.lines.iter().filter(|l| !l.construction) {
        let (Some(a), Some(b)) = (points.get(&line.from), points.get(&line.to)) else {
            continue;
        };
        strips.push(vec![plane.place(*a), plane.place(*b)]);
    }
    for circle in read.members.circles.iter().filter(|c| !c.construction) {
        let Some(&[cx, cy]) = points.get(&circle.center) else {
            continue;
        };
        let r = circle.radius.mm();
        let steps = 72;
        strips.push(
            (0..=steps)
                .map(|k| {
                    let t = 2.0 * std::f64::consts::PI * f64::from(k) / f64::from(steps);
                    plane.place([cx + r * libm::cos(t), cy + r * libm::sin(t)])
                })
                .collect(),
        );
    }
    if strips.is_empty() {
        return None;
    }
    let [r, g, b] = theme::sketch_state_colour(read.states.state);
    Strips::new(strips).ok().map(|s| (s, [r, g, b, 255]))
}

/// The size a `meshes` read asks for: the frame's, scaled by one factor so its longer side
/// is at most [`MAX_RENDER_SIDE`], the most a read takes, so the view's fit (the width over
/// the height) fits the shape shown; each side at least 1. The egui app's `read_size`.
pub fn read_size(size_px: [u32; 2]) -> [u32; 2] {
    let longer = size_px[0].max(size_px[1]);
    if longer <= MAX_RENDER_SIDE {
        return size_px.map(|side| side.max(1));
    }
    let scale = f64::from(MAX_RENDER_SIDE) / f64::from(longer);
    // At most MAX_RENDER_SIDE, so the cast keeps every value.
    size_px.map(|side| ((f64::from(side) * scale).round() as u32).clamp(1, MAX_RENDER_SIDE))
}

/// The frame's pixel of a point in the pane, `at` its offset from the pane's top-left in
/// points, at `scale` pixels a point.
pub fn pixel_of(at: [f32; 2], scale: f32) -> [i32; 2] {
    at.map(|c| {
        let p = libm::floorf(c * scale);
        if p.is_finite() {
            p.clamp(-1e6, 1e6) as i32
        } else {
            0
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_is_never_larger_than_a_read_takes_and_keeps_the_frames_shape() {
        assert_eq!(read_size([3840, 2000]), [3840, 2000]);
        assert_eq!(read_size([4096, 4096]), [4096, 4096]);
        // 5120 × 2880 (a 5K screen) by 4096 / 5120 = 0.8: 4096 × 2304.
        assert_eq!(read_size([5120, 2880]), [4096, 2304]);
        assert_eq!(read_size([2880, 5120]), [2304, 4096]);
        // A side scaled under 1 is 1.
        assert_eq!(read_size([16_384, 2]), [4096, 1]);
        assert_eq!(read_size([0, 0]), [1, 1]);
    }

    #[test]
    fn a_point_lands_on_the_pixel_it_is_in() {
        assert_eq!(pixel_of([10.4, 3.9], 1.0), [10, 3]);
        assert_eq!(pixel_of([10.4, 3.9], 2.0), [20, 7]);
        assert_eq!(pixel_of([-0.5, f32::NAN], 2.0), [-1, 0]);
    }
}
