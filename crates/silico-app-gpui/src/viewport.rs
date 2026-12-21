//! The viewport pane (docs/design/gpui-port.md, section 3): the model's display meshes, read
//! through the command API (`meshes`), drawn by [`crate::gpu`] on the viewport's own device,
//! straight into the window's view on macOS; a click or a hover picked from the frame's ID
//! buffer on that device and resolved at once to the element's name, from the mesh read that
//! drew it. The shown sketches' lines (`sketch`) are drawn among the bodies in their state's
//! colour. The camera is the pane's own once it's moved ([`Viewport::navigate`]).
//!
//! A frame is drawn only when something it shows has changed (the camera, the size, the
//! bodies, a selection or hover, the lines) or a picking is to be asked, and another is asked
//! for only while there's GPU work to finish: an idle pane draws nothing.
//!
//! Every command runs off the UI thread ([`Running`]), polled at each paint; the device is
//! started off it too. Nothing here waits.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use silico_core::command::meshes::{MeshElement, Meshes, MeshesRead};
use silico_core::command::sketch::SketchRead;
use silico_core::command::{ModelChoice, Running, SessionId, Sessions};
use silico_core::document::FeatureId;
use silico_core::kernel::Clients;
use silico_core::views::NamedView;
use silico_protocol::{Camera, MAX_RENDER_SIDE, Mesh};
use silico_render::render::{Lines, Look, Strips};

use crate::gpu::{
    self, Adapter, Drawn, Element, Fault, Frame, Gpu, Outlines, Picking, PixelRect, Tint, Tinted,
};
use crate::theme;

/// How far from the pointer a click takes an edge, in pixels, each way: the picking
/// rectangle's half side.
pub const PICK_REACH: i32 = 3;

/// How many paints a picking waits for its answer, which comes a frame or two after it's
/// asked: past this it's let go (a renderer that answers none), so the frames asked for
/// while one waits stop. The egui app's `PICK_FRAMES`.
pub const PICK_FRAMES: u32 = 8;

/// The first delay before a mesh read that was refused is asked again; each refusal after
/// it doubles it, up to [`RETRY_MOST`]. The egui app's.
pub const RETRY_FIRST: Duration = Duration::from_millis(250);

/// The longest delay before a refused mesh read is asked again.
pub const RETRY_MOST: Duration = Duration::from_secs(8);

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

impl Body {
    /// The names of `element`'s kind, and its number in them.
    fn names(&self, element: Element) -> (&[String], u32) {
        match element {
            Element::Face(n) => (&self.faces, n),
            Element::Edge(n) => (&self.edges, n),
            Element::Vertex(n) => (&self.vertices, n),
        }
    }

    /// The name of `element`, if the body has it.
    fn name(&self, element: Element) -> Option<&String> {
        let (names, n) = self.names(element);
        names.get(usize::try_from(n).ok()?.checked_sub(1)?)
    }

