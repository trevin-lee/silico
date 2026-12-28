//! Temporary, copied into silico-kernel's tests in CI: the cases of `probe/*.tsv` cut by
//! Silico's own kernel, the tube a ring padded or a disc bored, a JSON line for each in the
//! log the pieces' check writes (`SILICO_CHECK_LOG`), after that boolean's own.

use std::f64::consts::PI;
use std::io::Write as _;

use silico_kernel::{
    BooleanOp, Curve, FaceRegions, Region, Shape, SketchPlane, boolean, make_faces, prism,
    summarize,
};
use silico_protocol::FaceFrame;

fn circle(center: [f64; 2], radius: f64) -> Vec<Curve> {
    vec![Curve::Circle { center, radius }]
}

fn swept(
    plane: SketchPlane,
    outer: Vec<Curve>,
    holes: Vec<Vec<Curve>>,
    start: [f64; 3],
    vector: [f64; 3],
) -> Shape {
    let faces = make_faces(&FaceRegions {
        plane,
        regions: vec![Region { outer, holes }],
    })
    .unwrap();
    prism(&faces.shape, start, vector).unwrap().shape
}

fn note(line: &str) {
    let path = std::env::var("SILICO_CHECK_LOG").unwrap();
    let mut log = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .unwrap();
    log.write_all(format!("{line}\n").as_bytes()).unwrap();
}

#[test]
fn cases() {
    let number = |name: &str| std::env::var(name).unwrap().parse::<usize>().unwrap();
    let (shard, of) = (number("SLANT_K"), number("SLANT_N"));
    let text = std::fs::read_to_string(std::env::var("SLANT_CASES").unwrap()).unwrap();
    for (n, line) in text.lines().enumerate() {
        if n % of != shard {
            continue;
        }
        let mut words = line.split('\t');
        let tag = words.next().unwrap();
        let v: Vec<f64> = words.map(|w| w.parse().unwrap()).collect();
        let [
            b,
            a,
            h,
            r,
            off,
            lean,
            at,
            long,
            tube_seam,
            rod_seam,
            overlap,
        ] = v[..]
        else {
            panic!("{line}");
        };
        if tube_seam != 0.0 || !(tag.starts_with("tangent") || tag.starts_with("slid")) {
            continue;
        }
        let up = [0.0, 0.0, h];
        let lean = lean.to_radians();
        let (s, c) = (libm::sin(lean), libm::cos(lean));
        let normal = [s, 0.0, c];
        // Which model axis the rod's x follows, so it's `rod_seam` round from the lean.
        let axis = match rod_seam as i32 {
            90 => [0.0, 1.0, 0.0],
            270 => [0.0, -1.0, 0.0],
            0 if lean < 0.8 => [1.0, 0.0, 0.0],
            0 => [0.0, 0.0, -1.0],
            180 if lean < 0.8 => [-1.0, 0.0, 0.0],
            180 => [0.0, 0.0, 1.0],
            _ => continue,
        };
        let frame = FaceFrame::from_normal([0.0, 0.0, at], normal, axis).unwrap();
        let from = [
            -frame.origin[0],
            off - frame.origin[1],
            at - frame.origin[2],
        ];
        let dot = |p: [f64; 3], q: [f64; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
        let center = [dot(from, frame.x), dot(from, frame.y)];
        let rod = swept(
            SketchPlane::Face(frame),
            circle(center, r),
            Vec::new(),
            normal.map(|k| -0.5 * long * k),
            normal.map(|k| long * k),
        );
        let want = PI * (b - a) * (b + a) * h - overlap;
        for made in ["ring", "bored"] {
            let tube = if made == "ring" {
                let bore = vec![circle([0.0; 2], a)];
                swept(SketchPlane::Xy, circle([0.0; 2], b), bore, [0.0; 3], up)
            } else {
                let disc = swept(
                    SketchPlane::Xy,
                    circle([0.0; 2], b),
                    Vec::new(),
                    [0.0; 3],
                    up,
                );
                let bore = swept(
                    SketchPlane::Xy,
                    circle([0.0; 2], a),
                    Vec::new(),
                    [0.0, 0.0, -0.5 * h],
                    [0.0, 0.0, 2.0 * h],
                );
                match boolean(BooleanOp::Cut, &disc, &bore) {
                    Ok(built) => built.shape,
                    Err(refused) => {
                        note(&format!("{{\"unbored\": {n}, \"why\": \"{refused:?}\"}}"));
                        continue;
                    }
                }
            };
            let said = match boolean(BooleanOp::Cut, &tube, &rod) {
                Ok(built) => {
                    let s = summarize(&built.shape).unwrap();
                    format!(
                        "\"rel\": {}, \"valid\": {}, \"faces\": {}, \"left\": {}",
                        s.volume / want - 1.0,
                        s.valid,
                        s.faces,
                        s.volume / (want + overlap) - 1.0,
                    )
                }
                Err(_) => "\"refused\": true".to_owned(),
            };
            note(&format!(
                "{{\"case\": {n}, \"tag\": \"{tag}\", \"rodseam\": {rod_seam}, \"made\": \"{made}\", {said}}}"
            ));
        }
    }
}
