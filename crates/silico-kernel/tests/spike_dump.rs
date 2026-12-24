//! Temporary (docs/study/simulation-mesher.md's spike): Silico's own documents rebuilt on the
//! real kernel, each body's B-rep, facts, and face names written for the meshers to read.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../../silico-core/tests/common/bracket.rs"]
mod bracket;

use std::path::{Path, PathBuf};
use std::time::Duration;

use silico_core::document::{Checked, read};
use silico_core::fake::FakeSketches;
use silico_core::pool::KernelPool;
use silico_core::recompute::{FeatureOutcome, Recompute, RunOutcome};
use silico_protocol::{ElementKind, ElementRef};

const ENCLOSURE: &str = r#"
{"id": "s0000001", "type": "sketch", "v": 1, "name": "Outline", "plane": "xy", "points": [{"id": "pa000001", "x": 0, "y": 0, "construction": false}, {"id": "pa000002", "x": 100, "y": 0, "construction": false}, {"id": "pa000003", "x": 100, "y": 60, "construction": false}, {"id": "pa000004", "x": 0, "y": 60, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false}, {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false}, {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false}], "circles": [], "arcs": [], "constraints": []},
{"id": "p0000001", "type": "pad", "v": 1, "name": "Block", "sketch": "s0000001", "extent": {"type": "one_side", "length": 30, "reversed": false}},
{"id": "f0000001", "type": "fillet", "v": 1, "name": "Corners", "base": "p0000001", "edges": ["p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000001)", "p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000002)", "p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000003)", "p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000004)"], "radius": 6},
{"id": "h0000001", "type": "shell", "v": 1, "name": "Enclosure", "base": "f0000001", "faces": ["p0000001.pad.Face(G s0000001.sketch.Face1)"], "thickness": 2, "direction": "inside", "join": "arc"}
"#;

fn primitive(id: &str, kind: &str, at: [f64; 3], fields: &str) -> String {
    let [x, y, z] = at;
    format!(r#"{{"id": "{id}", "type": "{kind}", "v": 1, "name": "P", "position": [{x}, {y}, {z}], {fields}}}"#)
}
fn boolean(id: &str, kind: &str, base: &str, tool: &str) -> String {
    format!(r#"{{"id": "{id}", "type": "{kind}", "v": 1, "name": "B", "base": "{base}", "tool": "{tool}"}}"#)
}
fn document(features: &[String]) -> String {
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, "features": [{}]}}"#,
        features.join(", ")
    )
}

