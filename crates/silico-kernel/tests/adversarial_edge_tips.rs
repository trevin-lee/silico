//! break-it: an edge's two sides (`silico_kernel::edge_sides`) at a tip, where a surface closes to
//! a point, and beside one, from the origin out to the ends of a document's coordinates. There its
//! two directions are nothing or in line, and beside it so small that the rounding of its own
//! coordinates turns them. Cusps from 20 mm wide to a hundredth, flat and twisted, and some whose
//! poles are a rounding apart; long walls with short tips, a patch's and smoothed lofts'; a tip
//! under an offset; bodies made far off and moved back; corners whose two sides run on into one
//! another; and edges on a crease. Every answer is right to what `EdgeSides` promises, or
//! there's none: `SidesTrouble::NoNormal`, or `NoDirection`. Every expected value is by hand,
//! named where it's used, a smoothed loft's from its own poles, as FreeCAD reads them.

use super::cube_elements::{edge_at, edge_where, trouble};
use super::geometry::{apply, rotation};
use super::oracle::freecad;

use std::path::Path;

use silico_core::simulation::inside_angle;
use silico_kernel::{
    Curve, FaceRegions, LoftPart, Region, Shape, SketchPlane, describe_whole, edge_sides,
    from_text_brep, loft, make_faces, to_brep, translate,
};
use silico_protocol::vec3::{cross, dot, norm, normalize, sub};
use silico_protocol::{EdgeCurve, EdgeSides, SidesTrouble, Surface};

const PI: f64 = std::f64::consts::PI;

/// How near an angle inside the body is in these: a fifth of what's promised of one, as rounding
/// and hairs at their worst together turn none of them.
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
    /// Its u and v exchanged.
    exchanged: bool,
    /// How near two points are one to the body, everywhere.
    tolerance: Option<f64>,
}

