//! TEMPORARY: how far OCCT's line-to-torus distance is out.
use silico_kernel::*;
use silico_kernel::distance;
use silico_protocol::vec3::{cross, norm, normalize, sub};
use silico_protocol::*;
use std::f64::consts::TAU;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
    fn within(&mut self, a: f64, b: f64) -> f64 { a + (b - a) * self.next() }
}

/// OCCT's own least distance from the line to face 1.
fn raw(shape: &Shape, from: [f64; 3], to: [f64; 3]) -> f64 {
    let along = normalize(sub(to, from));
    let side = if along[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let y = normalize(cross(side, along));
    let far = norm(sub(to, from));
    let corners = [[0.0, 0.0], [far, 0.0], [far / 2.0, 1.0]];
    let regions = FaceRegions {
        plane: SketchPlane::Face(FaceFrame { origin: from, x: along, y }),
        regions: vec![Region {
            outer: (0..3).map(|n| Curve::Line { start: corners[n], end: corners[(n + 1) % 3] }).collect(),
            holes: vec![],
        }],
    };
    let made = make_faces(&regions).unwrap().shape;
    let about = describe_whole(&made).unwrap();
    let same = |a: [f64; 3], b: [f64; 3]| norm(sub(a, b)) < 1e-9;
    let edge = (1u32..).zip(&about.edges).find(|(_, e)| (same(e.start, from) && same(e.end, to)) || (same(e.start, to) && same(e.end, from))).unwrap().0;
    distance(&made, ElementRef::edge(edge), Some(shape), ElementRef::face(1)).unwrap().distance
}

#[test]
fn zz_tori() {
    let mut rng = Rng(7);
    let mut run = |major: f64, minor: f64, from: [f64; 3], to: [f64; 3]| {
        let ring = make(&Primitive::Torus { major_radius: major, minor_radius: minor }).unwrap();
        let by_line = raw(&ring, from, to);
        let mut least = f64::INFINITY;
        for n in 0..=400 {
            let at = [0, 1, 2].map(|i| from[i] + (to[i] - from[i]) * f64::from(n) / 400.0);
            // How far a point is from a whole torus, by formula.
            let off = ((at[0].hypot(at[1]) - major).hypot(at[2]) - minor).abs();
            least = least.min(off);
        }
        let ours = nearest_faces(&ring, &[AxisLine { from, to, except: vec![] }]).unwrap()[0].unwrap().distance;
        (by_line - least, ours - least, least)
    };
    println!("P given {:?}", {
        let (p, d) = ([-33.083, -10.143, -5.368], [-0.9265, -0.2628, 0.2692]);
        let mut all = vec![];
        for (a, b) in [(-2.0, 8.0), (0.0, 8.0), (-4.0, 4.0), (0.0, 6.0), (-1.0, 5.0), (0.0, 10.0)] {
            let at = |s: f64| [0, 1, 2].map(|i| p[i] + d[i] * s);
            all.push(((a, b), run(31.152, 6.943, at(a), at(b))));
        }
        all
    });
    let mut worst: Vec<(f64, String)> = vec![];
    let mut wrong = 0;
    for _ in 0..3000 {
        let major = rng.within(10.0, 40.0).round();
        let minor = rng.within(2.0, 8.0).round();
        let turn = rng.within(0.0, TAU);
        let (c, s) = (libm::cos(turn), libm::sin(turn));
        let (out, up) = (rng.within(-0.7, 0.7) * minor, rng.within(-0.7, 0.7) * minor);
        let p = [(major + out) * c, (major + out) * s, up];
        let d = normalize([rng.within(-1.0, 1.0), rng.within(-1.0, 1.0), rng.within(-1.0, 1.0)]);
        let (a, b) = (rng.within(0.5, 2.0 * minor), rng.within(0.5, 2.0 * minor));
        let round = |x: f64| (x * 10.0).round() / 10.0;
        let from = [0, 1, 2].map(|i| round(p[i] - d[i] * a));
        let to = [0, 1, 2].map(|i| round(p[i] + d[i] * b));
        let inside = |at: [f64; 3]| (at[0].hypot(at[1]) - major).hypot(at[2]) < minor - 0.05;
        if !(inside(from) && inside(to)) { continue; }
        let (long, ours, least) = run(major, minor, from, to);
        if long > 0.001 { wrong += 1; }
        worst.push((long, format!("R {major} r {minor} {from:?} {to:?}: long {long:.4}, ours {ours:.6}, least {least:.4}")));
    }
    println!("P {} lines, {wrong} long", worst.len());
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, line) in worst.iter().take(12) { println!("P {line}"); }
}

/// A drill's point 20 across, of 118 degrees, and a line across its axis 10 off it, 3.9914 past
/// its tip: 8.571673 from its side by hand, by OCCT asked of the whole line.
#[test]
fn zz_drills_point() {
    let height = 10.0 / libm::tan(59f64.to_radians());
    let cone = make(&Primitive::Cone { radius1: 10.0, radius2: 0.0, height }).unwrap();
    let about = describe_whole(&cone).unwrap();
    println!("P point's face 1: {:?}", about.faces[0].surface);
    let up = 10.0;
    let read: Vec<f64> = (0..24).map(|n| {
        let turn = f64::from(n) * TAU / 24.0;
        let (c, s) = (libm::cos(turn), libm::sin(turn));
        let at = |along: f64| [10.0 * c - along * s, 10.0 * s + along * c, up];
        raw(&cone, at(-20.0), at(20.0))
    }).collect();
    println!("P drill's point, up {up}: {read:?}");
}
