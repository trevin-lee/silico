//! Temporary: how many points a request measures from (docs/ports/measure.md's table), by the
//! probe that made the table (bj-tools/r4/zz_probe.rs, 2026-12-24).
use super::bolted_parts::{cone, rod};
use silico_kernel::{
    Primitive, Shape, boolean, copies, describe_whole, fillet, make, make_faces, nearest_faces,
    revolution,
};
use silico_protocol::{
    Axis, AxisLine, BooleanOp, CopiesOp, Curve, FaceFrame, FaceRegions, Placement, Region,
    SketchPlane, Surface,
};
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::sync::atomic::Ordering::Relaxed;

fn kind(s: &Surface) -> String { format!("{s:?}").split([' ', '{']).next().unwrap().to_owned() }

fn drill(from: [f64; 3], out: [f64; 3], deep: f64, radius: f64) -> Shape {
    // A hole with a drill's point of 118 degrees, from `from` against `out`.
    let faces = |tip: f64| {
        let high = radius / libm::tan(59f64.to_radians());
        let c = [[tip - high, 0.0], [tip + deep + 5.0, 0.0], [tip + deep + 5.0, radius], [tip, radius]];
        let sides = (0..4).map(|n| Curve::Line { start: c[n], end: c[(n + 1) % 4] }).collect();
        let x = out;
        let y = if out[2].abs() > 0.9 { [1.0, 0.0, 0.0] } else { let l = (out[0] * out[0] + out[1] * out[1]).sqrt(); [-out[1] / l, out[0] / l, 0.0] };
        make_faces(&FaceRegions { plane: SketchPlane::Face(FaceFrame { origin: from, x, y }), regions: vec![Region { outer: sides, holes: vec![] }] }).unwrap().shape
    };
    let axis = Axis { origin: from, direction: out };
    revolution(&faces(-deep), &axis, 0.7, TAU).unwrap().shape
}

/// `tool` cut from `base` on a grid 20 apart, in one boolean.
fn repeated(base: &Shape, tool: &Shape, nx: usize, ny: usize) -> Shape {
    let at = (0..nx * ny).skip(1).map(|n| Placement::Translation { offset: [20.0 * (n / ny) as f64, 20.0 * (n % ny) as f64, 0.0] });
    let at: Vec<Placement> = at.collect();
    copies(CopiesOp::Cut, base, tool, &at, true).unwrap().shape
}

#[test]
fn zz_points() {
    let grid = |nx: usize, ny: usize| (0..nx).flat_map(move |i| (0..ny).map(move |j| [10.0 + 20.0 * i as f64, 10.0 + 20.0 * j as f64]));
    let plate = |nx: usize, ny: usize, thick: f64, tool: &dyn Fn([f64; 2]) -> Shape| {
        let block = make(&Primitive::Box { dx: 20.0 * nx as f64, dy: 20.0 * ny as f64, dz: thick }).unwrap();
        repeated(&block, &tool([10.0, 10.0]), nx, ny)
    };
    let lines_of = |shape: &Shape, nx: usize, ny: usize, thick: f64| -> Vec<AxisLine> {
        let about = describe_whole(shape).unwrap();
        grid(nx, ny).map(|[x, y]| {
            let except = (1u32..).zip(&about.faces).filter(|(_, f)| {
                let c = f.centroid;
                let flat = matches!(&f.surface, Surface::Plane { normal, .. } if normal[2].abs() > 0.999);
                flat || ((c[0] - x).abs() < 6.0 && (c[1] - y).abs() < 6.0)
            }).map(|(n, _)| n).collect();
            AxisLine { from: [x, y, 0.0], to: [x, y, thick], except }
        }).collect()
    };
    let time = |name: &str, shape: &Shape, lines: Vec<AxisLine>| {
        let about = describe_whole(shape).unwrap();
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        for f in &about.faces { *kinds.entry(kind(&f.surface)).or_default() += 1; }
        for is_old in [false, true] {
            silico_kernel::ZZ_OLD.store(is_old, Relaxed);
            let found = nearest_faces(shape, &lines).unwrap();
            let points = silico_kernel::ZZ_POINTS.load(Relaxed);
            let which = if is_old { "with the step" } else { "as it is" };
            let far: Vec<_> = found.iter().take(3).map(|n| n.map(|n| n.distance)).collect();
            println!("P {name}, {which}: {} lines, {kinds:?}: {points} points, {far:?}", lines.len());
        }
    };
    let through = |thick: f64| move |[x, y]: [f64; 2]| rod([x, y, -1.0], [x, y, thick + 1.0], 3.3);
    let sunk = |thick: f64| move |[x, y]: [f64; 2]| {
        let hole = rod([x, y, -1.0], [x, y, thick + 1.0], 3.3);
        boolean(BooleanOp::Fuse, &hole, &cone([x, y], (thick - 3.3, 3.3), (thick, 6.6))).unwrap().shape
    };
    let plain = plate(10, 10, 12.0, &through(12.0));
    time("plain", &plain, lines_of(&plain, 10, 10, 12.0));
    let about = describe_whole(&plain).unwrap();
    let top: Vec<u32> = (1u32..).zip(&about.edges).filter(|(_, e)| [e.start, e.middle, e.end].iter().all(|p| (p[2] - 12.0).abs() < 1e-9)).map(|(n, _)| n).collect();
    let rounded = fillet(&plain, &top, 2.0).unwrap().shape;
    time("rounded", &rounded, lines_of(&rounded, 10, 10, 12.0));
    let s = plate(10, 10, 12.0, &sunk(12.0));
    time("countersunk", &s, lines_of(&s, 10, 10, 12.0));
    // Between the holes, blind ones with a drill's point, 14 off.
    let blind = plate(10, 10, 40.0, &through(40.0));
    let blind = repeated(&blind, &drill([20.0, 20.0, 40.0], [0.0, 0.0, 1.0], 25.0, 5.0), 9, 9);
    time("blind between", &blind, lines_of(&blind, 10, 10, 40.0));
    let s = plate(40, 25, 12.0, &sunk(12.0));
    time("a thousand countersunk", &s, lines_of(&s, 40, 25, 12.0));
    let s = plate(40, 25, 40.0, &sunk(40.0));
    time("a thousand countersunk, 40 thick", &s, lines_of(&s, 40, 25, 40.0));
}
