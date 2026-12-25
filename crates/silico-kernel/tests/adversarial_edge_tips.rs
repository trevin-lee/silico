//! break-it: an edge's two sides (`silico_kernel::edge_sides`) at a tip, where a surface closes
//! to a point, and beside one, from the origin out to the ends of a document's coordinates.
//! There its two directions are nothing or in line, and beside it so small that the rounding of
//! its own coordinates turns them. Cusps from 20 mm wide to a hundredth, flat and twisted, and
//! some whose poles are a rounding apart; long walls with short tips, a patch's and a smoothed
//! loft's; a tip under an offset; and bodies made far off and moved back. Every answer is right to what `EdgeSides` promises, or there's
//! none: `SidesTrouble::NoNormal`. Every expected value is by hand, named where it's used.

use super::cube_elements::{edge_at, edge_where, trouble};
use super::geometry::{apply, rotation};
use super::oracle::freecad;

use silico_core::simulation::inside_angle;
use silico_kernel::{
    Curve, FaceRegions, LoftPart, Region, Shape, SketchPlane, describe_whole, edge_sides,
    from_text_brep, loft, make_faces, translate,
};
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

/// What was asked and what came of it, kept until all of it has been.
#[derive(Default)]
struct Asked {
    right: u32,
    untold: Vec<String>,
    wrong: Vec<String>,
}

impl Asked {
    /// Asks `edge`'s angle at `at`, `want` by hand.
    fn angle(&mut self, what: &str, shape: &Shape, edge: u32, at: [f64; 3], want: f64) {
        match edge_sides(shape, edge, at) {
            Ok(sides) => match inside_angle(&sides) {
                Some(angle) if (angle - want).abs() <= PROMISED => self.right += 1,
                got => self.wrong.push(format!("{what}: {got:?}, not {want}")),
            },
            Err(_) => match trouble(shape, edge, at) {
                SidesTrouble::NoNormal { .. } => self.untold.push(what.to_owned()),
                other => self.wrong.push(format!("{what}: {other:?}, not {want}")),
            },
        }
    }

    /// That nothing was answered wrong, and what wasn't answered.
    #[track_caller]
    fn untold(self) -> Vec<String> {
        assert!(
            self.wrong.is_empty(),
            "{} right, {} wrong:\n{}",
            self.right,
            self.wrong.len(),
            self.wrong.join("\n")
        );
        assert!(self.right > 0);
        self.untold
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
    // coordinates' rounding for a good way off the tip.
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
                    asked.angle(&what, &shape, side, put.point([x, x * x / w, 0.0]), 90.0);
                }
            }
        }
    }
    assert_eq!(asked.untold(), Vec::<String>::new());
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
                    asked.angle(&what, &shape, side, put.point([x, x * x / w, 0.0]), 90.0);
                }
            }
        }
    }
    assert_eq!(asked.untold(), Vec::<String>::new());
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
                asked.angle(&what, &shape, side, put.point([x, 0.0, 0.0]), want);
            }
        }
    }
    assert_eq!(asked.untold(), Vec::<String>::new());
}

