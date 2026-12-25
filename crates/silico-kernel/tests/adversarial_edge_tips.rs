//! break-it: an edge's two sides (`silico_kernel::edge_sides`) at a tip, where a surface closes
//! to a point, and beside one, from the origin out to the ends of a document's coordinates.
//! There its two directions are nothing or in line, and beside it so small that the rounding of
//! its own coordinates turns them. Cusps from 20 mm wide to a hundredth, flat and twisted, and
//! some whose poles are a rounding apart; long walls with short tips, a patch's and smoothed
//! lofts'; a tip under an offset; and bodies made far off and moved back. Every answer is right to
//! what `EdgeSides` promises, or there's none: `SidesTrouble::NoNormal`. Every expected value is by
//! hand, named where it's used, a smoothed loft's from its own poles, as FreeCAD reads them.

use super::cube_elements::{edge_at, edge_where, trouble};
use super::geometry::{apply, rotation};
use super::oracle::freecad;

use std::path::Path;

use silico_core::simulation::inside_angle;
use silico_kernel::{
    Curve, FaceRegions, LoftPart, Region, Shape, SketchPlane, describe_whole, edge_sides,
    from_text_brep, loft, make_faces, to_brep, translate,
};
use silico_protocol::vec3::{cross, dot, normalize, sub};
use silico_protocol::{EdgeCurve, SidesTrouble, Surface};

const PI: f64 = std::f64::consts::PI;

/// How near an angle inside the body is: each of its two normals within a hundredth of a degree.
const PROMISED: f64 = 0.02;

/// The origin, and 100 mm, a metre, 100 m, and a kilometre from it, and the far corner of what a
/// document's coordinates may be (`MAX_LENGTH`), room left for a body a metre long.
const PLACES: [[f64; 3]; 6] = [
    [0.0; 3],
    [60.0, 64.0, 48.0],
    [600.0, 640.0, 480.0],
    [6e4, 6.4e4, 4.8e4],
    [6e5, 6.4e5, 4.8e5],
    [9.98e5, 9.98e5, 9.98e5],
];

/// A Bézier patch's poles, a row for each along u.
type Poles = Vec<Vec<[f64; 3]>>;

/// What a patch is besides its poles: by default a Bézier one, and as FreeCAD makes it.
#[derive(Debug, Clone, Copy, Default)]
struct Kind {
    /// The surface that far off the patch along its normal, in its place.
    offset: Option<f64>,
    /// A spline of this degree along u, its knots even and each once, in place of a Bézier one.
    degree: Option<usize>,
    /// The weight of its second row, the others' 1.
    weight: Option<f64>,
    /// How near two points are one to the body, everywhere.
    tolerance: Option<f64>,
}

/// The solid swept by `way` from the face of each patch of `bodies`, one FreeCAD making them all.
fn swept(bodies: &[(Poles, [f64; 3])], kind: Kind) -> Vec<Shape> {
    let (rows, ways): (Vec<_>, Vec<_>) = bodies.iter().cloned().unzip();
    let more = [
        kind.offset
            .map(|by| format!("patch = Part.OffsetSurface(patch, {by:?})")),
        Some("body = patch.toShape().extrude(App.Vector(*way))".to_owned()),
        kind.tolerance.map(|t| format!("body.fixTolerance({t:?})")),
    ];
    let make = match kind.degree {
        Some(degree) => format!(
            "spans = len(poles) - {degree}\n\
             \x20   ends = [{degree} + 1]\n\
             \x20   mults = ends + [1] * (spans - 1) + ends\n\
             \x20   knots = [i / spans for i in range(spans + 1)]\n\
             \x20   high = len(poles[0])\n\
             \x20   patch = Part.BSplineSurface()\n\
             \x20   rows = [[App.Vector(*pole) for pole in row] for row in poles]\n\
             \x20   patch.buildFromPolesMultsKnots(rows, mults, [high, high], knots, [0.0, 1.0], \
             False, False, {degree}, high - 1)"
        ),
        None => "patch = Part.BezierSurface()\n\
             \x20   patch.increase(len(poles) - 1, len(poles[0]) - 1)\n\
             \x20   for i, row in enumerate(poles):\n\
             \x20       for j, pole in enumerate(row):\n\
             \x20           patch.setPole(i + 1, j + 1, App.Vector(*pole))"
            .to_owned(),
    };
    let weigh = kind
        .weight
        .map(|w| format!("for j in range(len(poles[0])): patch.setWeight(2, j + 1, {w:?})"));
    let steps: Vec<_> = [Some(make), weigh]
        .into_iter()
        .chain(more)
        .flatten()
        .collect();
    shapes(&format!(
        "for poles, way in zip({rows:?}, {ways:?}):\n\
         \x20   {}\n\
         \x20   made.append(body)\n",
        steps.join("\n    ")
    ))
}

