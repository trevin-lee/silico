//! Temporary, copied into silico-kernel's tests in CI: one of NIST's real parts (`SLANT_PART`,
//! the text B-rep FreeCAD wrote of it) worked on as a person would, by Silico's own kernel:
//! along each axis a hole through its middle, one off it, a cut in half, a pocket and a boss
//! flush with its top, and a slot; and each of its round walls bored out a fifth wider, and
//! bored again at its own radius, right through. A JSON line for each in the log the pieces'
//! check writes (`SILICO_CHECK_LOG`), after that boolean's own.

use std::io::Write as _;

use silico_kernel::{
    BooleanOp, Curve, FaceRegions, Region, Shape, SketchPlane, boolean, describe_whole,
    from_text_brep, make_box, make_faces, prism, summarize, translate,
};
use silico_protocol::{FaceFrame, Surface};

fn note(line: &str) {
    let path = std::env::var("SILICO_CHECK_LOG").unwrap();
    let mut log = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .unwrap();
    log.write_all(format!("{line}\n").as_bytes()).unwrap();
}

fn dot(p: [f64; 3], q: [f64; 3]) -> f64 {
    p[0] * q[0] + p[1] * q[1] + p[2] * q[2]
}

/// A rod of `radius` about the line through `at` along the unit vector `along`, from `from` to
/// `to` along it.
fn rod(at: [f64; 3], along: [f64; 3], radius: f64, from: f64, to: f64) -> Option<Shape> {
    let across = (0..3)
        .min_by(|&i, &j| along[i].abs().total_cmp(&along[j].abs()))
        .unwrap();
    let mut x = [0.0; 3];
    x[across] = 1.0;
    let frame = FaceFrame::from_normal(at, along, x).ok()?;
    let off = [0, 1, 2].map(|k| at[k] - frame.origin[k]);
    let center = [dot(off, frame.x), dot(off, frame.y)];
    let faces = make_faces(&FaceRegions {
        plane: SketchPlane::Face(frame),
        regions: vec![Region {
            outer: vec![Curve::Circle { center, radius }],
            holes: Vec::new(),
        }],
    })
    .ok()?;
    let by = |t: f64| along.map(|c| t * c);
    Some(prism(&faces.shape, by(from), by(to - from)).ok()?.shape)
}

fn block(low: [f64; 3], high: [f64; 3]) -> Option<Shape> {
    let solid = make_box(high[0] - low[0], high[1] - low[1], high[2] - low[2]).ok()?;
    Some(translate(&solid, low).ok()?.shape)
}

#[test]
fn worked_on() {
    let path = std::env::var("SLANT_PART").unwrap();
    let name = path.rsplit('/').next().unwrap().to_owned();
    let part = from_text_brep(&std::fs::read(&path).unwrap()).unwrap();
    let [low, high] = summarize(&part).unwrap().bounds.unwrap();
    let size = [0, 1, 2].map(|k| high[k] - low[k]);
    let middle = [0, 1, 2].map(|k| 0.5 * (low[k] + high[k]));
    let across = dot(size, size).sqrt();
    let mut tools: Vec<(String, Option<Shape>, &[BooleanOp])> = Vec::new();
    use BooleanOp::{Common, Cut, Fuse};
    for a in 0..3 {
        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
        let mut along = [0.0; 3];
        along[a] = 1.0;
        let ends = (-0.5 * size[a] - 1.0, 0.5 * size[a] + 1.0);
        tools.push((
            format!("mid-hole {a}"),
            rod(middle, along, size[b].min(size[c]) / 8.0, ends.0, ends.1),
            &[Cut, Common, Fuse],
        ));
        let mut off = middle;
        off[b] = low[b] + 0.4637 * size[b];
        off[c] = low[c] + 0.4637 * size[c];
        tools.push((
            format!("off-hole {a}"),
            rod(off, along, across / 17.0, ends.0, ends.1),
            &[Cut, Common, Fuse],
        ));
        let boxed = |f: [f64; 2], g: [f64; 2], h: [f64; 2]| {
            let (mut from, mut to) = ([0.0; 3], [0.0; 3]);
            for (k, [p, q]) in [(a, f), (b, g), (c, h)] {
                from[k] = p;
                to[k] = q;
            }
            block(from, to)
        };
        let whole = |k: usize| [low[k] - 1.0, high[k] + 1.0];
        let mid = |k: usize, share: f64| {
            [
                middle[k] - 0.5 * share * size[k],
                middle[k] + 0.5 * share * size[k],
            ]
        };
        tools.push((
            format!("half {a}"),
            boxed(whole(a), [middle[b], high[b] + 1.0], whole(c)),
            &[Cut, Common],
        ));
        let deep = 0.1 * size[a];
        tools.push((
            format!("pocket {a}"),
            boxed([high[a] - deep, high[a]], mid(b, 1.0 / 3.0), mid(c, 1.0 / 3.0)),
            &[Cut, Common],
        ));
        tools.push((
            format!("boss {a}"),
            boxed([high[a], high[a] + deep], mid(b, 1.0 / 3.0), mid(c, 1.0 / 3.0)),
            &[Fuse],
        ));
        tools.push((
            format!("slot {a}"),
            boxed(whole(a), mid(b, 0.1), mid(c, 0.5)),
            &[Cut, Common],
        ));
    }
    let mut walls: Vec<([f64; 3], [f64; 3], f64)> = Vec::new();
    let faces = describe_whole(&part).map(|d| d.faces);
    if faces.is_err() {
        note(&format!("{{\"part\": \"{name}\", \"tool\": \"its walls\", \"unmade\": true}}"));
    }
    for face in faces.unwrap_or_default() {
        let Surface::Cylinder { axis, radius } = face.surface else {
            continue;
        };
        // The point of its axis nearest the part's middle, so walls about one line are one.
        let t = dot([0, 1, 2].map(|k| middle[k] - axis.origin[k]), axis.direction);
        let at = [0, 1, 2].map(|k| axis.origin[k] + t * axis.direction[k]);
        let same = |w: &([f64; 3], [f64; 3], f64)| {
            (0..3).all(|k| (w.0[k] - at[k]).abs() < 1e-4) && (w.2 - radius).abs() < 1e-6
        };
        if walls.len() < 8 && !walls.iter().any(same) {
            walls.push((at, axis.direction, radius));
        }
    }
    for (n, (at, along, radius)) in walls.into_iter().enumerate() {
        for (what, r) in [("wider", 1.2 * radius), ("again", radius)] {
            tools.push((
                format!("{what} {n} r {radius}"),
                rod(at, along, r, -across, across),
                &[Cut],
            ));
        }
    }
    for (tool, shape, ops) in tools {
        let Some(shape) = shape else {
            note(&format!("{{\"part\": \"{name}\", \"tool\": \"{tool}\", \"unmade\": true}}"));
            continue;
        };
        for &op in ops {
            let said = match boolean(op, &part, &shape) {
                Ok(built) => {
                    let s = summarize(&built.shape).unwrap();
                    format!("\"volume\": {}, \"ok\": {}", s.volume, s.valid)
                }
                Err(refused) => format!("\"refused\": \"{:?}\"", refused.kind()),
            };
            note(&format!(
                "{{\"part\": \"{name}\", \"tool\": \"{tool}\", \"does\": \"{op:?}\", {said}}}"
            ));
        }
    }
}
