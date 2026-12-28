//! Silico's app on GPUI, the egui app's port under way (docs/design/gpui-port.md, section 8).
//! A window laid out as Fusion's ([`window`]): the open documents ([`documents`]), the browser
//! and the properties at the sides of the 3D viewport, the timeline under them, and a status
//! bar. The viewport is drawn by silico-render on a wgpu device of its own straight into a view
//! GPUI shows beneath its content (a native view on macOS), picked on that device and resolved
//! to names at once; orbited, panned, zoomed, hovered, and clicked through GPUI's own mouse
//! events, from an element over the view, with the ViewCube, the triad, the view label, the nav
//! bar, and the menus over it ([`overlays`]); and turned to Fit, Home, the named views, and Look
//! At by their keys, the menus, the nav bar, and the ViewCube, easing there ([`Shell::look`]). One
//! client of the command API, as the egui app, MCP, and the CLI are (ARCHITECTURE.md,
//! invariant 3), never waiting on a command or the GPU on the UI thread (invariant 4).

pub mod actions;
pub mod documents;
pub mod gpu;
mod look_at;
pub mod missing;
pub mod overlays;
pub mod split;
pub mod theme;
pub mod timeline;
pub mod viewport;
mod window;

#[cfg(test)]
mod testing;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use futures::StreamExt as _;
use futures::channel::mpsc::UnboundedSender;
use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext as _, Bounds, Context, DispatchPhase, FocusHandle,
    FontWeight, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement as _, Pixels, Point, Render, Role, ScrollEvent, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Task, Window, canvas, div, px,
};
use silico_core::command::{Revision, SessionId, Sessions};
use silico_core::kernel::Clients;
use silico_core::views::NamedView;
use silico_ui::navigate::Navigation;
use silico_ui::pane_widths::{Kept, KeptLayout};
use silico_ui::transition::Motion;
use silico_ui::view_camera::ViewAsk;
use silico_ui::wake::IDLE_FRAME;

use crate::documents::{Answer, Asking, Document, Documents, Panel, Suggested};
use crate::look_at::LookAt;
use crate::overlays::{CUBE_COLUMN, Menu};
use crate::theme::rgba;

pub use gpu::Adapter;
pub use timeline::Timeline;
pub use viewport::{KeptView, Selected, Viewport};

/// How far a primary press may move, in points, and still be a click.
pub const CLICK_SLOP: f32 = 3.0;

/// The family of the app's type ([`silico_font::INTER_MEDIUM`]).
pub const UI_FONT: &str = "Inter";
/// The family names, IDs, and values are written in ([`silico_font::JETBRAINS_MONO_REGULAR`]).
pub const MONO_FONT: &str = "JetBrains Mono";

/// The fonts the app writes in, for the text system to load.
pub fn fonts() -> Vec<std::borrow::Cow<'static, [u8]>> {
    vec![
        std::borrow::Cow::Borrowed(silico_font::INTER_MEDIUM),
        std::borrow::Cow::Borrowed(silico_font::JETBRAINS_MONO_REGULAR),
    ]
}

/// How the shell starts: the document to open, the view, and the GPU to draw on.
#[derive(Debug, Clone)]
pub struct Start {
    pub path: Option<PathBuf>,
    pub view: NamedView,
    pub adapter: Adapter,
    /// Pixels per point the viewport draws at, in place of the window's (the screenshots'
    /// 1x on a Retina screen, GPUI then scaling the frame up); none for the window's own.
    pub scale: Option<f32>,
}

/// A press in the viewport and what its drag does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    /// A primary press not yet moved past [`CLICK_SLOP`]: a click if it's released so.
    Press { at: Point<Pixels> },
    /// A primary press moved past it: nothing, in the spike (the port's box select).
    Moved,
    /// A primary press on the ViewCube not yet moved past it: a click on what's there if it's
    /// released so, and an orbit once it's moved past it.
    Cube { from: Point<Pixels> },
    /// A primary press with the nav bar's tool chosen, moving the view as the tool does, from the
    /// pointer's last place: nothing once the tool is let go.
    Tool { last: Point<Pixels> },
    /// Orbiting, from the pointer's last place.
    Orbit { last: Point<Pixels> },
    /// Panning, from where it was pressed, at the pointer's last place.
    Pan {
        from: Point<Pixels>,
        last: Point<Pixels>,
    },
}

/// The window's view of the viewport on macOS: the view GPUI shows, and its handle.
#[cfg(target_os = "macos")]
struct Native {
    view: silico_surface::MetalView,
    shown: gpui::NativeView,
}