/// The shapes a FreeCAD's `script` puts in `made`.
fn shapes(script: &str) -> Vec<Shape> {
    let made = freecad(&format!(
        "import json, Part, FreeCAD as App\n\
         V = App.Vector\n\
         made = []\n\
         {script}\
         print(\"SILICO_ORACLE \" + json.dumps([one.exportBrepToString() for one in made]))\n"
    ));
    made.as_array()
        .unwrap()
        .iter()
        .map(|text| from_text_brep(text.as_str().unwrap().as_bytes()).unwrap())
        .collect()
}

/// A body turned about (1, 2, 3) by `turn` degrees, then moved to `place`.
#[derive(Debug, Clone, Copy)]
struct Put {
    turn: f64,
    place: [f64; 3],
}

impl Put {
    /// Eight turns at each of `PLACES`.
    fn all() -> impl Iterator<Item = Put> {
        PLACES.into_iter().flat_map(|place| {
            (1..=8).map(move |k| Put {
                turn: 20.0 * f64::from(k),
                place,
            })
        })
    }

    fn point(&self, p: [f64; 3]) -> [f64; 3] {
        apply(&rotation([1.0, 2.0, 3.0], self.turn), p, self.place)
    }

    /// Whether it's no farther than `far` from the origin, on each axis.
    fn within(&self, far: f64) -> bool {
        self.place.iter().all(|&c| c < 0.9 * far)
    }

    /// The patch of `poles` there, and the way z goes there, `up` long.
    fn body(&self, poles: &Poles, up: f64) -> (Poles, [f64; 3]) {
        let way = apply(
            &rotation([1.0, 2.0, 3.0], self.turn),
            [0.0, 0.0, up],
            [0.0; 3],
        );
        let put = |row: &Vec<[f64; 3]>| row.iter().map(|&p| self.point(p)).collect();
        (poles.iter().map(put).collect(), way)
    }
}

/// What was asked and what came of it, kept until all of it has been: how many answers were
/// right, and what's wrong of the rest.
struct Asked {
    /// How near an answer is that's right.
    near: f64,
    right: u32,
    wrong: Vec<String>,
}

impl Asked {
    fn within(near: f64) -> Self {
        Asked {
            near,
            right: 0,
            wrong: vec![],
        }
    }

    /// Asks `edge`'s angle at `at`: `want` by hand, or, unless it `must` be told, none at all.
    fn angle(
        &mut self,
        what: &str,
        (shape, edge): (&Shape, u32),
        at: [f64; 3],
        want: f64,
        must: bool,
    ) {
        let got = match edge_sides(shape, edge, at) {
            Ok(sides) => match inside_angle(&sides) {
                Some(angle) if (angle - want).abs() <= self.near => {
                    self.right += 1;
                    return;
                }
                angle => format!("{angle:?}"),
            },
            Err(_) => match trouble(shape, edge, at) {
                SidesTrouble::NoNormal { .. } | SidesTrouble::NoDirection if !must => return,
                trouble => format!("{trouble:?}"),
            },
        };
        self.wrong.push(format!("{what}: {got}, not {want}"));
    }

    #[track_caller]
    fn all_right(self) {
        assert!(
            self.wrong.is_empty(),
            "{} right, {} wrong:\n{}",
            self.right,
            self.wrong.len(),
            self.wrong.join("\n")
        );
        assert!(self.right > 0);
    }
}

/// The points along a side to ask at, by how far each is along x from the tip: at it, a hair off
/// it to 2 µm, and by its middle, `middle`.
fn beside(middle: f64) -> impl Iterator<Item = f64> {
    [0.0, 2e-6, 4e-6, 2e-5, 2e-4, 2e-3, 0.3, 1.0]
        .into_iter()
        .map(move |x| if x < 0.1 { x } else { x * middle })
}

#[test]
fn a_cusp_of_any_width_has_its_right_angle_all_the_way_to_its_tip_wherever_it_is() {
    // The flat leaf x = vw, y = v²w, w from one width to the other: a point at v = 0, which its
    // two long sides, y = x²/w, leave together. Swept up square to it, so a right angle all
    // along both, the tip among it. At x along a side the leaf is some x² wide, less than its
    // coordinates' rounding for a good way off the tip. All are told but, at the far corner,
    // the two no wider than a ninth of a millimetre.
    let row = |w: f64| vec![[0.0; 3], [w / 2.0, 0.0, 0.0], [w, w, 0.0]];
    let mut asked = Asked::within(PROMISED);
    for (low, high) in [(10.0, 20.0), (1.0, 1.1), (0.1, 0.11), (0.01, 0.02)] {
        let leaf = vec![row(low), row(high)];
        let bodies: Vec<_> = Put::all().map(|put| put.body(&leaf, 4.0)).collect();
        for (put, shape) in Put::all().zip(swept(&bodies, Kind::default())) {
            for w in [low, high] {
                let side = edge_at(&shape, put.point([w / 2.0, w / 4.0, 0.0]));
                for x in beside(w / 2.0) {
                    let what = format!("{low} to {high}, {w}'s, {x} along, {put:?}");
                    let must = high > 0.2 || put.within(1e6);
                    let at = put.point([x, x * x / w, 0.0]);
                    asked.angle(&what, (&shape, side), at, 90.0, must);
                }
            }
        }
    }
    asked.all_right();
}