/// The parts made here: the study's shapes, and hard ones for the failures.
fn made() -> Vec<(String, String)> {
    let block = |s: [f64; 3]| format!(r#""length": {}, "width": {}, "height": {}"#, s[0], s[1], s[2]);
    let round = |r: f64, h: f64| format!(r#""radius": {r}, "height": {h}"#);
    let mut out = vec![
        ("bracket".to_owned(), bracket::whole()),
        ("enclosure".to_owned(), document(&[ENCLOSURE.to_owned()])),
        ("box".to_owned(), document(&[primitive("b0000001", "box", [0.0; 3], &block([100.0, 60.0, 40.0]))])),
        ("cylinder".to_owned(), document(&[primitive("c0000001", "cylinder", [0.0; 3], &round(20.0, 60.0))])),
        ("sphere".to_owned(), document(&[primitive("d0000001", "sphere", [0.0; 3], r#""radius": 20"#)])),
        ("cone_apex".to_owned(), document(&[primitive("d0000001", "cone", [0.0; 3], r#""radius1": 20, "radius2": 0, "height": 40"#)])),
        ("torus".to_owned(), document(&[primitive("d0000001", "torus", [0.0; 3], r#""radius1": 30, "radius2": 8"#)])),
        ("thin_plate".to_owned(), document(&[primitive("b0000001", "box", [0.0; 3], &block([200.0, 200.0, 0.5]))])),
        ("needle".to_owned(), document(&[primitive("c0000001", "cylinder", [0.0; 3], &round(0.25, 500.0))])),
    ];
    // A plate drilled `n` by `m` (its holes cut one by one).
    let mut drilled = vec![primitive("b0000001", "box", [0.0; 3], &block([120.0, 80.0, 8.0]))];
    let mut base = "b0000001".to_owned();
    for i in 0..5u32 {
        for j in 0..3u32 {
            let k = i * 3 + j + 1;
            drilled.push(primitive(&format!("c00000{k:02}"), "cylinder", [20.0 + 20.0 * f64::from(i), 20.0 + 20.0 * f64::from(j), -1.0], &round(3.0 + 0.25 * f64::from(k), 10.0)));
            let id = format!("e00000{k:02}");
            drilled.push(boolean(&id, "cut", &base, &format!("c00000{k:02}")));
            base = id;
        }
    }
    out.push(("plate15".to_owned(), document(&drilled)));
    // Walls and steps far smaller than the part: a bore leaving `gap` to a side, a step of
    // `gap` on a block's top, and two cylinders `gap` from tangent (their cusp a sliver).
    for (label, gap) in [("1e-1", 0.1), ("1e-2", 0.01), ("1e-3", 0.001)] {
        out.push((format!("thin_wall_{label}"), document(&[
            primitive("b0000001", "box", [0.0; 3], &block([100.0, 40.0, 20.0])),
            primitive("c0000001", "cylinder", [50.0, 10.0 + gap, -1.0], &round(10.0, 30.0)),
            boolean("e0000001", "cut", "b0000001", "c0000001"),
        ])));
        out.push((format!("small_step_{label}"), document(&[
            primitive("b0000001", "box", [0.0; 3], &block([100.0, 40.0, 20.0])),
            primitive("b0000002", "box", [0.0; 3], &block([50.0, 40.0, 20.0 + gap])),
            boolean("e0000001", "fuse", "b0000001", "b0000002"),
        ])));
        out.push((format!("cusp_{label}"), document(&[
            primitive("c0000001", "cylinder", [0.0; 3], &round(10.0, 20.0)),
            primitive("c0000002", "cylinder", [20.0 - gap, 0.0, 0.0], &round(10.0, 20.0)),
            boolean("e0000001", "fuse", "c0000001", "c0000002"),
        ])));
    }
    out
}

/// A document's text (the oracle's, the golden models', the naming schemes').
fn committed() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files: Vec<PathBuf> = ["tests/oracle", "tests/golden", "crates/silico-core/tests/contract"]
        .iter()
        .flat_map(|dir| std::fs::read_dir(root.join(dir)).unwrap())
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "silico"))
        .collect();
    files.sort();
    files
        .iter()
        .map(|p| (p.file_stem().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(p).unwrap()))
        .collect()
}

#[test]
fn spike_dump() {
    let out = PathBuf::from(std::env::var("SPIKE_SHAPES").unwrap());
    std::fs::create_dir_all(&out).unwrap();
    let mut index = Vec::new();
    for (group, set) in [("made", made()), ("silico", committed())] {
        for (document, text) in set {
            let read = match read(text.as_bytes()) {
                Ok(read) => read,
                Err(e) => { println!("{document}: unread: {e}"); continue }
            };
            let checked = match Checked::new(read) {
                Ok(checked) => checked,
                Err(e) => { println!("{document}: refused: {:?}", e.errors().first()); continue }
            };
            let pool = KernelPool::start_workers(Path::new(env!("CARGO_BIN_EXE_silico-kernel-worker")), 4).unwrap();
            let engine = Recompute::new(pool).with_sketches(FakeSketches::new());
            let model = match engine.start(checked).wait_timeout(Duration::from_secs(600)) {
                Ok(Ok(RunOutcome::Published(model))) => model,
                _ => { println!("{document}: no model"); continue }
            };
            for (id, outcome) in model.features() {
                for e in outcome.errors() { println!("{document} {id}: {e}"); }
            }
            // Every stage of the bracket (its faces' numbers move from one to the next), and
            // every document's bodies.
            let stages = if document == "bracket" {
                model.features().iter().map(|(id, _)| (id.clone(), true)).collect()
            } else {
                Vec::new()
            };
            let bodies = model.bodies().iter().map(|id| (id.clone(), false));
            for (body, stage) in stages.into_iter().chain(bodies) {
                let body = &body;
                let Some(FeatureOutcome::Built { built, .. }) = model.outcome(body) else { continue };
                let Some(summary) = built.summary() else { println!("{document} {body}: unmeasured"); continue };
                let names = model.element_map(body);
                let faces: Vec<_> = built.description().map_or(Vec::new(), |d| d.faces.iter().enumerate().map(|(i, f)| {
                    let name = names.and_then(|m| m.name(ElementRef { kind: ElementKind::Face, index: u32::try_from(i + 1).unwrap() }));
                    serde_json::json!({
                        "area": f.area, "centroid": f.centroid,
                        "surface": format!("{:?}", f.surface).split([' ', '{', '(']).next().unwrap_or("").to_owned(),
                        "name": name.map(|n| n.to_string()),
                    })
                }).collect());
                let key = if stage { format!("bracket_{body}") } else if group == "made" { document.clone() } else { format!("{document}.{body}") };
                std::fs::write(out.join(format!("{key}.bin")), built.shape.brep().as_bytes()).unwrap();
                std::fs::write(out.join(format!("{key}.json")), serde_json::to_string(&serde_json::json!({
                    "key": key, "group": group, "volume": summary.volume, "area": summary.area,
                    "faces": faces, "counts": [summary.faces, summary.edges, summary.vertices],
                    "bounds": summary.bounds, "valid": summary.valid,
                })).unwrap()).unwrap();
                index.push(key);
            }
        }
    }
    println!("{} bodies", index.len());
}
