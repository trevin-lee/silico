//! A viewport's camera as its controls move it, which both apps share (docs/design/m5.0-app.md,
//! section 8; docs/design/gpui-port.md, section 3): Fit, Home, the named views, and Look At, each
//! worked out by [`crate::navigate`] once the pane's size is known and eased to by
//! [`crate::transition`]; a drag's or the wheel's step, taken at once; and the projection. Each
//! camera is raised to the least view the bodies drawn allow ([`navigate::clamped`]), so a
//! renderer draws every one. What it's fitted to and what's drawn are the pane's own, given to
//! each step as boxes.

use silico_core::command::Problems;
use silico_core::views::{self, NamedView};
use silico_protocol::{Camera, Mesh, Projection};

use crate::navigate::{self, Framing, HOME, NO_BOX, Navigation};
use crate::transition::{Motion, Step, Transition};

/// A view asked of a viewport. Each fits what the pane shows (its bodies and shown sketches)
/// with what the view's [`Framing`] adds in sketch mode.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ViewAsk {
    /// What the pane shows fitted, looking as it looks (F6, the navigation bar's Fit).
    Fit,
    /// A named view of what the pane shows, as the ViewCube gives it (Home, a face, an edge, a
    /// corner).
    Named(NamedView),
    /// Look At (Ctrl+8): the view square to a plane, looking from `toward`, its unit normal
    /// toward the eye, with `up` up the image ([`navigate::look_at`]).
    LookAt { toward: [f64; 3], up: [f64; 3] },
}

impl ViewAsk {
    /// Look At square to a planar face, from `toward`, its outward unit normal, up as the named
    /// views have it ([`views::up_across`]).
    pub fn face(toward: [f64; 3]) -> ViewAsk {
        ViewAsk::LookAt {
            toward,
            up: views::up_across(toward),
        }
    }
}

/// What the view is asked to go to once the pane's size is known: a view
/// ([`ViewCamera::ask`]), or a camera it had before ([`ViewCamera::return_to`]).
#[derive(Debug, Clone, PartialEq)]
enum Wanted {
    Ask(ViewAsk),
    Camera(Camera),
}

/// A viewport's camera, and what's under way of it.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewCamera {
    camera: Camera,
    /// Whether the view is perspective: kept through Home, the ViewCube, and fits.
    perspective: bool,
    /// Whether the camera was chosen: by the person, or by the first read's Home fit.
    placed: bool,
    /// The pane's height in pixels: an orthographic view's least is the renderer's at that
    /// height (`views::least_view_height`). 1 before the first frame, so a camera clamped then
    /// takes the 1-row floor until that frame clamps it again.
    rows: u32,
    /// A view asked for, or a camera to go back to, given once the pane's size is known.
    asked: Option<Wanted>,
    /// What sketch mode adds to a fit.
    framing: Framing,
    /// A view transition under way: Home, Fit, a named view, a ViewCube click, or Look At
    /// easing to its view, `camera` the camera drawn.
    transition: Option<Transition>,
}

impl Default for ViewCamera {
    fn default() -> Self {
        ViewCamera {
            camera: HOME.camera(NO_BOX, 1, 1),
            perspective: false,
            placed: false,
            rows: 1,
            asked: None,
            framing: Framing::default(),
            transition: None,
        }
    }
}

impl ViewCamera {
    /// The camera: the one drawn.
    pub fn camera(&self) -> &Camera {
        &self.camera
    }

    /// Whether the view is perspective.
    pub fn perspective(&self) -> bool {
        self.perspective
    }

    /// Whether the camera has been chosen: by the person, a view asked, or the first read's
    /// Home. Until it is, the camera is a stand-in, fitted to nothing.
    pub fn placed(&self) -> bool {
        self.placed
    }

    /// The pane's height in pixels, as it was last [`sized`](Self::sized).
    pub fn rows(&self) -> u32 {
        self.rows
    }

    /// The camera the view is heading for: the view a transition under way eases to, or the
    /// camera, with none under way. A view asked and not yet given isn't in it.
    pub fn heading(&self) -> &Camera {
        self.transition
            .as_ref()
            .map_or(&self.camera, Transition::to)
    }

    /// The view transition under way, if one is: [`camera`](Self::camera) is the camera it
    /// has reached, the one drawn.
    pub fn transition(&self) -> Option<&Transition> {
        self.transition.as_ref()
    }

    /// The camera the view label names: the one drawn, but while a transition is under way
    /// the one it named before it began, as the prototype's label is written again only once
    /// its transition ends (interact.js's `onView`, called from `stepAnim` at its end).
    pub fn labelled(&self) -> &Camera {
        self.transition
            .as_ref()
            .map_or(&self.camera, Transition::labelled)
    }

    /// `ask`ed of the view: given once the pane's size is known
    /// ([`give_asked`](Self::give_asked)), in place of any asked before it that hasn't been.
    pub fn ask(&mut self, ask: ViewAsk) {
        self.asked = Some(Wanted::Ask(ask));
    }