#[test]
fn a_cusp_whose_own_poles_are_a_rounding_apart_has_its_right_angle() {
    // The leaf of degree 5 across, as an approximated wall is, and every other pole at its tip a
    // step up along each axis, as rounding leaves them: 1.2e-10 mm far out. So Du doesn't come
    // to nothing at the tip, but to what's five times that, any way, and where the leaf is
    // 1e-6 mm wide that turns the normal by 6e-4 of a radian, 0.03°.
    let mut asked = Asked::within(PROMISED);
    for (low, high) in [(10.0, 20.0), (1.0, 1.1), (0.1, 0.2)] {
        let row = |i: u32| {
            let w = low + (high - low) * f64::from(i) / 5.0;
            vec![[0.0; 3], [w / 2.0, 0.0, 0.0], [w, w, 0.0]]
        };
        let leaf = (0..=5).map(row).collect();
        let bodies: Vec<_> = Put::all()
            .map(|put| {
                let (mut poles, way) = put.body(&leaf, 4.0);
                for row in poles.iter_mut().skip(1).step_by(2) {
                    row[0] = row[0].map(f64::next_up);
                }
                (poles, way)
            })
            .collect();
        for (put, shape) in Put::all().zip(swept(&bodies, Kind::default())) {
            for w in [low, high] {
                let side = edge_at(&shape, put.point([w / 2.0, w / 4.0, 0.0]));
                for x in beside(w / 2.0) {
                    let what = format!("{low} to {high}, {w}'s, {x} along, {put:?}");
                    let must = high > 0.2 || put.within(1e6);
                    let at = put.point([x, x * x / w, 0.0]);
                    asked.angle(&what, (&shape, side), at, 90.0, must);
                }
            }
        }
    }
    asked.all_right();
}

#[test]
fn a_twisted_tip_has_the_angle_it_starts_at() {
    // y = 10uv^k and z = 10uv^k (s + mv) over x = 10v: a point at v = 0 for k = 1 and a cusp
    // for k = 2, and along its side on the x axis the patch goes up as (1, s + mv) on y. It
    // stands with the wall y = 0, up z: 90° less arctan(s + mv) inside.
    let mut asked = Asked::within(PROMISED);
    for (k, s, m) in [(1, 0.0, 1.0), (1, 0.5, 3.0), (2, 0.5, 3.0)] {
        // v^k is the pole k of degree k + 1, k + 1 of them over; v^(k+1), its last.
        let row = |u: f64| -> Vec<[f64; 3]> {
            (0..=k + 1)
                .map(|j| {
                    let x = 10.0 * f64::from(j) / f64::from(k + 1);
                    let (y, more) = match j {
                        j if j < k => (0.0, 0.0),
                        j if j == k => (10.0 * u / f64::from(k + 1), 0.0),
                        _ => (10.0 * u, 10.0 * u * m),
                    };
                    [x, y, y * s + more]
                })
                .collect()
        };
        let patch = vec![row(0.0), row(1.0)];
        let bodies: Vec<_> = Put::all().map(|put| put.body(&patch, 20.0)).collect();
        for (put, shape) in Put::all().zip(swept(&bodies, Kind::default())) {
            let side = edge_at(&shape, put.point([5.0, 0.0, 0.0]));
            for x in beside(5.0) {
                let want = 90.0 - libm::atan(s + m * x / 10.0) * 180.0 / PI;
                let what = format!("{k} {s} {m}, {x} along, {put:?}");
                asked.angle(&what, (&shape, side), put.point([x, 0.0, 0.0]), want, true);
            }
        }
    }
    asked.all_right();
}

