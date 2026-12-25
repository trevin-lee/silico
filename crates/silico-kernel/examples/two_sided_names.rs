//! Probe only, never merged. Rebuilds each document of a list and writes, for every solid,
//! its measures and each element by name: `two_sided_names LIST OUT WORKER THREADS`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use std::io::Write;
use std::path::Path;

use serde_json::{Value, json};
use silico_core::document::{Checked, read};
use silico_core::fake::FakeSketches;
use silico_core::kernel::ElementKind;
use silico_core::pool::KernelPool;
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};

fn engine(worker: &str) -> Recompute<KernelPool> {
    Recompute::new(KernelPool::start_workers(Path::new(worker), 1).unwrap())
        .with_sketches(FakeSketches::new())
}

/// Numbers to nine decimals: a millionth of a millimetre and less.
fn short(v: Value) -> Value {
    match v {
        Value::Number(n) if n.is_f64() => {
            let x = (n.as_f64().unwrap() * 1e9).round() / 1e9;
            json!(if x == 0.0 { 0.0 } else { x })
        }
        Value::Array(a) => Value::Array(a.into_iter().map(short).collect()),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k, short(v))).collect()),
        other => other,
    }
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
                let mut elements = serde_json::Map::new();
                for (e, names) in map.iter() {
                    let n = e.index as usize - 1;
                    let place = d.map(|d| match e.kind {
                        ElementKind::Face => {
                            let f = &d.faces[n];
                            json!([f.area, f.centroid, f.surface])
                        }
                        ElementKind::Edge => {
                            let x = &d.edges[n];
                            json!([x.length, x.middle, x.start, x.end, x.curve])
                        }
                        ElementKind::Vertex => json!([0.0, d.vertices[n]]),
                        ElementKind::Solid => json!(null),
                    });
                    let name = &names[0];
                    elements.insert(
                        name.to_string(),
                        json!([
                            e.to_string(),
                            i32::from(map.is_unstable(name)),
                            short(json!(place)),
                            names[1..]
                                .iter()
                                .map(ToString::to_string)
                                .collect::<Vec<_>>()
                        ]),
                    );
                }
                out.push(json!({"doc": name, "feature": id.as_str(), "type": feature.operation.type_name(),
                    "volume": s.map(|s| s.volume), "area": s.map(|s| s.area), "bounds": s.and_then(|s| s.bounds),
                    "summary": s.map(|s| format!("{s:?}")), "valid": s.map(|s| s.valid),
                    "solids": topology.map(|t| t.solid_faces.len()),
                    "face_edges": topology.map(|t| &t.face_edges), "edge_vertices": topology.map(|t| &t.edge_vertices),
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
                    let mut rows = match read(&text)
                        .map_err(|e| e.to_string())
                        .and_then(|d| Checked::new(d).map_err(|e| format!("{:?}", e.errors())))
                    {
                        Err(why) => vec![json!({"doc": name, "refused": "gate", "why": why})],
                        Ok(document) => match running.start(document).wait() {
                            Ok(RunOutcome::Published(model)) => solids(name, &model),
                            other => vec![
                                json!({"doc": name, "refused": "run", "why": format!("{other:?}")}),
                            ],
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
