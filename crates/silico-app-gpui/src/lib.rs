//! Silico's app on GPUI: phase 0's spike (docs/design/gpui-port.md). A window with the 3D
//! viewport, drawn by silico-render on a wgpu device of its own and shown through a shared
//! frame GPUI composites (macOS), picked on that device and resolved to names at once; the
//! timeline, read from `timeline`; and a status line saying what's selected. One client of
//! the command API, as the egui app, MCP, and the CLI are (ARCHITECTURE.md, invariant 3),
//! never waiting on a command or the GPU on the UI thread (invariant 4).
//!
//! It proves the choice of GPUI (gpui-essentials on gpui-pre 0.3.12); it isn't the port,
//! which moves the egui app over pane by pane (the design's section 8).

pub mod gpu;
pub mod nv12;
pub mod theme;
pub mod timeline;
pub mod viewport;

use std::path::PathBuf;
use std::sync::Arc;

use futures::StreamExt as _;
use gpui::{
    Bounds, Context, FontWeight, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, Point, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Task, Window, canvas, div, px, rgb,
};
use silico_core::command::{Opened, Running, SessionId, Sessions};
use silico_core::kernel::Clients;
use silico_core::views::NamedView;

pub use gpu::Adapter;
pub use timeline::Timeline;
pub use viewport::{Selected, Viewport};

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

/// The window's root view: the viewport over the status line and the timeline.
pub struct Shell<P: Clients + 'static> {
    sessions: Arc<Sessions<P>>,
    opening: Option<Running<Opened>>,
    session: Option<SessionId>,
    timeline: Timeline,
    viewport: Viewport,
    /// Where the viewport was last painted, in the window's points: a click's pixel is
    /// taken from its corner.
    viewport_at: Option<Bounds<Pixels>>,
    scale: Option<f32>,
    /// Why the document couldn't be opened, if it couldn't.
    problem: Option<String>,
    /// The task that turns the core's wakes (and the device's start) into redraws.
    _wakes: Task<()>,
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
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });
        let opening = start.path.map(|path| sessions.open(path, false));
        let viewport = Viewport::new(start.view, start.adapter, move || {
            let _ = wake.unbounded_send(());
        });
        Shell {
            sessions,
            opening,
            session: None,
            timeline: Timeline::default(),
            viewport,
            viewport_at: None,
            scale: start.scale,
            problem: None,
            _wakes: wakes,
        }
    }

    /// The open session, once it's open.
    pub fn session(&self) -> Option<&SessionId> {
        self.session.as_ref()
    }

    /// The timeline pane's state.
    pub fn timeline(&self) -> &Timeline {
        &self.timeline
    }

    /// The viewport's state.
    pub fn viewport(&self) -> &Viewport {
        &self.viewport
    }

    /// Why the document couldn't be opened, if it couldn't.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Where the viewport was last painted, in the window's points.
    pub fn viewport_bounds(&self) -> Option<Bounds<Pixels>> {
        self.viewport_at
    }

    /// The pixels per point the viewport draws at.
    pub fn scale(&self, window: &Window) -> f32 {
        self.scale.unwrap_or_else(|| window.scale_factor())
    }

    /// Commands' answers taken, never waiting: the open, and the timeline; and the
    /// timeline and the meshes read again when the session's revision moves past the
    /// listing's.
    fn poll(&mut self) {
        if let Some(running) = self.opening.take() {
            match running.try_take() {
                Ok(response) => match response.result {
                    Ok(opened) => self.session = Some(opened.session),
                    Err(problems) => {
                        self.problem = Some(problems.errors().first().map_or_else(
                            || "The document couldn't be opened.".to_owned(),
                            |e| e.message().to_owned(),
                        ));
                    }
                },
                Err(running) => self.opening = Some(running),
            }
        }
        self.timeline.poll();
        let Some(session) = &self.session else {
            return;
        };
        if self.timeline.busy() {
            return;
        }
        let revision = match self.sessions.status(session).result {
            Ok(status) => Some(status.rebuild.revision),
            Err(_) => None,
        };
        if revision.is_some() && revision != self.timeline.revision() {
            self.timeline.reading(
                self.sessions
                    .timeline(session, silico_core::command::ModelChoice::Current),
            );
            self.viewport.model_changed();
        }
    }

    /// A press in the viewport: its pixel picked at the next frame.
    fn pressed(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bounds) = self.viewport_at else {
            return;
        };
        let offset = at - bounds.origin;
        let pixel = viewport::pixel_of(
            [f32::from(offset.x), f32::from(offset.y)],
            self.scale(window),
        );
        self.viewport.click(pixel);
        cx.notify();
    }

    /// The viewport painted into `bounds`: its frame drawn on its own device, and on macOS
    /// the newest finished frame composited by GPUI.
    fn paint_viewport(&mut self, bounds: Bounds<Pixels>, window: &mut Window) {
        self.viewport_at = Some(bounds);
        let scale = self.scale(window);
        let size = gpu::frame_size([
            f32::from(bounds.size.width) * scale,
            f32::from(bounds.size.height) * scale,
        ]);
        let sketches = self.timeline.sketches();
        let again = self.viewport.paint(
            &self.sessions,
            self.session.as_ref(),
            size,
            &sketches,
            scale,
        );
        #[cfg(target_os = "macos")]
        if let Some(buffer) = self.viewport.shown() {
            // The frame's own size in points: a side rounded up to even overhangs the pane
            // by a pixel, which its content mask clips.
            let shown = Bounds::new(
                bounds.origin,
                gpui::size(px(size[0] as f32 / scale), px(size[1] as f32 / scale)),
            );
            window.paint_surface(shown, buffer);
        }
        if again || self.timeline.busy() || self.opening.is_some() {
            window.request_animation_frame();
        }
    }
}