#[test]
fn a_long_walls_short_tip_is_read_at_the_tip_and_not_past_it() {
    // A patch `long` a side whose first poles are `tip` from its point: along its side on the x
    // axis, x = 2·tip·v(1 − v) + long·v², it leaves for its other as
    // (0, 2·tip(1 − v) + long·v, −2·tip(1 − v)). So with the wall y = 0 it's 135° inside at the
    // tip, and nearly 90° by the time long·v is past the tip. The other side leaves the tip
    // along (1, 1, −1), its wall out along (−1, 1, 0) and the patch along (0, −1, −1): 60°.
    // The patch a metre long whose poles are 0.1 from its tip has turned by half of its 45° past
    // 90° within 1.4e-4 mm, so it's told to a metre from the origin, on the side that bends the
    // less; and the one 100 mm long and 0.01, as far in a tenth of the way, needn't be.
    let mut asked = Asked::within(PROMISED);
    for (long, tip) in [(1000.0, 0.1), (100.0, 0.01), (100.0, 1.0), (1000.0, 1.0)] {
        let patch = vec![
            vec![[0.0; 3], [tip, 0.0, 0.0], [long, 0.0, 0.0]],
            vec![[0.0; 3], [tip, tip, -tip], [long, long, 0.0]],
        ];
        let bodies: Vec<_> = Put::all().map(|put| put.body(&patch, 4.0)).collect();
        for (put, shape) in Put::all().zip(swept(&bodies, Kind::default())) {
            let along = |v: f64| 2.0 * tip * v * (1.0 - v) + long * v * v;
            let (metre, near) = (put.within(1e3), put.within(1e5));
            let side = edge_at(&shape, put.point([along(0.5), 0.0, 0.0]));
            for v in [0.0, 1e-7, 1e-6, 1e-5, 1e-4, 1e-2, 0.5] {
                let down = 2.0 * tip * (1.0 - v);
                let want = 90.0 + libm::atan2(down, down + long * v) * 180.0 / PI;
                let what = format!("{tip} of {long}, {v} along, {put:?}");
                let must = near
                    && if tip == 1.0 {
                        true
                    } else {
                        long == 1000.0 && metre
                    };
                asked.angle(
                    &what,
                    (&shape, side),
                    put.point([along(v), 0.0, 0.0]),
                    want,
                    must,
                );
            }
            let (across, down) = (along(0.5), -tip / 2.0);
            let other = edge_at(&shape, put.point([across, across, down]));
            let what = format!("{tip} of {long}, the other side, {put:?}");
            asked.angle(&what, (&shape, other), put.place, 60.0, tip == 1.0 && near);
        }
    }
    asked.all_right();
}

/// A square of half-width `half` about the z axis, at height `z`, `place` its origin.
fn square(half: f64, z: f64, place: [f64; 3]) -> Shape {
    let corners = [[-half, -half], [half, -half], [half, half], [-half, half]]
        .map(|[x, y]| [x + place[0], y + place[1]]);
    let outer = (0..4)
        .map(|i| Curve::Line {
            start: corners[i],
            end: corners[(i + 1) % 4],
        })
        .collect();
    let regions = vec![Region {
        outer,
        holes: vec![],
    }];
    let face = make_faces(&FaceRegions {
        plane: SketchPlane::Xy,
        regions,
    })
    .unwrap()
    .shape;
    translate(&face, [0.0, 0.0, z + place[2]]).unwrap().shape
}

