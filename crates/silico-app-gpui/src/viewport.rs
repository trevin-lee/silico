//! The viewport pane (docs/design/gpui-port.md, section 3): the model's display meshes, read
//! through the command API (`meshes`), drawn by [`crate::gpu`] on the viewport's own device,
//! straight into the window's view on macOS; a click or a hover picked from the frame's ID
//! buffer on that device and resolved at once to the element's name, from the mesh read that
//! drew it. The shown sketches' lines (`sketch`) are drawn among the bodies in their state's
//! colour. The camera is the one both apps share ([`ViewCamera`]): placed by the document's first
//! read, then moved by the person's drags and wheel ([`Viewport::dragged`], [`Viewport::zoom`])
//! and by the views they ask for ([`Viewport::ask`]), which it eases to.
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
use std::sync::{Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use silico_core::command::meshes::{MeshElement, Meshes, MeshesRead};
use silico_core::command::sketch::SketchRead;
use silico_core::command::{ModelChoice, Revision, Running, SessionId, Sessions};
use silico_core::document::FeatureId;
use silico_core::kernel::Clients;
use silico_core::naming::Name;
use silico_core::views::{NamedView, joined};
use silico_protocol::{Camera, MAX_RENDER_SIDE, Mesh, Projection};
use silico_render::render::{Lines, Look, Strips};
use silico_ui::navigate::Navigation;
use silico_ui::sketch::bounds::model_box;
use silico_ui::transition::Motion;
use silico_ui::view_camera::{ViewAsk, ViewCamera, extent, nothing_to_fit};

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

/// The face selected, as the core is asked of it: its body and its name there, in the model of
/// `revision`, which the meshes were read from.
#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    pub revision: Revision,
    pub body: FeatureId,
    pub name: Arc<Name>,
}

/// A body as the last mesh read gave it: the feature it is; its tight box, if it was measured,
/// which a fit takes, and the box it's drawn in (its mesh's own extent, if it wasn't), which a
/// view's least is by; and its elements' names in the mesh's order, which the ID buffer numbers
/// from 1.
struct Body {
    feature: FeatureId,
    bounds: Option<[[f64; 3]; 2]>,
    drawn_box: Option<[[f64; 3]; 2]>,
    faces: Vec<Arc<Name>>,
    edges: Vec<Arc<Name>>,
    vertices: Vec<Arc<Name>>,
}

impl Body {
    /// The names of `element`'s kind, and its number in them.
    fn names(&self, element: Element) -> (&[Arc<Name>], u32) {
        match element {
            Element::Face(n) => (&self.faces, n),
            Element::Edge(n) => (&self.edges, n),
            Element::Vertex(n) => (&self.vertices, n),
        }
    }

    /// The name of `element`, if the body has it.
    fn name(&self, element: Element) -> Option<&Arc<Name>> {
        let (names, n) = self.names(element);
        names.get(usize::try_from(n).ok()?.checked_sub(1)?)
    }