    /// The element of `kind`'s kind named `name`, if the body has one.
    fn find(&self, kind: Element, name: &str) -> Option<Element> {
        let (names, _) = self.names(kind);
        let n = u32::try_from(names.iter().position(|x| x == name)? + 1).ok()?;
        Some(match kind {
            Element::Face(_) => Element::Face(n),
            Element::Edge(_) => Element::Edge(n),
            Element::Vertex(_) => Element::Vertex(n),
        })
    }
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

/// A picking a frame asked for, awaiting its answer.
#[derive(Debug, Clone, Copy)]
struct Asked {
    /// The serial of the frame that asked: only its answer is taken.
    frame: u64,
    rect: PixelRect,
    purpose: Purpose,
    /// Paints since it was asked with nothing on the GPU: each a chance the answer had to
    /// come back, however slow the GPU.
    paints: u32,
}

/// A shown sketch's lines, as [`Viewport::sketch_lines`] gives them.
#[derive(Debug, Clone, PartialEq)]
pub struct ShownLines {
    /// Each strip's points, in the document's space.
    pub strips: Vec<Vec<[f64; 3]>>,
    /// The colour they're drawn in.
    pub colour: [u8; 4],
}

/// A shown sketch's lines: their points, kept to be read back, and the strips drawn.
struct SketchLines {
    points: Vec<Vec<[f64; 3]>>,
    strips: Strips,
    colour: [u8; 4],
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
    /// Whether the model changed since the last mesh read was asked.
    stale: bool,
    /// When a refused mesh read is asked again, and the delay after the next refusal.
    retry_at: Option<Instant>,
    retry_delay: Duration,
    /// Whether the shown sketches are to be read again (the timeline listed them anew).
    sketches_stale: bool,
    camera: Option<Camera>,
    /// The camera the last read gave for the pane's named view: Home's.
    home: Option<Camera>,
    /// Whether the camera has been moved from the read's since Home.
    navigated: bool,
    bodies: BTreeMap<u32, Body>,
    /// Each body's newest mesh read but not yet uploaded (the device still starting).
    waiting: BTreeMap<u32, Arc<Mesh>>,
    sketches: Vec<(FeatureId, Running<SketchRead>)>,
    lines: BTreeMap<FeatureId, SketchLines>,
    /// The pixel last clicked, whose picking is asked for at the next frame drawn.
    click: Option<[i32; 2]>,
    /// The pixel the pointer rests on, if it's over the pane, and whether it has moved
    /// (or the view under it) since its picking was last asked.
    hover_at: Option<[i32; 2]>,
    hover_moved: bool,
    asked: Option<Asked>,
    serial: u64,
    selected: Option<Selected>,
    hovered: Option<Selected>,
    /// Why the last mesh read gave no bodies, if it didn't.
    read_problem: Option<String>,
    /// Why the last frame couldn't be drawn, if it couldn't.
    draw_fault: Option<Fault>,
    /// The frame's size in pixels, and the pane's pixels per point, last painted.
    size: [u32; 2],
    pixels_per_point: f32,
    /// Whether something the frame shows has changed since it was last drawn.
    dirty: bool,
    /// How many mesh reads have been taken.
    reads: u64,
    /// How many frames have been drawn ([`Viewport::frames`]).
    drawn: u64,
    /// For the tests: every picking's answer thrown away ([`Viewport::drop_answers`]).
    dropping_answers: bool,
}

impl Viewport {
    /// A viewport of `view`, its device started on `adapter` off this thread, telling `wake`
    /// once it has (or has failed), and again if the device is ever lost.
    pub fn new(
        view: NamedView,
        adapter: Adapter,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Viewport {
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(wake);
        let (send, receive) = mpsc::channel();
        let started = std::thread::Builder::new()
            .name("silico-viewport-gpu".to_owned())
            .spawn(move || {
                let _ = send.send(Gpu::start(adapter, Arc::clone(&wake)));
                wake();
            });
        let device = match started {
            Ok(_) => Device::Starting(receive),
            Err(e) => Device::Failed(Fault::NoDevice(format!(
                "the thread to start it couldn't be made: {e}"
            ))),
        };
        Viewport::with_device(view, device)
    }

    /// A viewport of `view` on `device`, as it stands.
    fn with_device(view: NamedView, device: Device) -> Viewport {
        Viewport {
            view,
            device,
            reading: None,
            stale: true,
            retry_at: None,
            retry_delay: RETRY_FIRST,
            sketches_stale: false,
            camera: None,
            home: None,
            navigated: false,
            bodies: BTreeMap::new(),
            waiting: BTreeMap::new(),
            sketches: Vec::new(),
            lines: BTreeMap::new(),
            click: None,
            hover_at: None,
            hover_moved: false,
            asked: None,
            serial: 0,
            selected: None,
            hovered: None,
            read_problem: None,
            draw_fault: None,
            size: [0, 0],
            pixels_per_point: 0.0,
            dirty: true,
            reads: 0,
            drawn: 0,
            dropping_answers: false,
        }
    }

    /// The model changed: its meshes read again at the next paint.
    pub fn model_changed(&mut self) {
        self.stale = true;
        self.retry_at = None;
    }

    /// The timeline listed the features anew: the shown sketches read again at the next
    /// paint, from its listing.
    pub fn sketches_changed(&mut self) {
        self.sketches_stale = true;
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
        if self.selected.take().is_some() {
            self.dirty = true;
        }
    }

    /// Why the viewport can't draw, if it can't: its device's fault, the last frame's, or
    /// the read's.
    pub fn fault(&self) -> Option<String> {
        match &self.device {
            Device::Failed(fault) => Some(fault.to_string()),
            Device::Ready(gpu) => gpu.lost().map(|why| Fault::Lost(why).to_string()),
            Device::Starting(_) => None,
        }
        .or_else(|| self.draw_fault.as_ref().map(Fault::to_string))
        .or_else(|| self.read_problem.clone())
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
        self.dirty = true;
        // What's under the pointer has moved under it.
        self.hover_moved = self.hover_at.is_some();
        true
    }

    /// The pane's named view again, as the last read gave it (the ViewCube's Home).
    pub fn home(&mut self) {
        if let Some(home) = &self.home {
            self.camera = Some(home.clone());
            self.navigated = false;
            self.dirty = true;
            self.hover_moved = self.hover_at.is_some();
        }
    }

    /// How many bodies it holds.
    pub fn bodies(&self) -> usize {
        self.bodies.len()
    }

    /// The shown sketches' lines, by sketch, in ID order.
    pub fn sketch_lines(&self) -> Vec<(FeatureId, ShownLines)> {
        self.lines
            .iter()
            .map(|(id, lines)| {
                (
                    id.clone(),
                    ShownLines {
                        strips: lines.points.clone(),
                        colour: lines.colour,
                    },
                )
            })
            .collect()
    }

    /// The device: for the tests that lose it, and the key that does (`Shell::lose_device`).
    pub fn gpu(&self) -> Option<&Gpu> {
        match &self.device {
            Device::Ready(gpu) => Some(gpu),
            _ => None,
        }
    }

    /// The frame's size in pixels last painted.
    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    /// Whether a picking awaits its answer, and how many paints it has waited.
    pub fn picking(&self) -> Option<u32> {
        self.asked.map(|asked| asked.paints)
    }

    /// The name the last mesh read gives `element` of `body`, if it has one.
    pub fn name_of(&self, body: u32, element: Element) -> Option<&str> {
        self.bodies.get(&body)?.name(element).map(String::as_str)
    }

    /// For the tests: while `held`, the device's GPU reads as busy ([`Gpu::hold_frames`]):
    /// every frame deferred, its picking not asked, and an awaited picking not let go.
    /// Whether it took: only a ready device has frames to hold.
    #[doc(hidden)]
    #[must_use]
    pub fn hold_frames(&mut self, held: bool) -> bool {
        match &mut self.device {
            Device::Ready(gpu) => {
                gpu.hold_frames(held);
                true
            }
            _ => false,
        }
    }

    /// For the tests: while `dropping`, each picking's answer is thrown away, as if it never
    /// came back.
    #[doc(hidden)]
    pub fn drop_answers(&mut self, dropping: bool) {
        self.dropping_answers = dropping;
    }

    /// How many frames have been drawn: prepared and submitted, shown or not.
    pub fn frames(&self) -> u64 {
        self.drawn
    }

    /// How many mesh reads have been taken: one more each time the model is read again.
    pub fn reads(&self) -> u64 {
        self.reads
    }

    /// When a refused mesh read is to be asked again, if one is.
    pub fn retry_at(&self) -> Option<Instant> {
        self.retry_at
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
            if pixel.is_none() && self.hovered.take().is_some() {
                self.dirty = true;
            }
        }
    }