/// How each spline wall of each of `lofts` starts at the loft's point and where it ends, as
/// FreeCAD reads the body: for the wall's two sides, their first pole, their second, and their
/// last.
fn walls(lofts: &[Shape], named: &str) -> Vec<Vec<[[[f64; 3]; 3]; 2]>> {
    let paths: Vec<_> = (0..lofts.len())
        .map(|i| Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{named}-{i}.bin")))
        .collect();
    for (path, loft) in paths.iter().zip(lofts) {
        std::fs::write(path, to_brep(loft).unwrap()).unwrap();
    }
    // Silico's bytes are OCCT's and a check of them, four long. OCCT's end with how the body is
    // turned, a byte, which of the shapes it is, counted from the last, and where it's put; and
    // FreeCAD's with which, counted from the first, where, and how, four bytes each.
    let read = freecad(&format!(
        "import json, re, struct, Part\n\
         out = []\n\
         for path in {paths:?}:\n\
         \x20   with open(path, 'rb') as file:\n\
         \x20       body = file.read()[:-4]\n\
         \x20   how, which, where = struct.unpack('<bii', body[-9:])\n\
         \x20   which = int(re.findall(rb'TShapes (\\d+)', body)[-1]) - which + 1\n\
         \x20   with open(path, 'wb') as file:\n\
         \x20       file.write(body[:-9] + struct.pack('<iii', which, where, how))\n\
         \x20   shape = Part.Shape()\n\
         \x20   shape.importBinary(path)\n\
         \x20   splines = [f.Surface for f in shape.Faces if f.Surface.TypeId == 'Part::GeomBSplineSurface']\n\
         \x20   sides = [[s.getPoles()[i] for i in (0, -1)] for s in splines]\n\
         \x20   out.append([[[list(row[j]) for j in (0, 1, -1)] for row in wall] for wall in sides])\n\
         print(\"SILICO_ORACLE \" + json.dumps(out))\n"
    ));
    serde_json::from_value(read).unwrap()
}

/// The angle inside a loft of squares between the two walls that meet at each of its corners,
/// at its point: those at (−, −), (+, −), (+, +), and (−, +) in turn. A wall between two sides
/// that leave the point along a and b, counter-clockwise from above, is out along b × a there,
/// and what's inside is 180° less the angle between two walls' ways out, or more where the
/// second wall goes out of the first.
fn angles_at_the_point(walls: &[[[[f64; 3]; 3]; 2]], place: [f64; 3]) -> [f64; 4] {
    let corner = |side: &[[f64; 3]; 3]| {
        let [x, y, _] = sub(side[2], place);
        match (x > 0.0, y > 0.0) {
            (false, false) => 0,
            (true, false) => 1,
            (true, true) => 2,
            (false, true) => 3,
        }
    };
    let leaves = |side: &[[f64; 3]; 3]| {
        assert_eq!(side[0], place);
        sub(side[1], side[0])
    };
    let wall = |from: usize| {
        let [a, b] = walls
            .iter()
            .find_map(|[a, b]| match (corner(a), corner(b)) {
                (a_at, b_at) if a_at == from && b_at == (from + 1) % 4 => Some([a, b]),
                (a_at, b_at) if b_at == from && a_at == (from + 1) % 4 => Some([b, a]),
                _ => None,
            })
            .unwrap()
            .map(leaves);
        (normalize(cross(b, a)), b)
    };
    std::array::from_fn(|k| {
        let ((before, _), (after, on)) = (wall((k + 3) % 4), wall(k));
        let between = libm::acos(dot(before, after).clamp(-1.0, 1.0)) * 180.0 / PI;
        if dot(before, on) < 0.0 {
            180.0 - between
        } else {
            180.0 + between
        }
    })
}

#[test]
fn a_smoothed_loft_to_a_point_has_the_angle_its_own_walls_leave_it_at() {
    // Square rods lofted from a point, their sections close together at it and far apart by the
    // end. OCCT smooths each to a spline that starts as its own first poles say, not as the
    // sections' own slope would have it, so what's right is worked out from those poles.
    // All of the third are told, and the first's to a metre from the origin. The second's first
    // poles are 1.5e-4 mm from its point and the next 0.36, so within 5e-7 mm of the point its
    // corners are half way from one angle to another. None of them need be told.
    // Half-width 1 − (1 − z)³ over the first millimetre, and 1 to a metre, 30 sections:
    let nose = [
        0.0376, 0.0781, 0.1223, 0.171, 0.2254, 0.2873, 0.3596, 0.4466, 0.5548, 0.689, 0.8421, 1.0,
    ]
    .map(|z| (1.0 - (1.0 - z) * (1.0 - z) * (1.0 - z), z));
    let rod = [
        1.5, 2.45, 4.255, 7.684, 14.201, 26.581, 50.104, 94.798, 179.715, 341.059, 647.613, 700.0,
        760.0, 820.0, 880.0, 940.0, 1000.0,
    ]
    .map(|z| (1.0, z));
    // And 5z/(z + 1), each section `by` times as far off as the one before.
    let grown = |first: f64, by: f64, long: f64| {
        let mut all = vec![];
        let mut z = first;
        while z < long / libm::sqrt(by) {
            all.push((5.0 * z / (z + 1.0), z));
            z *= by;
        }
        all.push((5.0 * long / (long + 1.0), long));
        all
    };
    let rods = [
        [&nose[..], &rod[..]].concat(),
        grown(0.1, 1.3, 1000.0),
        grown(0.05, 1.6, 100.0),
    ];
    let mut asked = Asked::within(PROMISED);
    let mut lofts = vec![];
    let mut of = vec![];
    for (i, sections) in rods.iter().enumerate() {
        for place in PLACES {
            let faces: Vec<Shape> = sections
                .iter()
                .map(|&(half, z)| square(half, z, place))
                .collect();
            let mut parts = vec![LoftPart::Point(place)];
            parts.extend(faces.iter().map(LoftPart::Face));
            lofts.push(loft(&parts, false, false).unwrap().shape);
            of.push((i, *sections.last().unwrap(), place));
        }
    }
    let walls = walls(&lofts, "smoothed-lofts");
    for ((shape, walls), (i, (half, long), place)) in lofts.iter().zip(&walls).zip(of) {
        let angles = angles_at_the_point(walls, place);
        let corners = [(-half, -half), (half, -half), (half, half), (-half, half)];
        for ((x, y), want) in corners.into_iter().zip(angles) {
            // The one edge from the point to that corner of the far end.
            let ends = [place, [place[0] + x, place[1] + y, place[2] + long]];
            let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-6);
            let edge = edge_where(shape, |e| {
                (near(e.start, ends[0]) && near(e.end, ends[1]))
                    || (near(e.start, ends[1]) && near(e.end, ends[0]))
            });
            let must = i == 2 || i == 0 && place.iter().all(|&c| c < 1e3);
            let what = format!("rod {i}, ({x}, {y}) at {place:?}");
            asked.angle(&what, (shape, edge), place, want, must);
        }
    }
    asked.all_right();
}