    /// Back to `camera`, a camera the view had (the one before sketch mode turned it to its
    /// sketch): given as a view worked out whole is, eased to and raised to the least the
    /// bodies allow, in the projection the view has then, in place of any view asked before it
    /// that hasn't been given.
    pub fn return_to(&mut self, camera: Camera) {
        self.asked = Some(Wanted::Camera(camera));
    }

    /// What sketch mode adds to a fit from now on ([`Framing`]).
    pub fn frame_with(&mut self, framing: Framing) {
        self.framing = framing;
    }

    /// Looks through `camera` as it's given, at once, ending any transition under way. It may be
    /// under the least the bodies allow: a control's camera goes through
    /// [`moved`](Self::moved), which raises it.
    pub fn set(&mut self, camera: Camera) {
        self.transition = None;
        self.camera = camera;
        self.placed = true;
    }

    /// The first read's camera taken, if it gave one and none has been chosen yet; and the
    /// view placed from then on, whether or not it gave one.
    pub fn place(&mut self, camera: Option<Camera>) {
        if let Some(camera) = camera
            && !self.placed
        {
            self.camera = camera;
        }
        self.placed = true;
    }

    /// The view raised to the least that what's `drawn` allows, if it's under it
    /// ([`navigate::clamped`]): what's drawn has changed.
    pub fn clamp(&mut self, drawn: &[[[f64; 3]; 2]]) {
        self.camera = navigate::clamped(self.camera.clone(), self.rows, drawn.iter().copied());
    }

    /// The pane `rows` pixels high (1 at least): a taller pane's least is more, and the view
    /// raised to it.
    pub fn sized(&mut self, rows: u32, drawn: &[[[f64; 3]; 2]]) {
        let rows = rows.max(1);
        if rows != self.rows {
            self.rows = rows;
            self.clamp(drawn);
        }
    }

    /// The transition under way moved on to `now`, its app's clock ([`Motion::now`]): the
    /// camera where it has reached, or, once its time is up, the view it was asked for,
    /// exactly, and it ends. A press on the canvas (`pressed`) ends it while it's still moving,
    /// the camera left where it was last drawn, what the person pressed on; once its time is
    /// up, the press is on the view asked for. Each camera raised to the least the bodies
    /// allow, as every camera a control makes is ([`navigate::clamped`]), which leaves the view
    /// asked for, already raised, as it was unless the bodies changed meanwhile.
    pub fn advance(&mut self, now: f64, pressed: bool, drawn: &[[[f64; 3]; 2]]) {
        let Some(transition) = &self.transition else {
            return;
        };
        let camera = match transition.at(now) {
            Step::Moving(_) if pressed => {
                self.transition = None;
                return;
            }
            Step::Moving(camera) => camera,
            Step::Ended(camera) => {
                self.transition = None;
                camera
            }
        };
        self.camera = navigate::clamped(camera, self.rows, drawn.iter().copied());
    }

    /// The camera moved to `camera`, if a control made one, its view raised to the least the
    /// bodies allow if it's under it ([`navigate::clamped`]), at once, ending any transition
    /// under way where it had reached. Whether it was taken.
    pub fn moved(&mut self, camera: Option<Camera>, drawn: &[[[f64; 3]; 2]]) -> bool {
        let Some(camera) = camera else {
            return false;
        };
        self.set(navigate::clamped(camera, self.rows, drawn.iter().copied()));
        true
    }

    /// Zooms by `scroll` points toward `cursor`, in a view `height` points high: an
    /// orthographic zoom in stops at the least view the bodies allow, the point under the
    /// cursor kept. Whether the view moved.
    pub fn zoom(
        &mut self,
        scroll: f64,
        cursor: [f64; 2],
        height: f64,
        drawn: &[[[f64; 3]; 2]],
    ) -> bool {
        let mut scroll = scroll;
        if let Projection::Orthographic { view_height } = self.camera.projection {
            // The last frame's rows, not `height` (points): for the one frame after a resize
            // the floor is the old pane's, and the next frame's clamp raises it.
            let least = views::least_view_height(
                self.rows,
                views::reach(self.camera.target, drawn.iter().copied()),
            );
            // The most it may zoom in: to the least, at 200 points an octave.
            let most = -navigate::ZOOM_POINTS_PER_OCTAVE * libm::log2(least / view_height);
            if scroll > 0.0 && least > 0.0 {
                scroll = scroll.min(most.max(0.0));
            }
        }
        if scroll == 0.0 {
            return false;
        }
        let camera = navigate::zoom(&self.camera, scroll, cursor, height);
        self.moved(camera, drawn)
    }

    /// Moved by a drag of `dx` points rightward and `dy` down, in a view `height` points high, as
    /// `navigation` takes it: a drag up zooms in, about the view's centre. Whether the view moved.
    pub fn dragged(
        &mut self,
        navigation: Navigation,
        [dx, dy]: [f64; 2],
        height: f64,
        drawn: &[[[f64; 3]; 2]],
    ) -> bool {
        let camera = match navigation {
            Navigation::Orbit => navigate::orbit(&self.camera, dx, dy),
            Navigation::Pan => navigate::pan(&self.camera, dx, dy, height),
            Navigation::Zoom => return self.zoom(-dy, [0.0, 0.0], height, drawn),
        };
        self.moved(camera, drawn)
    }