impl<P: Clients + 'static> Render for Shell<P> {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.poll();
        let shell = cx.entity();
        let fault = self.viewport.fault().or_else(|| self.problem.clone());
        let mut viewport = div()
            .id("viewport")
            .role(Role::Canvas)
            .aria_label("Viewport")
            .debug_selector(|| "viewport".to_owned())
            .relative()
            .flex_1()
            .w_full()
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.pressed(event.position, window, cx);
                }),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, cx| {
                        shell.update(cx, |shell, _| shell.paint_viewport(bounds, window));
                    },
                )
                .size_full(),
            );
        if let Some(fault) = fault {
            viewport = viewport.child(
                div()
                    .id("viewport-fault")
                    .role(Role::Alert)
                    .aria_label(SharedString::from(fault.clone()))
                    .debug_selector(|| "viewport-fault".to_owned())
                    .absolute()
                    .top(px(12.0))
                    .left(px(12.0))
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(px(4.0))
                    .bg(rgb(theme::BOTTOM_BAR_BG))
                    .text_color(rgb(theme::ERROR_TEXT))
                    .child(SharedString::from(fault)),
            );
        }
        let selected = self
            .viewport
            .selected()
            .map_or_else(|| "Nothing selected".to_owned(), |s| s.name.clone());
        let status = div()
            .id("status")
            .role(Role::Status)
            .aria_label(SharedString::from(selected.clone()))
            .debug_selector(|| "status".to_owned())
            .h(px(24.0))
            .px(px(8.0))
            .flex()
            .items_center()
            .bg(rgb(theme::BOTTOM_BAR_BG))
            .border_t_1()
            .border_color(rgb(theme::PANEL_BORDER))
            .text_size(px(12.0))
            .text_color(rgb(theme::TEXT_SUBDUED))
            .font_family(MONO_FONT)
            .child(SharedString::from(selected));
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(theme::PANEL_BG))
            .font_family(UI_FONT)
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(theme::TEXT_ROW))
            .child(viewport)
            .child(status)
            .child(self.timeline.element())
    }
}