#[test]
fn a_tip_under_an_offset_has_the_normal_the_offset_tends_to() {
    // The patch x = 10v, y = 10uv, z = 10uv², a point at v = 0, and the surface 1 mm off it,
    // which closes to a point too: down along (0, v, −1)/√(1 + v²) by its side u = 0, which
    // runs as (10, c, cv), c = (1 + v²)^(−3/2). Its wall up z is out along (c, −10, 0), so that
    // −10v/√((c² + 100)(1 + v²)) is between the two, and what's inside is 180° less its arccos.
    let patch = vec![
        vec![[0.0; 3], [5.0, 0.0, 0.0], [10.0, 0.0, 0.0]],
        vec![[0.0; 3], [5.0, 5.0, 0.0], [10.0, 10.0, 10.0]],
    ];
    let on = |v: f64| {
        let long = libm::sqrt(1.0 + v * v);
        [10.0 * v, v / long, -1.0 / long]
    };
    let off = Kind {
        offset: Some(1.0),
        ..Kind::default()
    };
    let mut asked = Asked::within(PROMISED);
    let bodies: Vec<_> = Put::all().map(|put| put.body(&patch, 20.0)).collect();
    for (put, shape) in Put::all().zip(swept(&bodies, off)) {
        let faces = describe_whole(&shape).unwrap().faces;
        assert!(faces.iter().any(|f| f.surface == Surface::Offset));
        let side = edge_at(&shape, put.point(on(0.5)));
        for v in [0.0, 1e-6, 1e-3, 0.5, 1.0] {
            let c = libm::pow(1.0 + v * v, -1.5);
            let between = -10.0 * v / libm::sqrt((c * c + 100.0) * (1.0 + v * v));
            let want = 180.0 - libm::acos(between) * 180.0 / PI;
            let what = format!("{v} along, {put:?}");
            asked.angle(&what, (&shape, side), put.point(on(v)), want, true);
        }
    }
    asked.all_right();
}

#[test]
fn a_tip_made_far_off_and_moved_back_keeps_the_rounding_it_was_made_with() {
    // The leaf between y = x²/10 and y = x²/20, made up to 1e6 mm from the origin and moved to
    // it: OCCT keeps the leaf where it was, and how far to move it.
    let leaf = [10.0, 20.0].map(|w| vec![[0.0; 3], [w / 2.0, 0.0, 0.0], [w, w, 0.0]]);
    let mut asked = Asked::within(PROMISED);
    let bodies: Vec<_> = Put::all()
        .map(|put| put.body(&leaf.to_vec(), 4.0))
        .collect();
    for (put, shape) in Put::all().zip(swept(&bodies, Kind::default())) {
        let shape = translate(&shape, put.place.map(|c| -c)).unwrap().shape;
        let here = Put {
            place: [0.0; 3],
            ..put
        };
        for w in [10.0, 20.0] {
            let side = edge_at(&shape, here.point([w / 2.0, w / 4.0, 0.0]));
            for x in beside(w / 2.0) {
                let what = format!("{w}'s, {x} along, from {put:?}");
                let at = here.point([x, x * x / w, 0.0]);
                asked.angle(&what, (&shape, side), at, 90.0, true);
            }
        }
    }
    asked.all_right();
}

/// The flat triangle (0, 0, 0), (10, 0, 0), (10, 10, 0) as `rows` rows of poles from its point
/// to its far side, each row's first pole `moved` from the point.
fn triangle(rows: u32, moved: impl Fn(u32) -> [f64; 3]) -> Poles {
    let far = |i: u32| 10.0 * f64::from(i) / f64::from(rows - 1);
    (0..rows)
        .map(|i| vec![moved(i), [10.0, far(i), 0.0]])
        .collect()
}

/// Asks the triangle's angle with the wall up z along its side on the x axis, 90° everywhere,
/// at two turns at each of `PLACES`. It must be told in those within `told` of the origin.
fn ask_triangle(asked: &mut Asked, what: &str, triangle: &Poles, kind: Kind, told: f64) {
    let puts: Vec<_> = Put::all().step_by(4).collect();
    let bodies: Vec<_> = puts.iter().map(|put| put.body(triangle, 4.0)).collect();
    // As many at once as print in less than the mebibyte that's read of a FreeCAD.
    let at_once = if triangle.len() > 100 { 2 } else { puts.len() };
    let made = bodies.chunks(at_once).flat_map(|some| swept(some, kind));
    for (put, shape) in puts.iter().zip(made) {
        let side = edge_at(&shape, put.point([5.0, 0.0, 0.0]));
        let must = put.within(told);
        for x in beside(5.0) {
            let what = format!("{what}, {x} along, {put:?}");
            asked.angle(&what, (&shape, side), put.point([x, 0.0, 0.0]), 90.0, must);
        }
    }
}

