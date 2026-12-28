//! The ViewCube as both apps draw it (docs/design/m5.0-app.md, section 8; docs/ux/fusion.md,
//! *ViewCube and Navigation Bar*): its faces, edges, and corners, what a camera sees of them,
//! and the parts of it a click takes, each with its named view, as plain places in points from
//! its middle ([`ViewCube`]). The looks are the prototype's (docs/design/m5-ui/js/viewport.js's
//! `buildCube` and `label`), its colours and sizes [`crate::theme`]'s; each app paints them, and
//! its menu's words are [`crate::words`]'.

use silico_core::views::{NAMED_VIEWS, NamedView};
use silico_protocol::vec3::dot;
use silico_protocol::{Camera, Frame};

use crate::navigate::screen_offset;
use crate::theme::{self, Rgba8};

/// A face of the ViewCube: its named view, its outward normal, and the way its label's
/// words run across it and the way their tops point, each a unit axis of the cube.
#[derive(Debug, Clone, Copy)]
pub struct CubeFace {
    pub view: NamedView,
    pub normal: [f64; 3],
    pub right: [f64; 3],
    pub up: [f64; 3],
}

/// The ViewCube's faces, each label lying as the prototype's textures do (viewport.js's
/// `buildCube`: three.js's `BoxGeometry` turned a quarter about x, so its +y face is the
/// top and its +z the front), read from outside the cube and upright from the face's own
/// view: the sides' words z up, the top's tops toward the back. The prototype's bottom view
/// looks with −y up, and its bottom's words read upright there, their tops toward the
/// front; the app's (`NamedView::up`) looks with +y up, so the bottom's tops are toward the
/// back here, or Bottom would show its own word upside down. Each face's `right × up` is
/// its normal.
pub const FACES: [CubeFace; 6] = [
    CubeFace {
        view: NamedView::Front,
        normal: [0.0, -1.0, 0.0],
        right: [1.0, 0.0, 0.0],
        up: [0.0, 0.0, 1.0],
    },
    CubeFace {
        view: NamedView::Back,
        normal: [0.0, 1.0, 0.0],
        right: [-1.0, 0.0, 0.0],
        up: [0.0, 0.0, 1.0],
    },
    CubeFace {
        view: NamedView::Left,
        normal: [-1.0, 0.0, 0.0],
        right: [0.0, -1.0, 0.0],
        up: [0.0, 0.0, 1.0],
    },
    CubeFace {
        view: NamedView::Right,
        normal: [1.0, 0.0, 0.0],
        right: [0.0, 1.0, 0.0],
        up: [0.0, 0.0, 1.0],
    },
    CubeFace {
        view: NamedView::Top,
        normal: [0.0, 0.0, 1.0],
        right: [1.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
    },
    CubeFace {
        view: NamedView::Bottom,
        normal: [0.0, 0.0, -1.0],
        right: [-1.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
    },
];

/// How far a face must face the view to be drawn: an edge-on face isn't.
const CUBE_FACE_SHOWN: f64 = 1e-9;

/// How far a face must face the view for its label to be drawn and its click taken.
const CUBE_FACE_LABELLED: f64 = 0.25;

/// How far a corner's view, or an edge's, must face the view for its click to be taken.
const CUBE_CORNER_SHOWN: f64 = 0.1;

/// The side of the square that takes a part's click, in points: about a face's middle, this
/// much of the ViewCube's side; about an edge's middle or a corner, this.
const CUBE_FACE_SIDE: f32 = 0.3 * theme::VIEW_CUBE_SIDE;
const CUBE_CORNER_SIDE: f32 = 12.0;

/// The cube's half side as a part of the ViewCube's side: the prototype's cube camera spans
/// 3.5 of the cube's units across the square it's drawn in, the cube 2 of them
/// (viewport.js's `buildCube`: `OrthographicCamera(-1.75, 1.75, 1.75, -1.75, …)` and
/// `BoxGeometry(2, 2, 2)`).
const CUBE_HALF_SIDE: f64 = 1.0 / 3.5;

/// The cube's axis stubs (viewport.js's `buildCube`, `ax`): from just outside its bottom
/// front left corner, 1.02 half sides from its centre on each axis, 1.4 half sides along x,
/// y, and z, each in its axis's colour, in the document's axes as the cube's faces are.
const CUBE_STUB_FROM: [f64; 3] = [-1.02, -1.02, -1.02];
const CUBE_STUB_LENGTH: f64 = 1.4;

/// Narrows `s`, an interval of s, to where c + m·s ≤ 0: false if nothing's left.
fn keep_where_not_above_zero(s: &mut [f64; 2], c: f64, m: f64) -> bool {
    if m > 0.0 {
        s[1] = s[1].min(-c / m);
    } else if m < 0.0 {
        s[0] = s[0].max(-c / m);
    } else if c > 0.0 {
        return false;
    }
    s[0] <= s[1]
}

/// The part of the segment from `from` to `from + along` (s from 0 to 1 along it) the cube
/// hides from a view looking along −`back`, as the cube is drawn, orthographic: where the
/// ray from the point toward the eye, along `back`, meets the cube (its points at most 1
/// from its centre on each axis). The cube is convex, so that's one interval of s, or none:
/// the s for which some t ≥ 0 puts `from + s·along + t·back` in the cube, each axis
/// bounding t from below and above by a line in s (or s itself, an axis the view is square
/// to), and every lower bound at most every upper one.
fn hidden_by_cube(from: [f64; 3], along: [f64; 3], back: [f64; 3]) -> Option<[f64; 2]> {
    let mut s = [0.0, 1.0];
    // t ≥ c + m·s, and t ≤ c + m·s, each as (c, m): t ≥ 0 first.
    let mut lower = vec![(0.0, 0.0)];
    let mut upper = Vec::new();
    for k in 0..3 {
        let (a, d, b) = (from[k], along[k], back[k]);
        if b == 0.0 {
            // −1 ≤ a + d·s ≤ 1.
            if !keep_where_not_above_zero(&mut s, a - 1.0, d)
                || !keep_where_not_above_zero(&mut s, -1.0 - a, -d)
            {
                return None;
            }
        } else {
            // a + d·s + t·b from −1 to 1: t between (−1 − a − d·s)/b and (1 − a − d·s)/b,
            // the lesser below, two lines in s of one slope.
            let slope = -d / b;
            let (one, other) = ((-1.0 - a) / b, (1.0 - a) / b);
            lower.push((one.min(other), slope));
            upper.push((one.max(other), slope));
        }
    }
    if upper.is_empty() {
        // No way to look along: nothing's hidden.
        return None;
    }
    for &(lc, lm) in &lower {
        for &(uc, um) in &upper {
            if !keep_where_not_above_zero(&mut s, lc - uc, lm - um) {
                return None;
            }
        }
    }
    Some(s)
}

/// The parts of the segment from `from` to `from + along` the cube doesn't hide from a view
/// looking along −`back` ([`hidden_by_cube`]), each by its s from 0 to 1: the whole, or what's
/// before and after the part it hides, each only if it's of some length.
fn seen_past_cube(from: [f64; 3], along: [f64; 3], back: [f64; 3]) -> Vec<[f64; 2]> {
    match hidden_by_cube(from, along, back) {
        None => vec![[0.0, 1.0]],
        Some([start, end]) => [[0.0, start], [end, 1.0]]
            .into_iter()
            .filter(|[a, b]| a < b)
            .collect(),
    }
}

/// A face's fill (viewport.js's `buildCube`).
fn cube_face_fill(view: NamedView) -> Rgba8 {
    match view {
        NamedView::Top => theme::VIEW_CUBE_TOP_FILL,
        NamedView::Bottom => theme::VIEW_CUBE_BOTTOM_FILL,
        NamedView::Front => theme::VIEW_CUBE_FRONT_FILL,
        NamedView::Back => theme::VIEW_CUBE_BACK_FILL,
        _ => theme::VIEW_CUBE_SIDE_FILL,
    }
}

/// An edge of the ViewCube: its two ends, corners of the cube (each coordinate ±1), and the
/// outward normals of the two faces it joins.
#[derive(Debug, Clone, Copy)]
pub struct CubeEdge {
    pub ends: [[f64; 3]; 2],
    pub faces: [[f64; 3]; 2],
}

/// The cube's twelve edges: for each axis, the four along it, from −1 to 1 on it.
pub fn cube_edges() -> impl Iterator<Item = CubeEdge> {
    (0..3).flat_map(|k| {
        let (a, b) = ((k + 1) % 3, (k + 2) % 3);
        [(1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (-1.0, 1.0)]
            .into_iter()
            .map(move |(sa, sb)| {
                let mut start = [0.0; 3];
                start[a] = sa;
                start[b] = sb;
                let mut end = start;
                start[k] = -1.0;
                end[k] = 1.0;
                let (mut one, mut other) = ([0.0; 3], [0.0; 3]);
                one[a] = sa;
                other[b] = sb;
                CubeEdge {
                    ends: [start, end],
                    faces: [one, other],
                }
            })
    })
}

/// The named views the ViewCube's edges and corners give, the edges' first: each between
/// two of its faces or three ([`NamedView::faces`]), in [`NAMED_VIEWS`]' order within each.
pub fn cube_points() -> impl Iterator<Item = NamedView> {
    let edges = NAMED_VIEWS.into_iter().filter(|view| view.faces() == 2);
    let corners = NAMED_VIEWS.into_iter().filter(|view| view.faces() == 3);
    edges.chain(corners)
}

/// A place on the screen, or how far to one, in points: x right, y down.
pub type Offset = [f32; 2];

/// A face of the ViewCube a camera sees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeenFace {
    pub view: NamedView,
    pub fill: Rgba8,
    /// Its middle, from the cube's; and how far one of its half sides moves across it, the way
    /// its label's words run, and down it. An orthographic view maps a face affinely, so a
    /// square on it is a parallelogram on the screen.
    pub centre: Offset,
    pub across: Offset,
    pub down: Offset,
    /// Whether it faces the view enough for its label to be drawn, and its click taken.
    pub labelled: bool,
}

/// A part of the ViewCube a click takes: the view it gives, and the square that takes it, by
/// its middle, from the cube's, and its side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubePart {
    pub view: NamedView,
    pub middle: Offset,
    pub side: f32,
}

/// The ViewCube as a camera sees it, turned as the camera is, [`theme::VIEW_CUBE_SIDE`] on a
/// side: each place in points from its middle.
#[derive(Debug, Clone, Copy)]
pub struct ViewCube {
    frame: Frame,
}

impl ViewCube {
    /// Points on the screen to a half side of a face seen square on.
    pub const HALF_SIDE: f64 = theme::VIEW_CUBE_SIDE as f64 * CUBE_HALF_SIDE;

    /// The cube `camera` sees; none for a camera that makes no frame ([`Camera::frame`]).
    pub fn seen_by(camera: &Camera) -> Option<ViewCube> {
        let frame = camera.frame().ok()?;
        Some(ViewCube { frame })
    }

    /// Where the cube's point (or along its direction) `v` is, in half sides.
    fn at(&self, v: [f64; 3]) -> Offset {
        screen_offset(&self.frame, v, Self::HALF_SIDE)
    }

    /// How far the unit normal, or view's direction, `v` faces the view: 1 straight at it, 0
    /// edge on.
    fn facing(&self, v: [f64; 3]) -> f64 {
        dot(v, self.frame.back)
    }

    /// The faces it shows.
    pub fn faces(&self) -> impl Iterator<Item = SeenFace> + '_ {
        FACES.into_iter().filter_map(move |face| {
            let faced = self.facing(face.normal);
            (faced > CUBE_FACE_SHOWN).then(|| SeenFace {
                view: face.view,
                fill: cube_face_fill(face.view),
                centre: self.at(face.normal),
                across: self.at(face.right),
                down: self.at(face.up.map(|c| -c)),
                labelled: faced > CUBE_FACE_LABELLED,
            })
        })
    }

    /// The edges of the faces it shows, each by its ends, drawn over them: each once, so one
    /// shared by two faces is no wider.
    pub fn edges(&self) -> impl Iterator<Item = [Offset; 2]> + '_ {
        cube_edges()
            .filter(move |edge| {
                let mut faces = edge.faces.iter();
                faces.any(|normal| self.facing(*normal) > CUBE_FACE_SHOWN)
            })
            .map(move |edge| edge.ends.map(|end| self.at(end)))
    }

    /// The axis stubs at its corner, drawn over its edges, each piece by its ends and in its
    /// axis's colour: but where the cube is in front of them (the prototype's are depth
    /// tested), and none seen end on, a point.
    pub fn stubs(&self) -> Vec<([Offset; 2], Rgba8)> {
        let mut pieces = Vec::new();
        for (k, colour) in [theme::AXIS_X, theme::AXIS_Y, theme::AXIS_Z]
            .into_iter()
            .enumerate()
        {
            let mut along = [0.0; 3];
            along[k] = CUBE_STUB_LENGTH;
            let point = |s: f64| {
                let mut p = CUBE_STUB_FROM;
                p[k] += s * along[k];
                self.at(p)
            };
            for [a, b] in seen_past_cube(CUBE_STUB_FROM, along, self.frame.back) {
                let ends = [point(a), point(b)];
                if ends[0] != ends[1] {
                    pieces.push((ends, colour));
                }
            }
        }
        pieces
    }

    /// The parts of it a click takes, a later one over an earlier where they meet: each face
    /// whose label it draws, at its middle; then each edge's view whose direction faces the view
    /// more than a tenth, at the edge's middle; then each corner's, at the corner, so a corner
    /// keeps its own square.
    pub fn parts(&self) -> Vec<CubePart> {
        let faces = self.faces().filter(|face| face.labelled);
        let faces = faces.map(|face| CubePart {
            view: face.view,
            middle: face.centre,
            side: CUBE_FACE_SIDE,
        });
        let points = cube_points().filter(|view| self.facing(view.direction()) > CUBE_CORNER_SHOWN);
        let points = points.map(|view| CubePart {
            view,
            middle: self.at(view.axes()),
            side: CUBE_CORNER_SIDE,
        });
        faces.chain(points).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// The faces' fills, typed from viewport.js's `names`: RIGHT and LEFT `#2c2b2b`, TOP
    /// `#363535`, BOTTOM `#212121`, FRONT `#303030`, BACK `#262626`.
    #[test]
    fn each_faces_fill_is_the_prototypes() {
        for (view, hex) in [
            (NamedView::Right, 0x2c2b2b),
            (NamedView::Left, 0x2c2b2b),
            (NamedView::Top, 0x363535),
            (NamedView::Bottom, 0x212121),
            (NamedView::Front, 0x303030),
            (NamedView::Back, 0x262626),
        ] {
            assert_eq!(cube_face_fill(view), theme::rgba8(hex), "{view:?}");
        }
    }

    /// What the front view sees, by hand. From −y, z up, right is x: the front face alone,
    /// square on, its middle the cube's and its half side 92/3.5 = 26.2857 points across and
    /// down; its four edges; X's stub, from 1.02 half sides left and below, 1.4 long, and Z's,
    /// Y's end on, so none; and the parts a click takes, the front's, 0.3 of 92 on a side, and
    /// at its rim its four edges' and four corners', whose views face it by 1/√2 and 1/√3, every
    /// other one's by nothing.
    #[test]
    fn the_front_view_sees_the_front_face_its_edges_and_the_parts_at_its_rim() {
        let camera = Camera {
            projection: silico_protocol::Projection::Orthographic { view_height: 80.0 },
            eye: [0.0, -100.0, 0.0],
            target: [0.0; 3],
            up: [0.0, 0.0, 1.0],
        };
        let near = |got: Offset, want: [f64; 2]| {
            (0..2).all(|k| (f64::from(got[k]) - want[k] * 92.0 / 3.5).abs() < 1e-4)
        };
        let cube = ViewCube::seen_by(&camera).unwrap();
        let faces: Vec<SeenFace> = cube.faces().collect();
        assert_eq!(faces.len(), 1, "{faces:?}");
        let front = faces[0];
        assert_eq!((front.view, front.labelled), (NamedView::Front, true));
        assert!(near(front.centre, [0.0, 0.0]), "{front:?}");
        assert!(near(front.across, [1.0, 0.0]), "{front:?}");
        assert!(near(front.down, [0.0, 1.0]), "{front:?}");
        let edges: Vec<[Offset; 2]> = cube.edges().collect();
        assert_eq!(edges.len(), 4, "{edges:?}");
        for end in edges.iter().flatten() {
            assert!(near(end.map(f32::abs), [1.0, 1.0]), "{edges:?}");
        }
        let stubs = cube.stubs();
        assert_eq!(stubs.len(), 2, "{stubs:?}");
        for ((ends, colour), (end, axis)) in stubs.into_iter().zip([
            ([0.38, 1.02], theme::AXIS_X),
            ([-1.02, -0.38], theme::AXIS_Z),
        ]) {
            assert!(near(ends[0], [-1.02, 1.02]), "{ends:?}");
            assert!(near(ends[1], end), "{ends:?}");
            assert_eq!(colour, axis);
        }
        let parts = cube.parts();
        assert_eq!(parts[0].view, NamedView::Front);
        assert!((parts[0].side - 27.6).abs() < 1e-4, "{parts:?}");
        let rim: Vec<(&str, f32)> = parts[1..].iter().map(|p| (p.view.name(), p.side)).collect();
        assert_eq!(rim.len(), 8, "{rim:?}");
        for part in &parts[1..] {
            let [x, y, z] = part.view.axes();
            assert_eq!(y, -1.0, "{part:?}");
            assert!(near(part.middle, [x, -z]), "{part:?}");
            assert_eq!(part.side, 12.0);
        }
        // The eye at its target makes no frame: no cube.
        let nowhere = Camera {
            eye: camera.target,
            ..camera
        };
        assert!(ViewCube::seen_by(&nowhere).is_none());
    }

    /// Raised from the front, the top faces the view by the sine of how far: 0.1987 at 0.2
    /// radians, drawn but neither labelled nor clicked, and 0.2955 at 0.3, both. Its edge with
    /// the back, whose view is (0, 1, 1)/√2, by the sine of how far past π/4: over a tenth from
    /// 0.8856 radians, its click taken from then.
    #[test]
    fn a_face_is_labelled_and_clicked_past_a_quarter_and_a_corner_past_a_tenth() {
        let seen = |eye: [f64; 3]| {
            ViewCube::seen_by(&Camera {
                projection: silico_protocol::Projection::Orthographic { view_height: 80.0 },
                eye,
                target: [0.0; 3],
                up: [0.0, 0.0, 1.0],
            })
            .unwrap()
        };
        let from = |angle: f64| seen([0.0, -100.0 * libm::cos(angle), 100.0 * libm::sin(angle)]);
        let top = |cube: &ViewCube| cube.faces().find(|f| f.view == NamedView::Top);
        let takes =
            |cube: &ViewCube, name: &str| cube.parts().iter().any(|part| part.view.name() == name);
        let low = from(0.2);
        assert_eq!(top(&low).map(|f| f.labelled), Some(false));
        assert!(!takes(&low, "top"));
        let high = from(0.3);
        assert_eq!(top(&high).map(|f| f.labelled), Some(true));
        assert!(takes(&high, "top"));
        assert!(!takes(&from(0.88), "top_back"));
        assert!(takes(&from(0.89), "top_back"));
        // At a tenth itself it isn't taken: from 7 back and 1 up, the top's edges with the sides,
        // (±1, 0, 1)/√2, each face the view by 1/√50 · 1/√2 = 1/10, and at this eye by the double
        // 0.1.
        let (at, past) = (seen([0.0, -7.7, 1.1]), seen([0.0, -7.7, 1.100_001]));
        for view in [NamedView::TopLeft, NamedView::TopRight] {
            assert_eq!(at.facing(view.direction()), CUBE_CORNER_SHOWN);
            assert!(!takes(&at, view.name()));
            assert!(takes(&past, view.name()));
        }
    }

    /// Each face's label reads from outside the cube (its right × up is its normal) and
    /// upright from the face's own named view as the core gives it: its normal the view's
    /// way, its up the view's up, its right the view's right (the up × that way).
    #[test]
    fn each_cube_faces_label_reads_upright_from_its_own_view() {
        use silico_protocol::vec3::cross;
        let mut views: Vec<NamedView> = FACES.iter().map(|face| face.view).collect();
        for face in FACES {
            let view = face.view;
            assert_eq!(cross(face.right, face.up), face.normal, "{view:?}");
            assert_eq!(view.direction(), face.normal, "{view:?}");
            assert_eq!(view.up(), face.up, "{view:?}");
            assert_eq!(cross(view.up(), view.direction()), face.right, "{view:?}");
        }
        // The six faces, each once.
        views.sort_by_key(|view| view.name());
        views.dedup();
        assert_eq!(views.len(), 6);
    }

    /// Its faces', its edges', and its corners' views: all 26 named views, each once; and the
    /// edges' before the corners', so that a corner's square, taken later, wins where they meet.
    #[test]
    fn every_named_view_is_a_part_of_the_cube_once_a_corners_after_an_edges() {
        let mut offered: Vec<NamedView> = FACES.iter().map(|face| face.view).collect();
        offered.extend(cube_points());
        assert_eq!(offered.len(), 26);
        let distinct: BTreeSet<NamedView> = offered.iter().copied().collect();
        assert_eq!(distinct, NAMED_VIEWS.into_iter().collect::<BTreeSet<_>>());
        let joined: Vec<usize> = cube_points().map(|view| view.faces()).collect();
        assert_eq!(joined, [[2; 12].as_slice(), &[3; 8]].concat());
        // Each edge's view is the middle of its ends, and each end a corner's.
        let at = |place: [f64; 3]| cube_points().filter(|view| view.axes() == place).count();
        for CubeEdge { ends, .. } in cube_edges() {
            let [start, end] = ends;
            assert_eq!(at(std::array::from_fn(|k| (start[k] + end[k]) / 2.0)), 1);
            assert_eq!(ends.map(at), [1, 1]);
        }
    }

    /// The cube's edges: its twelve, each once, along one axis from −1 to 1 at two corners,
    /// between the two faces whose normals are its other two coordinates.
    #[test]
    fn the_cubes_edges_are_its_twelve_each_once_between_the_faces_it_joins() {
        let mut seen = BTreeSet::new();
        let mut along = [0; 3];
        for CubeEdge {
            ends: [start, end],
            faces: [one, other],
        } in cube_edges()
        {
            let moving: Vec<usize> = (0..3).filter(|&k| start[k] != end[k]).collect();
            assert_eq!(moving.len(), 1, "{start:?} {end:?}");
            let k = moving[0];
            along[k] += 1;
            assert_eq!((start[k], end[k]), (-1.0, 1.0));
            assert!(start.iter().chain(&end).all(|c| c.abs() == 1.0));
            assert_ne!(one, other);
            for normal in [one, other] {
                let nonzero: Vec<usize> = (0..3).filter(|&a| normal[a] != 0.0).collect();
                assert_eq!(nonzero.len(), 1, "{normal:?}");
                let a = nonzero[0];
                assert_ne!(a, k);
                assert_eq!(normal[a], start[a], "{normal:?} at {start:?}");
            }
            assert!(seen.insert((start.map(f64::to_bits), end.map(f64::to_bits))));
            // The midpoint of its ends, their mean: on the axis it runs along 0, and on the
            // others its faces' ±1, their normals' sum.
            let midpoint: [f64; 3] = std::array::from_fn(|a| (start[a] + end[a]) / 2.0);
            let sum: [f64; 3] = std::array::from_fn(|a| one[a] + other[a]);
            assert_eq!(sum, midpoint, "{start:?} {end:?}");
        }
        assert_eq!(seen.len(), 12);
        assert_eq!(along, [4, 4, 4]);
    }

    /// `got` is the interval `want`, each end to 1e-12.
    #[track_caller]
    fn same_interval(got: Option<[f64; 2]>, want: [f64; 2]) {
        let got = got.unwrap_or_else(|| panic!("nothing hidden, against {want:?}"));
        assert!(
            (got[0] - want[0]).abs() < 1e-12 && (got[1] - want[1]).abs() < 1e-12,
            "{got:?} against {want:?}"
        );
    }

    /// The axis stubs, from (−1.02, −1.02, −1.02), 1.4 along each axis, hidden where the
    /// ray from a point toward the eye meets the cube, by hand. From the home view's way,
    /// (1, −1, 1)/√3, the x stub's point (−1.02 + 1.4·s, −1.02, −1.02) moves to y < −1 toward
    /// the eye, never in the cube: seen whole, as is the z stub. The y stub's (−1.02, y,
    /// −1.02) moves by u = t/√3 to (−1.02 + u, y − u, −1.02 + u): in the cube for u from 0.02
    /// to 2.02 and from y − 1 to y + 1, some u for y + 1 ≥ 0.02, so hidden from y = −0.98,
    /// s = 0.04/1.4 = 1/35, to its end, and seen from 0 to 1/35. From the back and above,
    /// (0, 1, 1)/√2, the x stub moves by u = t/√2 to (x, −1.02 + u, −1.02 + u), in the cube
    /// for u from 0.02 to 2.02 if its x is too, from s = 0.02/1.4 = 1/70: seen from 0 to
    /// 1/70. Square on from the front, (0, −1, 0), each stub's point moves away from the
    /// cube, or stays 0.02 outside it: none hidden.
    #[test]
    fn the_cubes_axis_stubs_are_hidden_where_the_cube_is_in_front_of_them() {
        let third = 1.0 / 3f64.sqrt();
        let home = [third, -third, third];
        let stub = |k: usize| {
            let mut along = [0.0; 3];
            along[k] = CUBE_STUB_LENGTH;
            along
        };
        assert_eq!(CUBE_STUB_FROM, [-1.02; 3]);
        assert_eq!(CUBE_STUB_LENGTH, 1.4);
        assert_eq!(hidden_by_cube(CUBE_STUB_FROM, stub(0), home), None);
        assert_eq!(hidden_by_cube(CUBE_STUB_FROM, stub(2), home), None);
        same_interval(
            hidden_by_cube(CUBE_STUB_FROM, stub(1), home),
            [1.0 / 35.0, 1.0],
        );
        assert_eq!(seen_past_cube(CUBE_STUB_FROM, stub(0), home), [[0.0, 1.0]]);
        let seen = seen_past_cube(CUBE_STUB_FROM, stub(1), home);
        assert_eq!(seen.len(), 1, "{seen:?}");
        assert_eq!(seen[0][0], 0.0);
        assert!((seen[0][1] - 1.0 / 35.0).abs() < 1e-12, "{seen:?}");
        let half = 1.0 / 2f64.sqrt();
        let back_above = [0.0, half, half];
        same_interval(
            hidden_by_cube(CUBE_STUB_FROM, stub(0), back_above),
            [1.0 / 70.0, 1.0],
        );
        for k in 0..3 {
            assert_eq!(
                hidden_by_cube(CUBE_STUB_FROM, stub(k), [0.0, -1.0, 0.0]),
                None,
                "{k}"
            );
        }
        // A segment through the cube's middle, along x at y = z = 0 from −2 to 2, seen from
        // the front: hidden where it's in the cube, x from −1 to 1, s from 1/4 to 3/4, and
        // seen either side of that.
        let through = ([-2.0, 0.0, 0.0], [4.0, 0.0, 0.0]);
        same_interval(
            hidden_by_cube(through.0, through.1, [0.0, -1.0, 0.0]),
            [0.25, 0.75],
        );
        assert_eq!(
            seen_past_cube(through.0, through.1, [0.0, -1.0, 0.0]),
            [[0.0, 0.25], [0.75, 1.0]]
        );
        // The same segment 0.5 in front of the cube: never hidden.
        assert_eq!(
            hidden_by_cube([-2.0, -1.5, 0.0], [4.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
            None
        );
        // And 0.5 behind it: hidden where the cube's in front, s from 1/4 to 3/4.
        same_interval(
            hidden_by_cube([-2.0, 1.5, 0.0], [4.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
            [0.25, 0.75],
        );
    }

    /// The cube's far face and its own faces, by hand. Along y at x = z = 0, from y = 1.5
    /// to 5, seen from (0.6, −0.8, 0): a point (0, y, 0) moves to (0.6t, y − 0.8t, 0) toward
    /// the eye, reaching the cube's far face, y = 1, at t = (y − 1)/0.8, and leaving it by
    /// its side, x = 1, at t = 1/0.6: hidden while (y − 1)/0.8 ≤ 5/3, to y = 7/3, s =
    /// (7/3 − 3/2)/3.5 = 5/21, and seen past that. The cube is closed: behind it from the
    /// front, along x from −2 to 2 at y = 1.5, a segment in the plane of its top face, z = 1,
    /// or its bottom's, z = −1, is hidden where the cube's in front, s from 1/4 to 3/4; one
    /// 0.5 above it or below it, never.
    #[test]
    fn the_cube_hides_a_segment_as_far_as_its_far_face_and_its_closed_faces_reach() {
        same_interval(
            hidden_by_cube([0.0, 1.5, 0.0], [0.0, 3.5, 0.0], [0.6, -0.8, 0.0]),
            [0.0, 5.0 / 21.0],
        );
        let seen = seen_past_cube([0.0, 1.5, 0.0], [0.0, 3.5, 0.0], [0.6, -0.8, 0.0]);
        assert_eq!(seen.len(), 1, "{seen:?}");
        assert!((seen[0][0] - 5.0 / 21.0).abs() < 1e-12, "{seen:?}");
        assert_eq!(seen[0][1], 1.0);
        let front = [0.0, -1.0, 0.0];
        for z in [1.0, -1.0] {
            same_interval(
                hidden_by_cube([-2.0, 1.5, z], [4.0, 0.0, 0.0], front),
                [0.25, 0.75],
            );
        }
        for z in [1.5, -1.5] {
            assert_eq!(
                hidden_by_cube([-2.0, 1.5, z], [4.0, 0.0, 0.0], front),
                None,
                "{z}"
            );
        }
    }
}
