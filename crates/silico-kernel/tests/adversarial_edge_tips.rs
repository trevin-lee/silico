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
use silico_protocol::{SidesTrouble, Surface};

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

/// The solid swept by `way` from the face of each patch of `bodies`, or, with an `offset`, from
/// the surface that far off it along its normal, one FreeCAD making them all.
fn swept(bodies: &[(Poles, [f64; 3])], offset: Option<f64>) -> Vec<Shape> {
    let (rows, ways): (Vec<_>, Vec<_>) = bodies.iter().cloned().unzip();
    let from = match offset {
        Some(by) => format!("Part.OffsetSurface(patch, {by:?})"),
        None => "patch".to_owned(),
    };
    let made = freecad(&format!(
        "import json, Part, FreeCAD as App\n\
         made = []\n\
         for poles, way in zip({rows:?}, {ways:?}):\n\
         \x20   patch = Part.BezierSurface()\n\
         \x20   patch.increase(len(poles) - 1, len(poles[0]) - 1)\n\
         \x20   for i, row in enumerate(poles):\n\
         \x20       for j, pole in enumerate(row):\n\
         \x20           patch.setPole(i + 1, j + 1, App.Vector(*pole))\n\
         \x20   body = {from}.toShape().extrude(App.Vector(*way))\n\
         \x20   made.append(body.exportBrepToString())\n\
         print(\"SILICO_ORACLE \" + json.dumps(made))\n"
    ));
    let made = made.as_array().unwrap();
    assert_eq!(made.len(), bodies.len());
    made.iter()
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
#[derive(Default)]
struct Asked {
    right: u32,
    wrong: Vec<String>,
}

impl Asked {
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
                Some(angle) if (angle - want).abs() <= PROMISED => {
                    self.right += 1;
                    return;
                }
                angle => format!("{angle:?}"),
            },
            Err(_) => match trouble(shape, edge, at) {
                SidesTrouble::NoNormal { .. } | SidesTrouble::NoDirection { .. } if !must => return,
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
    let mut asked = Asked::default();
    for (low, high) in [(10.0, 20.0), (1.0, 1.1), (0.1, 0.11), (0.01, 0.02)] {
        let leaf = vec![row(low), row(high)];
        let bodies: Vec<_> = Put::all().map(|put| put.body(&leaf, 4.0)).collect();
        for (put, shape) in Put::all().zip(swept(&bodies, None)) {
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
    let mut asked = Asked::default();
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
        for (put, shape) in Put::all().zip(swept(&bodies, None)) {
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
    let mut asked = Asked::default();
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
        for (put, shape) in Put::all().zip(swept(&bodies, None)) {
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
    let mut asked = Asked::default();
    for (long, tip) in [(1000.0, 0.1), (100.0, 0.01), (100.0, 1.0), (1000.0, 1.0)] {
        let patch = vec![
            vec![[0.0; 3], [tip, 0.0, 0.0], [long, 0.0, 0.0]],
            vec![[0.0; 3], [tip, tip, -tip], [long, long, 0.0]],
        ];
        let bodies: Vec<_> = Put::all().map(|put| put.body(&patch, 4.0)).collect();
        for (put, shape) in Put::all().zip(swept(&bodies, None)) {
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
    let mut asked = Asked::default();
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
    let mut asked = Asked::default();
    let bodies: Vec<_> = Put::all().map(|put| put.body(&patch, 20.0)).collect();
    for (put, shape) in Put::all().zip(swept(&bodies, Some(1.0))) {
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
    let mut asked = Asked::default();
    let bodies: Vec<_> = Put::all()
        .map(|put| put.body(&leaf.to_vec(), 4.0))
        .collect();
    for (put, shape) in Put::all().zip(swept(&bodies, None)) {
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