#[test]
fn a_tip_whose_poles_are_apart_by_less_than_two_points_is_a_point() {
    // The triangle's poles at its point off it by no more than OCCT, or a rough file's vertex,
    // tells two points apart, across the triangle or out of it: one pole, or each other one the
    // other way. Which way one's from the next is no way the triangle goes, but it's Du at the
    // tip, times the degree and the spans. Read where that's reckoned to turn the normal by no
    // more than 2e-5 of a radian, it turns it by half that, and what's told at the tip by 1.75
    // times as much: 0.001°.
    let mut asked = Asked::within(0.003);
    for (rows, degree) in [(9, None), (11, Some(3)), (37, Some(5))] {
        for (by, tolerance) in [(1e-9, None), (9e-8, None), (5e-7, Some(1e-6))] {
            let kind = Kind {
                degree,
                tolerance,
                ..Kind::default()
            };
            // The rough file's turn the smooth one by too much till it's half way over.
            let told = match tolerance {
                Some(_) if rows == 37 => 0.0,
                _ => f64::INFINITY,
            };
            for way in [[0.0, -by, 0.0], [0.0, 0.0, by], [0.0, 0.0, -by]] {
                let one = triangle(rows, |i| if i == 1 { way } else { [0.0; 3] });
                let what = format!("one of {rows} moved {way:?}");
                ask_triangle(&mut asked, &what, &one, kind, told);
            }
            let all = triangle(rows, |i| match i {
                0 => [0.0; 3],
                i if i % 2 == 0 => [0.0, 0.0, by],
                _ => [0.0, 0.0, -by],
            });
            ask_triangle(
                &mut asked,
                &format!("{rows} moved by {by}"),
                &all,
                kind,
                told,
            );
        }
    }
    asked.all_right();
}

#[test]
fn a_tips_weights_and_its_spans_are_counted_in_what_rounding_does() {
    // A rational patch is worked out from its poles times their weights, so a weight of 1000 has
    // a thousand times the rounding; and a spline's rate has what its poles' rounding is over
    // its own span, 800 of them in the smooth one. All are told but, past 1e5 mm from the
    // origin, the one with a weight of 1000. (FreeCAD won't sweep the spline with one there.)
    let mut asked = Asked::within(PROMISED);
    for (degree, weight, told) in [
        (None, 100.0, f64::INFINITY),
        (None, 1000.0, 1e5),
        (Some(2), 100.0, f64::INFINITY),
    ] {
        let kind = Kind {
            degree,
            weight: Some(weight),
            ..Kind::default()
        };
        let what = format!("{degree:?}, {weight}");
        ask_triangle(&mut asked, &what, &triangle(3, |_| [0.0; 3]), kind, told);
    }
    let smooth = Kind {
        degree: Some(5),
        ..Kind::default()
    };
    let spans = triangle(805, |_| [0.0; 3]);
    ask_triangle(&mut asked, "800 spans", &spans, smooth, f64::INFINITY);
    asked.all_right();
}

#[test]
fn a_tip_turned_about_an_axis_whose_own_point_is_far_off_has_its_right_angle() {
    // A quarter of a spindle's end: an arc of radius 30 about (−25, 0, h), h = √275, from its
    // point at the origin to 5 off its axis at height h, turned by 90° about z. Its wall meets
    // each of its flat ends square. Its axis is given by a point up to 1.7e6 mm along it, whose
    // rounding is in each way out from it.
    let h = 275f64.sqrt();
    let arc = |part: f64| {
        let angle = -libm::asin(h / 30.0) * (1.0 - part);
        [
            30.0 * libm::cos(angle) - 25.0,
            0.0,
            h + 30.0 * libm::sin(angle),
        ]
    };
    let mut asked = Asked::within(PROMISED);
    let puts: Vec<(Put, f64)> = Put::all()
        .take(16)
        .flat_map(|put| [0.0, 1e4, 1e6, 1.7e6].map(|far| (put, far)))
        .collect();
    let given: Vec<_> = puts
        .iter()
        .map(|(put, far)| {
            [arc(0.5), [5.0, 0.0, h], [0.0, 0.0, h], [0.0, 0.0, *far]].map(|p| put.point(p))
        })
        .collect();
    let (tips, ways): (Vec<_>, Vec<_>) = puts
        .iter()
        .map(|(put, _)| (put.point([0.0; 3]), put.body(&vec![], 1.0).1))
        .unzip();
    let made = shapes(&format!(
        "for tip, way, given in zip({tips:?}, {ways:?}, {given:?}):\n\
         \x20   tip, way = V(*tip), V(*way)\n\
         \x20   half, rim, foot, axis = [V(*p) for p in given]\n\
         \x20   side = Part.Arc(tip, half, rim).toShape()\n\
         \x20   rest = [Part.makeLine(rim, foot), Part.makeLine(foot, tip)]\n\
         \x20   made.append(Part.Face(Part.Wire([side] + rest)).revolve(axis, way, 90))\n"
    ));
    for ((put, far), shape) in puts.iter().zip(made) {
        let side = edge_at(&shape, put.point(arc(0.5)));
        for part in [0.0, 1e-7, 1e-6, 1e-5, 1e-3, 0.5] {
            let what = format!("{part} along, the axis from {far}, {put:?}");
            let at = put.point(arc(part));
            asked.angle(&what, (&shape, side), at, 90.0, true);
        }
    }
    asked.all_right();
}

