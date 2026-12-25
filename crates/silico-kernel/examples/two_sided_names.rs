//! Probe only, never merged. Rebuilds each document of a list and writes, for every solid,
//! its measures and each element by name: `two_sided_names LIST OUT WORKER THREADS`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

use serde_json::{Value, json};
use silico_core::document::{Checked, read};
use silico_core::fake::FakeSketches;
use silico_core::kernel::ElementKind;
use silico_core::pool::KernelPool;
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};
use silico_protocol::{EdgeCurve, Surface};

fn engine(worker: &str) -> Recompute<KernelPool> {
    Recompute::new(KernelPool::start_workers(Path::new(worker), 1).unwrap())
        .with_sketches(FakeSketches::new())
}

fn solids(name: &str, model: &Model) -> Vec<Value> {
    let mut out = Vec::new();
    for feature in &model.document().features {
        let id = &feature.id;
        match model.outcome(id) {
            Some(FeatureOutcome::Built { built, .. }) => {
                let s = built.summary();
                let map = model.element_map(id).unwrap();
                let d = model.description(id);
                let topology = built.history.as_ref().map(|h| &h.topology);
                let mut lowest: BTreeMap<u32, u32> = BTreeMap::new();
                for (f, edges) in topology.iter().flat_map(|t| t.face_edges.iter().enumerate()) {
                    for &e in edges {
                        lowest.entry(e).or_insert(f as u32 + 1);
                    }
                }
                let mut faces: BTreeMap<u32, String> = BTreeMap::new();
                for (e, names) in map.iter() {
                    if e.kind == ElementKind::Face {
                        faces.insert(e.index, names[0].to_string());
                    }
                }
                let mut elements = serde_json::Map::new();
                for (e, names) in map.iter() {
                    let n = e.index as usize - 1;
                    let place = d.map(|d| match e.kind {
                        ElementKind::Face => {
                            let f = &d.faces[n];
                            let axis = match &f.surface {
                                Surface::Cylinder { axis, .. }
                                | Surface::Cone { axis, .. }
                                | Surface::Sphere { axis, .. }
                                | Surface::Torus { axis, .. } => Some(axis.direction),
                                _ => None,
                            };
                            json!({"at": f.centroid, "size": f.area, "axis": axis})
                        }
                        ElementKind::Edge => {
                            let x = &d.edges[n];
                            let axis = match &x.curve {
                                EdgeCurve::Circle { axis, .. } => Some(axis.direction),
                                _ => None,
                            };
                            json!({"at": x.middle, "size": x.length, "start": x.start, "end": x.end, "axis": axis,
                                   "face": lowest.get(&e.index).and_then(|f| faces.get(f))})
                        }
                        ElementKind::Vertex => json!({"at": d.vertices[n], "size": 0.0}),
                        ElementKind::Solid => json!(null),
                    });
                    let name = &names[0];
                    elements.insert(
                        name.to_string(),
                        json!({"n": e.to_string(), "unstable": map.is_unstable(name), "place": place,
                               "also": names[1..].iter().map(ToString::to_string).collect::<Vec<_>>()}),
                    );
                }
                out.push(json!({"doc": name, "feature": id.as_str(), "type": feature.operation.type_name(),
                    "volume": s.map(|s| s.volume), "area": s.map(|s| s.area), "center": s.map(|s| s.center),
                    "bounds": s.and_then(|s| s.bounds), "valid": s.map(|s| s.valid), "solids": topology.map(|t| t.solid_faces.len()),
                    "elements": elements}));
            }
            Some(FeatureOutcome::Failed(e)) => {
                out.push(json!({"doc": name, "feature": id.as_str(), "refused": e.code().as_str(), "why": e.message()}));
            }
            Some(FeatureOutcome::Broken { errors, .. }) => {
                out.push(json!({"doc": name, "feature": id.as_str(), "refused": "broken", "why": errors[0].message()}));
            }
            Some(FeatureOutcome::Blocked { .. }) => {
                out.push(json!({"doc": name, "feature": id.as_str(), "refused": "blocked"}));
            }
            Some(FeatureOutcome::Plane(at)) => {
                out.push(json!({"doc": name, "feature": id.as_str(), "plane": [at.normal[0], at.normal[1], at.normal[2], at.offset]}));
            }
            _ => {}
        }
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let docs: Vec<String> = std::fs::read_to_string(&args[1])
        .unwrap()
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let threads: usize = args[4].parse().unwrap();
    let last = std::env::var_os("LAST").is_some();
    std::thread::scope(|scope| {
        for t in 0..threads {
            let (docs, worker) = (&docs, &args[3]);
            let file = std::fs::File::create(format!("{}.{t}", args[2])).unwrap();
            scope.spawn(move || {
                let mut out = std::io::BufWriter::new(file);
                let mut running = engine(worker);
                for (i, path) in docs.iter().skip(t).step_by(threads).enumerate() {
                    if i % 100 == 99 {
                        running = engine(worker);
                    }
                    let name = Path::new(path).file_stem().unwrap().to_str().unwrap();
                    let text = std::fs::read(path).unwrap();
                    let mut rows = match read(&text).map_err(|e| e.to_string()).and_then(|d| {
                        Checked::new(d).map_err(|e| format!("{:?}", e.errors()))
                    }) {
                        Err(why) => vec![json!({"doc": name, "refused": "gate", "why": why})],
                        Ok(document) => match running.start(document).wait() {
                            Ok(RunOutcome::Published(model)) => solids(name, &model),
                            other => vec![json!({"doc": name, "refused": "run", "why": format!("{other:?}")})],
                        },
                    };
                    if last && rows.len() > 1 {
                        rows.drain(..rows.len() - 1);
                    }
                    let mut lines = String::new();
                    for row in rows {
                        lines.push_str(&serde_json::to_string(&row).unwrap());
                        lines.push('\n');
                    }
                    out.write_all(lines.as_bytes()).unwrap();
                }
            });
        }
    });
}