/// The window's root view: the open documents, and the one shown, in its panes.
pub struct Shell<P: Clients + 'static> {
    sessions: Arc<Sessions<P>>,
    documents: Documents<P>,
    /// The document the panes show.
    shown: Option<SessionId>,
    /// The view each of the others was left at.
    views: BTreeMap<SessionId, KeptView>,
    /// The window it's drawn in, once it has been; what the person was last asked, for which it
    /// was brought forward; and whether it's been closed.
    window: Option<AnyWindowHandle>,
    asked: Option<Asking>,
    closed: bool,
    /// The side panes as they're laid out, whether the person has changed them, and where
    /// they're kept between runs.
    kept: Kept,
    panes_changed: bool,
    layout: KeptLayout,
    /// Asks for a frame, from any thread.
    wake: UnboundedSender<()>,
    timeline: Timeline,
    /// The revision the timeline and the meshes were last asked for: asked again only once
    /// the session's moves past it, so a read refused is never asked again at every wake.
    asked_revision: Option<Revision>,
    viewport: Viewport,
    /// The face selected, which Look At turns to.
    facing: LookAt,
    /// When the shell started: what a view's transition counts its time from.
    started: std::time::Instant,
    /// The GPU the viewport draws on: on Metal, into the window's view (macOS's alone).
    #[cfg(target_os = "macos")]
    adapter: Adapter,
    /// When the shell is woken to ask a refused mesh read again, and the task that wakes it.
    retry: Option<(std::time::Instant, Task<()>)>,
    /// Where the viewport was last painted, in the window's points: a pointer's pixel is
    /// taken from its corner.
    viewport_at: Option<Bounds<Pixels>>,
    scale: Option<f32>,
    drag: Option<Drag>,
    /// The nav bar's tool chosen in each document that has one chosen, as each tab of the egui
    /// app has its own: what a primary drag does there.
    tools: BTreeMap<SessionId, Navigation>,
    /// Whether the secondary button is held, pressed anywhere in the window.
    right_held: bool,
    /// Whether the last press on the ViewCube turned the view, so its release is no click.
    cube_turned: bool,
    /// The ViewCube's square, which has the keyboard once the part of it that had it has turned
    /// out of sight: no stop of Tab's own.
    cube_focus: FocusHandle,
    /// The menu open over the viewport, and how far it's scrolled in a window too short for it.
    menu: Option<Menu>,
    menu_scroll: ScrollHandle,
    /// Where the nav bar's Display settings was last laid out, which its menu opens over. A window
    /// resized is laid out twice (`split`), so an open menu goes with it.
    display_at: Bounds<Pixels>,
    #[cfg(target_os = "macos")]
    native: Option<Native>,
    /// Why the window's view couldn't be made, if it couldn't.
    native_problem: Option<String>,
    /// The tasks that keep the shell up with the core: at each of its wakes (and the device's
    /// start), drawn too; and at each idle interval, for the comparison with the disk that's
    /// started then.
    _tending: [Task<()>; 2],
}