    /// The window's view made the device's output, once the device is ready and while it
    /// isn't already: `make` gives a surface on the device's instance. A view that can't be
    /// made is the pane's fault.
    pub fn show_with(
        &mut self,
        make: impl FnOnce(&wgpu::Instance) -> Result<wgpu::Surface<'static>, String>,
    ) {
        let Device::Ready(gpu) = &mut self.device else {
            return;
        };
        if gpu.showing() {
            return;
        }
        let Some(instance) = gpu.instance() else {
            return;
        };
        match make(instance) {
            Ok(surface) => {
                gpu.show(surface);
                self.dirty = true;
            }
            Err(why) => self.device = Device::Failed(Fault::Surface(why)),
        }
    }

    /// Whether the pane draws into the window's view: its device ready, not lost, and
    /// drawing there.
    pub fn showing(&self) -> bool {
        matches!(&self.device, Device::Ready(gpu) if gpu.lost().is_none() && gpu.showing())
    }

    /// A paint of the pane at `size` pixels: the device's start taken, the reads moved on,
    /// and a frame drawn if anything it shows has changed or a picking is to be asked.
    /// Whether to paint again soon: for the GPU's work alone (a picking awaited, faces still
    /// being made, a change to draw once the frame before it is done), since a command's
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
        if size != self.size || pixels_per_point != self.pixels_per_point {
            self.size = size;
            self.pixels_per_point = pixels_per_point;
            self.dirty = true;
        }
        let gone = match &self.device {
            Device::Failed(_) => true,
            Device::Ready(gpu) => gpu.lost().is_some(),
            Device::Starting(_) => false,
        };
        // A failed or lost device is asked nothing more, and nothing is read for it: the
        // pane says so (`fault`), and the rest of the window goes on.
        if gone {
            return false;
        }
        if let Some(session) = session {
            self.read(sessions, session, sketch_ids);
        }
        let Device::Ready(gpu) = &mut self.device else {
            return again;
        };
        gpu.poll();
        for (body, mesh) in std::mem::take(&mut self.waiting) {
            match gpu.upload(body, &mesh) {
                Ok(()) => self.dirty = true,
                Err(e) => self.draw_fault = Some(e),
            }
        }
        let Some(camera) = self.camera.clone() else {
            return again;
        };
        let busy = gpu.in_flight();
        if let Some(picking) = gpu.take_picking()
            && !self.dropping_answers
        {
            self.picked(&picking);
        }
        if let Some(asked) = &mut self.asked
            && !busy
        {
            asked.paints += 1;
            if asked.paints > PICK_FRAMES {
                tracing::debug!(?asked, "a picking went unanswered and was let go");
                self.asked = None;
            }
        }
        let Device::Ready(gpu) = &mut self.device else {
            return again;
        };
        // A click's picking first; the hover's only once none is awaited, and only where
        // the pointer has moved (or the view under it). Taken only once a frame has asked
        // for it.
        let asking = match self.click {
            Some(pixel) => Some((pixel, Purpose::Click)),
            None if self.asked.is_none() && self.hover_moved => {
                self.hover_at.map(|pixel| (pixel, Purpose::Hover))
            }
            None => None,
        };
        // A frame is drawn while a picking is awaited too: re_renderer maps a frame's
        // readback only as the next frame begins, so an answer comes back only once a frame
        // after the one that asked is drawn.
        if !self.dirty && asking.is_none() && self.asked.is_none() && !gpu.uploading() {
            return again;
        }
        let picking = asking.map(|([x, y], _)| PixelRect {
            min: [x - PICK_REACH, y - PICK_REACH],
            size: [(2 * PICK_REACH + 1) as u32; 2],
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
            .values()
            .map(|lines| Lines {
                strips: &lines.strips,
                colour: lines.colour,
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
        let drawn = gpu.draw(&frame);
        let uploading = gpu.uploading();
        match drawn {
            Ok(Drawn::Deferred) => again = true,
            Ok(Drawn::Unshown) => {
                self.frame_drawn(picking, asking);
                self.draw_fault = None;
                again = true;
            }
            Ok(Drawn::Shown) => {
                self.frame_drawn(picking, asking);
                self.draw_fault = None;
                self.dirty = false;
            }
            Err(Fault::Lost(why)) => {
                // Kept by the device; said by `fault`.
                tracing::warn!(%why, "the viewport stopped: its device was lost");
                return false;
            }
            Err(fault) => {
                // Said over the pane, and not drawn again until something changes; nothing
                // was prepared, so nothing is uploading for it.
                tracing::warn!(%fault, "the viewport's frame wasn't drawn");
                self.draw_fault = Some(fault);
                self.dirty = false;
                return again || self.asked.is_some();
            }
        }
        again || self.asked.is_some() || uploading
    }

    /// A frame drawn (the newest serial's), which asked for `picking` for `asking`'s
    /// purpose if it asked: counted, and its asking taken and awaited.
    fn frame_drawn(&mut self, picking: Option<PixelRect>, asking: Option<([i32; 2], Purpose)>) {
        self.drawn += 1;
        let (Some(rect), Some((_, purpose))) = (picking, asking) else {
            return;
        };
        match purpose {
            Purpose::Click => self.click = None,
            Purpose::Hover => self.hover_moved = false,
        }
        self.asked = Some(Asked {
            frame: self.serial,
            rect,
            purpose,
            paints: 0,
        });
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
                self.dirty = true;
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

    /// The mesh and sketch reads asked and taken: a refused mesh read asked again after a
    /// delay that doubles.
    fn read<P: Clients + 'static>(
        &mut self,
        sessions: &Arc<Sessions<P>>,
        session: &SessionId,
        sketch_ids: &[FeatureId],
    ) {
        if self.retry_at.is_some_and(|at| Instant::now() >= at) {
            self.retry_at = None;
            self.stale = true;
        }
        if self.stale && self.reading.is_none() && self.size[0] > 0 && self.size[1] > 0 {
            self.stale = false;
            let [width, height] = read_size(self.size);
            self.reading = Some(sessions.meshes(
                session,
                ModelChoice::Current,
                Meshes {
                    view: Some(self.view),
                    camera: None,
                    width,
                    height,
                    features: None,
                    held: Vec::new(),
                },
            ));
        }
        if self.sketches_stale {
            self.sketches_stale = false;
            self.sketches = sketch_ids
                .iter()
                .map(|id| {
                    (
                        id.clone(),
                        sessions.sketch(session, ModelChoice::Current, id.clone()),
                    )
                })
                .collect();
            // A sketch no longer listed is no longer drawn.
            let before = self.lines.len();
            self.lines.retain(|id, _| sketch_ids.contains(id));
            self.dirty |= self.lines.len() != before;
        }
        if let Some(running) = self.reading.take() {
            match running.try_take() {
                Ok(response) => match response.result {
                    Ok(read) => {
                        self.retry_delay = RETRY_FIRST;
                        self.took(read);
                    }
                    Err(problems) => {
                        self.read_problem = Some(problems.errors().first().map_or_else(
                            || "The model's meshes couldn't be read.".to_owned(),
                            |e| e.message().to_owned(),
                        ));
                        self.retry_at = Some(Instant::now() + self.retry_delay);
                        self.retry_delay = (self.retry_delay * 2).min(RETRY_MOST);
                    }
                },
                Err(running) => self.reading = Some(running),
            }
        }
        let mut still = Vec::new();
        for (id, running) in std::mem::take(&mut self.sketches) {
            match running.try_take() {
                Ok(response) => {
                    let lines = response.result.ok().and_then(|read| sketch_lines(&read));
                    match lines {
                        Some(lines) => {
                            self.lines.insert(id, lines);
                        }
                        None => {
                            self.lines.remove(&id);
                        }
                    }
                    self.dirty = true;
                }
                Err(running) => still.push((id, running)),
            }
        }
        self.sketches = still;
    }

    /// A mesh read taken: its camera, Home's, and the pane's unless it has been moved; each
    /// body's mesh to upload and its names; and the selection found again by its name.
    fn took(&mut self, read: MeshesRead) {
        self.reads += 1;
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
                self.waiting.insert(body, Arc::clone(mesh));
            }
            let names =
                |elements: &[MeshElement]| elements.iter().map(|e| e.name.to_string()).collect();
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
        self.waiting.retain(|body, _| bodies.contains_key(body));
        self.bodies = bodies;
        self.read_problem = None;
        // The selection by its name, never its number, which the new meshes may give
        // another element: found again in the new read, or dropped if it's gone.
        self.selected = self.selected.take().and_then(|selected| {
            self.bodies.iter().find_map(|(&body, b)| {
                b.find(selected.element, &selected.name)
                    .map(|element| Selected {
                        body,
                        element,
                        name: selected.name.clone(),
                    })
            })
        });
        // A hover is picked again, the bodies perhaps changed under it.
        self.hovered = None;
        self.hover_moved = self.hover_at.is_some();
        self.dirty = true;
    }

    /// A picking answered: what it found (an edge within the reach before the face under
    /// the pointer), or nothing, selected if a click asked for it and hovered if the pointer
    /// did. A stale answer (a body replaced since) asks again.
    fn picked(&mut self, picking: &Picking) {
        let Some(asked) = self.asked else {
            return;
        };
        if asked.frame != picking.frame || asked.rect != picking.rect {
            return;
        }
        self.asked = None;
        if picking.stale {
            match asked.purpose {
                Purpose::Click => {
                    let [x, y] = picking.rect.min;
                    self.click = Some([x + PICK_REACH, y + PICK_REACH]);
                }
                Purpose::Hover => self.hover_moved = self.hover_at.is_some(),
            }
            return;
        }
        let hit = picking.edge.or(picking.hit);
        let found = hit.and_then(|pick| {
            let name = self.bodies.get(&pick.body)?.name(pick.hit)?.clone();
            Some(Selected {
                body: pick.body,
                element: pick.hit,
                name,
            })
        });
        let was = match asked.purpose {
            Purpose::Click => {
                if let Some(found) = &found {
                    tracing::info!(name = %found.name, "selected");
                }
                std::mem::replace(&mut self.selected, found)
            }
            // A hover answered after the pointer left the pane is let go.
            Purpose::Hover if self.hover_at.is_none() => self.hovered.take(),
            Purpose::Hover => std::mem::replace(&mut self.hovered, found),
        };
        let now = match asked.purpose {
            Purpose::Click => &self.selected,
            Purpose::Hover => &self.hovered,
        };
        if was != *now {
            self.dirty = true;
        }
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
fn sketch_lines(read: &SketchRead) -> Option<SketchLines> {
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
    Strips::new(strips.clone()).ok().map(|drawn| SketchLines {
        points: strips,
        strips: drawn,
        colour: [r, g, b, 255],
    })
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
    use std::sync::atomic::{AtomicBool, Ordering};

    use crate::gpu::Pick;
    use silico_core::cache::Cache;
    use silico_core::fake::{FakeKernel, FakeSketches};
    use silico_core::kernel::Op;
    use silico_core::sketch::SketchSolver;
    use silico_core::{Error, ErrorCode};

    /// A block, the M2.1 example's.
    const BLOCK: &str = r#"{
  "silico": 1,
  "units": {"length": "mm", "resolution": "1nm"},
  "naming": 11,
  "features": [
    {"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10}
  ]
}
"#;

    /// A viewport on a device that never starts, holding one body of one face, one edge,
    /// and one vertex, its click's picking asked by frame `frame` at `rect`; and the start's
    /// sender, held so the device stays starting.
    fn awaiting(
        frame: u64,
        rect: PixelRect,
    ) -> (mpsc::Sender<Result<gpu::Started, Fault>>, Viewport) {
        let (starting, never) = mpsc::channel();
        let mut viewport = Viewport::with_device(NamedView::Top, Device::Starting(never));
        viewport.bodies.insert(
            1,
            Body {
                faces: vec!["F".to_owned()],
                edges: vec!["E".to_owned()],
                vertices: vec!["V".to_owned()],
            },
        );
        viewport.asked = Some(Asked {
            frame,
            rect,
            purpose: Purpose::Click,
            paints: 0,
        });
        (starting, viewport)
    }

    /// Frame `frame`'s answer at `rect`: `hit` of body 1.
    fn answer(frame: u64, rect: PixelRect, hit: Element) -> Picking {
        Picking {
            frame,
            rect,
            hit: Some(Pick {
                body: 1,
                hit,
                pixel: [3, 3],
                point: None,
            }),
            edge: None,
            stale: false,
        }
    }

    #[test]
    fn a_picking_is_taken_only_from_the_frame_that_asked_for_it() {
        let rect = PixelRect {
            min: [0, 0],
            size: [7, 7],
        };
        let (_starting, mut viewport) = awaiting(5, rect);
        // An earlier frame's answer at the same rectangle (a hover's, say): not this click's.
        viewport.picked(&answer(4, rect, Element::Face(1)));
        assert_eq!(viewport.selected, None);
        assert!(viewport.asked.is_some());
        // A later frame's at the same rectangle: not this click's either.
        viewport.picked(&answer(6, rect, Element::Face(1)));
        assert_eq!(viewport.selected, None);
        assert!(viewport.asked.is_some());
        // Another rectangle's, of the same frame: not it either.
        let elsewhere = PixelRect {
            min: [1, 0],
            size: [7, 7],
        };
        viewport.picked(&answer(5, elsewhere, Element::Face(1)));
        assert_eq!(viewport.selected, None);
        assert!(viewport.asked.is_some());
        // Its own: selected by its name.
        viewport.picked(&answer(5, rect, Element::Edge(1)));
        assert_eq!(
            viewport.selected,
            Some(Selected {
                body: 1,
                element: Element::Edge(1),
                name: "E".to_owned(),
            })
        );
        assert!(viewport.asked.is_none());
    }

    #[test]
    fn a_refused_read_is_asked_again_on_a_doubling_backoff_and_at_once_for_a_new_revision() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("block.silico");
        std::fs::write(&path, BLOCK).unwrap();
        let kernel = Arc::new(FakeKernel::new(1).unwrap());
        let refusing = Arc::new(AtomicBool::new(true));
        let refuses = Arc::clone(&refusing);
        kernel.refuse(move |op| {
            (matches!(op, Op::Tessellate { .. }) && refuses.load(Ordering::SeqCst))
                .then(|| Error::new(ErrorCode::WorkerCrashed, "the worker crashed meshing"))
        });
        let secret = dir.path().join("secret");
        let solver = FakeSketches::new();
        let sessions = Arc::new(Sessions::with_stand_ins(
            Arc::clone(&kernel),
            move |cache| Cache::with_secret(cache, &secret),
            move || Ok(Box::new(solver.clone()) as Box<dyn SketchSolver>),
        ));
        let session = sessions.open(&path, false).wait().result.unwrap().session;
        // A device that never starts: the reads go on all the same, and nothing is drawn.
        let (_starting, never) = mpsc::channel();
        let mut viewport = Viewport::with_device(NamedView::Top, Device::Starting(never));
        // Painted till the read in flight is refused, the instants either side of the paint
        // that took the refusal given back.
        let refused = |viewport: &mut Viewport, size: [u32; 2]| {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let before = Instant::now();
                viewport.paint(&sessions, Some(&session), size, &[], 1.0);
                let after = Instant::now();
                if viewport.reading.is_none() && viewport.retry_at.is_some() {
                    return (before, after);
                }
                assert!(Instant::now() < deadline, "the read was never refused");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        for wait in [250, 500, 1000, 2000, 4000, 8000, 8000] {
            let (before, after) = refused(&mut viewport, [200, 100]);
            let at = viewport.retry_at.unwrap();
            let wait = Duration::from_millis(wait);
            assert!(at >= before + wait && at <= after + wait, "{wait:?}");
            let fault = viewport.fault().unwrap();
            assert!(fault.contains("the worker crashed meshing"), "{fault}");
            // Not yet due: painting asks nothing.
            viewport.paint(&sessions, Some(&session), [200, 100], &[], 1.0);
            assert!(viewport.reading.is_none());
            assert_eq!(viewport.retry_at, Some(at));
            // Due (moved to now, not waited for): asked again at the next paint, so the due
            // time is gone, and any there is is the next refusal's.
            let due = Instant::now();
            viewport.retry_at = Some(due);
            viewport.paint(&sessions, Some(&session), [200, 100], &[], 1.0);
            assert!(viewport.retry_at.is_none_or(|next| next > due));
            assert!(viewport.reading.is_some() || viewport.retry_at.is_some());
        }
        // A new revision: asked at once, however long the backoff had to go.
        refused(&mut viewport, [200, 100]);
        viewport.model_changed();
        assert_eq!(viewport.retry_at, None);
        viewport.paint(&sessions, Some(&session), [200, 100], &[], 1.0);
        assert!(viewport.reading.is_some() || viewport.retry_at.is_some());
        // The backoff isn't reset by a refusal: only a read that answers resets it.
        let (before, after) = refused(&mut viewport, [200, 100]);
        let at = viewport.retry_at.unwrap();
        let most = Duration::from_secs(8);
        assert!(at >= before + most && at <= after + most);
        // A read answered resets it: the next refusal waits the first delay again.
        refusing.store(false, Ordering::SeqCst);
        viewport.model_changed();
        let deadline = Instant::now() + Duration::from_secs(10);
        while viewport.reads == 0 {
            viewport.paint(&sessions, Some(&session), [200, 100], &[], 1.0);
            assert!(Instant::now() < deadline, "the read was never answered");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(viewport.fault(), None);
        // (At ten times the size, so the body is meshed finer and the mesh isn't the one the
        // core keeps from the read answered.)
        refusing.store(true, Ordering::SeqCst);
        viewport.model_changed();
        let (before, after) = refused(&mut viewport, [2000, 1000]);
        let at = viewport.retry_at.unwrap();
        let first = Duration::from_millis(250);
        assert!(at >= before + first && at <= after + first);
    }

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