#[test]
fn a_surface_off_a_quarter_round_has_its_normal_folded_through_the_axis_or_not() {
    // A quarter of a cylinder of radius 5 about the y axis, (5 cos t, y, 5 sin t), its normal
    // Du × Dv in toward the axis: 1 mm off it's of radius 4, and 8 mm off it has gone through
    // the axis to 3 on the other side, where Du is turned round. Swept by (−4, 0, −4), it leaves
    // its straight side at t = 0 along z, up at radius 4, and down past the axis: 135° from the
    // wall that goes by the sweep, and 45°.
    let quarter = vec![
        vec![[5.0, 0.0, 0.0], [5.0, 6.0, 0.0]],
        vec![[5.0, 0.0, 5.0], [5.0, 6.0, 5.0]],
        vec![[0.0, 0.0, 5.0], [0.0, 6.0, 5.0]],
    ];
    let mut asked = Asked::within(PROMISED);
    for (offset, x, want) in [(1.0, 4.0, 135.0), (8.0, -3.0, 45.0)] {
        let kind = Kind {
            offset: Some(offset),
            weight: Some(0.5f64.sqrt()),
            ..Kind::default()
        };
        let shape = &swept(&[(quarter.clone(), [-4.0, 0.0, -4.0])], kind)[0];
        let side = edge_at(shape, [x, 3.0, 0.0]);
        for y in [0.0, 1.0, 3.0] {
            asked.angle(
                &format!("{offset} off, {y} along"),
                (shape, side),
                [x, y, 0.0],
                want,
                true,
            );
        }
    }
    asked.all_right();
}

#[test]
fn a_wall_over_a_curve_off_another_has_that_ones_angles() {
    // 1 mm off the parabola y = x²/10 from the origin to (10, 10), out of the body above it: from
    // (0, −1), along x, to (10 + 2/√5, 10 − 1/√5), along (1, 2)/√5. With a wall up y at the one
    // end and along x at the other: 90° between them there, and arccos(1/√5) here.
    let d = 1.0 / 5f64.sqrt();
    let end = [10.0 + 2.0 * d, 10.0 - d];
    let shape = &shapes(&format!(
        "base = Part.BezierCurve()\n\
         base.setPoles([V(0, 0, 0), V(5, 0, 0), V(10, 10, 0)])\n\
         side = Part.OffsetCurve(base, 1.0, V(0, 0, 1)).toShape()\n\
         a, b, c = V(0, -1, 0), V({:?}, {:?}, 0), V(0, {:?}, 0)\n\
         rest = [Part.makeLine(b, c), Part.makeLine(c, a)]\n\
         made.append(Part.Face(Part.Wire([side] + rest)).extrude(V(0, 0, 4)))\n",
        end[0], end[1], end[1]
    ))[0];
    let mut asked = Asked::within(PROMISED);
    for ([x, y], want) in [([0.0, -1.0], 90.0), (end, libm::acos(d) * 180.0 / PI)] {
        let up = edge_at(shape, [x, y, 2.0]);
        for z in [0.0, 2.0] {
            let what = format!("up {x}, {z}");
            asked.angle(&what, (shape, up), [x, y, z], want, true);
        }
        let rim = edge_where(shape, |e| {
            e.middle[2] == 0.0 && e.curve == EdgeCurve::Offset
        });
        asked.angle(
            &format!("rim at {x}"),
            (shape, rim),
            [x, y, 0.0],
            90.0,
            true,
        );
    }
    asked.all_right();
}

#[test]
fn a_tube_whose_wall_has_no_ends_has_its_right_angle_all_round_its_rim() {
    // A cubic that closes on itself, a pole at each corner of a hexagon 10 in radius and a knot
    // over each: there it's (1 + 4·2 + 1)/12 of the way out, 25/3. Its last spans' poles go
    // round to the first.
    let corner = |k: u32, z: f64| {
        let angle = f64::from(k) * PI / 3.0;
        [10.0 * libm::cos(angle), 10.0 * libm::sin(angle), z]
    };
    let rows: Vec<_> = (0..6).map(|k| [corner(k, 0.0), corner(k, 3.0)]).collect();
    let shape = &shapes(&format!(
        "rows = [[V(*p) for p in row] for row in {rows:?}]\n\
         tube = Part.BSplineSurface()\n\
         tube.buildFromPolesMultsKnots(rows, [1] * 7, [2, 2], [i / 6 for i in range(7)], \
         [0.0, 1.0], True, False, 3, 1)\n\
         tube = tube.toShape()\n\
         rims = [e for e in tube.Edges if e.isClosed()]\n\
         assert len(rims) == 2\n\
         ends = [Part.Face(Part.Wire([rim])).reversed() for rim in rims]\n\
         made.append(Part.makeSolid(Part.Shell([tube] + ends)))\n\
         assert made[0].isValid()\n"
    ))[0];
    let rim = edge_where(shape, |e| e.middle[2].abs() < 1e-9);
    let mut asked = Asked::within(PROMISED);
    for k in 0..6 {
        let at = corner(k, 0.0).map(|c| c * 5.0 / 6.0);
        asked.angle(&format!("over {k}"), (shape, rim), at, 90.0, true);
    }
    asked.all_right();
}