impl<P: Clients + 'static> Shell<P> {
    /// The shell on `sessions`, opening `start.path` (off this thread, as every command
    /// runs), its viewport's device started off it too.
    pub fn new(sessions: Arc<Sessions<P>>, start: Start, cx: &mut Context<Self>) -> Self {
        let (wake, mut woken) = futures::channel::mpsc::unbounded::<()>();
        let told = wake.clone();
        // Called off this thread, with no lock of the core's held: it only asks for a frame.
        sessions.on_change(move || {
            let _ = told.unbounded_send(());
        });
        let wakes = cx.spawn(async move |this, cx| {
            while woken.next().await.is_some() {
                let tended = this.update(cx, |this, cx| {
                    this.tend(cx);
                    cx.notify();
                });
                if tended.is_err() {
                    break;
                }
            }
        });
        let idle = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(IDLE_FRAME).await;
                if this.update(cx, |this, cx| this.tend(cx)).is_err() {
                    break;
                }
            }
        });
        let mut documents = Documents::new(Arc::clone(&sessions));
        if let Some(path) = start.path {
            documents.open(path);
        }
        let started = wake.clone();
        let viewport = Viewport::new(start.view, start.adapter, move || {
            let _ = started.unbounded_send(());
        });
        Shell {
            sessions,
            documents,
            shown: None,
            views: BTreeMap::new(),
            window: None,
            asked: None,
            closed: false,
            kept: Kept::default(),
            panes_changed: false,
            layout: KeptLayout::unkept(),
            wake,
            timeline: Timeline::default(),
            asked_revision: None,
            viewport,
            facing: LookAt::default(),
            started: cx.background_executor().now(),
            #[cfg(target_os = "macos")]
            adapter: start.adapter,
            retry: None,
            viewport_at: None,
            scale: start.scale,
            drag: None,
            tools: BTreeMap::new(),
            right_held: false,
            cube_turned: false,
            cube_focus: cx.focus_handle(),
            menu: None,
            menu_scroll: ScrollHandle::new(),
            display_at: Bounds::default(),
            #[cfg(target_os = "macos")]
            native: None,
            native_problem: None,
            _tending: [wakes, idle],
        }
    }

    /// The session of the document shown, once one is open.
    pub fn session(&self) -> Option<&SessionId> {
        self.shown.as_ref()
    }

    /// The timeline pane's state.
    pub fn timeline(&self) -> &Timeline {
        &self.timeline
    }

    /// The viewport's state.
    pub fn viewport(&self) -> &Viewport {
        &self.viewport
    }

    /// The viewport's state, to change: for the tests' hooks ([`Viewport::drop_answers`]).
    #[doc(hidden)]
    pub fn viewport_mut(&mut self) -> &mut Viewport {
        &mut self.viewport
    }

    /// How many of the documents not shown have the view they were left at kept.
    #[doc(hidden)]
    pub fn kept_views(&self) -> usize {
        self.views.len()
    }

    /// Why the window's view couldn't be made, or else why the last thing asked of the documents
    /// (an open, a save) was refused, if either was.
    pub fn problem(&self) -> Option<&str> {
        self.native_problem
            .as_deref()
            .or_else(|| self.documents.problem())
    }

    /// Whether the window's view of the viewport (macOS's native view) is seen and is the one
    /// frames are drawn into: a surface made on its layer, and the view in the window, not
    /// hidden.
    #[cfg(target_os = "macos")]
    pub fn view_seen(&self) -> bool {
        self.native
            .as_ref()
            .is_some_and(|n| n.view.surfaced() && n.view.visible())
    }

    /// Where the viewport was last painted, in the window's points.
    pub fn viewport_bounds(&self) -> Option<Bounds<Pixels>> {
        self.viewport_at
    }

    /// The pixels per point the viewport draws at.
    pub fn scale(&self, window: &Window) -> f32 {
        self.scale.unwrap_or_else(|| window.scale_factor())
    }

    /// The nav bar's tool chosen in the document shown, if one is.
    pub fn tool(&self) -> Option<Navigation> {
        self.tools.get(self.shown.as_ref()?).copied()
    }

    /// Whether a menu is open over the viewport: the canvas's, the ViewCube's, or Display
    /// settings'.
    pub fn menu_open(&self) -> bool {
        self.menu.is_some()
    }

    /// The viewport's device lost, as a GPU reset would lose it: the spike's proof that the
    /// rest of the window goes on (its test's, and a key of the spike's window).
    pub fn lose_device(&mut self, cx: &mut Context<Self>) {
        if let Some(gpu) = self.viewport.gpu() {
            tracing::warn!("the viewport's device destroyed, on request");
            gpu.device().destroy();
        }
        cx.notify();
    }

    /// The document `shown` in the window's panes, in place of the one there: its view as it
    /// was left, if it was shown before.
    fn show(&mut self, shown: Option<SessionId>) {
        let view = shown.and_then(|id| self.views.remove(&id));
        let before = self.viewport.switch(view);
        if let Some((id, view)) = self.shown.zip(before) {
            self.views.insert(id, view);
        }
        let open = self.documents.list();
        let is_open = |id: &SessionId| open.iter().any(|d| d.id() == id);
        self.views.retain(|id, _| is_open(id));
        self.tools.retain(|id, _| is_open(id));
        self.shown = shown;
        self.timeline.stop();
        self.timeline = Timeline::default();
        self.facing.stop();
        self.unsay_look_at();
        self.asked_revision = None;
        self.drag = None;
        self.menu = None;
    }

    /// `f` done to the documents: a menu's, a key's, or a button's command. Not while the
    /// person is asked something, which comes first.
    pub(crate) fn command(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Documents<P>)) {
        if self.documents.asking().is_none() {
            f(&mut self.documents);
            self.tend(cx);
            cx.notify();
        }
    }

    /// The person's answer to what's asked.
    pub(crate) fn answer(&mut self, answer: Answer, cx: &mut Context<Self>) {
        self.documents.answer(answer);
        self.tend(cx);
        cx.notify();
    }

    /// The window asked to close: whether it may now, every document closed. If not, they're
    /// closed first, asking if any has unsaved edits, and the window with the last.
    pub fn may_close(&mut self, cx: &mut Context<Self>) -> bool {
        if self.documents.asking().is_none() {
            self.documents.ask_quit();
        }
        // The window closes itself, then: nothing here closes it again.
        self.closed |= self.documents.quit();
        self.tend(cx);
        cx.notify();
        self.closed
    }

    /// The side panes laid out as `layout` keeps them, once it's read, and what the person
    /// changes of them kept there.
    pub fn keep_layout(&mut self, layout: KeptLayout, cx: &mut Context<Self>) {
        let wake = self.wake.clone();
        layout.waking(move || {
            let _ = wake.unbounded_send(());
        });
        self.layout = layout;
        // It may have been read before it was told whom to wake.
        cx.notify();
    }

    /// The side panes' widths, and whether the browser is collapsed.
    pub fn kept(&self) -> Kept {
        self.kept
    }

    /// The panes as they're laid out now kept: the person's, whatever the file is then read to
    /// hold.
    pub(crate) fn keep(&mut self, cx: &mut Context<Self>) {
        self.panes_changed = true;
        self.layout.save(self.kept);
        cx.notify();
    }

    /// The browser collapsed to its strip, or shown again at its width.
    pub(crate) fn collapse_browser(&mut self, collapsed: bool, cx: &mut Context<Self>) {
        self.kept.browser_collapsed = collapsed;
        self.keep(cx);
    }

    /// The platform's file dialog opened for `panel`, its answer given to the documents.
    fn ask_file(&mut self, panel: &Panel, suggested: Suggested, cx: &mut Context<Self>) {
        const UNANSWERED: &str = "it closed without an answer";
        let picked = match panel {
            Panel::Open => {
                let answer = cx.prompt_for_paths(gpui::PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: None,
                });
                cx.background_spawn(async move {
                    match answer.await {
                        Ok(Ok(paths)) => Ok(paths.and_then(|paths| paths.into_iter().next())),
                        Ok(Err(e)) => Err(e.to_string()),
                        Err(_) => Err(UNANSWERED.to_owned()),
                    }
                })
            }
            Panel::SaveAs { .. } => {
                let folder = suggested.folder.or_else(std::env::home_dir);
                let answer =
                    cx.prompt_for_new_path(&folder.unwrap_or_default(), Some(&suggested.name));
                cx.background_spawn(async move {
                    match answer.await {
                        Ok(Ok(path)) => Ok(path),
                        Ok(Err(e)) => Err(e.to_string()),
                        Err(_) => Err(UNANSWERED.to_owned()),
                    }
                })
            }
        };
        cx.spawn(async move |this, cx| {
            let picked = picked.await;
            let _ = this.update(cx, |this, cx| {
                this.documents.picked(picked);
                this.tend(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The documents, the panes, and the window kept up with the core's answers, whether or
    /// not the window is drawn (one hidden or minimized isn't): commands' answers taken; the
    /// file dialog the documents ask for opened; the window brought forward to ask what they
    /// ask; and closed once a quit has nothing left to save.
    fn tend(&mut self, cx: &mut Context<Self>) {
        self.poll();
        if let Some((panel, suggested)) = self.documents.take_panel() {
            self.ask_file(&panel, suggested, cx);
        }
        let asked = self.documents.asking().cloned();
        if asked != self.asked {
            if asked.is_some() {
                // A question ends a drag that's held, as the egui app's do.
                self.drag = None;
                self.in_window(cx, |window| {
                    if !window.is_window_active() {
                        window.activate_window();
                    }
                });
            }
            self.asked = asked;
        }
        if self.documents.quit() && !self.closed {
            self.closed = true;
            self.in_window(cx, Window::remove_window);
        }
    }

    /// `f` done to the shell's window, once what's running now has.
    fn in_window(&self, cx: &mut Context<Self>, f: impl FnOnce(&mut Window) + 'static) {
        if let Some(handle) = self.window {
            cx.defer(move |cx| {
                let _ = handle.update(cx, |_, window, _| f(window));
            });
        }
    }

    /// Commands' answers taken, never waiting: the documents', and the timeline of the one
    /// shown (the viewport's sketches read again from its new listing); and its timeline and
    /// meshes read again when its revision moves past the one they were last asked for.
    fn poll(&mut self) {
        if let Some(kept) = self.layout.poll()
            && !self.panes_changed
        {
            self.kept = kept;
        }
        self.documents.poll();
        let shown = self.documents.shown().map(|d| *d.id());
        if shown != self.shown {
            self.show(shown);
        }
        if self.timeline.poll() {
            self.viewport.sketches_changed();
        }
        let Some(session) = self.shown.filter(|_| !self.closing()) else {
            // Nothing it reads keeps its close waiting; read again if it stays open.
            if self.asked_revision.take().is_some() {
                self.timeline.stop();
                self.viewport.stop();
            }
            return;
        };
        if self.timeline.busy() {
            return;
        }
        let revision = match self.sessions.status(&session).result {
            Ok(status) => Some(status.rebuild.revision),
            Err(_) => None,
        };
        if revision.is_some() && revision != self.asked_revision {
            self.asked_revision = revision;
            // SEAM: read of the published model, as the viewport's reads are to be, before the
            // first edits are ported (the port's step 4): this one waits for the rebuild.
            self.timeline.reading(
                self.sessions
                    .timeline(&session, silico_core::command::ModelChoice::Current),
            );
            self.viewport.model_changed();
        }
    }

    /// Whether the document shown is closing.
    fn closing(&self) -> bool {
        self.documents.shown().is_some_and(Document::closing)
    }

    /// The window's view of the viewport made and shown, once, where the viewport draws on
    /// Metal; a view that can't be is the shell's problem, and the pane draws nowhere.
    #[cfg(target_os = "macos")]
    fn native(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.adapter != Adapter::Metal || self.native.is_some() || self.native_problem.is_some()
        {
            return;
        }
        let made = silico_surface::MetalView::new().and_then(|view| {
            let shown = view.attach(window, cx)?;
            Ok(Native { view, shown })
        });
        match made {
            Ok(native) => {
                native.shown.set_background(rgba(theme::VIEWPORT_BG), cx);
                self.native = Some(native);
            }
            Err(e) => {
                tracing::error!(error = %e, "the viewport's view couldn't be shown");
                self.native_problem = Some(format!("The viewport can't show its frames: {e}"));
            }
        }
    }

    /// The pixel of the frame at `at`, a point of the window.
    fn pixel(&self, at: Point<Pixels>, window: &Window) -> Option<[i32; 2]> {
        let bounds = self.viewport_at?;
        Some(frame_pixel(at, bounds.origin, self.scale(window)))
    }

    /// A press in the viewport: a primary press a click or, with a tool of the nav bar's chosen,
    /// its drag; the middle button's a pan, or with Shift an orbit (Fusion's); the secondary's, its
    /// menu, but for one while another button's drag goes on, which is nothing, as the egui app's is.
    /// Any ends a view's transition where it's drawn, so the press is on what's seen.
    fn pressed(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if event.button == MouseButton::Right && self.drag.is_some() {
            return;
        }
        self.menu = None;
        let now = self.motion(cx).now;
        self.viewport.pressed(now);
        let at = event.position;
        self.drag = match event.button {
            MouseButton::Left if self.tool().is_some() => Some(Drag::Tool { last: at }),
            MouseButton::Left => Some(Drag::Press { at }),
            MouseButton::Middle if event.modifiers.shift => Some(Drag::Orbit { last: at }),
            MouseButton::Middle => Some(Drag::Pan { from: at, last: at }),
            MouseButton::Right => {
                self.menu = self.shown.map(|_| Menu::Canvas(at));
                None
            }
            _ => None,
        };
        cx.notify();
    }

    /// The pointer moved over the viewport, no button held: what's under it hovered.
    fn hovering(&mut self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        if self.drag.is_none() {
            let pixel = self.pixel(at, window);
            self.viewport.hover(pixel);
            cx.notify();
        }
    }

    /// The pointer moved anywhere in the window while a press in the viewport is held: the
    /// drag moved on.
    fn dragged(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(drag) = self.drag else {
            return;
        };
        self.drag = Some(match drag {
            Drag::Press { at: from } => {
                if past_slop(from, at) {
                    Drag::Moved
                } else {
                    drag
                }
            }
            Drag::Moved => drag,
            Drag::Cube { from } if !past_slop(from, at) => drag,
            Drag::Cube { from } => {
                self.cube_turned = true;
                self.navigated(Navigation::Orbit, from, at);
                Drag::Orbit { last: at }
            }
            Drag::Tool { last } => {
                if let Some(tool) = self.tool() {
                    self.navigated(tool, last, at);
                }
                Drag::Tool { last: at }
            }
            Drag::Orbit { last } => {
                self.navigated(Navigation::Orbit, last, at);
                Drag::Orbit { last: at }
            }
            Drag::Pan { from, last } => {
                self.navigated(Navigation::Pan, last, at);
                Drag::Pan { from, last: at }
            }
        });
        cx.notify();
    }

    /// The view moved by a drag from `last` to `at`, as `navigation` takes it.
    fn navigated(&mut self, navigation: Navigation, last: Point<Pixels>, at: Point<Pixels>) {
        if let Some(bounds) = self.viewport_at {
            let by = (at - last).map(|points| f64::from(f32::from(points)));
            let height = f64::from(f32::from(bounds.size.height));
            self.viewport.dragged(navigation, [by.x, by.y], height);
        }
    }

    /// A button released anywhere in the window: a press that didn't move a click, its
    /// pixel picked at the next frame; and a middle double-click that didn't, a Fit (Fusion's
    /// and SolidWorks'). The secondary's ends nothing, since its press began no drag; but macOS
    /// gives the primary's as the secondary's while Ctrl is held, and that ends the primary's
    /// drag, so the secondary's is the one that follows its press.
    fn released(&mut self, event: &MouseUpEvent, window: &Window, cx: &mut Context<Self>) {
        let right_held = std::mem::take(&mut self.right_held);
        if event.button == MouseButton::Right && right_held {
            return;
        }
        let at = event.position;
        match self.drag.take() {
            Some(Drag::Press { .. }) => {
                if let Some(pixel) = self.pixel(at, window) {
                    self.viewport.click(pixel);
                }
            }
            Some(Drag::Pan { from, .. }) if event.click_count == 2 && !past_slop(from, at) => {
                self.look(ViewAsk::Fit, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    /// The wheel or a trackpad's scroll over the viewport: a zoom toward the pointer.
    fn scrolled(&mut self, event: &ScrollEvent, window: &Window, cx: &mut Context<Self>) {
        let Some(bounds) = self.viewport_at else {
            return;
        };
        let delta = event.delta.pixel_delta(window.line_height());
        let centre = bounds.center();
        let cursor = [
            f64::from(f32::from(event.position.x - centre.x)),
            f64::from(f32::from(event.position.y - centre.y)),
        ];
        let height = f64::from(f32::from(bounds.size.height));
        let scroll = f64::from(f32::from(delta.y));
        if self.viewport.zoom(scroll, cursor, height) {
            cx.notify();
        }
    }

    /// How a view asked for now moves to it: over the prototype's 200 ms by GPUI's clock, or at
    /// once where GPUI is told to reduce motion.
    fn motion(&self, cx: &App) -> Motion {
        let now = cx.background_executor().now();
        Motion {
            now: now.saturating_duration_since(self.started).as_secs_f64(),
            seconds: if cx.reduce_motion() {
                0.0
            } else {
                silico_ui::theme::VIEW_TRANSITION_SECONDS
            },
        }
    }

    /// Whether a view may be asked for: not while the person is asked something, nor with no
    /// document shown.
    fn may_look(&self) -> bool {
        self.documents.asking().is_none() && self.shown.is_some()
    }

    /// `ask`ed of the document's view, if one may be: Fit, Home, or a named view, by its key or a
    /// menu. The view eases there from the next frame on, or as its first read places it.
    pub fn look(&mut self, ask: ViewAsk, cx: &mut Context<Self>) {
        self.menu = None;
        if self.may_look() {
            self.unsay_look_at();
            self.viewport.ask(ask);
        }
        cx.notify();
    }

    /// The document's named view again: the ViewCube's Home, and the Home key.
    pub fn home(&mut self, cx: &mut Context<Self>) {
        self.look(ViewAsk::Named(self.viewport.view()), cx);
    }

    /// The document's view made perspective, or orthographic: the ViewCube's menu's, and Display
    /// settings'.
    pub fn project(&mut self, perspective: bool, cx: &mut Context<Self>) {
        if self.may_look() {
            self.viewport.project(perspective);
        }
        cx.notify();
    }

    /// Look At: the view square to the flat face selected, from its outward normal, up as the
    /// named views have it; or what's missing said in the status bar, the view as it was.
    ///
    /// SEAM: said as a toast once they're ported (the port's step 9).
    pub fn look_at(&mut self, cx: &mut Context<Self>) {
        if !self.may_look() {
            return;
        }
        let face = self.viewport.selected_face();
        match self.facing.toward(face.as_ref()) {
            Ok(toward) => self.look(ViewAsk::face(toward), cx),
            Err(why) => {
                self.documents.say(Some(why.to_owned()));
                cx.notify();
            }
        }
    }

    /// What Look At last said let go, if it's still what's said: it may no longer be so, of
    /// another selection, a face measured since, or of a model read again, another document, or a
    /// view since asked for.
    fn unsay_look_at(&mut self) {
        if self.documents.note().is_some_and(look_at::says) {
            self.documents.say(None);
        }
    }

    /// The nav bar's tool that navigates so chosen in the document shown, in place of any other;
    /// or, chosen already, let go.
    pub fn choose(&mut self, navigation: Navigation, cx: &mut Context<Self>) {
        let Some(shown) = self.shown else {
            return;
        };
        if self.tools.insert(shown, navigation) == Some(navigation) {
            self.tools.remove(&shown);
        }
        cx.notify();
    }

    /// Escape: the menu open over the viewport closed, wherever the keyboard is (Tab may have
    /// taken it out of the menu, whose own Escape is then not found); or with none, the nav bar's
    /// tool chosen in the document shown let go, back to selecting. Whether it did either: not
    /// while the person is asked something, which takes Escape first, as in the egui app.
    pub(crate) fn escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.documents.asking().is_some() {
            return false;
        }
        let closed = self.menu.take().is_some();
        let taken = closed
            || self
                .shown
                .is_some_and(|id| self.tools.remove(&id).is_some());
        if taken {
            cx.notify();
        }
        taken
    }

    /// The menu's Clear selection.
    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.menu = None;
        self.unsay_look_at();
        self.viewport.clear_selection();
        cx.notify();
    }

    /// The viewport painted into `bounds`: its frame drawn on its own device, into the
    /// window's view on macOS; and the shell woken when a refused read is to be asked again.
    fn paint_viewport(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.viewport_at = Some(bounds);
        let scale = self.scale(window);
        let size = gpu::frame_size([
            f32::from(bounds.size.width) * scale,
            f32::from(bounds.size.height) * scale,
        ]);
        #[cfg(target_os = "macos")]
        if let Some(native) = &self.native {
            native.view.set_scale(f64::from(scale));
            self.viewport
                .show_with(|instance| native.view.surface(instance).map_err(|e| e.to_string()));
        }
        let sketches = self.timeline.sketches();
        let read = self.shown.filter(|_| !self.closing());
        let laid_out = self.viewport.over_the_view();
        // The view first, so the frame drawn is of it as it is now.
        let motion = self.motion(cx);
        self.viewport.turn(size, motion);
        let selected = self.viewport.selected().cloned();
        let again = self
            .viewport
            .paint(&self.sessions, read.as_ref(), size, &sketches, scale);
        // Another thing selected, by a picking or a read just taken, or the face selected
        // measured, or its model read again: the status bar, laid out before this paint, says so
        // at the next frame.
        let mut changed = self.viewport.selected() != selected.as_ref();
        if let Some(session) = &read {
            let face = self.viewport.selected_face();
            changed |= self.facing.follow(&self.sessions, session, face);
        }
        if changed {
            self.unsay_look_at();
        }
        // The ViewCube's parts and the view label were laid out before the view moved.
        let moved = self.viewport.over_the_view() != laid_out;
        if again || changed || moved || self.viewport.turning() {
            window.request_animation_frame();
        }
        let retry_at = self.viewport.retry_at();
        if retry_at != self.retry.as_ref().map(|(at, _)| *at) {
            self.retry = retry_at.map(|at| {
                let wait = at.saturating_duration_since(std::time::Instant::now());
                let wake = cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(wait).await;
                    let _ = this.update(cx, |_, cx| cx.notify());
                });
                (at, wake)
            });
        }
    }

    /// The window's view of the viewport, while it's drawn into: an element GPUI shows it
    /// at, beneath everything painted after it. Not painted, GPUI hides the view.
    fn shown_view(&self) -> Option<AnyElement> {
        #[cfg(target_os = "macos")]
        if let Some(native) = &self.native
            && self.viewport.showing()
        {
            return Some(
                div()
                    .absolute()
                    .size_full()
                    .child(native.shown.clone())
                    .into_any_element(),
            );
        }
        None
    }
}

impl<P: Clients + 'static> Render for Shell<P> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.window = Some(window.window_handle());
        self.tend(cx);
        #[cfg(target_os = "macos")]
        self.native(window, cx);
        let shell = cx.entity();
        let native = self.native_problem.clone();
        let fault = self.viewport.fault().or(native);
        let refused = self.documents.problem().map(str::to_owned);
        // Over the window's view, taking every press, move, and scroll from it: the
        // viewport's input reaches this code through GPUI's events on every platform.
        let input = div()
            .id("viewport-input")
            .debug_selector(|| "viewport-input".to_owned())
            .occlude()
            .absolute()
            .size_full()
            .on_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                this.pressed(event, cx);
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                this.hovering(event.position, window, cx);
            }))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if !*hovered {
                    this.viewport.hover(None);
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                this.scrolled(event, window, cx);
            }));
        let viewport = div()
            .id("viewport")
            .role(Role::Canvas)
            .aria_label("Viewport")
            .debug_selector(|| "viewport".to_owned())
            .relative()
            .h_full()
            .w_full()
            .overflow_hidden()
            .bg(rgba(theme::VIEWPORT_BG))
            .children(self.shown_view())
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, cx| {
                        shell.update(cx, |shell, cx| shell.paint_viewport(bounds, window, cx));
                        // A drag that started in the viewport is followed across the whole
                        // window, and ended wherever it's released.
                        let moved = shell.clone();
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _window, cx| {
                            if phase == DispatchPhase::Bubble {
                                moved.update(cx, |s, cx| s.dragged(event.position, cx));
                            }
                        });
                        // The secondary's press, wherever it is and whatever takes it.
                        let held = shell.clone();
                        window.on_mouse_event(move |event: &MouseDownEvent, phase, _window, cx| {
                            if phase == DispatchPhase::Capture && event.button == MouseButton::Right
                            {
                                held.update(cx, |s, _| s.right_held = true);
                            }
                        });
                        // A release ends the drag wherever it is, as SolidWorks' and Fusion's
                        // do: taken in the capture phase, before any element over it can keep
                        // it from what's under it (a move is taken in the bubble phase, so an
                        // element that keeps a move keeps it from the drag).
                        let released = shell.clone();
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture {
                                released.update(cx, |s, cx| s.released(event, window, cx));
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(input)
            .children(self.overlays(cx));
        let faults = [("viewport-fault", fault), ("refused", refused)]
            .into_iter()
            .filter_map(|(id, said)| Some(alert(id, said?)));
        let canvas = viewport.child(
            div()
                .absolute()
                .top(px(12.0))
                .left(px(12.0))
                .right(px(CUBE_COLUMN))
                .flex()
                .flex_col()
                .items_start()
                .gap(px(4.0))
                .children(faults),
        );
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgba(theme::PANEL_BG))
            .font_family(UI_FONT)
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgba(theme::TEXT_ROW))
            .child(self.top_bar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.panes(canvas.into_any_element(), cx)),
            )
            .child(self.status_bar())
            .child(self.asking(cx))
    }
}