    /// The element of `kind`'s kind named `name`, if the body has one.
    fn find(&self, kind: Element, name: &str) -> Option<Element> {
        let (names, _) = self.names(kind);
        let n = u32::try_from(names.iter().position(|x| x.to_string() == name)? + 1).ok()?;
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

/// A shown sketch's lines: their points, kept to be read back, the strips drawn, and the box a
/// fit takes the sketch by, its read's whole ([`model_box`]).
struct SketchLines {
    points: Vec<Vec<[f64; 3]>>,
    strips: Strips,
    colour: [u8; 4],
    fit: Option<[[f64; 3]; 2]>,
}

/// A document's view while another is shown ([`Viewport::switch`]): its camera, whatever is
/// under way of it.
#[derive(Debug, Clone, PartialEq)]
pub struct KeptView(ViewCamera);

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
    /// The camera of the document shown, placed once its first read has answered.
    looking: ViewCamera,
    /// The camera the empty pane is drawn with till then: the document's shown before.
    before: Option<Camera>,
    /// Whether the read asked next is of the camera, not of the pane's named view: the model has
    /// nothing for a named view to fit.
    by_camera: bool,
    /// The revision of the model the bodies were read from.
    model: Option<Revision>,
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

/// The threads starting viewports' devices, kept so a test can join them before its process
/// ends: one still making a device, or dropping one nobody took, at an exit meets glibc's
/// teardown with lavapipe's threads (`free(): invalid pointer`, gate 50798225585). Only
/// those running: each that has ended is joined as another is added.
static STARTING: Mutex<Vec<JoinHandle<()>>> = Mutex::new(Vec::new());

/// The threads starting viewports' devices, taken to be joined.
#[doc(hidden)]
pub fn take_device_threads() -> Vec<JoinHandle<()>> {
    std::mem::take(&mut *STARTING.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Threads that have ended, joined: the message of each that panicked, in their order.
fn reap(ended: Vec<JoinHandle<()>>) -> Vec<String> {
    ended
        .into_iter()
        .filter_map(|thread| thread.join().err())
        .map(|payload| panic_message(payload.as_ref()).to_owned())
        .collect()
}

/// A panic's message, if it's a string, as `panic!` makes them.
fn panic_message(payload: &(dyn std::any::Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("a panic with no message")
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
            Ok(thread) => {
                let ended = {
                    let mut threads = STARTING.lock().unwrap_or_else(PoisonError::into_inner);
                    let (ended, running): (Vec<_>, Vec<_>) = std::mem::take(&mut *threads)
                        .into_iter()
                        .partition(JoinHandle::is_finished);
                    *threads = running;
                    threads.push(thread);
                    ended
                };
                for panic in reap(ended) {
                    tracing::error!(%panic, "a thread that started a viewport's device panicked");
                }
                Device::Starting(receive)
            }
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
            looking: ViewCamera::default(),
            before: None,
            by_camera: false,
            model: None,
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
        self.by_camera = false;
    }

    /// The reads running cancelled and let go of (a session's close waits for every command
    /// asked before it), and asked again once a paint is given a session.
    pub fn stop(&mut self) {
        if let Some(running) = self.reading.take() {
            running.cancel();
        }
        for (_, running) in self.sketches.drain(..) {
            running.cancel();
            self.sketches_stale = true;
        }
        self.model_changed();
    }

    /// Another document's model shown from the next paint on, from the view `kept` of it when
    /// it was last shown, or as it's first read: nothing of the one shown before is left but,
    /// till that read, the camera the empty pane is drawn with. The view of the one before,
    /// for when it's shown again; none if it was never read.
    pub fn switch(&mut self, kept: Option<KeptView>) -> Option<KeptView> {
        self.stop();
        self.before = self.camera().cloned();
        let shown = kept.map_or_else(ViewCamera::default, |kept| kept.0);
        let before = std::mem::replace(&mut self.looking, shown);
        let before = before.placed().then_some(KeptView(before));
        self.model = None;
        if let Device::Ready(gpu) = &mut self.device {
            for &body in self.bodies.keys() {
                gpu.forget(body);
            }
        }
        self.bodies.clear();
        self.waiting.clear();
        self.lines.clear();
        self.sketches_stale = false;
        self.retry_delay = RETRY_FIRST;
        self.click = None;
        self.asked = None;
        self.selected = None;
        self.hovered = None;
        self.read_problem = None;
        self.dirty = true;
        before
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

    /// The camera the pane draws with: the document's, once its first read has placed it, and
    /// till then the one the empty pane was left with, if any document has been read.
    pub fn camera(&self) -> Option<&Camera> {
        if self.looking.placed() {
            Some(self.looking.camera())
        } else {
            self.before.as_ref()
        }
    }

    /// The camera the ViewCube and the triad are turned by: the one the pane draws with
    /// ([`camera`](Self::camera)), or, before any document has been read, the one a document's
    /// view starts from.
    pub fn seen(&self) -> &Camera {
        self.camera().unwrap_or_else(|| self.looking.camera())
    }

    /// The camera the view label names: the document's ([`ViewCamera::labelled`]), once its
    /// first read has placed it, and till then the one the ViewCube is turned by.
    pub fn labelled(&self) -> &Camera {
        if self.looking.placed() {
            self.looking.labelled()
        } else {
            self.seen()
        }
    }

    /// The cameras what's laid out over the view is by: the one the ViewCube is turned by, and
    /// the one the view label names.
    pub(crate) fn over_the_view(&self) -> [Camera; 2] {
        [self.seen().clone(), self.labelled().clone()]
    }

    /// Whether the document's view is perspective; before its first read, whether the one drawn
    /// is, which the view label names.
    pub fn perspective(&self) -> bool {
        if self.looking.placed() {
            self.looking.perspective()
        } else {
            matches!(self.seen().projection, Projection::Perspective { .. })
        }
    }

    /// The document's view made perspective, or orthographic, at once
    /// ([`ViewCamera::project`]): not before its first read, which places it.
    pub fn project(&mut self, perspective: bool) {
        if self.looking.placed() {
            let drawn = self.drawn_boxes();
            self.looking.project(perspective, &drawn);
            self.view_moved();
        }
    }

    /// The view moved by a drag of `by` points, rightward and down, in a pane `height` points
    /// high, as `navigation` takes it ([`ViewCamera::dragged`]), at once, ending any transition
    /// under way where it had reached; or, where it would make no view of the frame's size
    /// ([`Camera::check`]), staying as it was. Whether it moved.
    pub fn dragged(&mut self, navigation: Navigation, by: [f64; 2], height: f64) -> bool {
        let [columns, rows] = self.size.map(|side| side.max(1));
        self.controlled(|looking, drawn| {
            let mut moved = looking.clone();
            let taken = moved.dragged(navigation, by, height, drawn)
                && moved.camera().check(columns, rows).is_ok();
            if taken {
                *looking = moved;
            }
            taken
        })
    }

    /// Zooms by `scroll` points toward `cursor`, from the pane's centre, in a pane `height`
    /// points high, stopping at the least view the bodies allow ([`ViewCamera::zoom`]). Whether
    /// the view moved.
    pub fn zoom(&mut self, scroll: f64, cursor: [f64; 2], height: f64) -> bool {
        self.controlled(|looking, drawn| looking.zoom(scroll, cursor, height, drawn))
    }

    /// The view moved as `control` moves it, given the boxes drawn. Whether it moved: never before
    /// the document's first read, which places it.
    fn controlled(
        &mut self,
        control: impl FnOnce(&mut ViewCamera, &[[[f64; 3]; 2]]) -> bool,
    ) -> bool {
        let drawn = self.drawn_boxes();
        let moved = self.looking.placed() && control(&mut self.looking, &drawn);
        if moved {
            self.view_moved();
        }
        moved
    }

    /// `ask`ed of the view: given at the next [`turn`](Self::turn) once the document's first
    /// read has placed it, in place of any asked before it that hasn't been.
    pub fn ask(&mut self, ask: ViewAsk) {
        self.looking.ask(ask);
    }

    /// The pane's named view, which a document's first read is of: Home's.
    pub fn view(&self) -> NamedView {
        self.view
    }

    /// A press on the pane at `now`: a transition still moving ends where it was last drawn,
    /// what was pressed on ([`ViewCamera::advance`]).
    pub fn pressed(&mut self, now: f64) {
        self.advance(now, true);
    }

    /// The view brought up to a paint of the pane at `size` pixels, before it's drawn: a
    /// transition under way moved on to `motion`'s now, the view raised to the least the pane's
    /// rows allow, and a view asked for given, moved to as `motion` says. Nothing before the
    /// document's first read, or in a pane with no pixels, which there's no view to fit to.
    pub fn turn(&mut self, size: [u32; 2], motion: Motion) {
        if !self.looking.placed() || size.contains(&0) {
            return;
        }
        self.advance(motion.now, false);
        let was = self.looking.camera().clone();
        let (fitted, drawn) = (self.fit_box(), self.drawn_boxes());
        self.looking.give_asked(fitted, &drawn, size, motion);
        if *self.looking.camera() != was {
            self.view_moved();
        }
    }

    /// Whether the view has somewhere to go at the next paint: a transition under way, or a view
    /// asked for since the last [`turn`](Self::turn) that can now be given.
    pub fn turning(&self) -> bool {
        self.looking.placed() && (self.looking.transition().is_some() || self.looking.asked())
    }

    /// The transition under way moved on to `now` ([`ViewCamera::advance`]).
    fn advance(&mut self, now: f64, pressed: bool) {
        if self.looking.transition().is_some() {
            let was = self.looking.camera().clone();
            let drawn = self.drawn_boxes();
            self.looking.advance(now, pressed, &drawn);
            if *self.looking.camera() != was {
                self.view_moved();
            }
        }
    }

    /// The view moved: drawn again, and what's under the pointer picked again, having moved
    /// under it.
    fn view_moved(&mut self) {
        self.dirty = true;
        self.hover_moved = self.hover_at.is_some();
    }

    /// The box a fit takes, Home, a named view, and Look At with it: the bodies' boxes and the
    /// shown sketches', as Fusion's Fit takes every object shown (the egui app's `fit_bounds`).
    fn fit_box(&self) -> Option<[[f64; 3]; 2]> {
        joined(
            self.bodies
                .values()
                .filter_map(|body| body.bounds)
                .chain(self.lines.values().filter_map(|lines| lines.fit)),
        )
    }

    /// The boxes of what the frame draws, which the renderer takes a view's least by: each
    /// body's, and each shown sketch's lines'.
    fn drawn_boxes(&self) -> Vec<[[f64; 3]; 2]> {
        let lines = self.lines.values().filter_map(|lines| {
            let (low, high) = lines.strips.bounds()?;
            Some([low, high])
        });
        self.bodies
            .values()
            .filter_map(|body| body.drawn_box)
            .chain(lines)
            .collect()
    }

    /// The view raised to the least that what's drawn now allows, if it's under it.
    fn clamp(&mut self) {
        let drawn = self.drawn_boxes();
        self.looking.clamp(&drawn);
    }

    /// The face selected, if one is.
    pub fn selected_face(&self) -> Option<Face> {
        let selected = self.selected.as_ref()?;
        if !matches!(selected.element, Element::Face(_)) {
            return None;
        }
        let body = self.bodies.get(&selected.body)?;
        Some(Face {
            revision: self.model?,
            body: body.feature.clone(),
            name: Arc::clone(body.name(selected.element)?),
        })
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

    /// The device, to change: for the tests' hooks ([`Gpu::set_upload_budget`],
    /// [`Gpu::surface_outdated`]).
    #[doc(hidden)]
    pub fn gpu_mut(&mut self) -> Option<&mut Gpu> {
        match &mut self.device {
            Device::Ready(gpu) => Some(gpu),
            _ => None,
        }
    }

    /// The window's view's surface said outdated, as its next drawable would say it when
    /// the window's screen changes: configured again at the next frame, which is drawn. For
    /// the tests, which can't make the system say it ([`Gpu::surface_outdated`]).
    #[doc(hidden)]
    pub fn surface_outdated(&mut self) {
        if let Device::Ready(gpu) = &mut self.device {
            gpu.surface_outdated();
            self.dirty = true;
        }
    }

    /// The next frame shown read back, for the tests that read the window's pixels
    /// ([`Gpu::capture_next_frame`], [`Gpu::captured`]): a frame drawn for it.
    #[doc(hidden)]
    pub fn capture_next_frame(&mut self) {
        if let Device::Ready(gpu) = &mut self.device {
            gpu.capture_next_frame();
            self.dirty = true;
        }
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
    pub fn name_of(&self, body: u32, element: Element) -> Option<String> {
        Some(self.bodies.get(&body)?.name(element)?.to_string())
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
        match gpu.show(make) {
            Ok(()) => self.dirty = true,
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
        let again = self.started();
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
        let camera = self.camera().cloned();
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
        let Some(camera) = camera else {
            return again;
        };
        let busy = gpu.in_flight();
        if let Some(picking) = gpu.take_picking()
            && !self.dropping_answers
        {
            self.picked(&picking);
        }
        self.waited(busy);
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
        let picking = asking.map(|(pixel, _)| pick_rect(pixel));
        let bodies: Vec<u32> = self.bodies.keys().copied().collect();
        let (highlights, selected_faces) = split(self.selected.as_ref());
        let (hovered, hovered_faces) = split(self.hovered.as_ref());
        let groups = tints(&selected_faces, &hovered_faces);
        let lines: Vec<Lines<'_>> = self
            .lines
            .values()
            .map(|lines| Lines {
                strips: &lines.strips,
                colour: lines.colour,
                width: theme::VIEWPORT_SKETCH_WIDTH,
            })
            .collect();
        let frame = Frame {
            serial: next_serial(&mut self.serial),
            camera: &camera,
            size_px: size,
            pixels_per_point,
            bodies: &bodies,
            highlights: &highlights,
            hovered: &hovered,
            outlines: Outlines {
                selected: theme::rgb_of(theme::VIEWPORT_SELECTION_EDGE),
                hovered: theme::rgb_of(theme::VIEWPORT_HOVER_EDGE),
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
        self.after_draw(drawn, picking, asking, again, uploading)
    }

    /// What a frame given to the device became (`drawn`), the frame having asked for
    /// `picking` for `asking`'s purpose, if it asked: whether to paint again, given
    /// `again` (for the device's start) and `uploading` (faces left to make). A frame
    /// deferred (the GPU still busy) keeps its click or hover to ask at the next; one drawn,
    /// shown or not, takes it and awaits its picking; one that failed is said by `fault`.
    fn after_draw(
        &mut self,
        drawn: Result<Drawn, Fault>,
        picking: Option<PixelRect>,
        asking: Option<([i32; 2], Purpose)>,
        again: bool,
        uploading: bool,
    ) -> bool {
        match drawn {
            Ok(Drawn::Deferred) => true,
            Ok(Drawn::Unshown) => {
                self.frame_drawn(picking, asking);
                self.draw_fault = None;
                true
            }
            Ok(Drawn::Shown) => {
                self.frame_drawn(picking, asking);
                self.draw_fault = None;
                self.dirty = false;
                again || self.asked.is_some() || uploading
            }
            Err(Fault::Lost(why)) => {
                // Kept by the device; said by `fault`.
                tracing::warn!(%why, "the viewport stopped: its device was lost");
                false
            }
            Err(fault) => self.faulted(fault, again),
        }
    }

    /// A paint with nothing on the GPU: an awaited picking's wait counted, and past
    /// [`PICK_FRAMES`] it's let go. A paint while the GPU is busy counts nothing, since the
    /// answer can't have come back however long it takes.
    fn waited(&mut self, busy: bool) {
        if let Some(asked) = &mut self.asked
            && !busy
        {
            asked.paints += 1;
            if asked.paints > PICK_FRAMES {
                tracing::debug!(?asked, "a picking went unanswered and was let go");
                self.asked = None;
            }
        }
    }

    /// A frame that couldn't be drawn: said over the pane, and not drawn again until
    /// something changes (nothing was prepared, so nothing is uploading for it). Whether to
    /// paint again: for the device's start, or a picking still awaited.
    fn faulted(&mut self, fault: Fault, again: bool) -> bool {
        tracing::warn!(%fault, "the viewport's frame wasn't drawn");
        self.draw_fault = Some(fault);
        self.dirty = false;
        again || self.asked.is_some()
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
        if self.stale && self.reading.is_none() && !self.size.contains(&0) {
            self.read_meshes(sessions, session);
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
            if keep_listed(&mut self.lines, sketch_ids) {
                self.dirty = true;
            }
        }
        if let Some(running) = self.reading.take() {
            match running.try_take() {
                Ok(response) => match response.result {
                    Ok(read) => {
                        self.retry_delay = RETRY_FIRST;
                        self.took(read, response.model.map(|model| model.revision));
                    }
                    // A named view fits the bodies by their boxes: with none to fit (no body,
                    // or one that couldn't be measured), the view stays as it is, and the
                    // model is read for it. Never said: the view was the app's own ask. A
                    // document that has no model has been refused, whatever its errors name
                    // (a key of its own called `view`, say), and that is said.
                    Err(problems)
                        if !self.by_camera
                            && response.model.is_some()
                            && nothing_to_fit(&problems) =>
                    {
                        self.by_camera = true;
                        self.looking.place(None);
                        self.view_moved();
                        self.read_meshes(sessions, session);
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
                            self.clamp();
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

    /// The model's meshes asked for, at the pane's size: for its named view, or, where the model
    /// has nothing for one to fit, for the camera.
    ///
    /// SEAM: these and the shown sketches' are read of the published model before the first edits
    /// are ported (the port's step 4): of the current one, they wait for its rebuild.
    fn read_meshes<P: Clients + 'static>(
        &mut self,
        sessions: &Arc<Sessions<P>>,
        session: &SessionId,
    ) {
        self.stale = false;
        let [width, height] = read_size(self.size);
        self.reading = Some(sessions.meshes(
            session,
            ModelChoice::Current,
            Meshes {
                view: (!self.by_camera).then_some(self.view),
                camera: self.by_camera.then(|| self.looking.camera().clone()),
                width,
                height,
                features: None,
                held: Vec::new(),
            },
        ));
    }

    /// A mesh read of the model at revision `model` taken: each body's mesh to upload and its
    /// names; the view placed, if it's the document's first ([`first_view`](Self::first_view));
    /// and the selection found again by its name.
    fn took(&mut self, read: MeshesRead, model: Option<Revision>) {
        self.reads += 1;
        self.model = model;
        let first = !self.looking.placed();
        self.looking.place(Some(read.camera.camera()));
        let mut bodies = BTreeMap::new();
        for meshed in read.bodies {
            let Some(body) = meshed.body else {
                continue;
            };
            if let Some(mesh) = &meshed.mesh {
                self.waiting.insert(body, Arc::clone(mesh));
            }
            let names =
                |elements: &[MeshElement]| elements.iter().map(|e| Arc::clone(&e.name)).collect();
            bodies.insert(
                body,
                Body {
                    bounds: meshed.bounds,
                    drawn_box: meshed
                        .bounds
                        .or_else(|| meshed.mesh.as_deref().and_then(extent)),
                    feature: meshed.feature,
                    faces: names(&meshed.faces),
                    edges: names(&meshed.edges),
                    vertices: names(&meshed.vertices),
                },
            );
        }
        if let Device::Ready(gpu) = &mut self.device {
            for gone in gone_bodies(&self.bodies, &bodies) {
                gpu.forget(gone);
            }
        }
        self.waiting.retain(|body, _| bodies.contains_key(body));
        self.bodies = bodies;
        if first {
            self.first_view();
        }
        self.clamp();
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

    /// The document's first view: the pane's named view of the bodies just read, fitted to the
    /// pane as it is. The read's own camera is of the pane as it was when it was asked (a window
    /// resized since, or its side panes laid out at their kept widths, would show it cut off or
    /// small), and to the nanometre; it's left only in a pane with no pixels to fit to. The
    /// shown sketches, whose reads may or may not have come by now, aren't in it.
    fn first_view(&mut self) {
        if self.size.contains(&0) {
            return;
        }
        let fitted = joined(self.bodies.values().filter_map(|body| body.bounds));
        let drawn = self.drawn_boxes();
        let named = ViewAsk::Named(self.view);
        self.looking
            .give(named, fitted, &drawn, self.size, Motion::JUMP);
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
                Purpose::Click => self.click = Some(pick_centre(picking.rect)),
                Purpose::Hover => self.hover_moved = self.hover_at.is_some(),
            }
            return;
        }
        let hit = picking.edge.or(picking.hit);
        let found = hit.and_then(|pick| {
            let name = self.bodies.get(&pick.body)?.name(pick.hit)?.to_string();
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

/// The next frame's serial after `serial`, each frame's one more than the last's.
fn next_serial(serial: &mut u64) -> u64 {
    *serial += 1;
    *serial
}

/// The picking rectangle of a click or the pointer at `pixel`: [`PICK_REACH`] each way.
fn pick_rect([x, y]: [i32; 2]) -> PixelRect {
    PixelRect {
        min: [x - PICK_REACH, y - PICK_REACH],
        size: [PICK_REACH.unsigned_abs() * 2 + 1; 2],
    }
}

/// The pixel a picking rectangle was asked about: its centre ([`pick_rect`]'s inverse).
fn pick_centre(rect: PixelRect) -> [i32; 2] {
    let [x, y] = rect.min;
    [x + PICK_REACH, y + PICK_REACH]
}

/// The faces a frame tints: the selection's first, so a face both selected and hovered
/// shows selected, then the hover's; neither if it has no faces.
fn tints<'a>(selected: &'a [(u32, Element)], hovered: &'a [(u32, Element)]) -> Vec<Tinted<'a>> {
    let selection = Tint {
        colour: theme::rgb_of(theme::VIEWPORT_SELECTION_TINT),
        amount: theme::VIEWPORT_SELECTION_TINT_AMOUNT,
    };
    let hover = Tint {
        colour: theme::rgb_of(theme::VIEWPORT_HOVER_TINT),
        amount: theme::VIEWPORT_HOVER_TINT_AMOUNT,
    };
    [(selected, selection), (hovered, hover)]
        .into_iter()
        .filter(|(faces, _)| !faces.is_empty())
        .map(|(faces, tint)| Tinted { faces, tint })
        .collect()
}

/// The bodies a read had that the next has not, in order: each forgotten by the device.
fn gone_bodies<V, W>(before: &BTreeMap<u32, V>, after: &BTreeMap<u32, W>) -> Vec<u32> {
    before
        .keys()
        .filter(|body| !after.contains_key(body))
        .copied()
        .collect()
}

/// The shown sketches kept to those `listed`: whether any was dropped.
fn keep_listed<V>(lines: &mut BTreeMap<FeatureId, V>, listed: &[FeatureId]) -> bool {
    let before = lines.len();
    lines.retain(|id, _| listed.contains(id));
    lines.len() != before
}

/// The renderer's look, the egui app's (`renderer::look`): an outline reaching out from its
/// edge's stroke to the selection's width, half the difference each side.
fn look() -> Look {
    Look {
        body: theme::rgb_of(theme::VIEWPORT_BODY),
        edge: theme::rgb_of(theme::VIEWPORT_EDGE),
        edge_width: theme::VIEWPORT_EDGE_WIDTH,
        outline_reach: (theme::VIEWPORT_SELECTION_EDGE_WIDTH - theme::VIEWPORT_EDGE_WIDTH) / 2.0,
    }
}

/// The renderer given its look ([`look`]).
fn gpu_look(gpu: &mut Gpu) -> Result<(), Fault> {
    gpu.set_look(look())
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
    Strips::new(strips.clone()).ok().map(|drawn| SketchLines {
        points: strips,
        strips: drawn,
        colour: theme::sketch_state_colour(read.states.state),
        fit: model_box(read),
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
    use crate::testing::{BLOCK, edit, opened, sessions, sessions_on};
    use silico_core::fake::FakeKernel;
    use silico_core::kernel::Op;
    use silico_core::naming::{Maker, PrimitiveKind};
    use silico_protocol::{Reply, ShapeSummary};

    const FACE: &str = "k7f2qx3m.box.Face1";
    const EDGE: &str = "k7f2qx3m.box.Edge1";
    const VERTEX: &str = "k7f2qx3m.box.Vertex1";

    /// The names `texts` write, of a box's elements.
    fn names(texts: &[&str]) -> Vec<Arc<Name>> {
        let makers = |_: &FeatureId| Some(Maker::Itself(PrimitiveKind::Box));
        texts
            .iter()
            .map(|text| Arc::new(Name::parse(text, &makers).unwrap()))
            .collect()
    }

    /// The block's body, 40 × 20 × 10 mm, of one face, one edge, and one vertex.
    fn block() -> Body {
        let whole = Some([[0.0; 3], [40.0, 20.0, 10.0]]);
        Body {
            feature: FeatureId::new("k7f2qx3m").unwrap(),
            bounds: whole,
            drawn_box: whole,
            faces: names(&[FACE]),
            edges: names(&[EDGE]),
            vertices: names(&[VERTEX]),
        }
    }

    /// A viewport on a device that never starts, holding one body of one face, one edge,
    /// and one vertex, its click's picking asked by frame `frame` at `rect`; and the start's
    /// sender, held so the device stays starting.
    fn awaiting(
        frame: u64,
        rect: PixelRect,
    ) -> (mpsc::Sender<Result<gpu::Started, Fault>>, Viewport) {
        let (starting, never) = mpsc::channel();
        let mut viewport = Viewport::with_device(NamedView::Top, Device::Starting(never));
        viewport.bodies.insert(1, block());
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
                name: EDGE.to_owned(),
            })
        );
        assert!(viewport.asked.is_none());
    }

    /// A viewport on a device that never starts (the reads go on all the same, and nothing
    /// is drawn); and the start's sender, held so it stays starting.
    fn starting() -> (mpsc::Sender<Result<gpu::Started, Fault>>, Viewport) {
        let (starting, never) = mpsc::channel();
        (
            starting,
            Viewport::with_device(NamedView::Top, Device::Starting(never)),
        )
    }

    /// The threads that start viewports' devices: each viewport's kept while it runs, each
    /// taken once, and one that has ended let go as another starts. One test, as the threads
    /// are the process's: on Linux alone, where Metal, the adapter asked for, is never found,
    /// so each thread fails at once and makes no device (lavapipe, which pixi installs on
    /// macOS too, would make real ones).
    #[cfg(target_os = "linux")]
    #[test]
    fn the_threads_that_start_devices_are_kept_while_they_run_and_taken_once() {
        // Two, both held in their wakes, so neither has ended when it's taken.
        let held = Arc::new(std::sync::Barrier::new(3));
        let wake = || {
            let held = Arc::clone(&held);
            move || {
                held.wait();
            }
        };
        assert!(take_device_threads().is_empty());
        let first = Viewport::new(NamedView::Top, Adapter::Metal, wake());
        let second = Viewport::new(NamedView::Top, Adapter::Metal, wake());
        let threads = take_device_threads();
        assert_eq!(threads.len(), 2);
        for thread in &threads {
            assert_eq!(thread.thread().name(), Some("silico-viewport-gpu"));
        }
        // Taken once: a second take, as a second test's close would, finds none.
        assert!(take_device_threads().is_empty());
        held.wait();
        drop((first, second));
        for thread in threads {
            thread.join().unwrap();
        }

        // One that has ended, let go as the next starts, which is kept.
        let (woke, waking) = mpsc::channel();
        let first = Viewport::new(NamedView::Top, Adapter::Metal, move || {
            let _ = woke.send(());
        });
        waking.recv_timeout(Duration::from_secs(60)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(60);
        let ended = || {
            let threads = STARTING.lock().unwrap();
            threads.iter().all(JoinHandle::is_finished)
        };
        while !ended() {
            assert!(
                Instant::now() < deadline,
                "the first device's thread never ended"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        let held = Arc::new(std::sync::Barrier::new(2));
        let holding = Arc::clone(&held);
        let second = Viewport::new(NamedView::Top, Adapter::Metal, move || {
            holding.wait();
        });
        let threads = take_device_threads();
        assert_eq!(threads.len(), 1);
        assert!(!threads[0].is_finished());
        held.wait();
        drop((first, second));
        for thread in threads {
            thread.join().unwrap();
        }
    }

    #[test]
    fn threads_reaped_say_the_panics_of_those_that_panicked() {
        let threads = vec![
            std::thread::spawn(|| {}),
            std::thread::spawn(|| panic!("the device was lost")),
            std::thread::spawn(|| {}),
            std::thread::spawn(|| std::panic::panic_any(7)),
        ];
        assert_eq!(
            reap(threads),
            ["the device was lost", "a panic with no message"]
        );
        assert!(reap(Vec::new()).is_empty());
    }

    #[test]
    fn a_panics_message_is_its_string() {
        let said: Box<dyn std::any::Any + Send> = Box::new("lost");
        assert_eq!(panic_message(said.as_ref()), "lost");
        let said: Box<dyn std::any::Any + Send> = Box::new(String::from("lost twice"));
        assert_eq!(panic_message(said.as_ref()), "lost twice");
        let said: Box<dyn std::any::Any + Send> = Box::new(7);
        assert_eq!(panic_message(said.as_ref()), "a panic with no message");
    }

    #[test]
    fn a_refused_read_is_asked_again_on_a_doubling_backoff_and_at_once_for_a_new_revision() {
        let refusing = Arc::new(AtomicBool::new(true));
        let (_dir, sessions, session) = opened(&refusing);
        let (_starting, mut viewport) = starting();
        // Every paint, with the instants either side of the last kept: a refusal may be taken
        // by any paint that asks, the one that asked included.
        let last = std::cell::Cell::new((Instant::now(), Instant::now()));
        let paint = |viewport: &mut Viewport, size: [u32; 2]| {
            let before = Instant::now();
            viewport.paint(&sessions, Some(&session), size, &[], 1.0);
            last.set((before, Instant::now()));
        };
        // Painted till the read in flight is refused, unless the last paint took the refusal:
        // the instants either side of the paint that took it given back.
        let refused = |viewport: &mut Viewport, size: [u32; 2]| {
            let deadline = Instant::now() + Duration::from_secs(10);
            while viewport.reading.is_some() || viewport.retry_at.is_none() {
                assert!(Instant::now() < deadline, "the read was never refused");
                std::thread::sleep(Duration::from_millis(5));
                paint(viewport, size);
            }
            last.get()
        };
        for wait in [250, 500, 1000, 2000, 4000, 8000, 8000] {
            let (before, after) = refused(&mut viewport, [200, 100]);
            let at = viewport.retry_at().unwrap();
            let wait = Duration::from_millis(wait);
            assert!(at >= before + wait && at <= after + wait, "{wait:?}");
            let fault = viewport.fault().unwrap();
            assert!(fault.contains("the worker crashed meshing"), "{fault}");
            // Not yet due: painting asks nothing.
            paint(&mut viewport, [200, 100]);
            assert!(viewport.reading.is_none());
            assert_eq!(viewport.retry_at, Some(at));
            // Due (moved to now, not waited for): asked again at the next paint, so the due
            // time is gone, and any there is is the next refusal's.
            let due = Instant::now();
            viewport.retry_at = Some(due);
            paint(&mut viewport, [200, 100]);
            assert!(viewport.retry_at.is_none_or(|next| next > due));
            assert!(viewport.reading.is_some() || viewport.retry_at.is_some());
        }
        // A new revision: asked at once, however long the backoff had to go.
        refused(&mut viewport, [200, 100]);
        viewport.model_changed();
        assert_eq!(viewport.retry_at, None);
        paint(&mut viewport, [200, 100]);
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
            paint(&mut viewport, [200, 100]);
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

    #[test]
    fn nothing_is_read_for_a_pane_with_no_pixels() {
        let refusing = Arc::new(AtomicBool::new(false));
        let (_dir, sessions, session) = opened(&refusing);
        let (_starting, mut viewport) = starting();
        for size in [[0, 100], [100, 0], [0, 0]] {
            viewport.paint(&sessions, Some(&session), size, &[], 1.0);
            assert!(viewport.reading.is_none(), "{size:?}");
        }
        viewport.paint(&sessions, Some(&session), [1, 1], &[], 1.0);
        assert!(viewport.reading.is_some() || viewport.reads == 1);
    }

    /// `viewport` painted at `size` pixels till its next mesh read is taken.
    fn read_once<P: Clients + 'static>(
        viewport: &mut Viewport,
        sessions: &Arc<Sessions<P>>,
        session: &SessionId,
        size: [u32; 2],
    ) {
        let reads = viewport.reads;
        let deadline = Instant::now() + Duration::from_secs(10);
        while viewport.reads == reads {
            viewport.paint(sessions, Some(session), size, &[], 1.0);
            assert!(Instant::now() < deadline, "the read was never answered");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// `camera` onto the block's centre from its top, x across, `height` mm high.
    #[track_caller]
    fn top_of_the_block(camera: Option<&Camera>, height: f64) {
        let camera = camera.unwrap();
        // The block's diagonal, √(40² + 20² + 10²), above its centre.
        let eye = [20.0, 10.0, 5.0 + 2100f64.sqrt()];
        for (a, b) in [(camera.target, [20.0, 10.0, 5.0]), (camera.eye, eye)] {
            assert!((0..3).all(|k| (a[k] - b[k]).abs() < 1e-9), "{camera:?}");
        }
        assert_eq!(camera.up, [0.0, 1.0, 0.0]);
        let Projection::Orthographic { view_height } = camera.projection else {
            panic!("{camera:?} isn't orthographic")
        };
        assert!((view_height - height).abs() < 1e-9, "{view_height}");
    }

    /// How high `camera`'s view is, in mm.
    fn height(camera: &Camera) -> f64 {
        let Projection::Orthographic { view_height } = camera.projection else {
            panic!("{camera:?} isn't orthographic")
        };
        view_height
    }

    /// The least height of a view in a pane `rows` pixels high of what reaches `reach` mm from
    /// its target: the renderer's, rows · reach / 2¹⁹, and a hundredth more.
    fn least(rows: f64, reach: f64) -> f64 {
        rows * reach / 524_288.0 * 1.01
    }

    /// `viewport` given a shown sketch, s0000001: a line between `ends`, fitted by `fit`.
    fn shown(viewport: &mut Viewport, ends: [[f64; 3]; 2], fit: Option<[[f64; 3]; 2]>) {
        let strip = ends.to_vec();
        viewport.lines.insert(
            FeatureId::new("s0000001").unwrap(),
            SketchLines {
                strips: Strips::new(vec![strip.clone()]).unwrap(),
                points: vec![strip],
                colour: [0; 4],
                fit,
            },
        );
    }

    fn orbited(viewport: &mut Viewport) -> bool {
        viewport.dragged(Navigation::Orbit, [30.0, 10.0], 100.0)
    }

    #[test]
    fn a_documents_first_read_places_its_view_and_no_read_after_it_moves_it() {
        let refusing = Arc::new(AtomicBool::new(false));
        let (_dir, sessions, session) = opened(&refusing);
        let (_starting, mut viewport) = starting();
        assert_eq!(viewport.bodies(), 0);
        assert_eq!(viewport.camera(), None);
        // Nothing to turn, to zoom, or to press on yet.
        assert!(!orbited(&mut viewport));
        assert!(!viewport.zoom(100.0, [0.0, 0.0], 100.0));
        viewport.pressed(0.0);
        assert_eq!(viewport.camera(), None);
        read_once(&mut viewport, &sessions, &session, [200, 100]);
        assert_eq!(viewport.bodies(), 1);
        // The top of the block, 40 by 20, in a pane twice as wide as high: 1.1 · 20.
        top_of_the_block(viewport.camera(), 22.0);
        // Read again for a pane of another shape, twice as high as wide: the view stays, though
        // the read's own is 1.1 · 80 mm high, as Home is there.
        viewport.model_changed();
        read_once(&mut viewport, &sessions, &session, [100, 200]);
        top_of_the_block(viewport.camera(), 22.0);
        viewport.ask(ViewAsk::Named(NamedView::Top));
        assert!(viewport.turning());
        viewport.turn([100, 200], Motion::JUMP);
        assert!(!viewport.turning());
        top_of_the_block(viewport.camera(), 88.0);
        // Moved, it stays where it was moved to.
        assert!(orbited(&mut viewport));
        let moved = viewport.camera().cloned();
        viewport.model_changed();
        read_once(&mut viewport, &sessions, &session, [200, 100]);
        assert_eq!(viewport.camera().cloned(), moved);
    }

    #[test]
    fn a_documents_first_view_fits_the_pane_as_it_is_when_its_read_answers() {
        let refusing = Arc::new(AtomicBool::new(false));
        let (_dir, sessions, session) = opened(&refusing);
        // Asked in a pane twice as wide as high, where the top of the block, 40 by 20, is 1.1 ·
        // 20 mm high, and answered in one twice as high as wide: 40 across is 80 up, 1.1 · 80.
        let (_starting, mut viewport) = starting();
        viewport.size = [200, 100];
        viewport.read_meshes(&sessions, &session);
        read_once(&mut viewport, &sessions, &session, [100, 200]);
        top_of_the_block(viewport.camera(), 88.0);
        // Answered in one with no pixels: the core's camera for the size it was asked at, its
        // eye √(40² + 20² + 10²) = 45.82575694... above the block's centre, to the nanometre.
        let (_starting, mut viewport) = starting();
        viewport.size = [200, 100];
        viewport.read_meshes(&sessions, &session);
        read_once(&mut viewport, &sessions, &session, [0, 100]);
        let camera = viewport.camera().unwrap();
        assert_eq!(camera.eye, [20.0, 10.0, 50.825757]);
        assert_eq!(
            camera.projection,
            Projection::Orthographic { view_height: 22.0 }
        );
    }

    #[test]
    fn a_documents_first_view_is_one_the_renderer_draws_with_a_sketch_far_off() {
        let (_dir, sessions, session) = opened(&Arc::new(AtomicBool::new(false)));
        let (_starting, mut viewport) = starting();
        // A line from the block's centre to 20,000 mm off: fitted to the block alone the view
        // would be 22 mm high, and 1,000 rows need 38.5.
        let centre = [20.0, 10.0, 5.0];
        shown(&mut viewport, [centre, [20_020.0, 10.0, 5.0]], None);
        read_once(&mut viewport, &sessions, &session, [2000, 1000]);
        top_of_the_block(viewport.camera(), least(1000.0, 20_000.0));
    }

    #[test]
    fn a_sketch_read_before_the_bodies_is_left_out_of_the_first_view_and_taken_by_fit() {
        let (_dir, sessions, session) = opened(&Arc::new(AtomicBool::new(false)));
        let (_starting, mut viewport) = starting();
        let fit = [[0.0, -60.0, 0.0], [0.0; 3]];
        shown(&mut viewport, [[0.0; 3], [0.0, -30.0, 0.0]], Some(fit));
        read_once(&mut viewport, &sessions, &session, [200, 100]);
        top_of_the_block(viewport.camera(), 22.0);
        // With the sketch, 40 by 80 from the top, y from −60 to 20: 1.1 · 80 high, about −20.
        viewport.ask(ViewAsk::Fit);
        viewport.turn([200, 100], Motion::JUMP);
        let camera = viewport.camera().unwrap();
        assert!((camera.target[1] + 20.0).abs() < 1e-9, "{camera:?}");
        assert!((height(camera) - 88.0).abs() < 1e-9, "{camera:?}");
    }

    #[test]
    fn a_zoom_in_stops_at_the_least_the_block_allows_and_a_taller_pane_or_a_longer_block_raises_it()
    {
        let (_dir, sessions, session) = opened(&Arc::new(AtomicBool::new(false)));
        let (_starting, mut viewport) = starting();
        read_once(&mut viewport, &sessions, &session, [200, 100]);
        // Twenty octaves in, where twelve or so reach the least: from its centre the block
        // reaches half its diagonal.
        let half = 2100f64.sqrt() / 2.0;
        assert!(viewport.zoom(4000.0, [0.0, 0.0], 100.0));
        top_of_the_block(viewport.camera(), least(100.0, half));
        // Nor does a drag take it under: moved 100 mm along x, where the block's far corner is
        // (120, 10, 5) from where the view looks, and back, to zoom in to the first least again.
        let moved_by = |viewport: &mut Viewport, mm: f64| {
            let points = mm * 100.0 / height(viewport.camera().unwrap());
            assert!(viewport.dragged(Navigation::Pan, [-points, 0.0], 100.0));
        };
        moved_by(&mut viewport, 100.0);
        let camera = viewport.camera().unwrap();
        assert!((camera.target[0] - 120.0).abs() < 1e-9, "{camera:?}");
        let farther = least(100.0, 14_525f64.sqrt());
        assert!((height(camera) - farther).abs() < 1e-9, "{camera:?}");
        moved_by(&mut viewport, -100.0);
        assert!(viewport.dragged(Navigation::Zoom, [0.0, -4000.0], 100.0));
        top_of_the_block(viewport.camera(), least(100.0, half));
        viewport.turn([200, 400], Motion::JUMP);
        top_of_the_block(viewport.camera(), least(400.0, half));
        // Made 400 long, its far corner is (380, 10, 5) from where the view looks.
        edit(&sessions, &session, 400);
        viewport.model_changed();
        read_once(&mut viewport, &sessions, &session, [200, 400]);
        top_of_the_block(viewport.camera(), least(400.0, 144_525f64.sqrt()));
    }

    #[test]
    fn a_drag_to_a_view_that_makes_no_frame_at_the_panes_size_leaves_it_as_it_was() {
        let (_dir, sessions, session) = opened(&Arc::new(AtomicBool::new(false)));
        let (_starting, mut viewport) = starting();
        read_once(&mut viewport, &sessions, &session, [200, 100]);
        viewport.project(true);
        // Easing to another view as its pane is made 4096 pixels wide and 1 high, where a view 30
        // degrees high can't be drawn to an eighth of a pixel: 1 + tan² 15° · (1 + 4096²) is 1.2
        // million, past the 2²⁰ tan 15° = 281 thousand it may be.
        viewport.ask(ViewAsk::Named(NamedView::Front));
        let easing = Motion {
            now: 0.0,
            seconds: 0.2,
        };
        viewport.turn([200, 100], easing);
        viewport.size = [4096, 1];
        let before = viewport.camera().cloned();
        for navigation in [Navigation::Orbit, Navigation::Pan, Navigation::Zoom] {
            assert!(!viewport.dragged(navigation, [30.0, 10.0], 0.5));
            assert_eq!(viewport.camera().cloned(), before, "{navigation:?}");
            assert!(viewport.turning(), "{navigation:?}");
        }
        viewport.size = [200, 100];
        for navigation in [Navigation::Orbit, Navigation::Pan, Navigation::Zoom] {
            let before = viewport.camera().cloned();
            assert!(viewport.dragged(navigation, [30.0, 10.0], 100.0));
            assert_ne!(viewport.camera().cloned(), before, "{navigation:?}");
            assert!(!viewport.turning(), "{navigation:?}");
        }
    }

    #[test]
    fn a_body_that_wasnt_measured_stops_a_zoom_in_by_its_meshs_extent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("block.silico");
        std::fs::write(&path, BLOCK).unwrap();
        let kernel = Arc::new(FakeKernel::new(1).unwrap());
        kernel.answer_instead(|op| {
            matches!(op, Op::Summarize { .. }).then(|| {
                Reply::Summary(ShapeSummary {
                    volume: 8000.0,
                    area: 2800.0,
                    center: [20.0, 10.0, 5.0],
                    faces: 6,
                    edges: 12,
                    vertices: 8,
                    bounds: None,
                    valid: true,
                })
            })
        });
        let sessions = sessions_on(dir.path(), kernel);
        let session = sessions.open(&path, false).wait().result.unwrap().session;
        let (_starting, mut viewport) = starting();
        read_once(&mut viewport, &sessions, &session, [200, 100]);
        viewport.turn([200, 100], Motion::JUMP);
        // Nothing to fit, so it looks at the origin, which the block's far corner is its
        // diagonal from.
        assert_eq!(viewport.camera().unwrap().target, [0.0; 3]);
        assert!(viewport.zoom(4000.0, [0.0, 0.0], 100.0));
        let high = height(viewport.camera().unwrap());
        assert!((high - least(100.0, 2100f64.sqrt())).abs() < 1e-9, "{high}");
    }

    #[test]
    fn a_shown_sketch_is_fitted_by_its_reads_whole_box_and_its_lines_raise_a_view_too_close() {
        // A line from the origin 1,000 mm along x, and an arc over its far end, from (1010, 0)
        // round by (1000, 10) to (990, 0), which isn't drawn yet.
        let point = |id: &str, x: u32| {
            format!(r#"{{"id": "{id}", "x": {x}, "y": 0, "construction": false}}"#)
        };
        let points = [
            point("pa000001", 0),
            point("pa000002", 1000),
            point("pa000003", 1010),
            point("pa000004", 990),
        ]
        .join(", ");
        let sketch = format!(
            r#",
    {{"id": "s0000001", "type": "sketch", "v": 1, "name": "Far", "plane": "xy", "points": [{points}], "lines": [{{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}}], "circles": [], "arcs": [{{"id": "aa000001", "center": "pa000002", "start": "pa000003", "end": "pa000004", "construction": false}}], "constraints": []}}
  ]"#
        );
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sketched.silico");
        std::fs::write(&path, BLOCK.replace("\n  ]", &sketch)).unwrap();
        let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
        let session = sessions.open(&path, false).wait().result.unwrap().session;
        let (_starting, mut viewport) = starting();
        read_once(&mut viewport, &sessions, &session, [200, 100]);
        assert!(viewport.zoom(4000.0, [0.0, 0.0], 100.0));
        top_of_the_block(viewport.camera(), least(100.0, 2100f64.sqrt() / 2.0));
        let id = FeatureId::new("s0000001").unwrap();
        viewport.sketches_changed();
        let deadline = Instant::now() + Duration::from_secs(10);
        while viewport.lines.is_empty() {
            assert!(Instant::now() < deadline, "the sketch was never read");
            std::thread::sleep(Duration::from_millis(5));
            let listed = std::slice::from_ref(&id);
            viewport.paint(&sessions, Some(&session), [200, 100], listed, 1.0);
        }
        // The line's far end is (980, −10, −5) from where the view looks.
        top_of_the_block(viewport.camera(), least(100.0, 960_525f64.sqrt()));
        let [low, high] = viewport.lines[&id].fit.unwrap();
        for (corner, at) in [(low, [0.0; 3]), (high, [1010.0, 10.0, 0.0])] {
            assert!(
                (0..3).all(|k| (corner[k] - at[k]).abs() < 1e-9),
                "{corner:?} against {at:?}"
            );
        }
    }

    #[test]
    fn a_view_asked_for_before_the_first_read_is_given_once_that_read_has_placed_the_view() {
        let refusing = Arc::new(AtomicBool::new(false));
        let (_dir, sessions, session) = opened(&refusing);
        let (_starting, mut viewport) = starting();
        viewport.ask(ViewAsk::Named(NamedView::Right));
        viewport.turn([200, 100], Motion::JUMP);
        assert_eq!(viewport.camera(), None);
        assert!(!viewport.turning());
        read_once(&mut viewport, &sessions, &session, [200, 100]);
        // The pane's own first, the top; then the right, asked for, once the pane has pixels to
        // fit it to.
        top_of_the_block(viewport.camera(), 22.0);
        assert!(viewport.turning());
        viewport.turn([200, 0], Motion::JUMP);
        assert!(viewport.turning());
        viewport.dirty = false;
        viewport.hover_at = Some([3, 3]);
        viewport.hover_moved = false;
        viewport.turn([200, 100], Motion::JUMP);
        assert!(!viewport.turning());
        let right = viewport.camera().cloned().unwrap();
        assert!((right.eye[0] - (20.0 + 2100f64.sqrt())).abs() < 1e-9);
        // Drawn, and what's under the pointer picked, again.
        assert!(viewport.dirty && viewport.hover_moved);
        // Asked where it is: nothing moves, and nothing is drawn for it.
        viewport.dirty = false;
        viewport.ask(ViewAsk::Named(NamedView::Right));
        viewport.turn([200, 100], Motion::JUMP);
        assert!(!viewport.dirty && !viewport.turning());
    }

    #[test]
    fn a_view_easing_there_is_drawn_again_at_each_paint_that_has_moved_it_and_at_no_other() {
        let refusing = Arc::new(AtomicBool::new(false));
        let (_dir, sessions, session) = opened(&refusing);
        let (_starting, mut viewport) = starting();
        read_once(&mut viewport, &sessions, &session, [200, 100]);
        viewport.hover_at = Some([3, 3]);
        viewport.ask(ViewAsk::Named(NamedView::Right));
        // Begun at 10 s where it was, halfway at 10.1, and there once its 0.2 s are up: at each
        // paint that finds it moved, what's under the pointer is picked again too.
        let paints = [
            (10.0, false),
            (10.1, true),
            (10.1, false),
            (10.3, true),
            (10.3, false),
        ];
        for (at, (now, moved)) in paints.into_iter().enumerate() {
            viewport.dirty = false;
            viewport.hover_moved = false;
            viewport.turn([200, 100], Motion { now, seconds: 0.2 });
            let drawn = (viewport.dirty, viewport.hover_moved);
            assert_eq!(drawn, (moved, moved), "paint {at}, at {now} s");
        }
        assert!(!viewport.turning());
        let right = viewport.camera().cloned().unwrap();
        assert!((right.eye[0] - (20.0 + 2100f64.sqrt())).abs() < 1e-9);
    }

    #[test]
    fn a_part_with_nothing_to_fit_is_read_for_its_camera_and_nothing_is_said() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("empty.silico");
        let start = BLOCK.find("\"features\"").unwrap();
        std::fs::write(&path, format!("{}\"features\": []}}\n", &BLOCK[..start])).unwrap();
        let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
        let session = sessions.open(&path, false).wait().result.unwrap().session;
        let (_starting, mut viewport) = starting();
        read_once(&mut viewport, &sessions, &session, [200, 100]);
        assert_eq!(viewport.bodies(), 0);
        assert_eq!(viewport.fault(), None);
        assert_eq!(viewport.retry_at(), None);
        // The isometric view of a 100 mm cube about the origin, as the egui app's.
        let stand_in = viewport.camera().cloned().unwrap();
        assert_eq!(&stand_in, ViewCamera::default().camera());
        assert_eq!(stand_in.target, [0.0; 3]);
        // Home fits that cube: 1.1 · 100 mm high from the top, in a pane wider than high.
        viewport.ask(ViewAsk::Named(NamedView::Top));
        viewport.turn([200, 100], Motion::JUMP);
        let home = viewport.camera().cloned().unwrap();
        let Projection::Orthographic { view_height } = home.projection else {
            panic!("{home:?} isn't orthographic")
        };
        assert!((view_height - 110.0).abs() < 1e-9 && home.up == [0.0, 1.0, 0.0]);
        // A block made in it is read, and the view stays; Fit fits it.
        edit(&sessions, &session, 40);
        viewport.model_changed();
        read_once(&mut viewport, &sessions, &session, [200, 100]);
        assert_eq!(viewport.bodies(), 1);
        assert_eq!(viewport.camera(), Some(&home));
        viewport.ask(ViewAsk::Fit);
        viewport.turn([200, 100], Motion::JUMP);
        top_of_the_block(viewport.camera(), 22.0);
    }

    #[test]
    fn a_document_refused_for_a_key_called_view_is_fitted_once_its_file_is_mended() {
        // The core names the key it refuses as the refusal's parameter, and `view` is the
        // parameter of a named view with nothing to fit, too. `vieu` is no parameter's.
        for key in ["view", "vieu"] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("block.silico");
            let naming = "\"naming\": 11,";
            let wrong = BLOCK.replace(naming, &format!("{naming}\n  \"{key}\": 1,"));
            assert_ne!(wrong, BLOCK);
            std::fs::write(&path, wrong).unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let session = sessions.open(&path, false).wait().result.unwrap().session;
            let (_starting, mut viewport) = starting();
            let deadline = Instant::now() + Duration::from_secs(10);
            while viewport.fault().is_none() {
                viewport.paint(&sessions, Some(&session), [200, 100], &[], 1.0);
                assert!(Instant::now() < deadline, "{key}: nothing was said");
                std::thread::sleep(Duration::from_millis(5));
            }
            let fault = viewport.fault().unwrap();
            assert!(fault.contains(key), "{fault}");
            assert_eq!(viewport.camera(), None, "{key}");
            std::fs::write(&path, BLOCK).unwrap();
            viewport.model_changed();
            read_once(&mut viewport, &sessions, &session, [200, 100]);
            assert_eq!(viewport.fault(), None);
            // The top of the block, 40 by 20, in a pane twice as wide as high: 1.1 · 20.
            top_of_the_block(viewport.camera(), 22.0);
        }
    }

    #[test]
    fn whats_over_the_view_turns_with_it_and_its_label_waits_for_a_transition_to_end() {
        let refusing = Arc::new(AtomicBool::new(false));
        let (_dir, sessions, session) = opened(&refusing);
        let (_starting, mut viewport) = starting();
        // Before anything's read, where a document's view starts from; and no projection yet.
        let start = ViewCamera::default().camera().clone();
        viewport.project(true);
        assert!(!viewport.perspective());
        assert_eq!((viewport.seen(), viewport.labelled()), (&start, &start));
        read_once(&mut viewport, &sessions, &session, [200, 100]);
        let top = viewport.camera().cloned().unwrap();
        assert_eq!((viewport.seen(), viewport.labelled()), (&top, &top));
        // Halfway to the right, the label is still the top's; there, the right's.
        viewport.ask(ViewAsk::Named(NamedView::Right));
        for now in [10.0, 10.1] {
            viewport.turn([200, 100], Motion { now, seconds: 0.2 });
        }
        assert_ne!(viewport.seen(), &top);
        assert_eq!(viewport.labelled(), &top);
        viewport.turn(
            [200, 100],
            Motion {
                now: 10.3,
                seconds: 0.2,
            },
        );
        let right = viewport.camera().cloned().unwrap();
        assert!((right.eye[0] - (20.0 + 2100f64.sqrt())).abs() < 1e-9);
        assert_eq!((viewport.seen(), viewport.labelled()), (&right, &right));
        // In perspective, back, and in it again, each drawn again.
        for perspective in [true, false, true] {
            viewport.dirty = false;
            viewport.project(perspective);
            assert!(viewport.dirty);
            assert_eq!(viewport.perspective(), perspective);
            let projection = &viewport.seen().projection;
            assert_eq!(
                matches!(projection, Projection::Perspective { .. }),
                perspective
            );
        }
        // Another document shown, not read yet: the empty pane's camera, the last one's, its
        // projection with it, which nothing changes till that read.
        let left = viewport.camera().cloned().unwrap();
        viewport.switch(None);
        viewport.project(false);
        assert_eq!((viewport.seen(), viewport.labelled()), (&left, &left));
        assert!(viewport.perspective());
    }

    #[test]
    fn a_document_shown_again_has_the_view_it_was_left_at_and_nothing_of_the_others() {
        let refusing = Arc::new(AtomicBool::new(false));
        let (_dir, sessions, session) = opened(&refusing);
        let (_starting, mut viewport) = starting();
        // Never read, it has no view to keep.
        assert_eq!(viewport.switch(None), None);
        read_once(&mut viewport, &sessions, &session, [200, 100]);
        let home = viewport.camera().cloned();
        assert!(orbited(&mut viewport));
        let left_at = viewport.camera().cloned();
        viewport.selected = Some(Selected {
            body: 1,
            element: Element::Face(1),
            name: FACE.to_owned(),
        });
        viewport.retry_delay = RETRY_MOST;
        let kept = viewport.switch(None);
        assert!(kept.is_some());
        assert_eq!(viewport.bodies(), 0);
        assert_eq!(viewport.selected(), None);
        assert_eq!(viewport.retry_delay, RETRY_FIRST);
        assert!(viewport.stale && viewport.dirty && viewport.waiting.is_empty());
        // Till the other's first read its empty pane is drawn from where the first was left,
        // which nothing turns; and then its view is the read's.
        assert_eq!(viewport.camera().cloned(), left_at);
        assert!(!orbited(&mut viewport));
        assert!(!viewport.zoom(100.0, [0.0, 0.0], 100.0));
        assert_eq!(viewport.camera().cloned(), left_at);
        read_once(&mut viewport, &sessions, &session, [200, 100]);
        assert_eq!(viewport.camera().cloned(), home);
        // The first again: as it was left, kept through its next read, and Home its own.
        assert!(viewport.switch(kept).is_some());
        assert_eq!(viewport.camera().cloned(), left_at);
        read_once(&mut viewport, &sessions, &session, [200, 100]);
        assert_eq!(viewport.camera().cloned(), left_at);
        viewport.ask(ViewAsk::Named(NamedView::Top));
        viewport.turn([200, 100], Motion::JUMP);
        assert_eq!(viewport.camera().cloned(), home);
    }

    #[test]
    fn a_document_left_mid_transition_is_on_the_view_asked_for_when_its_shown_again() {
        let refusing = Arc::new(AtomicBool::new(false));
        let (_dir, sessions, session) = opened(&refusing);
        let (_starting, mut viewport) = starting();
        read_once(&mut viewport, &sessions, &session, [200, 100]);
        let top = viewport.camera().cloned();
        viewport.ask(ViewAsk::Named(NamedView::Right));
        let at = |now: f64| Motion { now, seconds: 0.2 };
        viewport.turn([200, 100], at(1.0));
        viewport.turn([200, 100], at(1.1));
        assert_ne!(viewport.camera().cloned(), top);
        let kept = viewport.switch(None);
        assert!(!viewport.turning());
        viewport.switch(kept);
        viewport.turn([200, 100], at(9.0));
        assert!(!viewport.turning());
        let right = viewport.camera().unwrap();
        assert!((right.eye[0] - (20.0 + 2100f64.sqrt())).abs() < 1e-9);
        assert_eq!(right.target, [20.0, 10.0, 5.0]);
    }

    #[test]
    fn a_fit_takes_the_shown_sketches_with_the_bodies_and_a_views_least_what_is_drawn() {
        let (_starting, mut viewport) = starting();
        let strip = vec![[0.0, 0.0, 0.0], [0.0, -30.0, 0.0]];
        let id = FeatureId::new("s0000001").unwrap();
        viewport.lines.insert(
            id.clone(),
            SketchLines {
                strips: Strips::new(vec![strip.clone()]).unwrap(),
                points: vec![strip],
                colour: [0; 4],
                fit: Some([[0.0, -60.0, 0.0], [0.0; 3]]),
            },
        );
        assert_eq!(viewport.fit_box(), Some([[0.0, -60.0, 0.0], [0.0; 3]]));
        assert_eq!(viewport.drawn_boxes(), [[[0.0, -30.0, 0.0], [0.0; 3]]]);
        viewport.bodies.insert(1, block());
        assert_eq!(
            viewport.fit_box(),
            Some([[0.0, -60.0, 0.0], [40.0, 20.0, 10.0]])
        );
        // A body that wasn't measured is drawn in its mesh's extent, and fitted by none.
        viewport.lines.remove(&id);
        let unmeasured = Body {
            bounds: None,
            ..block()
        };
        viewport.bodies.insert(1, unmeasured);
        assert_eq!(viewport.fit_box(), None);
        assert_eq!(viewport.drawn_boxes(), [[[0.0; 3], [40.0, 20.0, 10.0]]]);
    }

    #[test]
    fn the_face_selected_is_asked_of_by_its_bodys_feature_its_name_and_its_models_revision() {
        let refusing = Arc::new(AtomicBool::new(false));
        let (_dir, sessions, session) = opened(&refusing);
        let (_starting, mut viewport) = starting();
        read_once(&mut viewport, &sessions, &session, [200, 100]);
        assert_eq!(viewport.selected_face(), None);
        let select = |viewport: &mut Viewport, element: Element| {
            let name = viewport.name_of(1, element).unwrap();
            viewport.selected = Some(Selected {
                body: 1,
                element,
                name,
            });
        };
        select(&mut viewport, Element::Face(2));
        let face = viewport.selected_face().unwrap();
        assert_eq!(face.body.as_str(), "k7f2qx3m");
        assert_eq!(face.name.to_string(), "k7f2qx3m.box.Face2");
        assert_eq!(
            Some(face.revision),
            sessions.status(&session).session.map(|s| s.revision)
        );
        for other in [Element::Edge(1), Element::Vertex(1)] {
            select(&mut viewport, other);
            assert_eq!(viewport.selected_face(), None);
        }
    }

    #[test]
    fn a_hover_answered_after_the_pointer_left_is_let_go() {
        let rect = pick_rect([10, 10]);
        let (_starting, mut viewport) = awaiting(5, rect);
        viewport.asked = viewport.asked.map(|asked| Asked {
            purpose: Purpose::Hover,
            ..asked
        });
        viewport.hover_at = None;
        viewport.picked(&answer(5, rect, Element::Face(1)));
        assert_eq!(viewport.hovered, None);
        // Over the pane still: what it found is hovered.
        viewport.hover_at = Some([10, 10]);
        viewport.asked = Some(Asked {
            frame: 6,
            rect,
            purpose: Purpose::Hover,
            paints: 0,
        });
        viewport.picked(&answer(6, rect, Element::Face(1)));
        assert_eq!(viewport.hovered.map(|h| h.name), Some(FACE.to_owned()));
    }

    #[test]
    fn a_stale_clicks_picking_is_asked_again_at_the_pixel_clicked() {
        let rect = pick_rect([40, 25]);
        let (_starting, mut viewport) = awaiting(2, rect);
        viewport.picked(&Picking {
            stale: true,
            ..answer(2, rect, Element::Face(1))
        });
        assert_eq!(viewport.click, Some([40, 25]));
        assert_eq!(viewport.selected, None);
    }

    #[test]
    fn a_click_while_the_gpu_is_busy_is_kept_till_a_frame_is_drawn_for_it() {
        let (_starting, mut viewport) = starting();
        let pixel = [40, 25];
        viewport.click(pixel);
        let rect = pick_rect(pixel);
        let asking = Some((pixel, Purpose::Click));
        // Deferred: the click kept to ask at the next frame, nothing awaited, nothing drawn,
        // and a frame asked for.
        assert!(viewport.after_draw(Ok(Drawn::Deferred), Some(rect), asking, false, false));
        assert_eq!(viewport.click, Some(pixel));
        assert!(viewport.asked.is_none());
        assert_eq!(viewport.frames(), 0);
        // Drawn but not shown: the click taken and its picking awaited, a frame asked for.
        assert!(viewport.after_draw(Ok(Drawn::Unshown), Some(rect), asking, false, false));
        assert_eq!(viewport.click, None);
        assert_eq!(
            viewport.asked.map(|a| (a.rect, a.purpose)),
            Some((rect, Purpose::Click))
        );
        assert_eq!(viewport.frames(), 1);
        // Shown with nothing awaited, nothing starting, and no faces left: no frame asked
        // for; with faces left to make, one is.
        viewport.asked = None;
        viewport.dirty = true;
        assert!(!viewport.after_draw(Ok(Drawn::Shown), None, None, false, false));
        assert!(!viewport.dirty);
        assert!(viewport.after_draw(Ok(Drawn::Shown), None, None, false, true));
        assert!(viewport.after_draw(Ok(Drawn::Shown), None, None, true, false));
        assert_eq!(viewport.frames(), 4);
    }

    #[test]
    fn a_picking_is_the_square_reaching_three_pixels_each_way_from_its_pixel() {
        let rect = pick_rect([10, 20]);
        assert_eq!(
            rect,
            PixelRect {
                min: [7, 17],
                size: [7, 7],
            }
        );
        assert_eq!(pick_centre(rect), [10, 20]);
        assert_eq!(pick_centre(pick_rect([-2, 5])), [-2, 5]);
    }

    #[test]
    fn an_awaited_picking_is_let_go_after_eight_paints_with_nothing_on_the_gpu() {
        let (_starting, mut viewport) = awaiting(1, pick_rect([0, 0]));
        // While the GPU is busy, however long, nothing is counted.
        for _ in 0..20 {
            viewport.waited(true);
        }
        assert_eq!(viewport.picking(), Some(0));
        for paints in 1..=PICK_FRAMES {
            viewport.waited(false);
            assert_eq!(viewport.picking(), Some(paints));
        }
        viewport.waited(false);
        assert_eq!(viewport.picking(), None);
    }

    #[test]
    fn each_frame_has_a_serial_one_past_the_last() {
        let mut serial = 0;
        assert_eq!(next_serial(&mut serial), 1);
        assert_eq!(next_serial(&mut serial), 2);
        assert_eq!(next_serial(&mut serial), 3);
        assert_eq!(serial, 3);
    }

    #[test]
    fn a_frame_not_drawn_is_said_and_painted_again_only_for_a_start_or_a_picking() {
        let fault = || Fault::Render("refused".to_owned());
        let (_starting, mut viewport) = starting();
        assert!(!viewport.faulted(fault(), false));
        assert!(viewport.faulted(fault(), true));
        assert!(!viewport.dirty);
        assert_eq!(
            viewport.fault().as_deref(),
            Some(fault().to_string().as_str())
        );
        let (_starting, mut viewport) = awaiting(1, pick_rect([0, 0]));
        assert!(viewport.faulted(fault(), false));
    }

    #[test]
    fn the_selections_tint_comes_before_the_hovers_and_neither_without_faces() {
        // The prototype's: a selected face's blue (#2f7bff) at 0.55, a hovered face's white
        // at 0.28.
        const SELECTION_TINT: [u8; 3] = [0x2f, 0x7b, 0xff];
        const HOVER_TINT: [u8; 3] = [0xff, 0xff, 0xff];
        let selected = [(1, Element::Face(2))];
        let hovered = [(1, Element::Face(3))];
        assert!(tints(&[], &[]).is_empty());
        let both = tints(&selected, &hovered);
        assert_eq!(both.len(), 2);
        assert_eq!(both[0].faces, &selected);
        assert_eq!(both[0].tint.colour, SELECTION_TINT);
        assert_eq!(both[0].tint.amount, 0.55);
        assert_eq!(both[1].faces, &hovered);
        assert_eq!(both[1].tint.colour, HOVER_TINT);
        assert_eq!(both[1].tint.amount, 0.28);
        let only_hovered = tints(&[], &hovered);
        assert_eq!(only_hovered.len(), 1);
        assert_eq!(only_hovered[0].tint.colour, HOVER_TINT);
        let only_selected = tints(&selected, &[]);
        assert_eq!(only_selected.len(), 1);
        assert_eq!(only_selected[0].tint.colour, SELECTION_TINT);
    }

    #[test]
    fn a_face_is_tinted_and_an_edge_or_vertex_outlined() {
        let of = |element| Selected {
            body: 4,
            element,
            name: "N".to_owned(),
        };
        assert_eq!(
            split(Some(&of(Element::Face(2)))),
            (vec![], vec![(4, Element::Face(2))])
        );
        assert_eq!(
            split(Some(&of(Element::Edge(2)))),
            (vec![(4, Element::Edge(2))], vec![])
        );
        assert_eq!(
            split(Some(&of(Element::Vertex(1)))),
            (vec![(4, Element::Vertex(1))], vec![])
        );
        assert_eq!(split(None), (vec![], vec![]));
    }

    #[test]
    fn the_bodies_gone_from_a_read_are_those_the_last_had_and_it_has_not() {
        let before: BTreeMap<u32, ()> = [(1, ()), (2, ()), (3, ())].into();
        let after: BTreeMap<u32, ()> = [(2, ()), (4, ())].into();
        assert_eq!(gone_bodies(&before, &after), [1, 3]);
        assert!(gone_bodies(&after, &after).is_empty());
    }

    #[test]
    fn a_sketch_no_longer_listed_is_dropped_and_said() {
        let id = |s: &str| FeatureId::new(s).unwrap();
        let mut lines: BTreeMap<FeatureId, ()> =
            [(id("s0000001"), ()), (id("s0000002"), ())].into();
        assert!(keep_listed(&mut lines, &[id("s0000002")]));
        assert_eq!(lines.keys().cloned().collect::<Vec<_>>(), [id("s0000002")]);
        assert!(!keep_listed(&mut lines, &[id("s0000002"), id("s0000003")]));
    }

    #[test]
    fn the_outline_reaches_from_an_edges_stroke_to_the_selections_width() {
        let look = look();
        // (3.5 − 1.5) / 2: an outline a point each side of a 1.5-point stroke.
        assert_eq!(look.outline_reach, 1.0);
        assert_eq!(look.edge_width, 1.5);
        assert_eq!(look.body, [0xb9, 0xc0, 0xca]);
        assert_eq!(look.edge, [0x10, 0x10, 0x10]);
    }

    #[test]
    fn a_device_still_starting_is_neither_ready_nor_showing() {
        let (_starting, viewport) = starting();
        assert!(!viewport.ready());
        assert!(!viewport.showing());
    }

    #[test]
    fn a_switch_lets_go_of_the_reads_the_click_and_the_hover_under_way() {
        let (_dir, sessions, session) = opened(&Arc::new(AtomicBool::new(false)));
        let (_starting, mut viewport) = awaiting(1, pick_rect([3, 3]));
        viewport.click = Some([3, 3]);
        viewport.hovered = Some(Selected {
            body: 1,
            element: Element::Face(1),
            name: FACE.to_owned(),
        });
        let meshes = |viewport: &mut Viewport| {
            let id = FeatureId::new("s0000001").unwrap();
            // Asked, whatever has answered: put back as it was asked.
            viewport.reading = Some(sessions.meshes(
                &session,
                ModelChoice::Current,
                Meshes {
                    view: Some(NamedView::Top),
                    camera: None,
                    width: 200,
                    height: 100,
                    features: None,
                    held: Vec::new(),
                },
            ));
            let sketch = sessions.sketch(&session, ModelChoice::Current, id.clone());
            viewport.sketches = vec![(id, sketch)];
        };
        meshes(&mut viewport);
        viewport.switch(None);
        assert!(viewport.reading.is_none() && viewport.sketches.is_empty());
        assert!(viewport.click.is_none() && viewport.asked.is_none());
        assert!(viewport.hovered().is_none() && !viewport.sketches_stale);
        assert_eq!(viewport.bodies(), 0);
        // Stopped alone, its reads are let go of and are to be asked again, and it keeps what
        // it shows.
        let (_starting, mut viewport) = awaiting(1, pick_rect([3, 3]));
        meshes(&mut viewport);
        viewport.stale = false;
        viewport.sketches_stale = false;
        viewport.stop();
        assert!(viewport.reading.is_none() && viewport.sketches.is_empty());
        assert!(viewport.stale && viewport.sketches_stale);
        assert_eq!(viewport.bodies(), 1);
    }
}