/// The solid swept by `way` from the face of each patch of `bodies`, one FreeCAD making them all.
fn swept(bodies: &[(Poles, [f64; 3])], kind: Kind) -> Vec<Shape> {
    let (rows, ways): (Vec<_>, Vec<_>) = bodies.iter().cloned().unzip();
    let more = [
        kind.exchanged.then(|| "patch.exchangeUV()".to_owned()),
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

/// The shapes a FreeCAD's `script` puts in `made`, or their text.
fn shapes(script: &str) -> Vec<Shape> {
    let made = freecad(&format!(
        "import json, Part, FreeCAD as App\n\
         V = App.Vector\n\
         made = []\n\
         {script}\
         print(\"SILICO_ORACLE \" + json.dumps([one if isinstance(one, str) else one.exportBrepToString() for one in made]))\n"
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
        let off = |sides: &EdgeSides| {
            let angle = inside_angle(sides);
            let off = angle.map_or(f64::INFINITY, |angle| (angle - want).abs());
            (off, format!("{angle:?}, not {want}: {sides:?}"))
        };
        self.judge(what, (shape, edge), at, must, off);
    }

    /// Asks which way the two faces of `edge` go at `at`: `into` one from the edge, and `out` of
    /// one of them, by hand.
    fn ways(
        &mut self,
        what: &str,
        (shape, edge): (&Shape, u32),
        at: [f64; 3],
        [into, out]: [[f64; 3]; 2],
        must: bool,
    ) {
        let off = |sides: &EdgeSides| {
            let nearest = |is: [[f64; 3]; 2], want: [f64; 3]| {
                let off = is.map(|way| libm::acos(dot(way, want).clamp(-1.0, 1.0)));
                off[0].min(off[1]) * 180.0 / PI
            };
            let off = nearest(sides.sides.map(|side| side.into), into)
                .max(nearest(sides.sides.map(|side| side.normal), out));
            (off, format!("{off} off, {sides:?}"))
        };
        self.judge(what, (shape, edge), at, must, off);
    }

    /// Judges `edge`'s sides at `at` by how far `off` they are, and what it says of them.
    fn judge(
        &mut self,
        what: &str,
        (shape, edge): (&Shape, u32),
        at: [f64; 3],
        must: bool,
        off: impl Fn(&EdgeSides) -> (f64, String),
    ) {
        let got = match edge_sides(shape, edge, at) {
            Ok(sides) => match off(&sides) {
                (off, _) if off <= self.near => {
                    self.right += 1;
                    return;
                }
                (_, got) => got,
            },
            Err(_) => match trouble(shape, edge, at) {
                SidesTrouble::NoNormal { .. } | SidesTrouble::NoDirection if !must => return,
                trouble => format!("{trouble:?}"),
            },
        };
        self.wrong.push(format!("{what}: {got}"));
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

/// The number of the one edge of `shape` whose ends are `a` and `b`, either way round.
fn joining(shape: &Shape, a: [f64; 3], b: [f64; 3]) -> u32 {
    let near = |p: [f64; 3], q: [f64; 3]| norm(sub(p, q)) < 1e-6;
    edge_where(shape, |e| {
        near(e.start, a) && near(e.end, b) || near(e.start, b) && near(e.end, a)
    })
}

#[test]
fn a_cusp_of_any_width_has_its_right_angle_all_the_way_to_its_tip_wherever_it_is() {
    // The flat leaf x = vw, y = v²w, w from one width to the other: a point at v = 0, which its
    // two long sides, y = x²/w, leave together. Swept up square to it, so a right angle all
    // along both, the tip among it. At x along a side the leaf is some x² wide, less than its
    // coordinates' rounding for a good way off the tip. One whose widths are a millimetre apart
    // or more is told all along, as far out as there is; a narrower one by its middle, and
    // beside its tip, where it's narrower than a file's poles could be out, or not at all.
    let row = |w: f64| vec![[0.0; 3], [w / 2.0, 0.0, 0.0], [w, w, 0.0]];
    let mut asked = Asked::within(PROMISED);
    for (low, high) in [
        (10.0, 20.0),
        (1.0, 2.0),
        (1.0, 1.1),
        (0.1, 0.11),
        (0.01, 0.02),
    ] {
        let leaf = vec![row(low), row(high)];
        let bodies: Vec<_> = Put::all().map(|put| put.body(&leaf, 4.0)).collect();
        for (put, shape) in Put::all().zip(swept(&bodies, Kind::default())) {
            for w in [low, high] {
                let side = edge_at(&shape, put.point([w / 2.0, w / 4.0, 0.0]));
                for x in beside(w / 2.0) {
                    let what = format!("{low} to {high}, {w}'s, {x} along, {put:?}");
                    let must = high - low >= 1.0 || x >= w / 2.0;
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
    // 1e-6 mm wide that turns the normal by 6e-4 of a radian, 0.03°. The widest is told all
    // along, and the others by their middle.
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
                    let must = high > 2.0 || x >= w / 2.0;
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
    // stands with the wall y = 0, up z: 90° less arctan(s + mv) inside. The cusp is so narrow
    // where its angle is still what it starts at that it needn't be told there.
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
                let must = k == 1 || x > 1.0;
                asked.angle(&what, (&shape, side), put.point([x, 0.0, 0.0]), want, must);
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
    // The one whose poles are a twentieth of it from its point is told all along that side, and
    // the one whose are half of it both. The patch a metre long whose are 0.1 has turned by half
    // of its 45° past 90° within 1.4e-4 mm, where it's far too narrow beside the rest of it to be
    // told, and so are the others there.
    let mut asked = Asked::within(PROMISED);
    for (long, tip) in [
        (1000.0, 0.1),
        (100.0, 0.01),
        (100.0, 1.0),
        (1000.0, 1.0),
        (100.0, 5.0),
        (10.0, 5.0),
    ] {
        let patch = vec![
            vec![[0.0; 3], [tip, 0.0, 0.0], [long, 0.0, 0.0]],
            vec![[0.0; 3], [tip, tip, -tip], [long, long, 0.0]],
        ];
        let bodies: Vec<_> = Put::all().map(|put| put.body(&patch, 4.0)).collect();
        for (put, shape) in Put::all().zip(swept(&bodies, Kind::default())) {
            let along = |v: f64| 2.0 * tip * v * (1.0 - v) + long * v * v;
            let plain = 20.0 * tip >= long;
            let side = edge_at(&shape, put.point([along(0.5), 0.0, 0.0]));
            for v in [0.0, 1e-7, 1e-6, 1e-5, 1e-4, 1e-2, 0.5] {
                let down = 2.0 * tip * (1.0 - v);
                let want = 90.0 + libm::atan2(down, down + long * v) * 180.0 / PI;
                let what = format!("{tip} of {long}, {v} along, {put:?}");
                let at = put.point([along(v), 0.0, 0.0]);
                asked.angle(&what, (&shape, side), at, want, plain || v == 0.5);
            }
            let (across, down) = (along(0.5), -tip / 2.0);
            let other = edge_at(&shape, put.point([across, across, down]));
            let what = format!("{tip} of {long}, the other side, {put:?}");
            asked.angle(&what, (&shape, other), put.place, 60.0, 2.0 * tip >= long);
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
/// FreeCAD reads the body: for the wall's two sides, their first three poles, and their last.
fn walls(lofts: &[Shape], named: &str) -> Vec<Vec<[[[f64; 3]; 4]; 2]>> {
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
         \x20   out.append([[[list(row[j]) for j in (0, 1, 2, -1)] for row in wall] for wall in sides])\n\
         print(\"SILICO_ORACLE \" + json.dumps(out))\n"
    ));
    serde_json::from_value(read).unwrap()
}

/// The angle inside a loft of squares between the two walls that meet at each of its corners,
/// at its point: those at (−, −), (+, −), (+, +), and (−, +) in turn. A wall between two sides
/// that leave the point along a and b, counter-clockwise from above, is out along b × a there,
/// and what's inside is 180° less the angle between two walls' ways out, or more where the
/// second wall goes out of the first. A side leaves toward its `next` pole.
fn angles_at_the_point(walls: &[[[[f64; 3]; 4]; 2]], next: usize, place: [f64; 3]) -> [f64; 4] {
    let corner = |side: &[[f64; 3]; 4]| {
        let [x, y, _] = sub(side[3], place);
        match (x > 0.0, y > 0.0) {
            (false, false) => 0,
            (true, false) => 1,
            (true, true) => 2,
            (false, true) => 3,
        }
    };
    let leaves = |side: &[[f64; 3]; 4]| {
        assert_eq!(side[0], place);
        sub(side[next], side[0])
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
    // corners are half way from the angle those say to the one the next do. It's no wider there
    // than its poles could be out in a file, so that's what it's told as, or as the first, or
    // not at all.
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
        let [first, next] = [1, 2].map(|next| angles_at_the_point(walls, next, place));
        let corners = [(-half, -half), (half, -half), (half, half), (-half, half)];
        for ((x, y), (first, next)) in corners.into_iter().zip(first.into_iter().zip(next)) {
            // The one edge from the point to that corner of the far end.
            let ends = [place, [place[0] + x, place[1] + y, place[2] + long]];
            let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-6);
            let edge = edge_where(shape, |e| {
                (near(e.start, ends[0]) && near(e.end, ends[1]))
                    || (near(e.start, ends[1]) && near(e.end, ends[0]))
            });
            let must = i == 2 || i == 0 && place.iter().all(|&c| c < 1e3);
            let what = format!("rod {i}, ({x}, {y}) at {place:?}");
            let told = edge_sides(shape, edge, place).map(|sides| inside_angle(&sides));
            let is = |want: f64| matches!(told, Ok(Some(angle)) if (angle - want).abs() < 0.02);
            let want = if i == 1 && is(next) { next } else { first };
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
    // And a tenth of its size, its two poles at its point 8e-10 mm apart, which OCCT takes for
    // one where it goes off it.
    let on = |v: f64| {
        let long = libm::sqrt(1.0 + v * v);
        [10.0 * v, v / long, -1.0 / long]
    };
    let mut asked = Asked::within(PROMISED);
    for (scale, apart) in [(1.0, 0.0), (0.1, 8e-10)] {
        let sized = |p: [f64; 3]| p.map(|c| c * scale);
        let patch = vec![
            [[0.0; 3], [5.0, 0.0, 0.0], [10.0, 0.0, 0.0]]
                .map(sized)
                .to_vec(),
            [
                [0.0, 0.0, apart / scale],
                [5.0, 5.0, 0.0],
                [10.0, 10.0, 10.0],
            ]
            .map(sized)
            .to_vec(),
        ];
        let off = Kind {
            offset: Some(scale),
            ..Kind::default()
        };
        let bodies: Vec<_> = Put::all()
            .map(|put| put.body(&patch, 20.0 * scale))
            .collect();
        for (put, shape) in Put::all().zip(swept(&bodies, off)) {
            let faces = describe_whole(&shape).unwrap().faces;
            assert!(faces.iter().any(|f| f.surface == Surface::Offset));
            let side = edge_at(&shape, put.point(sized(on(0.5))));
            for v in [0.0, 1e-6, 1e-3, 0.5, 1.0] {
                let c = libm::pow(1.0 + v * v, -1.5);
                let between = -10.0 * v / libm::sqrt((c * c + 100.0) * (1.0 + v * v));
                let want = 180.0 - libm::acos(between) * 180.0 / PI;
                let what = format!("{v} along, {scale} of it, {put:?}");
                asked.angle(&what, (&shape, side), put.point(sized(on(v))), want, true);
            }
        }
    }
    asked.all_right();
}

#[test]
fn a_smooth_tips_offset_isnt_turned_over_by_rounding_beside_it() {
    // The flat triangle as a spline of degree 5 and 32 spans across, or of 3 and 8, and the
    // surface 2 mm off it: flat too, down z, or up it where its u and v are exchanged, and no
    // narrower. How fast its normal turns, which is not at all, is worked out from second rates
    // that rounding has, over how wide it is, and so near the tip that's anything. And one 10 mm
    // off, whose tip has a pole 1e-9 mm out of it, which its second rates have as well: within a
    // millionth of its side of the tip the surface turns a quarter round, 10 mm away, so it's
    // asked at that side's own ends and its middle.
    let mut asked = Asked::within(PROMISED);
    for (rows, degree, offset, by, at_once) in [
        (37, 5, 2.0, 0.0, 4),
        (11, 3, 2.0, 0.0, 8),
        (37, 5, 10.0, 1e-9, 2),
    ] {
        for (exchanged, up) in [(false, -offset), (true, offset)] {
            let kind = Kind {
                degree: Some(degree),
                offset: Some(offset),
                exchanged,
                ..Kind::default()
            };
            let flat = triangle(rows, |i| [0.0, 0.0, if i == 1 { by } else { 0.0 }]);
            let puts: Vec<_> = Put::all().step_by(if by > 0.0 { 6 } else { 3 }).collect();
            let bodies: Vec<_> = puts.iter().map(|put| put.body(&flat, 4.0)).collect();
            // (As many as print in less than the mebibyte that's read of a FreeCAD.)
            let made = bodies.chunks(at_once).flat_map(|some| swept(some, kind));
            for (put, shape) in puts.iter().zip(made) {
                let side = edge_at(&shape, put.point([5.0, 0.0, up]));
                let own = &describe_whole(&shape).unwrap().edges[side as usize - 1];
                let asks: Vec<_> = if by > 0.0 {
                    vec![(own.start, false), (own.middle, true), (own.end, false)]
                } else {
                    let on = |x| (put.point([x, 0.0, up]), x >= 1.0);
                    beside(5.0).map(on).collect()
                };
                for (at, must) in asks {
                    let what = format!("{rows}, {by}, {exchanged}, at {at:?}, {put:?}");
                    asked.angle(&what, (&shape, side), at, 90.0, must);
                }
            }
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
/// at two turns at each of `PLACES`. It must be told at `told`: how far along, and where it's
/// put. Its poles at its point are `out` of its plane, and that over how far apart two of them
/// are across, that far along, is what it's turned by where it's read; which is where poles 1e-5
/// out turn it by no more than a tenth of a radian. Nearer its point it's told as if they were
/// one.
fn ask_triangle(
    asked: &mut Asked,
    what: &str,
    triangle: &Poles,
    kind: Kind,
    out: f64,
    told: impl Fn(f64, &Put) -> bool,
) {
    let near = asked.near;
    let across = f64::from(u32::try_from(triangle.len() - 1).unwrap());
    let puts: Vec<_> = Put::all().step_by(4).collect();
    let bodies: Vec<_> = puts.iter().map(|put| put.body(triangle, 4.0)).collect();
    // As many at once as print in less than the mebibyte that's read of a FreeCAD.
    let at_once = if triangle.len() > 100 { 2 } else { puts.len() };
    let made = bodies.chunks(at_once).flat_map(|some| swept(some, kind));
    for (put, shape) in puts.iter().zip(made) {
        let side = edge_at(&shape, put.point([5.0, 0.0, 0.0]));
        for x in beside(5.0) {
            let what = format!("{what}, {x} along, {put:?}");
            asked.near = match out {
                0.0 => near,
                _ if x < 1.9e-4 * across => PROMISED,
                _ => near + libm::atan(out * across / x) * 180.0 / PI,
            };
            let at = put.point([x, 0.0, 0.0]);
            asked.angle(&what, (&shape, side), at, 90.0, told(x, put));
        }
    }
    asked.near = near;
}

#[test]
fn a_tip_whose_poles_are_apart_by_less_than_two_points_is_a_point() {
    // The triangle's poles at its point off it by no more than OCCT, or a rough file's vertex,
    // tells two points apart, across the triangle or out of it: one pole, or each other one the
    // other way. Which way one's from the next is no way the triangle goes, but it's Du at the
    // tip, times the degree and the spans. Across the triangle that alters no normal of it, and
    // it's told. Out of it, it's told for a nanometre; and for more, which turns it by over 1e-4
    // where it's wide enough to be read, or not at all.
    let mut asked = Asked::within(0.003);
    for (rows, degree, exchanged) in [
        (9, None, false),
        (9, None, true),
        (11, Some(3), false),
        (37, Some(5), true),
    ] {
        for (by, tolerance) in [(1e-9, None), (9e-8, None), (5e-7, Some(1e-6))] {
            let kind = Kind {
                degree,
                exchanged,
                tolerance,
                ..Kind::default()
            };
            for way in [[0.0, -by, 0.0], [0.0, 0.0, by], [0.0, 0.0, -by]] {
                let one = triangle(rows, |i| if i == 1 { way } else { [0.0; 3] });
                let what = format!("one of {rows} moved {way:?}");
                let (out, told) = (way[2].abs(), way[2] == 0.0 || by < 1e-8);
                ask_triangle(&mut asked, &what, &one, kind, out, |x, _| told || x > 1.0);
            }
            let all = triangle(rows, |i| match i {
                0 => [0.0; 3],
                i if i % 2 == 0 => [0.0, 0.0, by],
                _ => [0.0, 0.0, -by],
            });
            let what = format!("{rows} moved by {by}");
            ask_triangle(&mut asked, &what, &all, kind, by, |x, _| {
                by < 1e-8 || x > 1.0
            });
        }
    }
    asked.all_right();
}

#[test]
fn a_tips_weights_and_its_spans_are_counted_in_what_rounding_does() {
    // A rational patch is worked out from its poles times their weights, so a weight of 1000 has
    // a thousand times the rounding; and a spline's rate has what its poles are out over its own
    // span, 800 of them in the smooth one, each a hundredth of a millimetre wide at most. All are
    // told but, past 1e4 mm from the origin, the one with a weight of 1000, and the smooth one
    // near its point. (FreeCAD won't sweep the spline with a weight of 1000.)
    let mut asked = Asked::within(PROMISED);
    for exchanged in [false, true] {
        for (degree, weight, far) in [
            (None, 100.0, f64::INFINITY),
            (None, 1000.0, 1e4),
            (Some(2), 100.0, f64::INFINITY),
        ] {
            let kind = Kind {
                degree,
                weight: Some(weight),
                exchanged,
                ..Kind::default()
            };
            let what = format!("{degree:?}, {weight}, {exchanged}");
            let whole = triangle(3, |_| [0.0; 3]);
            ask_triangle(&mut asked, &what, &whole, kind, 0.0, |_, put| {
                put.within(far)
            });
        }
        let smooth = Kind {
            degree: Some(5),
            exchanged,
            ..Kind::default()
        };
        let spans = triangle(805, |_| [0.0; 3]);
        let what = format!("800 spans, {exchanged}");
        ask_triangle(&mut asked, &what, &spans, smooth, 0.0, |x, _| x > 1.0);
    }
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
    // round to the first, along u, and along v in another.
    let corner = |k: u32, z: f64| {
        let angle = f64::from(k) * PI / 3.0;
        [10.0 * libm::cos(angle), 10.0 * libm::sin(angle), z]
    };
    let rows: Vec<_> = (0..6).map(|k| [corner(k, 0.0), corner(k, 3.0)]).collect();
    let made = shapes(&format!(
        "rows = [[V(*p) for p in row] for row in {rows:?}]\n\
         for exchanged in False, True:\n\
         \x20   tube = Part.BSplineSurface()\n\
         \x20   tube.buildFromPolesMultsKnots(rows, [1] * 7, [2, 2], [i / 6 for i in range(7)], \
         [0.0, 1.0], True, False, 3, 1)\n\
         \x20   if exchanged: tube.exchangeUV()\n\
         \x20   tube = tube.toShape()\n\
         \x20   rims = [e for e in tube.Edges if e.isClosed()]\n\
         \x20   assert len(rims) == 2\n\
         \x20   ends = [Part.Face(Part.Wire([rim])) for rim in rims]\n\
         \x20   turned = [end.reversed() for end in ends]\n\
         \x20   solids = [Part.makeSolid(Part.Shell([wall] + flat)) \
         for wall in (tube, tube.reversed()) for flat in (ends, turned)]\n\
         \x20   made.append(next(s for s in solids if s.isValid() and s.Volume > 0))\n"
    ));
    let mut asked = Asked::within(PROMISED);
    for (shape, way) in made.iter().zip(["u", "v"]) {
        let rim = edge_where(shape, |e| e.middle[2].abs() < 1e-9);
        for k in 0..6 {
            let at = corner(k, 0.0).map(|c| c * 5.0 / 6.0);
            let what = format!("over {k}, round along {way}");
            asked.angle(&what, (shape, rim), at, 90.0, true);
        }
    }
    asked.all_right();
}

#[test]
fn a_great_spindles_wall_isnt_turned_by_what_occt_takes_for_nothing() {
    // The last 10 mm to its point of a torus that crosses its axis, its radii 5e5 and 1e6 mm. A
    // part of a rate within ten roundings of those, 3.3e-9, OCCT makes 0: so its side `turn`, a
    // thousandth of a radian, round from x has Du along y itself within 3.3e-6 mm of the point.
    // The wall leaves the point along t = −(√3 r + z)/2, r the way out at `turn`, and starts off
    // round, f. Swept along x, which is cos(turn) r − sin(turn) f, and square to t
    // cos(turn) (r/4 − √3/4 z) − sin(turn) f: of f that has −sin(turn) of its length.
    let turn = 1e-3;
    // (FreeCAD makes no such torus, so it's drawn as a circle turned about its axis, by the same
    // angles, and written as the torus it is.)
    let script = r"
import math, re
tip = 2 * math.pi / 3
at = V(0, 0, -1e6 * math.sin(tip))
ring = Part.Circle(at + V(5e5, 0, 0), V(0, -1, 0), 1e6)
ring.XAxis = V(1, 0, 0)
wall = Part.SurfaceOfRevolution(ring, at, V(0, 0, 1)).toShape(TURN, 1, tip - 1e-5, tip)
text = wall.extrude(V(4, 0, 0)).exportBrepToString()
turned = r'\n7 0 0 (\S+) 0 0 1 *\n2 500000 0 \S+ 0 -1 0 1 0 0 -0 0 1 1000000 *(?=\n)'
torus = r'\n5 0 0 \1 0 0 1 1 0 0 0 1 0 500000 1000000'
text, times = re.subn(turned, torus, text)
assert times == 1, text[:3000]
made.append(text)
";
    let shape = &shapes(&script.replace("TURN", &format!("{turn:?}")))[0];
    let faces = describe_whole(shape).unwrap().faces;
    assert!(
        faces
            .iter()
            .any(|f| matches!(f.surface, Surface::Torus { .. }))
    );
    let tip = 2.0 * PI / 3.0;
    let out = 1e6 * libm::cos(tip - 5e-6) + 5e5;
    let up = 1e6 * (libm::sin(tip - 5e-6) - libm::sin(tip));
    let half = [out * libm::cos(turn), out * libm::sin(turn), up];
    let side = edge_at(shape, half);
    let (sin, cos) = (libm::sin(turn), libm::cos(turn));
    let want = libm::acos(-sin / (cos * cos / 4.0 + sin * sin).sqrt()) * 180.0 / PI;
    let mut asked = Asked::within(PROMISED);
    asked.angle("at its point", (shape, side), [0.0; 3], want, true);
    asked.all_right();
}

#[test]
fn a_tip_that_a_degenerate_edge_marks_is_a_point_however_far_apart_its_poles_are() {
    // The triangle again, swept with its point exact, so that it has an edge marked a point there,
    // and then one of its poles at it moved, as a file rounded to a micrometre has it: its point
    // its first column of poles, its last, its first row, and its last, and the surface trimmed to
    // the whole of itself. Its rate across at the point is then 8 times as far as that: across the
    // triangle that alters no normal of it, and out of it, where it's told at all, it's as if its
    // point were one. And the spindle's end, its axis moved by a micrometre from its point, which
    // is then past it: its wall is inside out there. And a quarter of a cone, its radius a hair
    // less, so that its point is past its own. None of the bodies says how far off they are.
    let moves: Vec<[f64; 3]> = [2.05e-7, 1e-6, 1e-5]
        .into_iter()
        .flat_map(|by| [[0.0, -by, 0.0], [0.0, 0.0, by], [0.0, 0.0, -by]])
        .collect();
    let script = r"
import re
O, B = r'(?<![0-9.])0 0 0', r'(?<![0-9.])10 1\.25 0'
at = {
    (0, 0): r'()' + O + r'(\s+' + B + ')',
    (1, 0): r'(' + B + r'\s+)' + O + '()',
    (0, 1): r'(' + O + r'\s+)' + O + r'((?:\s+' + O + r'){7}\s+10 0 0\s+' + B + ')',
    (1, 1): r'(10 10 0\s+' + O + r'\s+)' + O + r'((?:\s+' + O + '){7})',
}
for last, exchanged, trimmed in (0, 0, 0), (1, 0, 0), (0, 1, 0), (1, 1, 0), (0, 0, 1):
    patch = Part.BezierSurface()
    patch.increase(8, 1)
    for i in range(9):
        patch.setPole(i + 1, 1 + last, V(0, 0, 0))
        patch.setPole(i + 1, 2 - last, V(10, 10 * i / 8, 0))
    if exchanged:
        patch.exchangeUV()
    text = patch.toShape().extrude(V(0, 0, 4)).exportBrepToString()
    if trimmed:
        text, times = re.subn(r'\n8 0 0 ', r'\n10 0 1 0 1\n8 0 0 ', text)
        assert times > 0
    for x, y, z in MOVES:
        to = rf'\g<1>{x!r} {y!r} {z!r}\g<2>'
        moved, times = re.subn(at[last, exchanged], to, text)
        assert times > 0, (last, exchanged, text[:2000])
        made.append(moved)
";
    let made = shapes(&script.replace("MOVES", &format!("{moves:?}")));
    let sides = [
        "the first column",
        "the last column",
        "the first row",
        "the last row",
        "trimmed",
    ];
    let mut asked = Asked::within(PROMISED);
    let bodies = sides
        .iter()
        .flat_map(|side| moves.iter().map(move |by| (side, by)));
    for ((which, by), shape) in bodies.zip(&made) {
        let side = edge_at(shape, [5.0, 0.0, 0.0]);
        for x in [0.0, 2e-6, 2e-5, 5.0] {
            let what = format!("{which} moved {by:?}, {x} along");
            let must = x > 4.0 || by[2] == 0.0;
            asked.angle(&what, (shape, side), [x, 0.0, 0.0], 90.0, must);
        }
    }
    let shape = &shapes(
        "h = 275 ** 0.5\n\
         side = Part.Arc(V(0, 0, 0), V(-25 + 875 ** 0.5, 0, h - 5), V(5, 0, h)).toShape()\n\
         rest = [Part.makeLine(V(5, 0, h), V(0, 0, h)), Part.makeLine(V(0, 0, h), V(0, 0, 0))]\n\
         body = Part.Face(Part.Wire([side] + rest)).revolve(V(0, 0, 0), V(0, 0, 1), 90)\n\
         text = body.exportBrepToString()\n\
         assert text.count('\\n7 0 0 0 0 0 1 ') == 1, text[:3000]\n\
         made.append(text.replace('\\n7 0 0 0 0 0 1 ', '\\n7 1e-06 0 0 0 0 1 '))\n",
    )[0];
    let side = edge_where(shape, |e| {
        e.middle[1].abs() < 1e-9 && matches!(e.curve, EdgeCurve::Circle { .. })
    });
    asked.angle("the spindle", (shape, side), [0.0; 3], 90.0, true);
    let less = [1.2e-7, 1e-6, 1e-5];
    let made = shapes(&format!(
        "text = Part.makeCone(5, 0, 6, V(0, 0, 0), V(0, 0, 1), 90).exportBrepToString()\n\
         cone = '\\n3 0 0 0 0 0 1 1 0 -0 -0 1 0 5\\n'\n\
         assert text.count(cone) == 1\n\
         for less in {less:?}:\n\
         \x20   made.append(text.replace(cone, cone[:-2] + repr(5 - less) + '\\n'))\n"
    ));
    for (less, shape) in less.iter().zip(&made) {
        let side = edge_at(shape, [2.5, 0.0, 3.0]);
        for part in [0.0, 4e-7, 1e-6, 1e-3, 0.5] {
            let what = format!("a cone {less} less round, {part} along");
            let at = [5.0 * part, 0.0, 6.0 - 6.0 * part];
            asked.angle(&what, (shape, side), at, 90.0, true);
        }
    }
    asked.all_right();
}

#[test]
fn an_edge_that_is_a_point_beside_a_balls_pole_doesnt_make_it_one() {
    // The corner of a dome, the ball of radius 3 over y > 0.05 and x > -half, whose edge over
    // y = 0.05 is cut twice `half` from that corner, across the way to the ball's pole; and that
    // piece is marked a point, as STEP's reader marks one there where a rough file's edges don't
    // quite meet (NIST's FTC 07 has one a sixth of the way round on each of its corners' balls).
    // Du is 0.05 long along it, and no hair: the ball is as round there as anywhere. Its normal is
    // a third of the point, so it meets x = -half at 180 less arccos (half / 3), and y = 0.05 at
    // 180 less arccos (-0.05 / 3), 89.045. The flat face under it has such a piece too: 90 all
    // round, and 180 where y = 0.05 goes on past its own.
    let halves = [5e-6, 0.03];
    let shapes = shapes(&format!(
        "import re\n\
         for half in {halves:?}:\n\
         \x20   at = [(-half, .05), (half, .05), (5, .05), (5, 5), (-half, 5), (-half, .05)]\n\
         \x20   post = Part.Face(Part.makePolygon([V(x, y, 0) for x, y in at])).extrude(V(0, 0, 5))\n\
         \x20   text = Part.makeSphere(3).common(post).Solids[0].exportBrepToString()\n\
         \x20   marked = []\n\
         \x20   def mark(found):\n\
         \x20       if float(found[4]) - float(found[3]) > 3 * half: return found[0]\n\
         \x20       marked.append(found[0])\n\
         \x20       return 'Ed\\n %s 1 1 1\\n1  %s 0 %s %s\\n' % found.groups()\n\
         \x20   text = re.sub(r'Ed\\n (\\S+) 1 1 0\\n1  (\\d+) 0 (\\S+) (\\S+)\\n', mark, text)\n\
         \x20   assert len(marked) == 2, (marked, text[:3000])\n\
         \x20   made.append(text)\n"
    ));
    let mut asked = Asked::within(PROMISED);
    for (half, shape) in halves.into_iter().zip(&shapes) {
        let edges = describe_whole(shape).unwrap().edges;
        let slant = |n: f64| 180.0 - libm::acos(n) * 180.0 / PI;
        let before = asked.right as usize + asked.wrong.len();
        for (side, edge) in (1..).zip(&edges) {
            if matches!(edge.curve, EdgeCurve::Degenerated) {
                continue;
            }
            let ends = [edge.start, edge.middle, edge.end];
            let on = |k: usize, at: f64| ends.iter().all(|p| (p[k] - at).abs() < 1e-9);
            let want = if on(2, 0.0) || (on(0, -half) && on(1, 0.05)) {
                90.0
            } else if on(0, half) {
                180.0
            } else if on(0, -half) {
                slant(half / 3.0)
            } else {
                slant(-0.05 / 3.0)
            };
            for at in ends {
                asked.angle(&format!("{half} {at:?}"), (shape, side), at, want, true);
            }
        }
        let now = asked.right as usize + asked.wrong.len();
        assert_eq!(now - before, 21, "{edges:?}");
    }
    asked.all_right();
}

#[test]
fn a_cone_a_hair_past_its_axis_isnt_turned_over_however_long_the_hair() {
    // A quarter of a cone, 5 to its point over 6, and square to its flat ends everywhere. Its
    // radius is less by a hair, so that past where it closes its wall is inside out up to its
    // point; and the edge that's a point there has its line on the cone a hair out of level, as a
    // rough file's ends leave it. Where a hair is past a sixteen-thousandth of what the wall is at
    // its widest it may be refused as far as it's inside out, and never turned over.
    let less = [
        1e-9, 1e-7, 1e-5, 5e-5, 1e-4, 1e-3, 4e-3, 6e-3, 0.02, 0.1, 0.5,
    ];
    let made = shapes(&format!(
        "import re\n\
         text = Part.makeCone(5, 0, 6, V(0, 0, 0), V(0, 0, 1), 90).exportBrepToString()\n\
         cone = '\\n3 0 0 0 0 0 1 1 0 -0 -0 1 0 5\\n'\n\
         assert text.count(cone) == 1\n\
         line = re.compile(r'\\n1 0 (\\S*7\\.81\\S*) 1 0 *\\n')\n\
         assert len(line.findall(text)) == 1, text[:2000]\n\
         for less in {less:?}:\n\
         \x20   for slant in (0, 2.7e-10, 2e-9, 1e-6):\n\
         \x20       moved = text.replace(cone, cone[:-2] + repr(5 - less) + '\\n')\n\
         \x20       made.append(line.sub(rf'\\n1 0 \\g<1> 1 {{slant!r}} \\n', moved))\n"
    ));
    let mut asked = Asked::within(PROMISED);
    let each = less.iter().flat_map(|less| (0..4).map(move |k| (less, k)));
    for ((less, slant), shape) in each.zip(&made) {
        let side = edge_at(shape, [2.5, 0.0, 3.0]);
        for part in [0.0, 4e-7, 1e-6, 1e-5, 1e-3, 0.03, 0.5] {
            let what = format!("{less} less round, slant {slant}, {part} along");
            let at = [5.0 * part, 0.0, 6.0 - 6.0 * part];
            let must = *less < 2e-4 || 5.0 * part > 1.2 * less;
            asked.angle(&what, (shape, side), at, 90.0, must);
        }
    }
    asked.all_right();
}

#[test]
fn a_triangles_point_open_by_a_hair_isnt_turned_over_however_long_the_hair() {
    // The flat triangle, one of its three poles at its point moved back in its plane, which has it
    // inside out there, or out of it, on either side. Along its side at x it then goes across by
    // (0, x, 2(1 - x/10) z), z how far out the pole is: arctan of the one over the other out of
    // the plane, which at its point runs into the wall up z, or on from it: 0 inside, which to a
    // tenth of a degree has no angle, or 180. Where z is less than a thousandth it may be told
    // as if there were no hair.
    let mut asked = Asked::within(PROMISED);
    for by in [1e-7, 2e-6, 5e-5, 1e-4, 1e-3, 5e-3, 0.05, 0.3] {
        for exchanged in [false, true] {
            for (y, z) in [(-by, 0.0), (0.0, by), (0.0, -by)] {
                let kind = Kind {
                    exchanged,
                    ..Kind::default()
                };
                let poles = triangle(3, |i| if i == 1 { [0.0, y, z] } else { [0.0; 3] });
                let puts: Vec<_> = Put::all().step_by(4).collect();
                let bodies: Vec<_> = puts.iter().map(|put| put.body(&poles, 4.0)).collect();
                for (put, shape) in puts.iter().zip(swept(&bodies, kind)) {
                    let side = edge_at(&shape, put.point([5.0, 0.0, 0.0]));
                    for x in beside(5.0) {
                        let out = 2.0 * (1.0 - x / 10.0) * z;
                        let own = 90.0 - libm::atan2(out, x) * 180.0 / PI;
                        let off = |sides: &EdgeSides| {
                            let angle = inside_angle(sides);
                            let from_own = angle.map_or(own - 0.1, |angle| (angle - own).abs());
                            let from_flat = angle.map_or(180.0, |angle| (angle - 90.0).abs());
                            let off = if by < 1e-3 {
                                from_own.min(from_flat)
                            } else {
                                from_own
                            };
                            (off, format!("{angle:?}, not {own}: {sides:?}"))
                        };
                        let what = format!("({y}, {z}) out, {exchanged}, {x} along, {put:?}");
                        let must = x > 1.0 || (z == 0.0 && by < 2e-4);
                        let at = put.point([x, 0.0, 0.0]);
                        asked.judge(&what, (&shape, side), at, must, off);
                    }
                }
            }
        }
    }
    asked.all_right();
}

#[test]
fn a_surface_off_a_cone_that_closes_where_the_cone_doesnt_isnt_turned_over_there() {
    // The surface about 2 mm inside the same quarter of a cone, over as much of it as closes 2 mm
    // inside it, where r = 5 cos a - 2 sin a for tan a = 5/6: V = (5 - 2 cos a) / sin a along it,
    // and swept out by (-4, 0, -4). Its side in y = 0 is swept in its own plane, which it meets
    // square. A hair more than 2 mm and it's past its axis there, inside out, and a micrometre
    // more it needn't be told there.
    let more = [0.0, 1e-12, 1e-9, 1e-7, 1e-6, 1e-5, 1e-4, 1e-3, -1e-6];
    let made = shapes(&format!(
        "from math import atan, cos, sin, pi\n\
         a = atan(5 / 6)\n\
         solid = Part.makeCone(5, 0, 6, V(0, 0, 0), V(0, 0, 1), 90)\n\
         cone = [f.Surface for f in solid.Faces if 'Cone' in f.Surface.TypeId][0]\n\
         for more in {more:?}:\n\
         \x20   off = Part.OffsetSurface(cone, -2 - more)\n\
         \x20   face = off.toShape(0, pi / 2, 0, (5 - 2 * cos(a)) / sin(a))\n\
         \x20   made.append(face.extrude(V(-4, 0, -4)))\n"
    ));
    let slope = libm::atan(5.0 / 6.0);
    let (sin, cos) = (libm::sin(slope), libm::cos(slope));
    let long = (5.0 - 2.0 * cos) / sin;
    let mut asked = Asked::within(PROMISED);
    for (more, shape) in more.iter().zip(&made) {
        let on = |part: f64| {
            let (v, off) = (long * (1.0 - part), 2.0 + more);
            [5.0 - v * sin - off * cos, 0.0, v * cos - off * sin]
        };
        let side = edge_at(shape, on(0.5));
        for part in [0.0, 1e-7, 1e-6, 1e-4, 0.5, 1.0] {
            let what = format!("{more} more, {part} along");
            let must = more.abs() < 2e-4 || part > 0.1;
            asked.angle(&what, (shape, side), on(part), 90.0, must);
        }
    }
    asked.all_right();
}

#[test]
fn an_ellipse_as_flat_as_a_blade_has_its_direction_at_its_sharp_ends() {
    // Its rim turns right round within a few degrees there, and it's slow there, but no slower than
    // its short radius. Swept straight: 90.
    let flat = [2.0, 20.0, 100.0];
    let made = shapes(&format!(
        "for flat in {flat:?}:\n\
         \x20   rim = Part.Ellipse(V(0, 0, 0), flat, 1).toShape()\n\
         \x20   made.append(Part.Face(Part.Wire([rim])).extrude(V(0, 0, 4)))\n"
    ));
    let mut asked = Asked::within(PROMISED);
    for (long, shape) in flat.iter().zip(&made) {
        let rim = edge_where(shape, |e| {
            e.middle[2] == 0.0 && matches!(e.curve, EdgeCurve::Ellipse { .. })
        });
        for part in [0.0, 0.004, 0.02, 0.1, 0.25, 0.5, 0.7, 0.9, 0.98, 0.996, 1.0] {
            let (sin, cos) = (libm::sin(PI * part), libm::cos(PI * part));
            for at in [[long * cos, sin, 0.0], [long * cos, -sin, 0.0]] {
                asked.angle(&format!("{long}, {part}"), (shape, rim), at, 90.0, true);
            }
        }
    }
    asked.all_right();
}

#[test]
fn a_threads_edge_has_its_angle_however_many_turns_it_goes() {
    // A rib of four turns round a rod, 3 up each, 1 high and from 4 to 5 out, its walls straight
    // out from the axis: square to the rod's surface all along both its edges on it. The edge is
    // one line on that surface, and an eighth of it is half a turn, by where the normal is the
    // other way.
    let shape = &shapes(
        "from math import pi\n\
         V2, G = App.Base.Vector2d, Part.Geom2d\n\
         faces, rims = [], {}\n\
         for r in (5, 4):\n\
         \x20   rod = Part.Cylinder()\n\
         \x20   rod.Radius = r\n\
         \x20   on = lambda a, b: G.Line2dSegment(V2(*a), V2(*b)).toShape(rod)\n\
         \x20   corners = [(0, 0), (8 * pi, 12), (8 * pi, 13), (0, 1)]\n\
         \x20   ring = [on(a, b) for a, b in zip(corners, corners[1:] + corners[:1])]\n\
         \x20   faces.append(Part.Face(rod, Part.Wire(ring)))\n\
         \x20   rims[r] = [ring[0], ring[2]]\n\
         faces += [Part.makeRuledSurface(a, b) for a, b in zip(rims[5], rims[4])]\n\
         for z in (0, 12):\n\
         \x20   ring = [V(4, 0, z), V(5, 0, z), V(5, 0, z + 1), V(4, 0, z + 1), V(4, 0, z)]\n\
         \x20   faces.append(Part.Face(Part.makePolygon(ring)))\n\
         shell = Part.makeShell(faces)\n\
         shell.sewShape(1e-4)\n\
         rib = Part.makeSolid(shell)\n\
         rib.fix(1e-5, 1e-5, 1e-3)\n\
         assert rib.isValid() and abs(rib.Volume - 36 * pi) < 0.01, rib.Volume\n\
         made.append(rib)\n",
    )[0];
    let mut asked = Asked::within(PROMISED);
    for low in [0.0, 1.0] {
        let ends = [[5.0, 0.0, low], [5.0, 0.0, 12.0 + low]];
        let near = |a: [f64; 3], b: [f64; 3]| norm(sub(a, b)) < 1e-4;
        let edge = edge_where(shape, |e| {
            near(e.start, ends[0]) && near(e.end, ends[1])
                || near(e.start, ends[1]) && near(e.end, ends[0])
        });
        let own = &describe_whole(shape).unwrap().edges[edge as usize - 1];
        for at in [own.start, own.middle, own.end] {
            asked.angle(&format!("{low}, {at:?}"), (shape, edge), at, 90.0, true);
        }
    }
    asked.all_right();
}

#[test]
fn an_edge_round_a_ring_or_an_oval_many_times_is_smooth_all_along() {
    // Two strips side by side on one surface, four turns of it: round the tube of a ring, 5 in
    // radius and 20 from its axis, and round an oval, 8 by 5. They're one surface, so it's 180
    // degrees all along the edge between them.
    let made = shapes(
        "from math import pi\n\
         V2, G = App.Base.Vector2d, Part.Geom2d\n\
         ring = Part.Toroid()\n\
         ring.MajorRadius, ring.MinorRadius = 20, 5\n\
         oval = Part.SurfaceOfExtrusion(Part.Ellipse(V(0, 0, 0), 8, 5), V(0, 0, 1))\n\
         for surface, to, wide in (ring, (1, 8 * pi), (0.1, 0)), (oval, (8 * pi, 12), (0, 1)):\n\
         \x20   on = lambda a, b: G.Line2dSegment(V2(*a), V2(*b)).toShape(surface)\n\
         \x20   strips = []\n\
         \x20   for k in (0, 1):\n\
         \x20       a, b = [tuple(p + (k + n) * w for p, w in zip((0, 0), wide)) for n in (0, 1)]\n\
         \x20       c, d = [tuple(p + q for p, q in zip(one, to)) for one in (b, a)]\n\
         \x20       ring_ = [on(a, d), on(d, c), on(c, b), on(b, a)]\n\
         \x20       strips.append(Part.Face(surface, Part.Wire(ring_)))\n\
         \x20   shell = Part.makeShell(strips)\n\
         \x20   shell.sewShape()\n\
         \x20   assert len(shell.Edges) == 7, len(shell.Edges)\n\
         \x20   made.append(shell)\n",
    );
    let (sin, cos) = (libm::sin(0.1), libm::cos(0.1));
    let ends = [
        (
            [25.0 * cos, 25.0 * sin, 0.0],
            [25.0 * libm::cos(1.1), 25.0 * libm::sin(1.1), 0.0],
        ),
        ([8.0, 0.0, 1.0], [8.0, 0.0, 13.0]),
    ];
    let mut asked = Asked::within(PROMISED);
    for ((shape, (a, b)), what) in made.iter().zip(ends).zip(["a ring", "an oval"]) {
        let near = |a: [f64; 3], b: [f64; 3]| norm(sub(a, b)) < 1e-4;
        let edge = edge_where(shape, |e| {
            near(e.start, a) && near(e.end, b) || near(e.start, b) && near(e.end, a)
        });
        let own = &describe_whole(shape).unwrap().edges[edge as usize - 1];
        for at in [own.start, own.middle, own.end] {
            asked.angle(&format!("{what}, {at:?}"), (shape, edge), at, 180.0, true);
        }
    }
    asked.all_right();
}

#[test]
fn a_rod_cut_on_a_slant_has_its_angle_all_round_its_rim() {
    // A rod of radius 5 cut at `tilt` degrees to its axis, so that its rim is an ellipse
    // 1 / sin(tilt) times as long as it's wide: at f round from the x axis, about which the cut is
    // turned, the rod's wall is (cos f, sin f, 0) out and the cut (0, cos tilt, sin tilt), and
    // inside is a half turn less what's between them. A cone's, 5 to its point over 20, cut 0.05
    // beside its axis, which is (cos a cos f, cos a sin f, sin a) out, a its slope, arctan 5/20,
    // and as far round from the cut's (1, 0, 0) as cos f = 0.05 / r has it.
    let tilts = [45.0f64, 15.0, 5.0, 1.0];
    let made = shapes(&format!(
        "from math import pi, tan\n\
         for tilt in {tilts:?}:\n\
         \x20   long = 20 + 10 / tan(tilt * pi / 180)\n\
         \x20   rod = Part.makeCylinder(5, long, V(0, 0, -long / 2))\n\
         \x20   half = Part.makeBox(2 * long, 2 * long, long, V(-long, -long, 0))\n\
         \x20   half.rotate(V(0, 0, 0), V(1, 0, 0), tilt - 90)\n\
         \x20   made.append(rod.cut(half))\n\
         made.append(Part.makeCone(5, 0, 20).cut(Part.makeBox(10, 20, 30, V(0.05, -10, -5))))\n"
    ));
    let mut asked = Asked::within(PROMISED);
    let turns = (0..48).map(|k| 7.5 * f64::from(k));
    let sharp = [0.01, 0.1, 0.5, 2.0].map(|by| [90.0 - by, 90.0 + by, 270.0 - by, 270.0 + by]);
    let round: Vec<f64> = turns.chain(sharp.into_iter().flatten()).collect();
    for (tilt, shape) in tilts.iter().zip(&made) {
        let rim = edge_where(shape, |e| matches!(e.curve, EdgeCurve::Ellipse { .. }));
        let (sin, cos) = (libm::sin(tilt * PI / 180.0), libm::cos(tilt * PI / 180.0));
        for f in &round {
            let (y, x) = (libm::sin(f * PI / 180.0), libm::cos(f * PI / 180.0));
            let want = 180.0 - libm::acos(y * cos) * 180.0 / PI;
            let at = [5.0 * x, 5.0 * y, -5.0 * y * cos / sin];
            asked.angle(&format!("{tilt}, {f} round"), (shape, rim), at, want, true);
        }
    }
    let cone = made.last().unwrap();
    for r in [
        0.05f64, 0.0501, 0.051, 0.06, 0.1, 0.3, 1.0, 1.6, 2.5, 4.0, 5.0,
    ] {
        let want = 180.0 - libm::acos(20.0 / libm::hypot(5.0, 20.0) * 0.05 / r) * 180.0 / PI;
        for side in [-1.0, 1.0] {
            let y = side * libm::sqrt(r * r - 0.05 * 0.05);
            let rim = edge_where(cone, |e| {
                e.curve == EdgeCurve::Hyperbola && e.middle[1] * side > 0.0
            });
            let what = format!("the cone, {r} out, {side}");
            asked.angle(&what, (cone, rim), [0.05, y, 20.0 - 4.0 * r], want, true);
        }
    }
    asked.all_right();
}

#[test]
fn a_bend_as_tight_as_a_hairpins_isnt_taken_for_a_wall_turned_over() {
    // One cubic out along x and back, from 20 to 1,000 times as long as it's wide, closed by a
    // line and swept straight: 90 all along it, and at its bend, half way.
    let wide = [1.0, 0.2, 0.02];
    let made = shapes(&format!(
        "for wide in {wide:?}:\n\
         \x20   pin = Part.BezierCurve()\n\
         \x20   pin.setPoles([V(0, 0, 0), V(20, 0, 0), V(20, wide, 0), V(0, wide, 0)])\n\
         \x20   rim = Part.Wire([pin.toShape(), Part.makeLine(V(0, wide, 0), V(0, 0, 0))])\n\
         \x20   made.append(Part.Face(rim).extrude(V(0, 0, 4)))\n"
    ));
    let mut asked = Asked::within(PROMISED);
    for (wide, shape) in wide.iter().zip(&made) {
        let on = |t: f64| {
            let y = wide * t * t * (3.0 - 2.0 * t);
            [60.0 * t * (1.0 - t), y, 0.0]
        };
        let pin = edge_at(shape, on(0.5));
        for part in [0.0, 1e-3, 0.1, 0.3, 0.4, 0.45, 0.49, 0.499, 0.5] {
            for t in [part, 1.0 - part] {
                asked.angle(&format!("{wide}, {t}"), (shape, pin), on(t), 90.0, true);
            }
        }
    }
    asked.all_right();
}

/// The bodies of `a_knot_a_hair_from_the_next_takes_nothing_from_what_a_wall_is`: a box 10 square
/// and 4 high whose front, y = 0, is a cubic along x with a knot `in_by` mm from its start and one
/// as far past its middle, or whose floor is a cubic each way with such knots; each knot there
/// `times` over, three to make each piece a cubic of its own. A `hook` puts the front's first pole
/// that far out of line. It's turned by `turn` degrees about z, and then its corner is `at`.
fn knotted(in_by: &[f64], times: u32, hook: f64, at: [f64; 3], turn: f64) -> Vec<Shape> {
    shapes(&format!(
        "from math import cos, sin, radians\n\
         at, turn = V(*{at:?}), radians({turn:?})\n\
         x, y = V(cos(turn), sin(turn), 0), V(-sin(turn), cos(turn), 0)\n\
         V = lambda a, b, c, x=x, y=y: at + x * a + y * b + App.Vector(0, 0, c)\n\
         up = App.Vector(0, 0, 4)\n\
         for by in {in_by:?}:\n\
         \x20   front = Part.LineSegment(V(0, 0, 0), V(10, 0, 0)).toBSpline()\n\
         \x20   front.increaseDegree(3)\n\
         \x20   a, b = front.FirstParameter, front.LastParameter\n\
         \x20   for x in (by, 5, 5 + by):\n\
         \x20       front.insertKnot(a + x / 10 * (b - a), {times}, 0)\n\
         \x20   front.setPole(1, V(0, -{hook}, 0))\n\
         \x20   ring = [front.value(b), V(10, 10, 0), V(0, 10, 0), front.value(a)]\n\
         \x20   rest = [Part.makeLine(p, q) for p, q in zip(ring, ring[1:])]\n\
         \x20   made.append(Part.Face(Part.Wire([front.toShape()] + rest)).extrude(up))\n\
         \x20   floor = Part.BSplineSurface()\n\
         \x20   poles = [[V(10 * i / 3, 10 * j / 3, 0) for j in range(4)] for i in range(4)]\n\
         \x20   floor.buildFromPolesMultsKnots(poles, [4, 4], [4, 4], [0, 1], [0, 1], False, False, 3, 3)\n\
         \x20   for x in (by, 5, 5 + by):\n\
         \x20       floor.insertUKnot(x / 10, {times}, 0)\n\
         \x20       floor.insertVKnot(x / 10, {times}, 0)\n\
         \x20   made.append(floor.toShape().extrude(up))\n"
    ))
}

#[test]
fn a_knot_a_hair_from_the_next_takes_nothing_from_what_a_wall_is() {
    // A knot put in a straight side, or a flat floor, changes nothing of it, however near the one
    // before it, nor however many times over, as a file has it whose every piece is a cubic of its
    // own: 90 everywhere on the box.
    let in_by = [1e-2, 1e-3, 5e-4, 1e-4, 1e-6];
    let mut asked = Asked::within(PROMISED);
    for times in [1, 3] {
        let made = knotted(&in_by, times, 0.0, [0.0; 3], 0.0);
        for (by, pair) in in_by.iter().zip(made.chunks(2)) {
            for (shape, how) in pair.iter().zip(["the front", "the floor"]) {
                let how = format!("{how}, {by} in, {times} over");
                let front = edge_at(shape, [5.0, 0.0, 0.0]);
                for x in [
                    0.0,
                    by / 2.0,
                    *by,
                    2.0 * by,
                    5.0,
                    5.0 + by / 2.0,
                    5.0 + by,
                    10.0,
                ] {
                    let what = format!("{how}, {x} along");
                    asked.angle(&what, (shape, front), [x, 0.0, 0.0], 90.0, true);
                }
                let up = edge_at(shape, [0.0, 0.0, 2.0]);
                let left = edge_at(shape, [0.0, 5.0, 0.0]);
                for part in [0.0, 1e-5, 0.3, 0.5, 1.0] {
                    let what = format!("{how}, {part}");
                    asked.angle(&what, (shape, up), [0.0, 0.0, 4.0 * part], 90.0, true);
                    asked.angle(&what, (shape, left), [0.0, 10.0 * part, 0.0], 90.0, true);
                }
            }
        }
    }
    // Far off, the poles' own rounding turns a piece as short as that: right to all that's
    // promised, a tenth of a degree, or none.
    let mut far = Asked::within(0.1);
    let puts = PLACES[3..]
        .iter()
        .flat_map(|place| [(place, 0.0), (place, 30.0)]);
    for (place, turn) in puts {
        let in_by = [1e-3, 1e-5, 1e-6, 1e-7, 1e-8];
        let made = knotted(&in_by, 1, 0.0, *place, turn);
        for (by, pair) in in_by.iter().zip(made.chunks(2)) {
            for (shape, how) in pair.iter().zip(["the front", "the floor"]) {
                let to = |p: [f64; 3]| apply(&rotation([0.0, 0.0, 1.0], turn), p, *place);
                let front = edge_at(shape, to([5.0, 0.0, 0.0]));
                let up = edge_at(shape, to([0.0, 0.0, 2.0]));
                let what = format!("{how}, {by} in, at {place:?}, turned {turn}");
                let must = *by == 1e-3;
                far.angle(&what, (shape, front), *place, 90.0, must);
                far.angle(&what, (shape, up), to([0.0, 0.0, 2.0]), 90.0, must);
            }
        }
    }
    asked.all_right();
    far.all_right();
    // With its first pole a ten-thousandth out of line, the front has turned by some 30° there,
    // which the poles of a file can do: there it's neither, and past the knot the wall's.
    let mut past = Asked::within(PROMISED);
    for times in [1, 3] {
        let hooked = &knotted(&[5e-4], times, 1e-4, [0.0; 3], 0.0)[0];
        let front = edge_at(hooked, [5.0, 0.0, 0.0]);
        let start = [0.0, -1e-4, 0.0];
        assert_eq!(trouble(hooked, front, start), SidesTrouble::NoDirection);
        let up = edge_at(hooked, [0.0, -1e-4, 2.0]);
        let told = trouble(hooked, up, [0.0, -1e-4, 2.0]);
        assert!(matches!(told, SidesTrouble::NoNormal { .. }), "{told:?}");
        let what = format!("past the hook, its knot {times} over");
        past.angle(&what, (hooked, front), [2e-3, 0.0, 0.0], 90.0, true);
    }
    past.all_right();
}

#[test]
fn short_pieces_in_a_row_at_a_walls_ends_take_nothing_from_it_either() {
    // `knotted`'s box, its front or its floor with three knots half a thousandth of a millimetre
    // apart at each end, so that no piece there is long enough to be read by itself, and at the
    // far end there's none after them: 90 all the same, however fast the front or the floor goes by
    // its own parameters. And so on the surface 1 mm above the floor. (OCCT has none off a
    // surface with a knot three times over, where it could have a crease.)
    let mut asked = Asked::within(PROMISED);
    let in_by = [5e-4, 1e-3, 1.5e-3];
    let made = shapes(&format!(
        "up = V(0, 0, 4)\n\
         ends = [x / 10 for x in {in_by:?}] + [1 - x / 10 for x in reversed({in_by:?})]\n\
         for whole in (1, 1000):\n\
         \x20   for times in (1, 3):\n\
         \x20       front = Part.LineSegment(V(0, 0, 0), V(10, 0, 0)).toBSpline()\n\
         \x20       front.increaseDegree(3)\n\
         \x20       front.scaleKnotsToBounds(0, whole)\n\
         \x20       for x in ends:\n\
         \x20           front.insertKnot(x * whole, times, 0)\n\
         \x20       ring = [V(10, 0, 0), V(10, 10, 0), V(0, 10, 0), V(0, 0, 0)]\n\
         \x20       rest = [Part.makeLine(p, q) for p, q in zip(ring, ring[1:])]\n\
         \x20       made.append(Part.Face(Part.Wire([front.toShape()] + rest)).extrude(up))\n\
         \x20       floor = Part.BSplineSurface()\n\
         \x20       poles = [[V(10 * i / 3, 10 * j / 3, 0) for j in range(4)] for i in range(4)]\n\
         \x20       floor.buildFromPolesMultsKnots(poles, [4, 4], [4, 4], [0, whole], [0, whole], False, False, 3, 3)\n\
         \x20       for x in ends:\n\
         \x20           floor.insertUKnot(x * whole, times, 0)\n\
         \x20           floor.insertVKnot(x * whole, times, 0)\n\
         \x20       made.append(floor.toShape().extrude(up))\n\
         \x20       if times == 1:\n\
         \x20           made.append(Part.OffsetSurface(floor, 1.0).toShape().extrude(up))\n"
    ));
    let cases = [(1, 1), (1, 3), (1000, 1), (1000, 3)];
    let mut left = made.iter();
    for (whole, times) in cases {
        let hows = [
            ("the front", 0.0),
            ("the floor", 0.0),
            ("off the floor", 1.0),
        ];
        for (how, z) in hows.into_iter().take(if times == 1 { 3 } else { 2 }) {
            let shape = left.next().unwrap();
            let how = format!("{how} over {whole}, its knots {times} over");
            // Along the bottom's four edges, at and between the knots by each end, and up the
            // four upright ones.
            for x in [
                0.0,
                2.5e-4,
                7e-4,
                1.2e-3,
                1.7e-3,
                5.0,
                10.0 - 1.7e-3,
                10.0 - 1.2e-3,
                10.0 - 2.5e-4,
                10.0,
            ] {
                for (from, at) in [
                    ([5.0, 0.0, z], [x, 0.0, z]),
                    ([10.0, 5.0, z], [10.0, x, z]),
                    ([5.0, 10.0, z], [x, 10.0, z]),
                    ([0.0, 5.0, z], [0.0, x, z]),
                ] {
                    let what = format!("{how}, at {at:?}");
                    asked.angle(&what, (shape, edge_at(shape, from)), at, 90.0, true);
                }
            }
            for (x, y) in [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)] {
                let at = [x, y, z + 2.0];
                let what = format!("{how}, up at {at:?}");
                asked.angle(&what, (shape, edge_at(shape, at)), at, 90.0, true);
            }
        }
    }
    asked.all_right();
}

#[test]
fn a_round_wall_with_a_short_piece_at_each_end_has_its_sides() {
    // A quarter of a disc about the origin, 4 high, its round side a spline with a knot 3e-4 mm
    // from each end, twice over to make the pieces there arcs of their own: its sides are square
    // at both ends. Of radius 1 it has turned by 3e-4 of a radian by the knot. Of 0.01, by 1.7°,
    // and by 8.6° at another knot 1.5e-3 from the end, past which it's more than a tenth of a
    // radian from how it ends: it's judged by the first piece long enough, and told as it is.
    let radii = [(1.0, "[3e-4]"), (0.01, "[3e-4, 1.5e-3]")];
    let made = shapes(&format!(
        "for r, knots in [{}]:\n\
         \x20   for times in (1, 2):\n\
         \x20       round = Part.BezierCurve()\n\
         \x20       round.setPoles([V(r, 0, 0), V(r, r, 0), V(0, r, 0)])\n\
         \x20       round.setWeight(2, 0.5 ** 0.5)\n\
         \x20       round = round.toBSpline()\n\
         \x20       assert round.Degree == 2\n\
         \x20       a, b = round.FirstParameter, round.LastParameter\n\
         \x20       ends = [round.parameterAtDistance(k, a) for k in knots]\n\
         \x20       ends += [round.parameterAtDistance(-k, b) for k in knots]\n\
         \x20       for u in ends:\n\
         \x20           round.insertKnot(u, times, 0)\n\
         \x20       sides = [Part.makeLine(V(0, r, 0), V(0, 0, 0)), Part.makeLine(V(0, 0, 0), V(r, 0, 0))]\n\
         \x20       made.append(Part.Face(Part.Wire([round.toShape()] + sides)).extrude(V(0, 0, 4)))\n",
        radii
            .map(|(r, knots)| format!("({r:?}, {knots})"))
            .join(", ")
    ));
    let mut asked = Asked::within(PROMISED);
    let cases = radii.iter().flat_map(|(r, _)| [(r, 1), (r, 2)]);
    for ((&r, times), shape) in cases.zip(&made) {
        let how = format!("{r} round, its knots {times} over");
        for end in [[r, 0.0], [0.0, r]] {
            let [x, y] = end;
            let up = edge_at(shape, [x, y, 2.0]);
            for z in [0.0, 1.0, 4.0] {
                let what = format!("{how}, up at {end:?}");
                asked.angle(&what, (shape, up), [x, y, z], 90.0, true);
            }
            let round = joining(shape, [r, 0.0, 0.0], [0.0, r, 0.0]);
            let what = format!("{how}, round at {end:?}");
            asked.angle(&what, (shape, round), [x, y, 0.0], 90.0, true);
        }
    }
    asked.all_right();
}

#[test]
fn a_loft_of_sides_with_a_short_piece_at_each_end_has_its_corners() {
    // A square rod lofted smoothly through three sections, each side with a knot 5e-4 mm from each
    // end: 90 all the way up each corner, and along its bottom.
    let made = shapes(
        "sections = []\n\
         for z in (0, 4, 8):\n\
         \x20   ring = [V(0, 0, z), V(10, 0, z), V(10, 10, z), V(0, 10, z), V(0, 0, z)]\n\
         \x20   sides = []\n\
         \x20   for p, q in zip(ring, ring[1:]):\n\
         \x20       side = Part.LineSegment(p, q).toBSpline()\n\
         \x20       side.increaseDegree(3)\n\
         \x20       a, b = side.FirstParameter, side.LastParameter\n\
         \x20       for x in (5e-5, 1 - 5e-5):\n\
         \x20           side.insertKnot(a + x * (b - a), 1, 0)\n\
         \x20       sides.append(side.toShape())\n\
         \x20   sections.append(Part.Wire(sides))\n\
         made.append(Part.makeLoft(sections, True, False))\n",
    );
    let mut asked = Asked::within(PROMISED);
    let loft = &made[0];
    for (x, y) in [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)] {
        let up = edge_at(loft, [x, y, 4.0]);
        for z in [0.0, 2.0, 4.0, 8.0] {
            let at = [x, y, z];
            asked.angle(&format!("up at {at:?}"), (loft, up), at, 90.0, true);
        }
    }
    let front = edge_at(loft, [5.0, 0.0, 0.0]);
    for x in [0.0, 5.0, 10.0] {
        let at = [x, 0.0, 0.0];
        asked.angle(&format!("along at {at:?}"), (loft, front), at, 90.0, true);
    }
    asked.all_right();
}

#[test]
fn a_short_piece_whose_next_is_as_short_by_its_own_parameters_isnt_told() {
    // What's known not to be told, and is safe. How long a piece must be is worked out from how
    // fast the short one goes, so on a spline whose knots are as far apart by its own parameters,
    // though its pieces are 5e-4 mm and 10 long, no piece seems long enough: each is 5 long by its
    // parameters, and the short one goes 1e-4 mm for each, so that it'd take 6, 2 · 3 · 1e-5 mm /
    // (0.1 · 1e-4), for poles 1e-5 mm out to turn it by no more than a tenth. The box it's the front
    // of is square at its corners, and at the one its short piece is at it's said not to be known.
    let made = shapes(
        "front = Part.LineSegment(V(0, 0, 0), V(10, 0, 0)).toBSpline()\n\
         front.increaseDegree(3)\n\
         a, b = front.FirstParameter, front.LastParameter\n\
         front.insertKnot(a + 5e-5 * (b - a), 3, 0)\n\
         front.setKnot(2, (a + b) / 2)\n\
         ring = [V(10, 0, 0), V(10, 10, 0), V(0, 10, 0), V(0, 0, 0)]\n\
         rest = [Part.makeLine(p, q) for p, q in zip(ring, ring[1:])]\n\
         made.append(Part.Face(Part.Wire([front.toShape()] + rest)).extrude(V(0, 0, 8)))\n",
    );
    let shape = &made[0];
    let front = edge_where(shape, |e| {
        [e.start, e.middle, e.end]
            .iter()
            .all(|&[_, y, z]| y.abs().max(z.abs()) < 1e-6)
    });
    assert_eq!(trouble(shape, front, [0.0; 3]), SidesTrouble::NoDirection);
    let at = [0.0, 0.0, 4.0];
    let told = trouble(shape, edge_at(shape, at), at);
    assert!(matches!(told, SidesTrouble::NoNormal { .. }), "{told:?}");
    let mut asked = Asked::within(PROMISED);
    for x in [5.0, 10.0] {
        asked.angle("along", (shape, front), [x, 0.0, 0.0], 90.0, true);
    }
    let at = [10.0, 0.0, 4.0];
    asked.angle("up", (shape, edge_at(shape, at)), at, 90.0, true);
    // Nor is a tip whose first piece is as short, here the flat triangle's: beside a point it's
    // only read where a file's poles could turn it by a tenth at most. At the end of that piece's
    // first eighth it's 6.25e-5 mm wide, and poles 1e-5 out turn it by 2e-5 over that, 0.32, and
    // by 0.08 the way along it.
    let made = shapes(
        "patch = Part.BSplineSurface()\n\
         rows = [[V(5 * j, 5 * j * i, 0) for j in (0, 1, 2)] for i in (0, 1)]\n\
         patch.buildFromPolesMultsKnots(rows, [2, 2], [3, 3], [0, 1], [0, 1], False, False, 1, 2)\n\
         patch.insertVKnot(5e-5, 1, 0)\n\
         made.append(patch.toShape().extrude(V(0, 0, 4)))\n",
    );
    let side = joining(&made[0], [0.0; 3], [10.0, 0.0, 0.0]);
    let told = trouble(&made[0], side, [0.0; 3]);
    assert!(matches!(told, SidesTrouble::NoNormal { .. }), "{told:?}");
    let at = [5.0, 0.0, 0.0];
    asked.angle("beside the tip", (&made[0], side), at, 90.0, true);
    asked.all_right();
}

#[test]
fn a_tip_whose_edge_is_drawn_a_hair_off_its_surface_is_told_all_the_same() {
    // The flat triangle with its point at the origin, 10 along x and up to y = x, its side along x
    // the surface's u = 0, or its u = 1; the side's own line on the surface is a hair past that,
    // as a rough file's is. There's no surface past it to be another's. Swept straight: 90.
    let past = [0.0, 1e-10, 1e-9, 1e-8];
    let made = shapes(&format!(
        "V2, G = App.Base.Vector2d, Part.Geom2d\n\
         for past in {past:?}:\n\
         \x20   for spline in (False, True) if past != 1e-10 else (False,):\n\
         \x20       for end in (0, 1):\n\
         \x20           rows = [[V(5 * j, 5 * j * abs(i - end), 0) for j in (0, 1, 2)] for i in (0, 1)]\n\
         \x20           patch = Part.BSplineSurface() if spline else Part.BezierSurface()\n\
         \x20           if spline:\n\
         \x20               patch.buildFromPolesMultsKnots(rows, [2, 2], [3, 3], [0, 1], [0, 1], False, False, 1, 2)\n\
         \x20           else:\n\
         \x20               patch.increase(1, 2)\n\
         \x20               for i, row in enumerate(rows):\n\
         \x20                   for j, pole in enumerate(row):\n\
         \x20                       patch.setPole(i + 1, j + 1, pole)\n\
         \x20           side, rest = (1 + past, 0) if end else (-past, 1)\n\
         \x20           corners = [(side, 0), (side, 1), (rest, 1), (rest, 0)]\n\
         \x20           on = lambda a, b: G.Line2dSegment(V2(*a), V2(*b)).toShape(patch)\n\
         \x20           ring = [on(a, b) for a, b in zip(corners, corners[1:])]\n\
         \x20           face = Part.Face(patch, Part.Wire(ring))\n\
         \x20           made.append(face.extrude(V(0, 0, 4)))\n"
    ));
    let mut asked = Asked::within(PROMISED);
    let mut left = made.iter();
    for past in past {
        // (FreeCAD draws no edge a ten-billionth past a spline.)
        let hows = ["first", "last", "a spline's first", "a spline's last"];
        for how in hows.into_iter().take(if past == 1e-10 { 2 } else { 4 }) {
            let shape = left.next().unwrap();
            let side = edge_at(shape, [5.0, 0.0, 0.0]);
            for x in beside(5.0) {
                let what = format!("{past} past its {how}, {x} along");
                asked.angle(&what, (shape, side), [x, 0.0, 0.0], 90.0, true);
            }
        }
    }
    asked.all_right();
}

#[test]
fn a_hair_short_beside_its_wall_isnt_told_as_the_wall_whichever_way_it_goes() {
    // The flat triangle a hundred times as large, one pole of its point a hundredth of a mm out of
    // its plane: at the point the surface goes across by that alone, 0 or 180 inside, and a
    // hundredth of the way along it's flat to a tenth of a degree.
    let mut asked = Asked::within(PROMISED);
    for exchanged in [false, true] {
        for out in [-1e-2, 1e-2] {
            let kind = Kind {
                exchanged,
                ..Kind::default()
            };
            let moved = |i| {
                if i == 1 {
                    [0.0, 0.0, out / 100.0]
                } else {
                    [0.0; 3]
                }
            };
            let mut poles = triangle(3, moved);
            for p in poles.iter_mut().flatten().flatten() {
                *p *= 100.0;
            }
            let shape = &swept(&[(poles, [0.0, 0.0, 4.0])], kind)[0];
            let side = edge_at(shape, [500.0, 0.0, 0.0]);
            let what = format!("{out} out, {exchanged}");
            asked.angle(&what, (shape, side), [0.0; 3], 90.0, false);
            asked.angle(&what, (shape, side), [500.0, 0.0, 0.0], 90.0, true);
        }
    }
    asked.all_right();
}

#[test]
fn a_wall_that_crosses_itself_beside_its_tip_isnt_told_by_what_its_before_that() {
    // A flat patch from its point at the origin, one side along x, the other a curve that leaves
    // the point below that side, crosses it a twenty-first of the way along, and goes on above:
    // up to there the patch is inside out. Its two sides' poles are (5, 0) and (10, 0), and
    // (5, -0.25) and (10, 10), so that it's 2 s (1 - s) (-0.25) + 10 s squared across: nothing at
    // s = 0.5 / 10.5. Swept straight: 90 past that, and before it 90 or none.
    let mut asked = Asked::within(PROMISED);
    let mid = |y: f64| [5.0, y, 0.0];
    let poles = vec![
        vec![[0.0; 3], mid(0.0), [10.0, 0.0, 0.0]],
        vec![[0.0; 3], mid(-0.25), [10.0, 10.0, 0.0]],
    ];
    for exchanged in [false, true] {
        let kind = Kind {
            exchanged,
            ..Kind::default()
        };
        let shape = &swept(&[(poles.clone(), [0.0, 0.0, 4.0])], kind)[0];
        let side = edge_at(shape, [5.0, 0.0, 0.0]);
        for x in beside(5.0) {
            let what = format!("{x} along, {exchanged}");
            asked.angle(&what, (shape, side), [x, 0.0, 0.0], 90.0, x > 1.0);
        }
    }
    asked.all_right();
}

#[test]
fn a_long_thin_floor_askew_has_its_sides() {
    // A flat patch 1,000 mm along x and 0.02 wide, its ends from (0, 0) to (1000, 0.02): which way
    // it goes along one side is 0.00115 degrees from the way it goes along the other. Swept
    // straight: 90.
    let along = [0.0, 500.0, 1000.0];
    let poles = [0.0, 1.0].map(|v| along.map(|x| [x + 1000.0 * v, 0.02 * v, 0.0]).to_vec());
    let mut asked = Asked::within(PROMISED);
    for exchanged in [false, true] {
        let kind = Kind {
            exchanged,
            ..Kind::default()
        };
        let shape = &swept(&[(poles.to_vec(), [0.0, 0.0, 4.0])], kind)[0];
        let side = edge_at(shape, [500.0, 0.0, 0.0]);
        for x in along {
            let what = format!("{x} along, {exchanged}");
            asked.angle(&what, (shape, side), [x, 0.0, 0.0], 90.0, true);
        }
    }
    asked.all_right();
}

#[test]
fn a_tip_that_isnt_its_surfaces_first_poles_is_still_the_surfaces_own() {
    // v times a curve of degree 2 from (10, 0, 10) by (10, 10, 10) to (0, 10, 10), as a cubic
    // along v whose knots are even, each once: a point at v = 0, but its first poles are at
    // v = −1. Along its side to (0, 10, 10) it's square to (0, 1, −1), and leaves it along x.
    // Swept by (−4, −4, 4), which is out of the other way.
    let shape = &shapes(
        "ways = [(10, 0, 10), (10, 10, 10), (0, 10, 10)]\n\
         rows = [[V(*way) * v for v in (-1, 0, 1, 2)] for way in ways]\n\
         patch = Part.BSplineSurface()\n\
         patch.buildFromPolesMultsKnots(rows, [3, 3], [1] * 8, [0, 1], \
         [-3, -2, -1, 0, 1, 2, 3, 4], False, False, 2, 3)\n\
         made.append(patch.toShape().extrude(V(-4, -4, 4)))\n",
    )[0];
    let side = edge_at(shape, [0.0, 5.0, 5.0]);
    let half = 0.5f64.sqrt();
    let ways = [[1.0, 0.0, 0.0], [0.0, half, -half]];
    let mut asked = Asked::within(PROMISED / 2.0);
    for far in [0.0, 1e-6, 0.01, 1.0, 5.0, 9.0] {
        let what = format!("{far} along");
        asked.ways(&what, (shape, side), [0.0, far, far], ways, true);
    }
    asked.all_right();
}

#[test]
fn a_wall_with_an_end_too_small_for_its_body_is_told_as_it_is_or_not_at_all() {
    // A wall 100 mm long, straight across from the x axis to (0, 0, 0.009) at one end and (100, 1,
    // 0) at the other, so along (0, v, 0.009 (1 − v)) from its side at 100v. Swept by (0, 3, −4),
    // which is to the same side of that all along. Its body is good to 1e-7 mm, or only to 0.01,
    // where that end is a point.
    let patch = vec![
        vec![[0.0; 3], [100.0, 0.0, 0.0]],
        vec![[0.0, 0.0, 0.009], [100.0, 1.0, 0.0]],
    ];
    let mut asked = Asked::within(PROMISED);
    for (tolerance, must) in [(None, true), (Some(0.01), false)] {
        let kind = Kind {
            tolerance,
            ..Kind::default()
        };
        let shape = &swept(&[(patch.clone(), [0.0, 3.0, -4.0])], kind)[0];
        let side = edge_at(shape, [50.0, 0.0, 0.0]);
        for x in [0.0, 10.0, 30.0, 50.0, 90.0] {
            let v = x / 100.0;
            let across = [v, 0.009 * (1.0 - v)];
            let long = 5.0 * libm::hypot(across[0], across[1]);
            let want = libm::acos((3.0 * across[0] - 4.0 * across[1]) / long) * 180.0 / PI;
            let what = format!("{tolerance:?}, {x} along");
            asked.angle(&what, (shape, side), [x, 0.0, 0.0], want, must);
        }
    }
    asked.all_right();
}

/// Roofs 20 wide and 10 long, up to the ridge x = 0, z = 10 and down again, each one surface with
/// a crease along the ridge that both of its faces share: a spline, a line swept, and a gable
/// swept, each of its two sides a piece of one curve with a corner.
const CREASED_ROOFS: &str = "bends = [V(-10, 0, 0), V(0, 0, 10), V(10, 0, 0)]\n\
     patch = Part.BSplineSurface()\n\
     patch.buildFromPolesMultsKnots([[p, p + V(0, 10, 0)] for p in bends], [2, 1, 2], \
     [2, 2], [0, 1, 2], [0, 1], False, False, 1, 1)\n\
     line = Part.BSplineCurve()\n\
     line.buildFromPolesMultsKnots(bends, [2, 1, 2], [0, 1, 2], False, 1)\n\
     swept = Part.SurfaceOfExtrusion(line, V(0, 1, 0))\n\
     corners = [V(-10, 0, 0), V(10, 0, 0), V(10, 10, 0), V(-10, 10, 0), V(-10, 0, 0)]\n\
     ends = [Part.Face(Part.makePolygon([p + V(0, y, 0) for p in bends + bends[:1]])) \
     for y in (0, 10)]\n\
     for roof, long in ((patch, 1), (swept, 10)):\n\
     \x20   halves = [roof.toShape(0, 1, 0, long), roof.toShape(1, 2, 0, long)]\n\
     \x20   shell = Part.makeShell(halves + ends + [Part.Face(Part.makePolygon(corners))])\n\
     \x20   shell.sewShape()\n\
     \x20   solid = Part.makeSolid(shell)\n\
     \x20   solid.fix(1e-7, 1e-7, 1e-6)\n\
     \x20   assert solid.isValid() and abs(solid.Volume - 1000) < 1e-6\n\
     \x20   made.append(solid)\n\
     sides = [line.toShape(0, 1), line.toShape(1, 2), Part.makeLine(bends[2], bends[0])]\n\
     made.append(Part.Face(Part.Wire(sides)).extrude(V(0, 10, 0)))\n";
const ROOFS: [&str; 3] = ["a spline", "swept", "a gable swept"];

#[test]
fn an_edge_on_a_crease_of_a_surface_two_faces_share_has_each_ones_own_side() {
    // The two halves of the roof go down at 45° from the ridge they share: 90° between them. And
    // the sides of the gable, which end on the crease, have their own half's normal there, and
    // the way into the gable square to that. And a roof of one face, turned any way, then cut
    // down along its ridge by a boolean, one half left, or the other: 45° there, by the half
    // that's left.
    let made = shapes(CREASED_ROOFS);
    let half = 0.5f64.sqrt();
    let mut asked = Asked::within(PROMISED);
    let mut ways = Asked::within(PROMISED / 2.0);
    for (shape, how) in made.iter().zip(ROOFS) {
        for x in [-1.0, 1.0] {
            let side = edge_at(shape, [5.0 * x, 0.0, 5.0]);
            for down in [0.0, 1.0] {
                let what = format!("{how}, the side toward {x}, {down} down");
                let at = [x * down, 0.0, 10.0 - down];
                let want = [[-x * half, 0.0, -half], [x * half, 0.0, half]];
                ways.ways(&what, (shape, side), at, want, true);
            }
        }
        let ridge = edge_at(shape, [0.0, 5.0, 10.0]);
        for y in [0.0, 3.0, 5.0, 10.0] {
            let what = format!("{how}, {y} along");
            asked.angle(&what, (shape, ridge), [0.0, y, 10.0], 90.0, true);
        }
    }
    let turns = [0.0, 20.0, 40.0, 70.0, 110.0, 163.0];
    let halves = shapes(&format!(
        "{CREASED_ROOFS}\
         rim = Part.Wire([line.toShape(), Part.makeLine(bends[2], bends[0])])\n\
         one = Part.Face(rim).extrude(V(0, 10, 0))\n\
         assert len(one.Faces) == 4\n\
         made = []\n\
         for turn in {turns:?}:\n\
         \x20   for nurbs in (False, True):\n\
         \x20       for x in (-20, 0):\n\
         \x20           roof = one.toNurbs() if nurbs else one\n\
         \x20           pair = [roof.copy(), Part.makeBox(20, 20, 20, V(x, -5, -5))]\n\
         \x20           for body in pair:\n\
         \x20               body.rotate(V(0, 0, 0), V(1, 2, 3), turn)\n\
         \x20           made.append(pair[0].cut(pair[1]).Solids[0])\n"
    ));
    for (turn, four) in turns.iter().zip(halves.chunks(4)) {
        let turned = |p: [f64; 3]| apply(&rotation([1.0, 2.0, 3.0], *turn), p, [0.0; 3]);
        let hows = ["past, swept", "before, swept", "past", "before"];
        for (shape, half) in four.iter().zip(hows) {
            let ridge = edge_at(shape, turned([0.0, 5.0, 10.0]));
            for y in [0.0, 3.0, 5.0, 10.0] {
                let what = format!("turned {turn}, the half {half} the crease, {y} along");
                asked.angle(&what, (shape, ridge), turned([0.0, y, 10.0]), 45.0, true);
            }
        }
    }
    ways.all_right();
    asked.all_right();
}

#[test]
fn a_short_nose_is_told_or_not_and_never_as_the_wall_past_it() {
    // A wall cubic along x, 100 long and 100 wide at its end, its two knots double, so that it
    // only starts as straight as it goes on: flat, y = ux, but for its second poles at a third of
    // its first span, `nose` long, as far below z = 0 as they're out in y. So it starts by going
    // down at 45° in x and u, and is z = −ux(1 − x/nose)² to the first knot: 90° and arctan (1 −
    // x/nose)² from the wall up z along x. Its poles at its point are up to `apart` from one
    // another, up and down in turn, all within a vertex as rough: half of that, times its degree
    // and its spans, is its rate across there, and x beside it. It's read from where x is 2e-4 mm
    // for each degree and span on, where a file's poles 1e-5 out turn it by a tenth of a radian,
    // turned by the one over the other; and told short of there where that's in the first 128th
    // of the nose, and turns it by no more than 1e-4.
    let mut asked = Asked::within(PROMISED);
    let promised = asked.near;
    for (degree, spans, nose, apart, rough, exchanged) in [
        (3, 1, 3.0, 1e-9, 1e-7, false),
        (3, 1, 3.0, 1e-5, 1e-5, false),
        (3, 1, 5.0, 1.5e-7, 1e-5, true),
        (3, 1, 0.5, 2e-6, 1e-5, true),
        (3, 8, 1.0, 1e-9, 1e-7, false),
        (3, 8, 0.2, 9e-8, 1e-7, true),
        (5, 32, 10.0, 1e-9, 1e-7, true),
        (5, 32, 1.0, 9e-8, 1e-7, false),
        (5, 32, 1.0, 5e-10, 1e-7, true),
        (5, 32, 0.01, 1e-9, 1e-7, false),
        (5, 32, 0.01, 0.0, 1e-7, true),
    ] {
        for place in PLACES {
            let shape = &shapes(&format!(
                "p, n, k = {degree}, {spans}, {nose:?} / 100\n\
                 along, across = [0, k, min(0.5, 8 * k), 1], [i / n for i in range(n + 1)]\n\
                 deep = [p + 1] + [1] * (n - 1) + [p + 1]\n\
                 flat = [0] * p + across + [1] * p\n\
                 far = [0] * 4 + [along[1]] * 2 + [along[2]] * 2 + [1] * 4\n\
                 rows = []\n\
                 for i in range(n + p):\n\
                 \x20   u = sum(flat[i + 1 : i + p + 1]) / p\n\
                 \x20   x = [100 * sum(far[j + 1 : j + 4]) / 3 for j in range(8)]\n\
                 \x20   row = [V(a, a * u, -a * u if j == 1 else 0) for j, a in enumerate(x)]\n\
                 \x20   if 0 < i < n + p - 1:\n\
                 \x20       row[0] = V(0, 0, {apart:?} * (0.5 if i % 2 else -0.5))\n\
                 \x20   rows.append([V(*{place:?}) + pole for pole in row])\n\
                 patch = Part.BSplineSurface()\n\
                 patch.buildFromPolesMultsKnots(rows, deep, [4, 2, 2, 4], across, along, \
                 False, False, p, 3)\n\
                 if {}: patch.exchangeUV()\n\
                 body = patch.toShape().extrude(V(0, 0, 4))\n\
                 body.fixTolerance({rough:?})\n\
                 made.append(body)\n",
                if exchanged { "True" } else { "False" }
            ))[0];
            let put = Put { turn: 0.0, place };
            let side = edge_where(shape, |e| {
                let [x, y, z] = sub(e.middle, place);
                y.abs() < 1e-6 && z.abs() < 1e-6 && x > 1.0
            });
            for part in [0.0, 0.01, 0.1, 0.3, 0.5, 0.9] {
                let want = 90.0 + libm::atan((1.0 - part) * (1.0 - part)) * 180.0 / PI;
                let what = format!("{degree}, {spans}, {nose}, {apart}, {part} along, {place:?}");
                let at = put.point([part * nose, 0.0, 0.0]);
                let times = f64::from(degree * spans);
                let (x, read) = (part * nose, 2e-4 * times);
                let hair = 0.5 * apart * times / x.max(read);
                let must = x > 1.5 * read || (128.0 * read < nose && hair < 1e-4);
                let turned = if x < 0.9 * read { 0.0 } else { hair };
                asked.near = promised + turned * 180.0 / PI;
                asked.angle(&what, (shape, side), at, want, must);
            }
        }
    }
    asked.all_right();
}

#[test]
fn a_curve_that_stops_dead_goes_the_way_it_starts_however_short_or_no_way() {
    // A side whose curve stops dead at the origin and starts off down at 45° for `nose` mm, to
    // its first knot, and past it goes along x to (100, 0). Swept up z, and turned about the
    // line x = −50 along y: at the origin its end goes up at 45° from it, and its wall's
    // normal is out the other way. A nose of a tenth of a micrometre, whose poles in a file
    // could be as far out, leaves its wall none. And one three hundredths of a millimetre long,
    // on a side nearly a kilometre long, is told from places a 10^10th of the way along it.
    let half = 0.5f64.sqrt();
    let ways = [[half, half, 0.0], [-half, -half, 0.0]];
    let mut asked = Asked::within(PROMISED / 2.0);
    for (nose, out, long) in [
        (1.0, 1e7, 100.0),
        (0.01, 1e7, 100.0),
        (1e-4, 0.0, 100.0),
        (1e-5, 0.0, 100.0),
        (0.03, 1e7, 9e5),
    ] {
        let place = |p: &[f64; 3]| long < 1e5 || p[0] == 0.0;
        for place in PLACES.into_iter().filter(place) {
            let made = shapes(&format!(
                "n, long = {nose:?}, {long:?}\n\
                 side = Part.BSplineCurve()\n\
                 poles = [(0, 0), (0, 0), (n, -n), (0.3 * long, -n), (0.6 * long, 0), (long, 0)]\n\
                 at = V(*{place:?})\n\
                 poles = [at + V(x, y, 0) for x, y in poles]\n\
                 side.buildFromPolesMultsKnots(poles, [4, 2, 4], [0, n / long, 1], False, 3)\n\
                 a, b = at + V(long, 10, 0), at + V(0, 10, 0)\n\
                 rest = [Part.makeLine(*ends) for ends in ((poles[-1], a), (a, b), (b, at))]\n\
                 face = Part.Face(Part.Wire([side.toShape()] + rest))\n\
                 made.append(face.extrude(V(0, 0, 4)))\n\
                 made.append(face.revolve(at + V(-50, 0, 0), V(0, 1, 0), 90))\n"
            ));
            for (shape, how) in made.iter().zip(["swept", "turned"]) {
                let side = edge_where(shape, |e| {
                    (e.middle[2] - place[2]).abs() < 1e-6
                        && matches!(e.curve, EdgeCurve::Bspline { .. })
                });
                let must = dot(place, place) < out * out;
                let what = format!("{how}, {nose}, {place:?}");
                asked.ways(&what, (shape, side), place, ways, must);
            }
        }
    }
    asked.all_right();
}

/// The front of a box, along x from the origin to (100, 0), whose curve stays where it is for a
/// part of its parameters: at the origin for the first half of them, or at (100, 0) for the last
/// nine tenths. Each box, and that edge at its foot, which is 100 mm long.
fn resting() -> Vec<(Shape, u32)> {
    let made = shapes(
        "for still, goes, knot in ((4, 1, 0.5), (1, 4, 0.1)):\n\
         \x20   side = Part.BSplineCurve()\n\
         \x20   poles = [V(0, 0, 0)] * still + [V(100, 0, 0)] * goes\n\
         \x20   side.buildFromPolesMultsKnots(poles, [4, 1, 4], [0, knot, 1], False, 3)\n\
         \x20   corners = [V(100, 0, 0), V(100, 10, 0), V(0, 10, 0), V(0, 0, 0)]\n\
         \x20   rest = [Part.makeLine(*ends) for ends in zip(corners, corners[1:])]\n\
         \x20   face = Part.Face(Part.Wire([side.toShape()] + rest))\n\
         \x20   made.append(face.extrude(V(0, 0, 4)))\n",
    );
    let with_side = |shape: Shape| {
        let side = edge_where(&shape, |e| {
            e.middle[2].abs() < 1e-6 && matches!(e.curve, EdgeCurve::Bspline { .. })
        });
        let length = describe_whole(&shape).unwrap().edges[side as usize - 1].length;
        assert!((length - 100.0).abs() < 1e-6, "{length}");
        (shape, side)
    };
    made.into_iter().map(with_side).collect()
}

#[test]
fn a_curve_that_stands_still_and_then_goes_isnt_a_point() {
    // There's no way it goes where it stands, but it's an edge, and at its other end it's square to
    // what's swept from it.
    let (shape, side) = &resting()[0];
    assert_eq!(trouble(shape, *side, [0.0; 3]), SidesTrouble::NoDirection);
    let mut asked = Asked::within(PROMISED);
    let end = [100.0, 0.0, 0.0];
    asked.angle("its other end", (shape, *side), end, 90.0, true);
    asked.all_right();
}

#[test]
fn a_known_wrong_point_is_what_an_edge_whose_curve_rests_for_most_of_it_is_called() {
    // **What's pinned here is wrong, and known to be** (docs/design/simulation.md, section 8). An
    // edge 100 mm long is no point, and where its curve rests it has no way it goes that can be
    // told: `NoDirection`, as the test before this one's. But how fast a curve goes is asked a
    // sixth of the way along it, half way, and five sixths, and one that rests at all three is
    // called a point where it rests. It's right at its other end.
    let (shape, side) = &resting()[1];
    let rests = [100.0, 0.0, 0.0];
    assert_eq!(trouble(shape, *side, rests), SidesTrouble::Degenerate);
    let mut asked = Asked::within(PROMISED);
    asked.angle("its other end", (shape, *side), [0.0; 3], 90.0, true);
    asked.all_right();
}

#[test]
fn a_tight_bend_in_a_loose_body_has_its_own_angle() {
    // A sheet flat for 50 mm and then round by a quarter of 0.07 mm in radius, two cubics, to its
    // end, straight up z. Swept back and up by (−4, 0, 4), it's 135° between the sheet, down
    // from its end, and the wall that goes by the sweep. The body's vertices are good to 0.01
    // mm, and the round's poles no farther apart than two of those.
    let shape = &shapes(
        "import math\n\
         r, quarter = 0.07, math.pi / 4\n\
         k = 4 / 3 * math.tan(quarter / 4)\n\
         at = lambda t: V(r * math.sin(t), 0, r - r * math.cos(t))\n\
         way = lambda t: V(math.cos(t), 0, math.sin(t))\n\
         line = [V(-50, 0, 0), V(-33, 0, 0), V(-17, 0, 0), V(0, 0, 0)]\n\
         for a in (0, quarter):\n\
         \x20   b = a + quarter\n\
         \x20   line += [at(a) + way(a) * (k * r), at(b) - way(b) * (k * r), at(b)]\n\
         knots = [0, 50, 50 + r * quarter, 50 + 2 * r * quarter]\n\
         patch = Part.BSplineSurface()\n\
         patch.buildFromPolesMultsKnots([line, [p + V(0, 10, 0) for p in line]], [2, 2], \
         [4, 3, 3, 4], [0, 1], knots, False, False, 1, 3)\n\
         body = patch.toShape().extrude(V(-4, 0, 4))\n\
         body.fixTolerance(0.01)\n\
         made.append(body)\n",
    )[0];
    let end = edge_at(shape, [0.07, 5.0, 0.07]);
    let mut asked = Asked::within(PROMISED);
    for y in [0.0, 5.0] {
        asked.angle(&format!("{y}"), (shape, end), [0.07, y, 0.07], 135.0, true);
    }
    asked.all_right();
}

#[test]
fn a_wall_of_a_high_degree_is_told_right_or_not_at_all() {
    // A wall from (30, 0, 100) and (0, 30, 100) down to its point at the origin, straight along
    // its one side, a, and going in and out by a tenth at each other pole of its other, b, but not
    // at the last: so along a it starts between a and b. OCCT adds up its powers, and to the
    // 19th they're some 1e8 times what they come to. Swept out by d, it's the angle between b
    // and d, both square to a. (OCCT can't sweep one of degree 21 with half of that.)
    let (a, b, d) = ([30.0, 0.0, 100.0], [0.0, 30.0, 100.0], [-3.0, -3.0, 1.0]);
    let square = |to: [f64; 3]| {
        let along = dot(to, a) / dot(a, a);
        normalize(sub(to, a.map(|c| along * c)))
    };
    let want = libm::acos(dot(square(b), square(d))) * 180.0 / PI;
    let mut asked = Asked::within(PROMISED);
    for degree in [5, 9, 13, 17, 19] {
        let row = |of: [f64; 3], by: f64| -> Vec<[f64; 3]> {
            (0..=degree)
                .map(|j| {
                    let part = 1.0 - f64::from(j) / f64::from(degree);
                    let by = if j % 2 == 1 { by } else { 0.0 };
                    let [x, y, z] = of.map(|c| c * part);
                    [x, y * (1.0 + by), z * (1.0 - by)]
                })
                .collect()
        };
        let patch = vec![row(a, 0.0), row(b, 0.1)];
        let shape = &swept(&[(patch, d)], Kind::default())[0];
        let side = edge_at(shape, a.map(|c| c / 2.0));
        for part in [0.0, 1e-9, 1e-8, 3e-8] {
            let what = format!("degree {degree}, {part} along");
            asked.angle(&what, (shape, side), a.map(|c| c * part), want, degree < 10);
        }
    }
    asked.all_right();
}

/// A disc in a plane tilted by `tilt` about x, as one rational patch with four sides, its rim
/// from `turn` cut `split` on, half way round, and `split` past that; its poles and weights to
/// `decimals`, its u and v `exchanged` or not.
#[derive(Debug, Clone, Copy)]
struct Disc {
    r: f64,
    split: f64,
    turn: f64,
    tilt: f64,
    decimals: usize,
    exchanged: bool,
}

#[test]
fn a_corner_where_two_sides_run_on_isnt_read_from_its_poles_rounding() {
    // At each corner of the disc one side runs on into the next: Du and Dv are in line there, and
    // its poles' rounding in a file, to seven decimals, six, or five, has them cross by a hair,
    // over or back. Flat, or tilted, so that they're out of its plane too, which leaves nothing to
    // tell a corner's normal by. Swept square to it: 90° all round the rim. Where its sides are
    // as long as each other its two rates are as well; where they aren't, one of them is far past
    // what the rounding makes of it.
    let mut discs = vec![];
    for r in [7.0, 11.3, 23.9] {
        for tilt in [0.0, 0.7] {
            for decimals in [15, 7, 6, 5] {
                discs.push(Disc {
                    r,
                    split: PI / 2.0,
                    turn: PI / 4.0,
                    tilt,
                    decimals,
                    exchanged: false,
                });
            }
        }
    }
    for (r, split, turn, tilt) in [
        (26.0, 0.2, 2.22, 0.0),
        (28.0, 0.2, 2.96, 0.0),
        (25.0, 0.2, 1.85, 0.7),
        (23.0, 0.3, 1.11, 0.7),
        (24.0, 0.3, 1.48, 0.7),
    ] {
        for exchanged in [false, true] {
            discs.push(Disc {
                r,
                split,
                turn,
                tilt,
                decimals: 5,
                exchanged,
            });
        }
    }
    let list: Vec<_> = discs
        .iter()
        .map(|d| {
            (
                d.r,
                d.split,
                d.turn,
                d.tilt,
                d.decimals,
                u8::from(d.exchanged),
            )
        })
        .collect();
    let made = shapes(&format!(
        "from math import cos, sin, pi\n\
         for r, split, turn, tilt, decimals, exchanged in {list:?}:\n\
         \x20   at = [turn + a for a in (0, split, pi, pi + split, 2 * pi)]\n\
         \x20   on = lambda a, k=1.0: (r * k * cos(a), r * k * sin(a), 1.0)\n\
         \x20   def mid(i):\n\
         \x20       w = cos((at[i + 1] - at[i]) / 2)\n\
         \x20       return on((at[i] + at[i + 1]) / 2, 1 / w)[:2] + (w,)\n\
         \x20   rows = [[on(at[0]), mid(3), on(at[3])], [mid(0), (0, 0, 1.0), mid(2)],\n\
         \x20       [on(at[1]), mid(1), on(at[2])]]\n\
         \x20   patch = Part.BezierSurface()\n\
         \x20   patch.increase(2, 2)\n\
         \x20   for i, row in enumerate(rows):\n\
         \x20       for j, (x, y, w) in enumerate(row):\n\
         \x20           pole = V(*[round(c, decimals) for c in (x, y * cos(tilt), y * sin(tilt))])\n\
         \x20           patch.setPole(i + 1, j + 1, pole)\n\
         \x20           patch.setWeight(i + 1, j + 1, round(w, decimals))\n\
         \x20   if exchanged:\n\
         \x20       patch.exchangeUV()\n\
         \x20   made.append(patch.toShape().extrude(V(0, 4 * sin(tilt), -4 * cos(tilt))))\n"
    ));
    let mut asked = Asked::within(PROMISED);
    for (disc, shape) in discs.iter().zip(&made) {
        let up = [0.0, -libm::sin(disc.tilt), libm::cos(disc.tilt)];
        let edges = describe_whole(shape).unwrap().edges;
        // (A long side's own pole is ten times as far out as the rim is, by a weight of a tenth.)
        let on = |p: [f64; 3]| dot(p, up).abs() < 1e-2 && (norm(p) - disc.r).abs() < 1e-2;
        let rim: Vec<_> = (1..)
            .zip(&edges)
            .filter(|(_, e)| [e.start, e.middle, e.end].into_iter().all(on))
            .collect();
        assert_eq!(rim.len(), 4, "{disc:?}: {edges:?}");
        for (side, edge) in rim {
            for at in [edge.start, edge.middle, edge.end] {
                let must = disc.tilt == 0.0 || disc.decimals == 15 || at == edge.middle;
                let what = format!("{disc:?} at {at:?}");
                asked.angle(&what, (shape, side), at, 90.0, must);
            }
        }
    }
    asked.all_right();
}

#[test]
fn a_corner_across_a_patch_from_its_tip_isnt_read_from_its_poles_rounding() {
    // A wedge `long` from its point at the origin, one side straight and running on into a
    // quarter round of `r` at its far end, where the straight side's corner is as the disc's
    // are. It's one rational patch, whose fourth side is its point. In a file of five
    // decimals, or six, flat or tilted, and swept square to it: 90° everywhere.
    let mut wedges = vec![];
    for (long, r, decimals) in [
        (50.0, 5.0, 5),
        (100.0, 5.0, 5),
        (100.0, 1.0, 5),
        (100.0, 0.5, 6),
        (100.0, 0.5, 15),
    ] {
        for (tilt, exchanged) in [(0.0, 0), (0.0, 1), (0.7, 0), (0.7, 1)] {
            for k in 0..8 {
                let turn = 0.1 + 0.8 * f64::from(k);
                wedges.push((long, r, decimals, tilt, turn, exchanged));
            }
        }
    }
    let made = shapes(&format!(
        "from math import cos, sin\n\
         for long, r, decimals, tilt, turn, exchanged in {wedges:?}:\n\
         \x20   def put(x, y):\n\
         \x20       x, y = x * cos(turn) - y * sin(turn), x * sin(turn) + y * cos(turn)\n\
         \x20       return V(*[round(c, decimals) for c in (x, y * cos(tilt), y * sin(tilt))])\n\
         \x20   patch = Part.BezierSurface()\n\
         \x20   patch.increase(2, 2)\n\
         \x20   far = [(long, 0), (long + r, 0), (long + r, r)]\n\
         \x20   half = [(x / 2, y / 2) for x, y in far]\n\
         \x20   half[1] = tuple((a + b) / 2 for a, b in zip(half[0], half[2]))\n\
         \x20   for i in range(3):\n\
         \x20       for j, at in enumerate(((0, 0), half[i], far[i])):\n\
         \x20           patch.setPole(i + 1, j + 1, put(*at))\n\
         \x20           patch.setWeight(i + 1, j + 1, round(0.5 ** 0.5, decimals) if i == 1 else 1.0)\n\
         \x20   if exchanged: patch.exchangeUV()\n\
         \x20   made.append(patch.toShape().extrude(V(0, 4 * sin(tilt), -4 * cos(tilt))))\n"
    ));
    let mut asked = Asked::within(PROMISED);
    for (&(long, r, decimals, tilt, turn, _), shape) in wedges.iter().zip(&made) {
        let put = |x: f64, y: f64| {
            let (c, s) = (libm::cos(turn), libm::sin(turn));
            let (x, y) = (x * c - y * s, x * s + y * c);
            [x, y * libm::cos(tilt), y * libm::sin(tilt)]
        };
        let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-4);
        let corner = put(long, 0.0);
        let half = r * 0.5f64.sqrt();
        for (name, middle) in [
            ("straight", put(long / 2.0, 0.0)),
            ("round", put(long + half, r - half)),
        ] {
            let side = edge_where(shape, |e| near(e.middle, middle));
            let edge = &describe_whole(shape).unwrap().edges[side as usize - 1];
            assert!(near(edge.start, corner) || near(edge.end, corner));
            for at in [edge.start, edge.middle, edge.end] {
                let what = format!("{long}, {r}, {decimals}, {tilt}, {turn}, {name}, {at:?}");
                let must = tilt == 0.0 || at == edge.middle;
                asked.angle(&what, (shape, side), at, 90.0, must);
            }
        }
    }
    asked.all_right();
}

#[test]
fn a_corner_between_two_heavy_poles_isnt_read_from_their_rounding() {
    // A flat patch whose side from the origin runs straight on into the one it comes by, as the
    // disc's do, each of the poles next to the corner weighing 5 or 10 times what the corner's
    // does: how far a file's five decimals put those out counts as many times over in the
    // corner's rates. Flat or tilted, and swept square to it: 90° everywhere.
    let mut patches = vec![];
    for weight in [5.0, 10.0] {
        for tilt in [0.0, 0.7] {
            for exchanged in [false, true] {
                for turn in [0.1, 0.4, 0.5, 0.6, 1.1, 1.5] {
                    patches.push((weight, tilt, turn, exchanged));
                }
            }
        }
    }
    let of_python: Vec<_> = patches
        .iter()
        .map(|&(weight, tilt, turn, exchanged)| (weight, tilt, turn, u8::from(exchanged)))
        .collect();
    let made = shapes(&format!(
        "from math import cos, sin\n\
         for weight, tilt, turn, exchanged in {of_python:?}:\n\
         \x20   def put(x, y):\n\
         \x20       x, y = x * cos(turn) - y * sin(turn), x * sin(turn) + y * cos(turn)\n\
         \x20       return V(*[round(c, 5) for c in (x, y * cos(tilt), y * sin(tilt))])\n\
         \x20   patch = Part.BezierSurface()\n\
         \x20   patch.increase(2, 1)\n\
         \x20   rows = [((0, 0), (-5, 0)), ((6, 0), (0, 8)), ((10, 4), (8, 10))]\n\
         \x20   for i, row in enumerate(rows):\n\
         \x20       for j, at in enumerate(row):\n\
         \x20           patch.setPole(i + 1, j + 1, put(*at))\n\
         \x20   patch.setWeight(2, 1, weight)\n\
         \x20   patch.setWeight(1, 2, weight)\n\
         \x20   if exchanged:\n\
         \x20       patch.exchangeUV()\n\
         \x20   made.append(patch.toShape().extrude(V(0, 4 * sin(tilt), -4 * cos(tilt))))\n"
    ));
    let mut asked = Asked::within(PROMISED);
    for (&(weight, tilt, turn, exchanged), shape) in patches.iter().zip(&made) {
        let put = |x: f64, y: f64| {
            let (c, s) = (libm::cos(turn), libm::sin(turn));
            let (x, y) = (x * c - y * s, x * s + y * c);
            [x, y * libm::cos(tilt), y * libm::sin(tilt)]
        };
        let near = |a: [f64; 3], b: [f64; 3]| norm(sub(a, b)) < 1e-4;
        let joins = |a: [f64; 3], b: [f64; 3], to: [f64; 3]| {
            near(a, [0.0; 3]) && near(b, to) || near(b, [0.0; 3]) && near(a, to)
        };
        for end in [put(-5.0, 0.0), put(10.0, 4.0)] {
            let side = edge_where(shape, |e| joins(e.start, e.end, end));
            let edge = &describe_whole(shape).unwrap().edges[side as usize - 1];
            for at in [edge.start, edge.middle, edge.end] {
                let what = format!("{weight}, {tilt}, {turn}, {exchanged}, {at:?}");
                let must = tilt == 0.0 || !near(at, [0.0; 3]);
                asked.angle(&what, (shape, side), at, 90.0, must);
            }
        }
    }
    asked.all_right();
}

/// The creased roofs' surfaces, up at 45° to the ridge x = 0 and down, their front askew along
/// y = 5 + slope x, each with how it's made: one face, drawn on its surface with a corner on the
/// crease; built of its faces, where the slope is under a half; and cut from a roof by a boolean,
/// which leaves what's behind the front, "cut", and what was before it, "cut off". (Those of one
/// slope print in less than the mebibyte that's read of a FreeCAD.)
fn askew_roofs(slope: f64) -> Vec<(Shape, &'static str)> {
    let ways = [
        "a spline in one face",
        "a spline",
        "swept",
        "a spline, cut",
        "swept, cut",
        "a gable swept, cut",
        "a spline, cut off",
        "swept, cut off",
        "a gable swept, cut off",
    ];
    let made = shapes(&format!(
        "{CREASED_ROOFS}\
         fix = lambda shape: shape.fix(1e-7, 1e-7, 1e-6)\n\
         flat = lambda *ring: Part.makePolygon([*ring, ring[0]])\n\
         front = [V(x, 5 + {slope} * x, 0) for x in (-10, 10)]\n\
         back, ridge = [V(-10, 10, 0), V(10, 10, 0)], [V(0, 5, 10), V(0, 10, 10)]\n\
         askew = []\n\
         for surface in (patch, swept) if abs({slope}) < 0.5 else ():\n\
         \x20   faces = [Part.Face(flat(*front, ridge[0])), Part.Face(flat(*back, ridge[1])),\n\
         \x20       Part.Face(flat(*front, back[1], back[0]))]\n\
         \x20   for low, high in zip(front, back):\n\
         \x20       faces.append(Part.Face(surface, flat(ridge[0], low, high, ridge[1])))\n\
         \x20       fix(faces[-1])\n\
         \x20   shell = Part.makeShell(faces)\n\
         \x20   shell.sewShape()\n\
         \x20   askew.append(Part.makeSolid(shell))\n\
         \x20   fix(askew[-1])\n\
         ends = [V(x, 5 + {slope} * x, -5) for x in (-20, 20)]\n\
         ends += [p - V(0, 500, 0) for p in reversed(ends)]\n\
         block = Part.Face(flat(*ends)).extrude(V(0, 0, 30))\n\
         halves = [roof.cut(block) for roof in made] + [roof.common(block) for roof in made]\n\
         made = askew + [half.Solids[0] for half in halves]\n\
         for solid in made:\n\
         \x20   assert solid.isValid() and abs(solid.Volume - 500) < 0.1, solid.Volume\n\
         V2, G, s = App.Base.Vector2d, Part.Geom2d, {slope}\n\
         ring = [(0, 0.5 - s), (1, 0.5), (2, 0.5 + s), (2, 1), (1, 1), (0, 1)]\n\
         if s > 1:\n\
         \x20   ring = [(1 - 0.5 / s, 0), (1, 0.5), (1 + 0.5 / s, 1), (1, 1), (0, 1), (0, 0)]\n\
         if s < -1:\n\
         \x20   ring = [(1 + 0.5 / s, 1), (1, 0.5), (1 - 0.5 / s, 0), (2, 0), (2, 1), (1, 1)]\n\
         on = lambda a, b: G.Line2dSegment(V2(*a), V2(*b)).toShape(patch)\n\
         wire = Part.Wire([on(a, b) for a, b in zip(ring, ring[1:] + ring[:1])])\n\
         made.insert(0, Part.Face(patch, wire).extrude(V(0, 0, -20)))\n"
    ));
    let ways = [&ways[..1], &ways[ways.len() + 1 - made.len()..]].concat();
    made.into_iter().zip(ways).collect()
}

/// The angle inside a roof of [`askew_roofs`] at its front's side toward `x`, 1 or −1: out is
/// (slope, −1, 0) of the front and (±1, 0, 1) of each half of the roof, so that slope /
/// √(2 + 2 slope²), or less than nothing of it, is between them. What's cut off has the front the
/// other way round, and so the rest of a half turn.
fn askew_angle(how: &str, slope: f64, x: f64) -> f64 {
    let between = x * slope / libm::sqrt(2.0 + 2.0 * slope * slope);
    let front = 180.0 - libm::acos(between) * 180.0 / PI;
    if how.ends_with("cut off") {
        180.0 - front
    } else {
        front
    }
}

#[test]
fn an_edge_that_meets_a_crease_askew_has_its_own_sides_normal_there() {
    // A boolean goes 2.4e-7 mm back at the end of one side, by the ridge, which is no way that side
    // goes, so it needn't be told there. And at a slope of 10 either way, 6° from the ridge itself,
    // it can be told wrong there, which is the next test's.
    let slopes: [f64; 6] = [-10.0, -0.3, -0.06, 0.06, 0.3, 10.0];
    let mut asked = Asked::within(PROMISED);
    for slope in slopes {
        // How far down the roof its sides go, to its eaves or its end.
        let far = f64::min(10.0, 5.0 / slope.abs());
        for (shape, how) in &askew_roofs(slope) {
            for x in [-1.0, 1.0] {
                let end = [far * x, 5.0 + far * x * slope, 10.0 - far];
                let side = joining(shape, [0.0, 5.0, 10.0], end);
                let want = askew_angle(how, slope, x);
                for down in [0.0, 0.1, 0.5, 1.0].map(|part| part * far) {
                    let what = format!("{how} at {slope}, the side toward {x}, {down} down");
                    let at = [x * down, 5.0 + x * down * slope, 10.0 - down];
                    let must = down > 0.0 || !how.contains("cut");
                    if must || slope.abs() < 1.0 {
                        asked.angle(&what, (shape, side), at, want, must);
                    }
                }
            }
        }
    }
    asked.all_right();
}

#[test]
fn a_known_wrong_angle_is_told_where_a_cut_ends_past_a_crease_and_nowhere_else() {
    // **What's pinned at the vertex here is wrong, and known to be** (docs/design/simulation.md,
    // section 8). A roof whose halves are two faces of one surface, cut by a boolean 6° from its
    // ridge: where the front meets the ridge two of its sides end, one with 45.284° inside and the other
    // with 134.716°, by hand (`askew_angle`: acos(10 / √202), and the rest of a half turn). One of
    // them can end up to 1.6e-8 mm past the ridge, on the roof's other half, and is told there what
    // the other has: 134.716° for 45.284° on one of the two bodies that the cut leaves, and 45.284°
    // for 134.716° on the other. What's held of it is what whoever asks can count on:
    // - it's one of the two alone, and the other is told its own there;
    // - each is told its own from a thousandth of a mm in, as at the other end of a mesh's piece;
    // - the ridge, the third edge that ends there, has 90° or is refused, and 90° along it;
    // - so the greatest of the three, each asked at the vertex and along it, is the 134.716°, on both
    //   bodies; and at the vertex alone it isn't, on one.
    // At the vertex half a degree is let, as the boolean turns these edges at their ends: by hand,
    // one that's turned from where its faces cross by as much as the design lets, 0.008 of the
    // sines, has these angles out by up to 0.46°.
    let (narrow, wide) = (45.284, 134.716);
    let is = |told: f64, angle: f64| (told - angle).abs() < 0.5;
    let mut wrong = vec![];
    for slope in [-10.0, 10.0_f64] {
        for (shape, how) in &askew_roofs(slope) {
            if !how.contains("cut") {
                continue;
            }
            let what = format!("{how} at {slope}");
            // Each side's own angle, and what's told of it `down` from the ridge; its end is half a
            // mm down.
            let sides = [-1.0, 1.0].map(|x: f64| {
                let on = |down: f64| [x * down, 5.0 + x * down * slope, 10.0 - down];
                let side = joining(shape, on(0.0), on(0.5));
                let told = |down| {
                    let sides = edge_sides(shape, side, on(down)).ok()?;
                    Some(inside_angle(&sides).unwrap())
                };
                let own = askew_angle(how, slope, x);
                assert!((own - narrow).abs() < 1e-3 || (own - wide).abs() < 1e-3);
                for down in [1e-3, 0.01, 0.1, 0.25, 0.4, 0.499] {
                    let along = told(down).unwrap();
                    assert!(
                        (along - own).abs() < PROMISED,
                        "{what}, {x}, {down}: {along}"
                    );
                }
                (own, told(0.0), told(1e-3).unwrap())
            });
            for ((own, there, _), (others, beside, _)) in
                [(sides[0], sides[1]), (sides[1], sides[0])]
            {
                // One that sets out a hair back is refused.
                let Some(there) = there else { continue };
                if !is(there, own) {
                    assert!(is(there, others), "{what}: {there}");
                    assert!(is(beside.unwrap(), others), "{what}: {beside:?}");
                    wrong.push(own);
                }
            }
            // The roof is kept behind the front, or, cut off, before it.
            let end = if how.ends_with("cut off") { 0.0 } else { 10.0 };
            let ridge = joining(shape, [0.0, 5.0, 10.0], [0.0, end, 10.0]);
            let on = |along: f64| [0.0, 5.0 + along * (end - 5.0), 10.0];
            let told = |at| Some(inside_angle(&edge_sides(shape, ridge, at).ok()?).unwrap());
            let (there, along) = (told(on(0.0)), told(on(2e-4)).unwrap());
            assert!(
                there.is_none_or(|there| is(there, 90.0)),
                "{what}: {there:?}"
            );
            assert!((along - 90.0).abs() < PROMISED, "{what}: {along}");
            let all = sides
                .iter()
                .flat_map(|&(_, there, along)| [there, Some(along)]);
            let all = all.chain([there, Some(along)]).flatten();
            assert!(is(all.fold(0.0, f64::max), wide), "{what}");
        }
    }
    // Of each kind there's one, or the limit is gone, and the design should say so.
    assert!(wrong.iter().any(|&own| is(own, narrow)), "{wrong:?}");
    assert!(wrong.iter().any(|&own| is(own, wide)), "{wrong:?}");
}

#[test]
fn a_known_wrong_side_of_180_is_told_where_two_creases_end_and_the_right_one_beside_it() {
    // **What's pinned at the vertex here is wrong, and known to be** (docs/design/simulation.md,
    // section 8), and on one of these bodies nothing asked at the vertex alone says that it turns
    // inward there. A roof up at 45° to its ridge x = 0 on one side of the front y = 5 + slope x,
    // and on the other one with its ridge along y = 5, a tenth as steep. At slopes of 10
    // either way both are 10 − |x| high all along the front, so they meet in it with no wall
    // between them, and both ridges end where it crosses them. By hand, out is (±1, 0, 1) / √2 of
    // the one and (0, ±1, 10) / √101 of the other, 45.284° apart, acos(10 / √202), on both sides of
    // the ridges. On one of them the steep roof is the higher where it's kept, and the edge a
    // valley, 225.284° inside; on the other it's the lower, and the edge a hip, 134.716°. The
    // gentle ridge, two faces' edge, has 180° less twice the arctangent of a tenth, 168.579°. (The
    // steep one is no edge, but a crease inside its face.)
    //
    // Their volumes by hand: half the steep roof is 500 mm³ above z = 0, and half the gentle one
    // 3975 down to z = −30. Under the steep half is a block 60 long and 30 deep, on average 29.5
    // wide behind the front, to its own side, and 20.5 before it, to the end of what's cut off.
    //
    // At the vertex the valley can be told as the hip, so that no edge that ends there says that
    // the body turns inward, though one does. A thousandth of a mm from it along each edge, and at
    // its other end, each is told its own: so the greatest of every edge at the vertex and along it
    // says so.
    let apart = libm::acos(10.0 / libm::sqrt(202.0)) * 180.0 / PI;
    let gentle = 180.0 - 2.0 * libm::atan(0.1) * 180.0 / PI;
    assert!((apart - 45.284).abs() < 1e-3 && (gentle - 168.579).abs() < 1e-3);
    let corner = [0.0, 5.0, 10.0];
    let near = |a: [f64; 3], b: [f64; 3]| norm(sub(a, b)) < 1e-5;
    let mut unsaid = vec![];
    for slope in [-10.0, 10.0_f64] {
        let made = shapes(&format!(
            "{CREASED_ROOFS}\
             steep = patch.toShape().extrude(V(0, 0, -20))\n\
             steep = steep.fuse(Part.makeBox(60, 60, 30, V(-30, -30, -30)))\n\
             tops = [V(-10, 0, 9.5), V(-10, 5, 10), V(-10, 10, 9.5)]\n\
             top = Part.BSplineCurve()\n\
             top.buildFromPolesMultsKnots(tops, [2, 1, 2], [0, 1, 2], False, 1)\n\
             ring = [tops[2], V(-10, 10, -30), V(-10, 0, -30), tops[0]]\n\
             ring = [Part.makeLine(p, q) for p, q in zip(ring, ring[1:])]\n\
             ring = Part.Wire([top.toShape(0, 1), top.toShape(1, 2)] + ring)\n\
             gentle = Part.Face(ring).extrude(V(20, 0, 0))\n\
             ends = [V(x, 5 + {slope} * x, -30) for x in (-20, 20)]\n\
             ends += [p - V(0, 500, 0) for p in reversed(ends)]\n\
             block = Part.Face(Part.makePolygon(ends + ends[:1])).extrude(V(0, 0, 60))\n\
             made = [steep.cut(block).fuse(gentle.common(block)), steep.common(block).fuse(gentle.cut(block))]\n\
             assert all(body.isValid() for body in made)\n\
             made = [body.Solids[0] for body in made]\n\
             assert all(abs(b.Volume - v) < 1 for b, v in zip(made, (57575, 41375)))\n"
        ));
        // The steep roof is kept behind the front, then before it.
        for (shape, kept) in made.iter().zip([1.0, -1.0]) {
            let what = format!("{slope}, {kept}");
            let (mut there, mut along) = (vec![], vec![]);
            for (edge, e) in (1..).zip(&describe_whole(shape).unwrap().edges) {
                let far = if near(e.start, corner) {
                    e.end
                } else if near(e.end, corner) {
                    e.start
                } else {
                    continue;
                };
                let way = normalize(sub(far, corner));
                let own = if way[1].abs() < 1e-6 {
                    gentle
                } else {
                    180.0 + apart * (kept * slope * way[0]).signum()
                };
                let told = |at| Some(inside_angle(&edge_sides(shape, edge, at).ok()?).unwrap());
                there.push(told(corner));
                for at in [[0, 1, 2].map(|i| corner[i] + 1e-3 * way[i]), far] {
                    let told = told(at).unwrap();
                    assert!(
                        (told - own).abs() < PROMISED,
                        "{what}, {way:?}, {at:?}: {told}"
                    );
                    along.push(told);
                }
            }
            assert_eq!(there.len(), 3, "{what}");
            // At the vertex an angle can be out by half a degree, as in the test before this one's.
            let greatest = |told: &mut dyn Iterator<Item = f64>| told.fold(0.0, f64::max);
            let all = greatest(&mut there.iter().flatten().chain(&along).copied());
            assert!((all - 180.0 - apart).abs() < 0.5, "{what}: {all}");
            // One that's refused is doubted, and so says enough.
            if there.iter().all(Option::is_some)
                && greatest(&mut there.into_iter().flatten()) < 180.0
            {
                unsaid.push(what);
            }
        }
    }
    // One is known, and by chance: where a boolean ends an edge is its rounding's to say. If another
    // FreeCAD makes none here, look for another body before calling the limit gone.
    assert!(!unsaid.is_empty());
}

#[test]
fn a_known_wrong_side_of_180_is_told_where_a_plane_leaves_a_crease_and_the_right_one_beside_it() {
    // **What's pinned near the vertex here is wrong of the body, and known to be**
    // (docs/design/simulation.md, section 8). A roof of one creased face, up at 45° to its ridge
    // (x = 0, z = 10), and a plane that falls along the ridge by `fall` degrees and meets it at y =
    // 5: with t its tangent, z = 10 − t (y − 5). Past there the two cross in two edges, |x| = t (y −
    // 5), which both end where the plane leaves the ridge, one each side of it. By hand, out is
    // (±1, 0, 1) / √2 of the roof and (0, t, 1) / √(1 + t²) of the plane, acos(1 / √(2 + 2t²))
    // apart. So where the plane takes the roof's top off, 180° less that is inside, some 135°; and
    // where the roof stands out of a body whose top the plane is, 180° and that, some 225°, on both
    // edges.
    //
    // OCCT draws one of the two over the ridge where it sets out, by less than the edge's own
    // tolerance, and there it's on the roof's other half and is told what that has, 360° less its
    // own. So what's told is right for where OCCT put the edge, at every place asked: it turns over
    // where the edge's own point crosses the ridge. The other is told its own at the same vertex, or
    // refused, never turned over too: so the greatest there is past 180°, or doubted, wherever the
    // body turns inward, and some places where it doesn't. By a hundredth of its length in each is
    // told its own, on a roof of 10 mm and on one 50 times as large.
    let cases = [
        (1.0, [10.0, 8.0, 7.0, 4.3]),
        (50.0, [2.8, 2.25, 1.75, 1.25_f64]),
    ];
    let mut wrong = [0, 0];
    for (big, falls) in cases {
        let made = shapes(&format!(
            "{CREASED_ROOFS}\
             from math import radians, tan\n\
             roofs = [patch.toShape(), swept.toShape(0, 2, 0, 10)][:{}]\n\
             made = []\n\
             for roof in [top.extrude(V(0, 0, -20)) for top in roofs]:\n\
             \x20   roof.scale({big})\n\
             \x20   for t in [tan(radians(fall)) for fall in {falls:?}]:\n\
             \x20       plane = [V(x, y, 10 - t * (y - 5)) for x, y in ((-20, -35), (20, -35), (20, 45), (-20, 45))]\n\
             \x20       plane = Part.Face(Part.makePolygon([{big} * p for p in plane + plane[:1]]))\n\
             \x20       up = V(0, 0, 60 * {big})\n\
             \x20       pair = [roof.cut(plane.extrude(up)), roof.fuse(plane.extrude(-up))]\n\
             \x20       assert all(body.isValid() and len(body.Solids) == 1 for body in pair), t\n\
             \x20       made += [body.Solids[0] for body in pair]\n",
            if big == 1.0 { 2 } else { 1 }
        ));
        let bodies = ["a spline", "swept"].into_iter();
        let bodies = bodies.flat_map(|how| falls.map(|fall| (how, fall)));
        let mut longest = 0.0_f64;
        for ((how, fall), pair) in bodies.zip(made.chunks(2)) {
            let t = libm::tan(fall * PI / 180.0);
            let apart = libm::acos(1.0 / libm::sqrt(2.0 + 2.0 * t * t)) * 180.0 / PI;
            for ((shape, own), wrong) in pair
                .iter()
                .zip([180.0 - apart, 180.0 + apart])
                .zip(&mut wrong)
            {
                let what = format!("{how}, {big}, {fall}, {own}");
                let corner = [0.0, 5.0 * big, 10.0 * big];
                let near = |a: [f64; 3], b: [f64; 3]| norm(sub(a, b)) < 4e-3 * t * big;
                let (mut there, mut turned) = (0, 0);
                for (edge, e) in (1..).zip(&describe_whole(shape).unwrap().edges) {
                    let far = if near(e.start, corner) {
                        e.end
                    } else if near(e.end, corner) {
                        e.start
                    } else {
                        continue;
                    };
                    there += 1;
                    let x = far[0].signum();
                    let end = [x * 5.0 * t, 10.0, 10.0 - 5.0 * t].map(|c| c * big);
                    assert!(near(far, end), "{what}: {far:?}");
                    for part in [0.0, 1e-6, 1e-5, 1e-4, 1e-3, 0.01, 0.02, 0.2, 1.0] {
                        let at = [0, 1, 2].map(|i| corner[i] + part * (end[i] - corner[i]));
                        let what = format!("{what}, {x}, {part}");
                        // One that sets out a hair back is refused, and only near the ridge.
                        let Ok(sides) = edge_sides(shape, edge, at) else {
                            assert!(part < 0.01, "{what}");
                            continue;
                        };
                        let told = inside_angle(&sides).unwrap();
                        // The vertex is on the ridge itself, and what's told there is of the way on.
                        let (turn, over) = ((told - own).abs() > 1.0, sides.at[0] * x < 0.0);
                        assert!(turn == over || part == 0.0, "{what}: {told}");
                        assert!(!turn || part < 0.01, "{what}: {told}");
                        // OCCT's edge is turned where it sets out, and an angle is out there by up
                        // to 0.46°, as in the test of the roof cut across.
                        let by = if part < 0.02 { 0.5 } else { PROMISED };
                        let want = if turn { 360.0 - own } else { own };
                        assert!((told - want).abs() < by, "{what}: {told}");
                        turned += i32::from(turn && part == 0.0);
                        longest = longest.max(if turn { part } else { 0.0 });
                    }
                }
                assert!(there == 2 && turned < 2, "{what}: {there}, {turned}");
                *wrong += turned;
            }
        }
        // On the large roof it's still over the ridge a thousandth of its length along, 0.25 mm,
        // which on the small one is 0.005: a number of mm wouldn't say how far to ask.
        assert!(big == 1.0 || longest == 1e-3, "{longest}");
    }
    // Of each kind there's one, or the limit is gone, and the design should say so.
    assert!(wrong.iter().all(|&turned| turned > 0), "{wrong:?}");
}

#[test]
fn an_edge_a_little_out_of_its_faces_has_their_angle_and_one_turned_far_from_it_none() {
    // A bar 10 mm long along x, square, or a roof whose sides fall 1° each way, 178° inside: the
    // edge at the origin is made a cubic that sets out `y` and `z` a millimetre from where its
    // two faces cross, runs along them half way, and comes back, as a file holds one that its
    // writer approximated. The faces are planes, so the angle is theirs all along it; and one it
    // sets out too far from has none at its ends, by hand: 7.25° of a square corner, and 39.6° of
    // the roof, where sin 2° · (1 − cos 39.6°) is 0.008. Along the roof 16.7° puts it out by
    // sin 2° · (1 − cos 16.7°), 0.084°, and 31.0° by 0.285°.
    let cases = [
        (0, 0.0376, 0.0, 90.0, 0.001),
        (0, 0.0, -0.0376, 90.0, 0.001),
        (0, 0.02, 0.02, 90.0, 0.012),
        (0, 0.12, 0.0, 90.0, 0.001),
        (0, 0.15, 0.0, 90.0, 0.0),
        (0, 0.0, 0.15, 90.0, 0.0),
        (1, 0.3, 0.0, 178.0, 0.09),
        (1, 0.6, 0.0, 178.0, 0.29),
        (1, 0.9, 0.0, 178.0, 0.0),
    ];
    let made = shapes(&format!(
        "import re\n\
         from math import pi, tan\n\
         down = -10 * tan(pi / 180)\n\
         bars = [\n\
         \x20   [(0, 0), (10, 0), (10, 10), (0, 10)],\n\
         \x20   [(0, 0), (10, down), (10, -5), (-10, -5), (-10, down)],\n\
         ]\n\
         line = r'\\n1 -?0 -?0 -?0 1 -?0 -?0 *\\n'\n\
         for bar, y, z in {:?}:\n\
         \x20   section = [V(0, *at) for at in bars[bar]]\n\
         \x20   body = Part.Face(Part.makePolygon(section + section[:1])).extrude(V(10, 0, 0))\n\
         \x20   body.fixTolerance(0.01 + 3 * max(abs(y), abs(z)))\n\
         \x20   out = f'{{10 * y / 3!r}} {{10 * z / 3!r}}'\n\
         \x20   poles = f'0 0 0 {{10 / 3!r}} {{out}} {{20 / 3!r}} {{out}} 10 0 0'\n\
         \x20   text, times = re.subn(line, f'\\n7 0 0 3 4 2 {{poles}} 0 4 10 4\\n', body.exportBrepToString())\n\
         \x20   assert times == 1, text[:3000]\n\
         \x20   made.append(text)\n",
        cases.map(|(bar, y, z, ..)| (bar, y, z))
    ));
    for ((bar, y, z, want, near), shape) in cases.into_iter().zip(&made) {
        let edges = describe_whole(shape).unwrap().edges;
        let is = |a: [f64; 3], b: [f64; 3]| norm(sub(a, b)) < 1e-9;
        let edge = edge_where(shape, |e| {
            is(e.start, [0.0; 3]) && is(e.end, [10.0, 0.0, 0.0])
        });
        // It's the cubic: half way it's three quarters as far out as its poles.
        let middle = [5.0, 2.5 * y, 2.5 * z];
        assert!(is(edges[edge as usize - 1].middle, middle), "{y}, {z}");
        let half = inside_angle(&edge_sides(shape, edge, middle).unwrap()).unwrap();
        assert!((half - want).abs() < 1e-9, "{bar}, {y}, {z}: {half}");
        for at in [[0.0; 3], [10.0, 0.0, 0.0]] {
            if near == 0.0 {
                assert_eq!(trouble(shape, edge, at), SidesTrouble::NoDirection);
                continue;
            }
            let angle = inside_angle(&edge_sides(shape, edge, at).unwrap()).unwrap();
            assert!((angle - want).abs() < near, "{bar}, {y}, {z}: {angle}");
        }
    }
}

#[test]
fn a_wall_of_a_high_degree_both_ways_has_its_normal() {
    // A dome 100 long and `wide` across, of degree 11 or 14 one way and 11 or 8 the other, its
    // poles on 30 sin(πi/p) cos(1.5j/q): its corners' normals are across its poles beside them,
    // and its wall down −z goes in from its side along x square to that.
    let mut asked = Asked::within(PROMISED / 2.0);
    for (p, q) in [(11, 11), (14, 8)] {
        for wide in [20.0, 100.0] {
            let pole = |i: u32, j: u32| {
                let (u, v) = (f64::from(i) / f64::from(p), f64::from(j) / f64::from(q));
                let up = 30.0 * libm::sin(PI * u) * libm::cos(1.5 * v);
                [100.0 * u, wide * v, up]
            };
            let poles = (0..=p)
                .map(|i| (0..=q).map(|j| pole(i, j)).collect())
                .collect();
            let shape = &swept(&[(poles, [0.0, 0.0, -50.0])], Kind::default())[0];
            for j in [0, q] {
                let ends = [pole(0, j), pole(p, j)];
                let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-6);
                let side = edge_where(shape, |e| {
                    near(e.start, ends[0]) && near(e.end, ends[1])
                        || near(e.start, ends[1]) && near(e.end, ends[0])
                });
                for i in [0, p] {
                    let at = pole(i, j);
                    let on = |a, b| normalize(sub(pole(a, b), at));
                    let (x, y) = (
                        on(if i == 0 { 1 } else { p - 1 }, j),
                        on(i, if j == 0 { 1 } else { q - 1 }),
                    );
                    let out = normalize(cross(x, y));
                    let out = out.map(|c| c * out[2].signum());
                    let down = [x[2] * x[0], x[2] * x[1], x[2] * x[2] - 1.0];
                    let what = format!("{p} by {q}, {wide} wide, at {at:?}");
                    asked.ways(&what, (shape, side), at, [normalize(down), out], true);
                }
            }
        }
    }
    asked.all_right();
}

#[test]
fn what_rounding_could_turn_by_more_than_is_let_isnt_told() {
    // Rounding puts which way a side goes out by 8.9e-16 of how far off it is and how large, three
    // times that for each degree past the third, and as many times as its heaviest weight is its
    // lightest; and turns it by that over how far its poles are apart, twice its degree over it;
    // where 2e-5 is let. By hand, straight all, so that all it's told is 90:
    // - A straight side of degree p, however long, 8.9e-16 3^(p-3) 2p: 1.5e-6 at degree 19, and
    //   4.5e-5 at 22. So too the curve 0.05 off it, out along −y, and where it's its next piece
    //   that is read for a short one's, 1e-3 of 1.
    // - A floor of that degree along x, 0.1 by 0.01: 2.4e-6 and 7.3e-5; and of the 0.01 alone
    //   it'd be 6.6e-6.
    // - A side 10 long of degree 2, its middle pole 220 times as heavy as its ends: it's slowest
    //   half way, where it goes at 20/221 of a millimetre, and so turned by 44 for each mm. At the
    //   far corner, 1.73e6 mm off, twice over for its weights: 3.0e-5.
    let made = shapes(
        "def box(side):\n\
         \x20   a, b = side.value(side.FirstParameter), side.value(side.LastParameter)\n\
         \x20   ring = [b, b + V(0, 0.1, 0), a + V(0, 0.1, 0), a]\n\
         \x20   rest = [Part.makeLine(p, q) for p, q in zip(ring, ring[1:])]\n\
         \x20   made.append(Part.Face(Part.Wire([side.toShape()] + rest)).extrude(V(0, 0, 0.1)))\n\
         for degree in (19, 22):\n\
         \x20   side = Part.BezierCurve()\n\
         \x20   side.setPoles([V(0.1 * i / degree, 0, 0) for i in range(degree + 1)])\n\
         \x20   box(side)\n\
         \x20   box(Part.OffsetCurve(side, 0.05, V(0, 0, 1)))\n\
         \x20   side = Part.BSplineCurve()\n\
         \x20   side.buildFromPolesMultsKnots([V(i / degree, 0, 0) for i in range(degree + 1)], \
         [degree + 1] * 2, [0, 1], False, degree)\n\
         \x20   side.insertKnot(1e-3, 1, 0)\n\
         \x20   box(side)\n\
         \x20   for exchanged in (False, True):\n\
         \x20       floor = Part.BezierSurface()\n\
         \x20       floor.increase(degree, 1)\n\
         \x20       for i in range(degree + 1):\n\
         \x20           for j in (0, 1):\n\
         \x20               floor.setPole(i + 1, j + 1, V(0.1 * i / degree, 0.01 * j, 0))\n\
         \x20       if exchanged:\n\
         \x20           floor.exchangeUV()\n\
         \x20       made.append(floor.toShape().extrude(V(0, 0, 0.1)))\n\
         for at in (0, 9.98e5):\n\
         \x20   side = Part.BezierCurve()\n\
         \x20   side.setPoles([V(at + x, at, at) for x in (0, 5, 10)])\n\
         \x20   side.setWeight(2, 220)\n\
         \x20   box(side)\n",
    );
    let mut asked = Asked::within(PROMISED);
    for (five, told) in made.chunks(5).zip([true, false]) {
        let mut ask = |what: &str, shape, edge, at| {
            if told {
                asked.angle(what, (shape, edge), at, 90.0, true);
            } else {
                let no = trouble(shape, edge, at);
                let which = match no {
                    SidesTrouble::NoDirection => "its way",
                    SidesTrouble::NoNormal { .. } => "a normal",
                    _ => "",
                };
                assert!(what.ends_with(which) && !which.is_empty(), "{what}: {no:?}");
            }
        };
        for (shape, (long, y)) in five.iter().zip([(0.1, 0.0), (0.1, -0.05), (1.0, 0.0)]) {
            let front = joining(shape, [0.0, y, 0.0], [long, y, 0.0]);
            for part in [0.0, 0.5, 1.0] {
                let what = format!("{long} long, {y} off, {part} along, its way");
                ask(&what, shape, front, [long * part, y, 0.0]);
            }
            for x in [0.0, long] {
                let up = joining(shape, [x, y, 0.0], [x, y, 0.1]);
                let what = format!("{long} long, {y} off, up at {x}, a normal");
                ask(&what, shape, up, [x, y, 0.05]);
            }
        }
        for (shape, how) in five[3..].iter().zip(["along u", "along v"]) {
            for x in [0.0, 0.1] {
                let end = joining(shape, [x, 0.0, 0.0], [x, 0.01, 0.0]);
                let what = format!("a floor {how}, at {x}, a normal");
                ask(&what, shape, end, [x, 0.005, 0.0]);
            }
        }
    }
    for (shape, at) in made[10..].iter().zip([0.0, 9.98e5]) {
        let front = joining(shape, [at; 3], [at + 10.0, at, at]);
        let half = [at + 5.0, at, at];
        if at == 0.0 {
            asked.angle("weighed", (shape, front), half, 90.0, true);
        } else {
            assert_eq!(trouble(shape, front, half), SidesTrouble::NoDirection);
        }
        asked.angle("its end", (shape, front), [at; 3], 90.0, true);
    }
    asked.all_right();
}

/// How far along an edge, a share of it, the two noses below end: where the places a reading is
/// looked for at, each a power of a half, come at 1.2 of the way to its end and at none nearer it.
const NOSE: &str = "2 ** -10 / 1.2";

#[test]
fn a_side_whose_nose_is_too_small_to_read_isnt_told_as_the_nose_ends() {
    // A side that stops dead at the origin, sets out down along y, and by its first knot, 2.2e-4
    // mm off, goes along x, to (100, 0): only by that knot does it go fast enough for its poles,
    // 1e-5 out, not to turn it: at an eighth of the nose they turn it by 3.6, where a tenth is let.
    // So there's no telling which way it starts, and it isn't along x, as it's read past the piece
    // for all that's asked of the piece there. Either way round; and
    // on a curve that goes round on itself, its nose the last of it, or the first, and the side
    // from there to half way round, past where it starts.
    let made = shapes(&format!(
        "p = {NOSE}\n\
         O, E = V(0, 0, 0), V(2.2e-4, -2e-5, 0)\n\
         nose = [O, O, V(0, -2e-5, 0), E]\n\
         ends = V(100, -2e-5, 0)\n\
         line = nose + [E + (ends - E) * k for k in (1 / 3, 2 / 3, 1)]\n\
         def body(side, *corners):\n\
         \x20   rest = [Part.makeLine(a, b) for a, b in zip(corners, corners[1:])]\n\
         \x20   made.append(Part.Face(Part.Wire([side] + rest)).extrude(V(0, 0, 4)))\n\
         for poles, knot in ((line, p), (line[::-1], 1 - p)):\n\
         \x20   side = Part.BSplineCurve()\n\
         \x20   side.buildFromPolesMultsKnots(poles, [4, 3, 4], [0, knot, 1], False, 3)\n\
         \x20   body(side.toShape(), ends, V(100, 10, 0), V(0, 10, 0), O)\n\
         p = p / 2 / (1 - p / 2)\n\
         round = [E, V(60, 0, 0), V(0, 60, 0), O, O, V(0, -2e-5, 0)]\n\
         side = Part.BSplineCurve()\n\
         side.buildFromPolesMultsKnots(round, [3, 3, 3], [0, 1 - p, 1], True, 3)\n\
         half = side.value((1 - p) / 2)\n\
         body(side.toShape(1 - p, 1 + (1 - p) / 2), half, O)\n\
         side = side.copy()\n\
         side.reverse()\n\
         body(side.toShape(1 - (1 - p) / 2, 1 + p), half, O)\n"
    ));
    let mut asked = Asked::within(PROMISED);
    // Where each ends, and the way in from there: half way round it goes along (−1, 1, 0), as its
    // four poles there have it to 4e-6.
    let half = [(180.0 + 2.2e-4) / 8.0, (180.0 - 2e-5) / 8.0, 0.0];
    let d = 0.5f64.sqrt();
    let line = ([100.0, -2e-5, 0.0], [0.0, 1.0, 0.0]);
    let round = (half, [-d, -d, 0.0]);
    let ways = ["on", "back", "round", "round and back"];
    for ((shape, (end, into)), way) in made.iter().zip([line, line, round, round]).zip(ways) {
        let side = edge_where(shape, |e| {
            let near = |p, q| norm(sub(p, q)) < 1e-6;
            let joins = near(e.start, [0.0; 3]) && near(e.end, end)
                || near(e.end, [0.0; 3]) && near(e.start, end);
            joins && matches!(e.curve, EdgeCurve::Bspline { .. })
        });
        let told = edge_sides(shape, side, [0.0; 3]);
        assert!(told.is_err(), "{way}: {told:?}");
        assert_eq!(
            trouble(shape, side, [0.0; 3]),
            SidesTrouble::NoDirection,
            "{way}"
        );
        let out = into.map(|c| -c);
        asked.ways(way, (shape, side), end, [into, out], true);
    }
    asked.all_right();
}

#[test]
fn a_wall_whose_nose_is_too_narrow_to_read_isnt_told_as_the_nose_ends() {
    // A floor with its point at the origin and its side along x to (100, 0), as wide as it's
    // long. But over its first 0.1 mm, to its first knot, it sets out up along z, and is along y
    // by the knot, where it's 2.3e-4 mm wide: and only by there wide enough for its poles, 1e-5
    // out, not to turn it: at an eighth of that it's 5.8e-6 mm wide, and they turn it by 2e-5 over
    // that, 3.5, where a tenth is let. So there's no telling how it starts, and it isn't as it is at
    // the knot, as it's read past the piece. Its u and v exchanged or not, its point first or last. And the
    // surface 1 mm off such a one that's flat, which isn't told either.
    let made = shapes(&format!(
        "p = {NOSE}\n\
         up = [(0, 0), (0.1 / 3, 2e-5), (0.2 / 3, 0), (0.1, 2.3e-4)]\n\
         up = [(x, V(0, 0, w) if x < 0.05 else V(0, w, 0)) for x, w in up]\n\
         up += [(0.1 + k * 33.3, V(0, 2.3e-4 + k * (100 - 2.3e-4) / 3, 0)) for k in (1, 2, 3)]\n\
         flat = [(0, 0), (0.1 / 3, 2e-5), (0.2 / 3, 0)]\n\
         flat += [(0.2 / 3 + 0.1 / 3 / p, 2.3e-4 / p), (70, 50), (100, 100)]\n\
         flat = [(x, V(0, w, 0)) for x, w in flat]\n\
         for poles, times in ((up, 3), (flat, 2)):\n\
         \x20   for exchanged in (False, True):\n\
         \x20       for back in (False, True):\n\
         \x20           rows = [[V(x, 0, 0) + w * k for x, w in poles] for k in (0, 1)]\n\
         \x20           if back:\n\
         \x20               rows = [row[::-1] for row in rows]\n\
         \x20           patch = Part.BSplineSurface()\n\
         \x20           patch.buildFromPolesMultsKnots(rows, [2, 2], [4, times, 4], [0, 1], \
         [0, 1 - p if back else p, 1], False, False, 1, 3)\n\
         \x20           if exchanged:\n\
         \x20               patch.exchangeUV()\n\
         \x20           if times == 2:\n\
         \x20               patch = Part.OffsetSurface(patch, 1.0)\n\
         \x20           made.append(patch.toShape().extrude(V(0, 0, 4)))\n"
    ));
    let mut asked = Asked::within(PROMISED);
    let ways = [false, true].map(|exchanged| [false, true].map(|back| (exchanged, back)));
    for (four, offset) in made.chunks(4).zip([false, true]) {
        for (shape, &(exchanged, back)) in four.iter().zip(ways.iter().flatten()) {
            // Off it along Du × Dv: (0, 1, 0) × (1, 0, 0), or as many times the other way.
            let z = match (offset, exchanged == back) {
                (false, _) => 0.0,
                (true, true) => -1.0,
                (true, false) => 1.0,
            };
            let what = format!("offset {offset}, exchanged {exchanged}, back {back}");
            let side = joining(shape, [0.0, 0.0, z], [100.0, 0.0, z]);
            let told = edge_sides(shape, side, [0.0, 0.0, z]);
            assert!(told.is_err(), "{what}: {told:?}");
            let told = trouble(shape, side, [0.0, 0.0, z]);
            assert!(
                matches!(told, SidesTrouble::NoNormal { .. }),
                "{what}: {told:?}"
            );
            asked.angle(&what, (shape, side), [100.0, 0.0, z], 90.0, true);
        }
    }
    asked.all_right();
}

#[test]
fn an_edge_on_a_crease_has_its_own_side_whatever_the_surfaces_parameters_run_over() {
    // The creased roof as one spline, its u and v exchanged or not, swept straight down, so that
    // a cut down along its ridge leaves 45° there: a roof of one face, one half of it cut away
    // for half its length, so that the edge along the crease is inside what the face's parameters
    // run over, those across the ridge as many as those along it or 30,000 times; and each half
    // of it alone, whose crease is a million of them from their start.
    let made = shapes(
        "bends = [V(-10, 0, 0), V(0, 0, 10), V(10, 0, 0)]\n\
         def roof(knots, exchanged):\n\
         \x20   patch = Part.BSplineSurface()\n\
         \x20   patch.buildFromPolesMultsKnots([[p, p + V(0, 10, 0)] for p in bends], [2, 1, 2], \
         [2, 2], knots, [0, 1], False, False, 1, 1)\n\
         \x20   if exchanged:\n\
         \x20       patch.exchangeUV()\n\
         \x20   return patch\n\
         down = V(0, 0, -20)\n\
         for exchanged in (False, True):\n\
         \x20   for k in (1, 3e4):\n\
         \x20       body = roof([0, k, 2 * k], exchanged).toShape().extrude(down)\n\
         \x20       for x in (-20, 0):\n\
         \x20           half = body.cut(Part.makeBox(20, 10, 40, V(x, -5, -25)))\n\
         \x20           assert len(half.Solids) == 1 and abs(half.Volume - 3000) < 1, half.Volume\n\
         \x20           made.append(half.Solids[0])\n\
         \x20   for a in (1e6, 1e6 + 1):\n\
         \x20       over = (0, 1, a, a + 1) if exchanged else (a, a + 1, 0, 1)\n\
         \x20       half = roof([1e6, 1e6 + 1, 1e6 + 2], exchanged).toShape(*over)\n\
         \x20       made.append(half.extrude(down))\n",
    );
    let mut asked = Asked::within(PROMISED);
    for (six, exchanged) in made.chunks(6).zip([false, true]) {
        for (i, shape) in six.iter().enumerate() {
            let long = if i < 4 { 5.0 } else { 10.0 };
            let ridge = joining(shape, [0.0, 0.0, 10.0], [0.0, long, 10.0]);
            for part in [0.0, 0.3, 0.5, 0.7, 1.0] {
                let what = format!("exchanged {exchanged}, the {i}th, {part} along");
                let at = [0.0, long * part, 10.0];
                asked.angle(&what, (shape, ridge), at, 45.0, true);
            }
        }
    }
    asked.all_right();
}

#[test]
fn a_tip_on_a_knot_is_told_from_the_side_of_it_its_face_is_on() {
    // The flat triangle as a spline of two spans across, and the half of it to either side of its
    // knot, which goes from its point to the middle of its far side, (10, 5): swept straight, 90
    // all along that.
    let poles = triangle(4, |_| [0.0; 3]);
    let made = shapes(&format!(
        "rows = [[V(*pole) for pole in row] for row in {poles:?}]\n\
         for exchanged in (False, True):\n\
         \x20   for a in (0, 0.5):\n\
         \x20       patch = Part.BSplineSurface()\n\
         \x20       patch.buildFromPolesMultsKnots(rows, [3, 1, 3], [2, 2], [0, 0.5, 1], [0, 1], \
         False, False, 2, 1)\n\
         \x20       over = (a, a + 0.5, 0, 1)\n\
         \x20       if exchanged:\n\
         \x20           patch.exchangeUV()\n\
         \x20           over = over[2:] + over[:2]\n\
         \x20       made.append(patch.toShape(*over).extrude(V(0, 0, 4)))\n"
    ));
    let mut asked = Asked::within(PROMISED);
    for (shape, how) in made.iter().zip(["before", "past", "before, v", "past, v"]) {
        let along = joining(shape, [0.0; 3], [10.0, 5.0, 0.0]);
        for x in beside(5.0) {
            let what = format!("{how}, {x} along");
            asked.angle(&what, (shape, along), [x, x / 2.0, 0.0], 90.0, true);
        }
    }
    asked.all_right();
}

#[test]
fn a_wall_turned_about_an_axis_has_its_short_pieces_told_and_its_hook_not() {
    // `knotted`'s front as the side of a face 10 square, turned by 90° about the line x = −50 along
    // y: it's flat, and square to the inner wall, which starts at x = 0. A short piece there, 5e-4
    // mm or 3e-4, is told, and one whose first pole is a ten-thousandth out of line, 31° or 45° from
    // it, isn't: poles 1e-5 mm out could turn it by over the tenth that's let, by 6e-5 over what it
    // goes, 5.8e-4 mm or 4.2e-4, so it's only told if it goes as the next piece does.
    let hooks = [0.0, 1e-4];
    let made = shapes(&format!(
        "for hook in {hooks:?}:\n\
         \x20   for short, times in ((5e-5, 1), (3e-5, 3)):\n\
         \x20       front = Part.LineSegment(V(0, 0, 0), V(10, 0, 0)).toBSpline()\n\
         \x20       front.increaseDegree(3)\n\
         \x20       a, b = front.FirstParameter, front.LastParameter\n\
         \x20       front.insertKnot(a + short * (b - a), times, 0)\n\
         \x20       front.setPole(1, V(0, -hook, 0))\n\
         \x20       ring = [front.value(b), V(10, 10, 0), V(0, 10, 0), front.value(a)]\n\
         \x20       rest = [Part.makeLine(p, q) for p, q in zip(ring, ring[1:])]\n\
         \x20       face = Part.Face(Part.Wire([front.toShape()] + rest))\n\
         \x20       made.append(face.revolve(V(-50, 0, 0), V(0, 1, 0), 90))\n"
    ));
    let mut asked = Asked::within(PROMISED);
    for (pair, hook) in made.chunks(2).zip(hooks) {
        for (shape, times) in pair.iter().zip([1, 3]) {
            let on = |part: f64| {
                let angle = part * PI / 2.0;
                let (sin, cos) = (libm::sin(angle), libm::cos(angle));
                [50.0 * cos - 50.0, -hook, -50.0 * sin]
            };
            let round = joining(shape, on(0.0), on(1.0));
            for part in [0.0, 0.5, 1.0] {
                let what = format!("{hook} out, its knot {times} over, {part} round");
                if hook == 0.0 {
                    asked.angle(&what, (shape, round), on(part), 90.0, true);
                } else {
                    let told = trouble(shape, round, on(part));
                    assert!(
                        matches!(told, SidesTrouble::NoNormal { .. }),
                        "{what}: {told:?}"
                    );
                }
            }
        }
    }
    asked.all_right();
}

#[test]
fn a_straight_edge_that_sets_out_a_hair_back_goes_the_way_it_goes() {
    // A box 1e4 long, its front and its floor planes, and their edge a cubic on their line whose
    // second pole is a thousandth of a millimetre behind its first: it sets out backward, by which
    // the inside would be the outside, 270 for 90, and has turned round within 1e-9 mm.
    let made = shapes(
        "side = Part.BezierCurve()\n\
         side.setPoles([V(x, 0, 0) for x in (0, -1e-3, 5e3, 1e4)])\n\
         side = side.toShape()\n\
         P = [V(x, y, z) for z in (0, 10) for y in (0, 10) for x in (0, 1e4)]\n\
         line = lambda i, j: Part.makeLine(P[i], P[j])\n\
         rings = [[side, line(1, 3), line(3, 2), line(2, 0)], \
         [side, line(1, 5), line(5, 4), line(4, 0)]]\n\
         rings += [[line(a, b) for a, b in zip(ring, ring[1:] + ring[:1])] \
         for ring in ([4, 5, 7, 6], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5])]\n\
         shell = Part.makeShell([Part.Face(Part.Wire(ring)) for ring in rings])\n\
         shell.sewShape()\n\
         solid = Part.makeSolid(shell)\n\
         solid.fix(1e-7, 1e-7, 1e-6)\n\
         assert solid.isValid() and abs(solid.Volume - 1e6) < 1, solid.Volume\n\
         made.append(solid)\n",
    );
    let shape = &made[0];
    let faces = describe_whole(shape).unwrap().faces;
    let plane = |f: &silico_protocol::FaceDescription| matches!(f.surface, Surface::Plane { .. });
    assert!(faces.iter().all(plane));
    let side = joining(shape, [0.0; 3], [1e4, 0.0, 0.0]);
    let mut asked = Asked::within(PROMISED);
    for x in [0.0, 1e3, 5e3, 1e4] {
        let what = format!("{x} along");
        asked.angle(&what, (shape, side), [x, 0.0, 0.0], 90.0, true);
    }
    asked.all_right();
}

#[test]
fn a_hair_is_held_against_the_widest_a_wall_gets_and_not_its_middle() {
    // A flat floor 1,000 along x from its point at the origin, and 1,000 (x / 1,000)^9 wide, so
    // no more than 2 half way: and a pole of its point 2e-3 out of its plane, by which alone it
    // goes across there, 0 or 180 inside. That's a hair to it, though not to its middle.
    let mut asked = Asked::within(PROMISED);
    let x = |j: u32| 1000.0 * f64::from(j) / 9.0;
    let poles: Poles = (0..3)
        .map(|i| {
            (0..10)
                .map(|j| match (i, j) {
                    (1, 0) => [0.0, 0.0, 2e-3],
                    (_, 9) => [x(j), 500.0 * f64::from(i), 0.0],
                    _ => [x(j), 0.0, 0.0],
                })
                .collect()
        })
        .collect();
    for exchanged in [false, true] {
        let kind = Kind {
            exchanged,
            ..Kind::default()
        };
        let shape = &swept(&[(poles.clone(), [0.0, 0.0, 4.0])], kind)[0];
        let side = joining(shape, [0.0; 3], [1000.0, 0.0, 0.0]);
        for part in [0.0, 0.5, 0.9, 1.0] {
            let what = format!("exchanged {exchanged}, {part} along");
            let at = [1000.0 * part, 0.0, 0.0];
            asked.angle(&what, (shape, side), at, 90.0, part > 0.0);
        }
    }
    asked.all_right();
}

#[test]
fn a_surface_off_a_cone_past_where_it_closes_is_inside_out_from_there() {
    // The surface about 2 mm inside a quarter of a cone, 5 to its point over 6, from where it
    // closes, V = (5 - 2 cos a) / sin a along it for tan a = 5/6, and 2 mm on: past its axis, on
    // the other side of it, and inside out. Its side in y = 0 is swept in its own plane, which it
    // meets square, from where it closes on.
    let made = shapes(
        "from math import atan, cos, sin, pi\n\
         a = atan(5 / 6)\n\
         solid = Part.makeCone(5, 0, 6, V(0, 0, 0), V(0, 0, 1), 90)\n\
         cone = [f.Surface for f in solid.Faces if 'Cone' in f.Surface.TypeId][0]\n\
         closes = (5 - 2 * cos(a)) / sin(a)\n\
         face = Part.OffsetSurface(cone, -2).toShape(0, pi / 2, closes, closes + 2)\n\
         made.append(face.extrude(V(-4, 0, 0)))\n",
    );
    let slope = libm::atan(5.0 / 6.0);
    let (sin, cos) = (libm::sin(slope), libm::cos(slope));
    let on = |past: f64| {
        let v = (5.0 - 2.0 * cos) / sin + past;
        [5.0 - v * sin - 2.0 * cos, 0.0, v * cos - 2.0 * sin]
    };
    let side = joining(&made[0], on(0.0), on(2.0));
    let mut asked = Asked::within(PROMISED);
    for past in [0.0, 1e-6, 1e-3, 1.0, 2.0] {
        let what = format!("{past} past it");
        asked.angle(&what, (&made[0], side), on(past), 90.0, true);
    }
    asked.all_right();
}