    /// The view made perspective, or orthographic: at once, and if a transition is under way,
    /// its view, which it ends, so the view is the one asked for, in the projection asked.
    pub fn project(&mut self, perspective: bool, drawn: &[[[f64; 3]; 2]]) {
        let camera = navigate::projected(self.heading(), perspective);
        if self.moved(camera, drawn) {
            self.perspective = perspective;
        }
    }

    /// Whether a view (or a camera to go back to) is asked and not yet given.
    pub fn asked(&self) -> bool {
        self.asked.is_some()
    }

    /// The pane `size_px` pixels in size ([`sized`](Self::sized)), and what was asked of the
    /// view, if anything, given in it now ([`give`](Self::give)).
    pub fn give_asked(
        &mut self,
        fitted: Option<[[f64; 3]; 2]>,
        drawn: &[[[f64; 3]; 2]],
        size_px: [u32; 2],
        motion: Motion,
    ) {
        self.sized(size_px[1], drawn);
        match self.asked.take() {
            Some(Wanted::Ask(ask)) => self.give(ask, fitted, drawn, size_px, motion),
            Some(Wanted::Camera(camera)) => {
                let camera = navigate::projected(&camera, self.perspective);
                self.go_to(camera, drawn, motion);
            }
            None => {}
        }
    }

    /// The view `ask` asks for of `fitted`, the box of what the pane shows (if it shows
    /// anything), given now, in a pane `size_px` pixels in size, whose height the view is
    /// [`sized`](Self::sized) to first, moved to as `motion` says: clear of sketch mode's bands, in
    /// the view's projection. A named view and Look At of nothing, or
    /// of a box that has no extent to fit, are a cube's ([`NO_BOX`]); a fit of either leaves the
    /// view as it is.
    pub fn give(
        &mut self,
        ask: ViewAsk,
        fitted: Option<[[f64; 3]; 2]>,
        drawn: &[[[f64; 3]; 2]],
        size_px: [u32; 2],
        motion: Motion,
    ) {
        let [width, height] = size_px;
        self.sized(height, drawn);
        let inset = self.framing.inset;
        // The open sketch's geometry is fitted with what the pane shows.
        let fitted = views::joined(fitted.into_iter().chain(self.framing.sketch_box));
        let whole = |view: &dyn Fn([[f64; 3]; 2]) -> Option<Camera>| {
            view(fitted.unwrap_or(NO_BOX))
                .or_else(|| view(NO_BOX))
                .and_then(|camera| navigate::projected(&camera, self.perspective))
        };
        let camera = match ask {
            ViewAsk::Fit => fitted
                .and_then(|bounds| navigate::fit_in(&self.camera, bounds, width, height, inset)),
            ViewAsk::Named(view) => {
                whole(&|bounds| navigate::named_in(view, bounds, width, height, inset))
            }
            ViewAsk::LookAt { toward, up } => {
                whole(&|bounds| navigate::look_at(toward, up, bounds, width, height, inset))
            }
        };
        self.go_to(camera, drawn, motion);
    }

    /// The view worked out whole as `camera` (Home's, a fit's, a named view's, Look At's), if
    /// one was, raised to the least the bodies allow as [`moved`](Self::moved) raises it, and
    /// moved to as `motion` says: eased to from the camera as it is, from where any transition
    /// under way has reached (its label kept), or, for a jump or a camera already there,
    /// taken at once.
    fn go_to(&mut self, camera: Option<Camera>, drawn: &[[[f64; 3]; 2]], motion: Motion) {
        let Some(camera) = camera else {
            return;
        };
        let to = navigate::clamped(camera, self.rows, drawn.iter().copied());
        self.placed = true;
        let labelled = self.transition.take().map_or_else(
            || self.camera.clone(),
            |under_way| under_way.labelled().clone(),
        );
        if motion.seconds > 0.0 && to != self.camera {
            self.transition = Some(Transition::new(self.camera.clone(), to, labelled, motion));
        } else {
            self.camera = to;
        }
    }
}

/// Whether `problems`, a mesh read's of a named view, say that one can't fit the model: it has no
/// body, or one that wasn't measured or is past what a view takes in. The view was the app's own
/// ask, so nothing is said of it.
pub fn nothing_to_fit(problems: &Problems) -> bool {
    problems
        .errors()
        .iter()
        .any(|error| error.parameter() == Some("view"))
}

/// The box of a mesh's positions and edge points, if it has any: what's drawn of a body that
/// couldn't be measured.
pub fn extent(mesh: &Mesh) -> Option<[[f64; 3]; 2]> {
    views::joined(
        mesh.positions
            .iter()
            .chain(&mesh.edge_points)
            .map(|point| [*point, *point]),
    )
}

#[cfg(test)]
mod tests;