#[test]
fn a_long_walls_short_tip_is_read_at_the_tip_and_not_past_it() {
    // A patch `long` a side whose first poles are `tip` from its point: along its side on the x
    // axis, x = 2·tip·v(1 − v) + long·v², it leaves for its other as
    // (0, 2·tip(1 − v) + long·v, −2·tip(1 − v)). So with the wall y = 0 it's 135° inside at the
    // tip, and nearly 90° by the time long·v is past the tip. The other side leaves the tip
    // along (1, 1, −1), its wall out along (−1, 1, 0) and the patch along (0, −1, −1): 60°.
    let mut asked = Asked::default();
    let mut told = 0;
    for (long, tip) in [(1000.0, 0.1), (100.0, 0.01), (100.0, 1.0), (1000.0, 1.0)] {
        let patch = vec![
            vec![[0.0; 3], [tip, 0.0, 0.0], [long, 0.0, 0.0]],
            vec![[0.0; 3], [tip, tip, -tip], [long, long, 0.0]],
        ];
        let bodies: Vec<_> = Put::all().map(|put| put.body(&patch, 4.0)).collect();
        for (put, shape) in Put::all().zip(swept(&bodies, None)) {
            let along = |v: f64| 2.0 * tip * v * (1.0 - v) + long * v * v;
            let side = edge_at(&shape, put.point([along(0.5), 0.0, 0.0]));
            for v in [0.0, 1e-7, 1e-6, 1e-5, 1e-4, 1e-2, 0.5] {
                let down = 2.0 * tip * (1.0 - v);
                let want = 90.0 + libm::atan2(down, down + long * v) * 180.0 / PI;
                let what = format!("{tip} of {long}, {v} along, {put:?}");
                asked.angle(&what, &shape, side, put.point([along(v), 0.0, 0.0]), want);
            }
            let (across, down) = (along(0.5), -tip / 2.0);
            let other = edge_at(&shape, put.point([across, across, down]));
            let what = format!("{tip} of {long}, the other side, {put:?}");
            let before = asked.right;
            asked.angle(&what, &shape, other, put.place, 60.0);
            told += asked.right - before;
        }
    }
    println!("{told}");
    assert_eq!(asked.untold(), Vec::<String>::new());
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

#[test]
fn a_smoothed_loft_to_a_point_has_the_angle_its_nose_starts_at() {
    // A square rod a metre long and 1 in half-width, its last millimetre a nose, half-width
    // 1 − (1 − z)³ at z from its point, 30 sections in all, as a document lofts it. It opens at
    // 3 to 1, so its walls are out along (1, 0, −3)/√10 and (0, 1, −3)/√10 at the point, 9/10
    // between them, and 180° less arccos(9/10) inside along the edges between walls.
    let nose = [
        0.0376, 0.0781, 0.1223, 0.171, 0.2254, 0.2873, 0.3596, 0.4466, 0.5548, 0.689, 0.8421, 1.0,
    ];
    let rod = [
        1.5, 2.45, 4.255, 7.684, 14.201, 26.581, 50.104, 94.798, 179.715, 341.059, 647.613, 700.0,
        760.0, 820.0, 880.0, 940.0, 1000.0,
    ];
    let want = 180.0 - libm::acos(0.9) * 180.0 / PI;
    let mut asked = Asked::default();
    for place in PLACES {
        let faces: Vec<Shape> = nose
            .iter()
            .map(|&z| (1.0 - (1.0 - z) * (1.0 - z) * (1.0 - z), z))
            .chain(rod.iter().map(|&z| (1.0, z)))
            .map(|(half, z)| square(half, z, place))
            .collect();
        let mut sections = vec![LoftPart::Point(place)];
        sections.extend(faces.iter().map(LoftPart::Face));
        assert_eq!(sections.len(), 30);
        let shape = loft(&sections, false, false).unwrap().shape;
        for (x, y) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
            // The one edge from the point to that corner of the far end.
            let ends = [place, [place[0] + x, place[1] + y, place[2] + 1000.0]];
            let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-6);
            let edge = edge_where(&shape, |e| {
                (near(e.start, ends[0]) && near(e.end, ends[1]))
                    || (near(e.start, ends[1]) && near(e.end, ends[0]))
            });
            let what = format!("({x}, {y}) at {place:?}");
            asked.angle(&what, &shape, edge, place, want);
        }
    }
    assert_eq!(asked.untold(), Vec::<String>::new());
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
            asked.angle(&what, &shape, side, put.point(on(v)), want);
        }
    }
    assert_eq!(asked.untold(), Vec::<String>::new());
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
                asked.angle(&what, &shape, side, here.point([x, x * x / w, 0.0]), 90.0);
            }
        }
    }
    assert_eq!(asked.untold(), Vec::<String>::new());
}