/// Words over the canvas that something failed.
fn alert(id: &'static str, said: String) -> impl IntoElement {
    let said = SharedString::from(said);
    div()
        .id(id)
        .role(Role::Alert)
        .aria_label(said.clone())
        .debug_selector(move || id.to_owned())
        .max_w_full()
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(4.0))
        .bg(rgba(theme::BOTTOM_BAR_BG))
        .text_size(px(12.0))
        .text_color(rgba(theme::ERROR_TEXT))
        .child(said)
}

/// The frame's pixel at `at`, a point of the window, the viewport's top-left at `origin`
/// and its frame drawn at `scale` pixels a point.
fn frame_pixel(at: Point<Pixels>, origin: Point<Pixels>, scale: f32) -> [i32; 2] {
    let offset = at - origin;
    viewport::pixel_of([f32::from(offset.x), f32::from(offset.y)], scale)
}

/// Whether a press at `from` moved to `at` has gone past [`CLICK_SLOP`]: no longer a click.
fn past_slop(from: Point<Pixels>, at: Point<Pixels>) -> bool {
    let moved = at - from;
    libm::hypotf(f32::from(moved.x), f32::from(moved.y)) > CLICK_SLOP
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::point;

    #[test]
    fn a_point_is_the_frames_pixel_from_the_viewports_corner_at_its_scale() {
        let origin = point(px(100.0), px(50.0));
        assert_eq!(
            frame_pixel(point(px(110.5), px(53.0)), origin, 1.0),
            [10, 3]
        );
        assert_eq!(
            frame_pixel(point(px(110.5), px(53.0)), origin, 2.0),
            [21, 6]
        );
        assert_eq!(frame_pixel(origin, origin, 2.0), [0, 0]);
    }

    #[test]
    fn a_press_is_a_click_till_it_moves_past_three_points() {
        let from = point(px(100.0), px(100.0));
        assert!(!past_slop(from, from));
        // 3 points exactly, either way: still a click.
        assert!(!past_slop(from, point(px(103.0), px(100.0))));
        assert!(!past_slop(from, point(px(100.0), px(97.0))));
        assert!(past_slop(from, point(px(103.01), px(100.0))));
        assert!(past_slop(from, point(px(100.0), px(96.9))));
    }
}
