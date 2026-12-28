//! Temporary, on a branch that's never merged (probe/sketch-edit-ids): how often renaming a
//! sketch's IDs changes the answer of an edit that writes geometry (#843), and how far a
//! solve leaves a held end from the contact it's held at, with what a trim back to it then
//! does (#844). Asserts nothing: writes one JSON line a case, and a summary.
//!
//!   sketch_ids ids OUT SEED COUNT MINUTES
//!   sketch_ids contact OUT TRIALS
#![allow(clippy::all, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{Value as Json, json};
use silico_core::document::sketch_edit::{self, NewIds};
use silico_core::document::{Document, ElementId, Form, Operation, Sketch, read, validate, write};
use silico_core::sketch::{SketchSolver, SketchWorker, Translation};
use silico_core::sketch_judge::{
    DRAG, EXTEND, JOIN, Judged, MERGE, SPLIT, TRIM, UNBUILDABLE, UNJOIN, WritingEdit, judge,
    severity,
};
use silico_core::Error;
use silico_oracle::sketch_edit::{Edit, ExtendBy, ExtendEnd, silico_edit};
use silico_protocol::{Algorithm, SolverConstraint};

/// The ways each edit is tried with its sketch's IDs renamed, and as it is (new IDs alone
/// drawn again).
const RENAMES: usize = 8;
const RETRIES: usize = 6;
/// Edits tried of each sketch, at most.
const EDITS: usize = 9;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.unit()
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn coin(&mut self) -> bool {
        self.next() & 1 == 1
    }
    fn id(&mut self) -> String {
        const DIGITS: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";
        (0..8).map(|_| DIGITS[self.below(32)] as char).collect()
    }
}

fn mm3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0 + 0.0
}

fn s(v: &Json) -> String {
    v.as_str().unwrap().to_owned()
}

fn eid(text: &str) -> ElementId {
    ElementId::new(text).unwrap()
}

const LISTS: [&str; 5] = ["points", "lines", "circles", "arcs", "constraints"];

/// `text`'s document, if the gate takes it.
fn document(json: &Json) -> Result<Document, String> {
    let doc = read(json.to_string().as_bytes()).map_err(|e| e.to_string())?;
    validate(&doc).map_err(|i| i.errors().iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; "))?;
    Ok(doc)
}

fn sketch_of(doc: &Document) -> &Sketch {
    match &doc.features[0].operation {
        Operation::Sketch(sketch) => sketch,
        _ => panic!("the first feature isn't a sketch"),
    }
}

fn with_sketch(doc: &Document, sketch: Sketch) -> Document {
    let mut doc = doc.clone();
    doc.features[0].operation = Operation::Sketch(sketch);
    doc
}

fn as_json(doc: &Document) -> Json {
    serde_json::from_str(&write(doc).unwrap()).unwrap()
}

/// Every ID of the sketch's members.
fn members(json: &Json) -> Vec<String> {
    LISTS
        .iter()
        .flat_map(|l| json["features"][0][l].as_array().unwrap().iter().map(|m| s(&m["id"])))
        .collect()
}

/// `json` with its members named by `map`, and its lists in the new IDs' order, as a save
/// writes them.
fn renamed(json: &Json, map: &BTreeMap<String, String>) -> Json {
    fn go(v: &mut Json, map: &BTreeMap<String, String>) {
        match v {
            Json::String(t) => {
                if let Some(to) = map.get(t) {
                    *t = to.clone();
                }
            }
            Json::Array(a) => a.iter_mut().for_each(|v| go(v, map)),
            Json::Object(o) => o.values_mut().for_each(|v| go(v, map)),
            _ => {}
        }
    }
    let mut out = json.clone();
    for l in LISTS {
        go(&mut out["features"][0][l], map);
        out["features"][0][l]
            .as_array_mut()
            .unwrap()
            .sort_by_key(|m| m["id"].as_str().unwrap().to_owned());
    }
    out
}

#[derive(Clone, Debug)]
enum Op {
    Split { curve: String, at: Vec<[f64; 2]> },
    Trim { curve: String, pick: [f64; 2] },
    Unjoin { point: String, curve: String },
    Merge { points: Vec<String> },
    Extend { curve: String, start: bool, by: f64, angle: bool },
    Join { point: String },
    Release { moves: Vec<(String, [f64; 2])> },
}

impl Op {
    fn kind(&self) -> &'static str {
        match self {
            Op::Split { .. } => "split",
            Op::Trim { .. } => "trim",
            Op::Unjoin { .. } => "unjoin",
            Op::Merge { .. } => "merge",
            Op::Extend { .. } => "extend",
            Op::Join { .. } => "join",
            Op::Release { .. } => "drag",
        }
    }
    fn edit(&self) -> WritingEdit {
        match self {
            Op::Split { .. } => SPLIT,
            Op::Trim { .. } => TRIM,
            Op::Unjoin { .. } => UNJOIN,
            Op::Merge { .. } => MERGE,
            Op::Extend { .. } => EXTEND,
            Op::Join { .. } => JOIN,
            Op::Release { .. } => DRAG,
        }
    }
    fn draws(&self) -> bool {
        matches!(self, Op::Split { .. } | Op::Trim { .. } | Op::Unjoin { .. })
    }
    fn renamed(&self, map: &BTreeMap<String, String>) -> Op {
        let to = |id: &String| map.get(id).unwrap().clone();
        match self.clone() {
            Op::Split { curve, at } => Op::Split { curve: to(&curve), at },
            Op::Trim { curve, pick } => Op::Trim { curve: to(&curve), pick },
            Op::Unjoin { point, curve } => Op::Unjoin { point: to(&point), curve: to(&curve) },
            Op::Merge { points } => Op::Merge { points: points.iter().map(to).collect() },
            Op::Extend { curve, start, by, angle } => {
                Op::Extend { curve: to(&curve), start, by, angle }
            }
            Op::Join { point } => Op::Join { point: to(&point) },
            Op::Release { moves } => Op::Release {
                moves: moves.iter().map(|(p, by)| (to(p), *by)).collect(),
            },
        }
    }
}

/// A sketch's solve as the judge reads it, and the sketch as a save would write it back.
fn solved(sketch: &Sketch, solver: &mut SketchWorker) -> Result<(Judged, Option<Sketch>), String> {
    match Translation::new(sketch) {
        Err(e) => Ok((Judged { outcome: Err(e), diagnosis: None }, None)),
        Ok(t) => {
            let answer = t.solve(solver).map_err(|e| format!("solver: {e}"))?;
            let written = answer.outcome().ok().map(|x| x.written(sketch));
            Ok((Judged::of(answer), written))
        }
    }
}

/// The session's own reading (`command::session::sketch_edits::judged`).
fn verdict(before: &Judged, after: &Judged, edit: WritingEdit) -> Option<Error> {
    match severity(after) {
        0 => None,
        UNBUILDABLE => judge(None, after, edit),
        _ => judge(Some(before), after, edit),
    }
}

/// `op` made on `sketch`: the sketch edited, or the edit's own refusal.
fn made(op: &Op, sketch: &Sketch, rng: &mut Rng, solver: &mut SketchWorker) -> Result<Sketch, String> {
    let mut draw = |taken: &dyn Fn(&ElementId) -> bool| -> Result<ElementId, Error> {
        loop {
            let id = eid(&rng.id());
            if !taken(&id) {
                return Ok(id);
            }
        }
    };
    let code = |e: Error| format!("{:?}", e.code());
    match op {
        Op::Split { curve, at } => sketch_edit::split_with(sketch, &eid(curve), at, NewIds::Drawn(&mut draw))
            .map(|x| x.edited.sketch)
            .map_err(code),
        Op::Trim { curve, pick } => sketch_edit::trim_with(sketch, &eid(curve), *pick, NewIds::Drawn(&mut draw))
            .map(|x| x.edited.sketch)
            .map_err(code),
        Op::Unjoin { point, curve } => {
            sketch_edit::unjoin_with(sketch, &eid(point), &eid(curve), NewIds::Drawn(&mut draw))
                .map(|x| x.sketch)
                .map_err(code)
        }
        Op::Merge { points } => {
            let points: Vec<ElementId> = points.iter().map(|p| eid(p)).collect();
            sketch_edit::merge(sketch, &points).map(|x| x.sketch).map_err(code)
        }
        Op::Join { point } => sketch_edit::join(sketch, &eid(point))
            .map(|x| x.edited.sketch)
            .map_err(code),
        Op::Extend { curve, start, by, angle } => {
            let edit = Edit::Extend {
                curve: curve.clone(),
                end: if *start { ExtendEnd::Start } else { ExtendEnd::End },
                by: if *angle { ExtendBy::Angle(*by) } else { ExtendBy::Length(*by) },
            };
            match silico_edit(sketch, &edit, solver)? {
                Ok(edited) => Ok(edited.sketch),
                Err(refusal) => Err(refusal.code),
            }
        }
        Op::Release { moves } => {
            // As a drag's release leaves it: the sketch solved from points moved.
            let mut moved = sketch.clone();
            for p in &mut moved.points {
                if let Some((_, by)) = moves.iter().find(|(id, _)| id == p.id.as_str()) {
                    let at = |v: f64, by: f64| silico_core::document::Coordinate::new(v + by).unwrap();
                    (p.x, p.y) = (at(p.x.mm(), by[0]), at(p.y.mm(), by[1]));
                }
            }
            match solved(&moved, solver)? {
                (_, Some(written)) => Ok(written),
                _ => Err("kept: the release doesn't solve".to_owned()),
            }
        }
    }
}

/// Names in the first sketch's IDs: a member it had by its own, a new one by what it is.
struct Canon<'a> {
    back: &'a BTreeMap<String, String>,
    json: Json,
}
impl Canon<'_> {
    fn id(&self, id: &str) -> String {
        if let Some(own) = self.back.get(id) {
            return own.clone();
        }
        for l in LISTS {
            for m in self.json["features"][0][l].as_array().unwrap() {
                if m["id"] == id {
                    if l != "constraints" {
                        return format!("+{l}");
                    }
                    let mut parts = Vec::new();
                    for (key, value) in m.as_object().unwrap() {
                        if key == "id" || key == "value" {
                            continue;
                        }
                        let text = value.as_str().map_or_else(|| value.to_string(), |t| {
                            if key == "type" || key == "side" || key == "direction" || ["origin", "x_axis", "y_axis"].contains(&t) {
                                t.to_owned()
                            } else {
                                self.back.get(t).cloned().unwrap_or_else(|| "+".to_owned())
                            }
                        });
                        parts.push(text);
                    }
                    return format!("+{}", parts.join(" "));
                }
            }
        }
        format!("?{id}")
    }
    fn ids<'b>(&self, ids: impl IntoIterator<Item = &'b str>) -> Vec<String> {
        let mut out: Vec<String> = ids.into_iter().map(|id| self.id(id)).collect();
        out.sort();
        out
    }
}

fn flags(j: &Judged, canon: &Canon<'_>) -> Json {
    let list = |set: &BTreeSet<ElementId>| canon.ids(set.iter().map(|i| i.as_str()));
    match &j.diagnosis {
        None => json!({"sev": severity(j), "code": j.outcome.as_ref().err().map(|e| format!("{:?}", e.code()))}),
        Some(d) => json!({
            "sev": severity(j),
            "dofs": d.dofs,
            "red": list(&d.redundant),
            "par": list(&d.partially_redundant),
            "con": list(&d.conflicting),
        }),
    }
}

fn rows(c: &SolverConstraint) -> i64 {
    match c {
        SolverConstraint::ArcRules { .. } => 4,
        SolverConstraint::Coincident { .. }
        | SolverConstraint::TangentOn { .. }
        | SolverConstraint::SymmetricLine { .. }
        | SolverConstraint::SymmetricPoint { .. } => 2,
        _ => 1,
    }
}

/// The count the judge would compare: the constraints' equations, less the freedoms they take
/// from the geometry with its arcs' own rules (`count`); and how many of those say again that a
/// point is on a curve where each constraint saying it says more (`doubled`).
fn light(sketch: &Sketch, solver: &mut SketchWorker) -> Json {
    let Ok(t) = Translation::new(sketch) else {
        return json!(null);
    };
    let mut system = t.system.clone();
    system.algorithms = vec![Algorithm::DogLeg];
    let unknowns = system.unknowns.len() as i64;
    let mut rank = |rules_only: bool| -> Option<i64> {
        let mut some = system.clone();
        if rules_only {
            some.constraints.retain(|c| c.tag().is_none());
        }
        let solved = solver.solve(some).ok()?;
        Some(if solved.no_equations { 0 } else { unknowns - i64::from(solved.dofs.max(0)) })
    };
    let (Some(all), Some(rules)) = (rank(false), rank(true)) else {
        return json!(null);
    };
    let said: i64 = system.constraints.iter().filter(|c| c.tag().is_some()).map(rows).sum();
    let ruled: i64 = system.constraints.iter().filter(|c| c.tag().is_none()).map(rows).sum();
    let mut held: BTreeMap<String, i64> = BTreeMap::new();
    for c in &sketch.constraints {
        match &c.form {
            Form::TangentOn { at, b, .. } => *held.entry(format!("{at:?} {b:?}")).or_default() += 1,
            Form::Midpoint { point, line } => *held.entry(format!("{point:?} {line:?}")).or_default() += 1,
            _ => {}
        }
    }
    let doubled: i64 = held.values().map(|n| n - 1).sum();
    json!({"count": said - (all - rules), "doubled": doubled, "rules": ruled - rules})
}

/// What a sketch repeats, as numbers no name reaches: how many equations follow from the
/// rest (`repeats`), which constraints each follow whole from all the others (`whole`), and
/// how many can go at once with nothing freed (`most`, `least`: by several orders), each
/// asked of the solver as the freedoms left without them.
fn measures(sketch: &Sketch, solver: &mut SketchWorker, canon: &Canon<'_>, rng: &mut Rng) -> Json {
    let Ok(t) = Translation::new(sketch) else {
        return json!(null);
    };
    let mut system = t.system.clone();
    system.algorithms = vec![Algorithm::DogLeg];
    let unknowns = system.unknowns.len() as i64;
    let mut rank = |without: &BTreeSet<u32>| -> Option<i64> {
        let mut some = system.clone();
        some.constraints.retain(|c| c.tag().is_none_or(|t| !without.contains(&t.0)));
        let solved = solver.solve(some).ok()?;
        Some(if solved.no_equations { 0 } else { unknowns - i64::from(solved.dofs.max(0)) })
    };
    let Some(all) = rank(&BTreeSet::new()) else {
        return json!(null);
    };
    let total: i64 = system.constraints.iter().map(rows).sum();
    let repeats = total - all;
    // The point-on-curve equation two or more `tangent_on`s each carry, past the first.
    let mut held: BTreeMap<String, i64> = BTreeMap::new();
    for c in &system.constraints {
        if let SolverConstraint::TangentOn { point, b, .. } = c {
            *held.entry(format!("{point:?} {b:?}")).or_default() += 1;
        }
    }
    let shared: i64 = held.values().map(|n| n - 1).sum();
    if repeats == 0 {
        return json!({"unknowns": unknowns, "rank": all, "repeats": 0, "shared": shared, "whole": [], "most": 0, "least": 0});
    }
    let tags: BTreeSet<u32> = system.constraints.iter().filter_map(|c| c.tag().map(|t| t.0)).collect();
    let whole: Vec<u32> = tags
        .iter()
        .copied()
        .filter(|t| rank(&BTreeSet::from([*t])) == Some(all))
        .collect();
    // Each constraint some of whose equations are in a repeat, one diagnosis each.
    let mut each: BTreeMap<u32, i64> = BTreeMap::new();
    for c in &system.constraints {
        if let Some(t) = c.tag() {
            *each.entry(t.0).or_default() += rows(c);
        }
    }
    let clock = Instant::now();
    let among: Vec<u32> = each
        .iter()
        .filter(|(t, rows)| rank(&BTreeSet::from([**t])).is_some_and(|r| **rows > all - r))
        .map(|(t, _)| *t)
        .collect();
    let among_ms = clock.elapsed().as_secs_f64() * 1e3;
    let mut counts = Vec::new();
    for order in 0..6 {
        let mut list = whole.clone();
        match order {
            0 => {}
            1 => list.reverse(),
            _ => {
                for i in (1..list.len()).rev() {
                    list.swap(i, rng.below(i + 1));
                }
            }
        }
        let mut gone = BTreeSet::new();
        for t in list {
            gone.insert(t);
            if rank(&gone) != Some(all) {
                gone.remove(&t);
            }
        }
        counts.push(gone.len());
        if whole.len() < 2 {
            break;
        }
    }
    let named: Vec<&str> = whole
        .iter()
        .filter_map(|x| t.constraint_id(silico_protocol::Tag(*x)).map(|i| i.as_str()))
        .collect();
    json!({
        "unknowns": unknowns,
        "rank": all,
        "repeats": repeats,
        "shared": shared,
        "whole": canon.ids(named),
        "among": canon.ids(among.iter().filter_map(|x| t.constraint_id(silico_protocol::Tag(*x)).map(|i| i.as_str()))),
        "among_ms": among_ms,
        "constraints": each.len(),
        "most": counts.iter().max(),
        "least": counts.iter().min(),
    })
}

fn number(m: &Json, key: &str) -> f64 {
    m[key].as_f64().unwrap()
}

/// The sketch's points, and its curves by kind, from its JSON.
struct Drawn {
    at: BTreeMap<String, [f64; 2]>,
    lines: Vec<(String, String, String)>,
    circles: Vec<(String, String, f64)>,
    arcs: Vec<(String, String, String, String)>,
}
impl Drawn {
    fn of(json: &Json) -> Drawn {
        let list = |l: &str| json["features"][0][l].as_array().unwrap().clone();
        Drawn {
            at: list("points").iter().map(|p| (s(&p["id"]), [number(p, "x"), number(p, "y")])).collect(),
            lines: list("lines").iter().map(|l| (s(&l["id"]), s(&l["from"]), s(&l["to"]))).collect(),
            circles: list("circles").iter().map(|c| (s(&c["id"]), s(&c["center"]), number(c, "radius"))).collect(),
            arcs: list("arcs").iter().map(|a| (s(&a["id"]), s(&a["center"]), s(&a["start"]), s(&a["end"]))).collect(),
        }
    }
    fn curves(&self) -> Vec<String> {
        self.lines.iter().map(|l| l.0.clone())
            .chain(self.circles.iter().map(|c| c.0.clone()))
            .chain(self.arcs.iter().map(|a| a.0.clone()))
            .collect()
    }
    fn along(&self, curve: &str, t: f64) -> [f64; 2] {
        if let Some((_, a, b)) = self.lines.iter().find(|l| l.0 == curve) {
            let (a, b) = (self.at[a], self.at[b]);
            return [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
        }
        if let Some((_, c, r)) = self.circles.iter().find(|c| c.0 == curve) {
            let c = self.at[c];
            let x = t * std::f64::consts::TAU;
            return [c[0] + r * x.cos(), c[1] + r * x.sin()];
        }
        let (_, c, a, b) = self.arcs.iter().find(|a| a.0 == curve).unwrap();
        let (c, a, b) = (self.at[c], self.at[a], self.at[b]);
        let [r, from, to] = silico_protocol::arc_from_points(c, a, b).unwrap();
        let x = from + t * (to - from);
        [c[0] + r * x.cos(), c[1] + r * x.sin()]
    }
    fn shared(&self) -> Vec<(String, Vec<String>)> {
        let mut users: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (id, a, b) in &self.lines {
            for p in [a, b] {
                users.entry(p.clone()).or_default().push(id.clone());
            }
        }
        for (id, c, _) in &self.circles {
            users.entry(c.clone()).or_default().push(id.clone());
        }
        for (id, c, a, b) in &self.arcs {
            for p in [c, a, b] {
                users.entry(p.clone()).or_default().push(id.clone());
            }
        }
        users.into_iter().filter(|(_, c)| c.len() > 1).collect()
    }
}

/// `json` with up to `n` constraints more, each true of the drawing (but the odd one given
/// a millimetre too much, a conflict), each kept only if the gate takes it.
fn constrained(json: &Json, n: usize, rng: &mut Rng) -> Json {
    let mut json = json.clone();
    for i in 0..n {
        let d = Drawn::of(&json);
        let level: Vec<&(String, String, String)> = d.lines.iter().filter(|l| d.at[&l.1][1] == d.at[&l.2][1]).collect();
        let upright: Vec<&(String, String, String)> = d.lines.iter().filter(|l| d.at[&l.1][0] == d.at[&l.2][0]).collect();
        let points: Vec<&String> = d.at.keys().collect();
        let mut next = json.clone();
        let f = &mut next["features"][0];
        let id = format!("j{i:07}");
        let any = |list: &[&(String, String, String)], rng: &mut Rng| {
            (!list.is_empty()).then(|| list[rng.below(list.len())].clone())
        };
        let wrong = if rng.below(12) == 0 { 1.0 } else { 0.0 };
        let body = match rng.below(13) {
            0 => any(&level, rng).map(|l| json!({"type": "horizontal", "line": l.0})),
            1 => any(&upright, rng).map(|l| json!({"type": "vertical", "line": l.0})),
            2 => any(&level, rng).zip(any(&level, rng)).filter(|(a, b)| a.0 != b.0)
                .map(|(a, b)| json!({"type": "parallel", "a": a.0, "b": b.0})),
            3 => any(&upright, rng).zip(any(&upright, rng)).filter(|(a, b)| a.0 != b.0)
                .map(|(a, b)| json!({"type": "parallel", "a": a.0, "b": b.0})),
            4 => any(&level, rng).zip(any(&upright, rng))
                .map(|(a, b)| json!({"type": "perpendicular", "a": a.0, "b": b.0})),
            5 => any(&level, rng).map(|l| {
                let v = (d.at[&l.2][0] - d.at[&l.1][0]).abs();
                json!({"type": "length", "line": l.0, "value": mm3(v + wrong), "driving": true})
            }),
            6 => any(&upright, rng).map(|l| {
                let v = (d.at[&l.2][1] - d.at[&l.1][1]).abs();
                json!({"type": "length", "line": l.0, "value": mm3(v + wrong), "driving": true})
            }),
            7 | 8 => {
                let (a, b) = (points[rng.below(points.len())], points[rng.below(points.len())]);
                let v = mm3(d.at[b][0] - d.at[a][0]);
                (a != b).then(|| json!({"type": "distance_x", "a": a, "b": b, "value": v, "driving": true}))
            }
            9 | 10 => {
                let (a, b) = (points[rng.below(points.len())], points[rng.below(points.len())]);
                let v = mm3(d.at[b][1] - d.at[a][1]);
                (a != b).then(|| json!({"type": "distance_y", "a": a, "b": b, "value": v, "driving": true}))
            }
            11 => d.circles.first().filter(|_| d.circles.len() > 1)
                .map(|c| json!({"type": "equal", "a": c.0, "b": d.circles[1].0})),
            _ => {
                // A point held at a tangent contact on both curves, a line from it or not.
                let touching = f["constraints"].as_array().unwrap().iter()
                    .find(|c| c["type"] == "tangent").map(|c| (s(&c["a"]), s(&c["b"])));
                touching.and_then(|(a, b)| {
                    let (line, round) = if d.lines.iter().any(|l| l.0 == a) { (a, b) } else { (b, a) };
                    let l = d.lines.iter().find(|l| l.0 == line)?;
                    let c = d.circles.iter().find(|c| c.0 == round)?;
                    let at = [d.at[&c.1][0], d.at[&l.1][1]];
                    let p = format!("q{i:07}");
                    f["points"].as_array_mut()?.push(json!({"id": p, "x": at[0], "y": at[1], "construction": false}));
                    if rng.coin() {
                        let far = format!("r{i:07}");
                        f["points"].as_array_mut()?.push(json!({"id": far, "x": mm3(at[0] + 3.0), "y": mm3(at[1] - 4.0), "construction": false}));
                        f["lines"].as_array_mut()?.push(json!({"id": format!("m{i:07}"), "from": p, "to": far, "construction": false}));
                    }
                    f["constraints"].as_array_mut()?.push(json!({"id": format!("h{i:07}"), "type": "on", "point": p, "curve": line}));
                    Some(json!({"type": "on", "point": p, "curve": round}))
                })
            }
        };
        let Some(mut body) = body else { continue };
        body["id"] = json!(id);
        f["constraints"].as_array_mut().unwrap().push(body);
        if document(&next).is_ok() {
            json = next;
        }
    }
    json
}

/// Edits of `json`'s sketch to try: every kind it has a place for, drawn at random.
fn edits(json: &Json, rng: &mut Rng) -> Vec<Op> {
    let d = Drawn::of(json);
    let curves = d.curves();
    let mut out = Vec::new();
    let circle = |c: &str| d.circles.iter().any(|x| x.0 == c);
    for c in &curves {
        let t = rng.between(0.1, 0.9);
        out.push(Op::Trim { curve: c.clone(), pick: d.along(c, t) });
        let t = rng.between(0.1, 0.9);
        out.push(Op::Trim { curve: c.clone(), pick: d.along(c, t) });
        let t = rng.between(0.15, 0.85);
        let at = if circle(c) {
            vec![d.along(c, t), d.along(c, (t + rng.between(0.2, 0.8)).fract())]
        } else {
            vec![d.along(c, t)]
        };
        out.push(Op::Split { curve: c.clone(), at });
    }
    for (point, users) in d.shared() {
        out.push(Op::Unjoin { point, curve: users[rng.below(users.len())].clone() });
    }
    let ids: Vec<&String> = d.at.keys().collect();
    for (i, a) in ids.iter().enumerate() {
        for b in &ids[i + 1..] {
            if d.at[*a] == d.at[*b] {
                out.push(Op::Merge { points: vec![(*a).clone(), (*b).clone()] });
            }
        }
    }
    for (id, a, b) in &d.lines {
        let (a, b) = (d.at[a], d.at[b]);
        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
        out.push(Op::Extend { curve: id.clone(), start: rng.coin(), by: mm3(rng.between(-0.6 * length, length)), angle: false });
    }
    for (id, ..) in &d.arcs {
        out.push(Op::Extend { curve: id.clone(), start: rng.coin(), by: mm3(rng.between(-30.0, 60.0)), angle: true });
    }
    for _ in 0..2 {
        let p = ids[rng.below(ids.len())].clone();
        out.push(Op::Release { moves: vec![(p, [mm3(rng.between(-3.0, 3.0)), mm3(rng.between(-3.0, 3.0))])] });
    }
    for i in (1..out.len()).rev() {
        out.swap(i, rng.below(i + 1));
    }
    // One of each kind first, then the rest.
    let mut first: Vec<Op> = Vec::new();
    let mut rest: Vec<Op> = Vec::new();
    for op in out {
        if first.iter().any(|f| f.kind() == op.kind()) { rest.push(op) } else { first.push(op) }
    }
    first.extend(rest);
    first.truncate(EDITS);
    first
}

struct Tried {
    answer: String,
    names: Vec<String>,
    /// What was made, in the first sketch's IDs: for telling an edit made two ways.
    shape: String,
    before: Json,
    after: Json,
    /// The sketches before and after, solved and written, and how to read their IDs.
    kept: Option<(Sketch, Sketch, Json)>,
}

fn try_once(json: &Json, op: &Op, back: &BTreeMap<String, String>, rng: &mut Rng, solver: &mut SketchWorker) -> Result<Tried, String> {
    let doc = document(json)?;
    let sketch = sketch_of(&doc);
    let mut tried = Tried { answer: String::new(), names: vec![], shape: String::new(), before: json!(null), after: json!(null), kept: None };
    let edited = match made(op, sketch, rng, solver) {
        Err(why) => {
            tried.answer = format!("edit: {why}");
            return Ok(tried);
        }
        Ok(edited) => edited,
    };
    let after_doc = with_sketch(&doc, edited);
    if let Err(invalid) = validate(&after_doc) {
        tried.answer = format!("gate: {:?}", invalid.errors().first().map(|e| e.code()));
        return Ok(tried);
    }
    let after_json = as_json(&after_doc);
    let canon = Canon { back, json: after_json.clone() };
    let (before, before_written) = solved(sketch, solver)?;
    let (after, after_written) = solved(sketch_of(&after_doc), solver)?;
    tried.before = flags(&before, &canon);
    tried.after = flags(&after, &canon);
    match verdict(&before, &after, op.edit()) {
        None => tried.answer = "made".to_owned(),
        Some(e) => {
            tried.answer = format!("refused: {:?}", e.code());
            tried.names = canon.ids(e.elements().iter().map(|x| x.as_str()));
        }
    }
    let mut shape: Vec<String> = Vec::new();
    let f = &after_json["features"][0];
    for p in f["points"].as_array().unwrap() {
        shape.push(format!("{} {:.7} {:.7}", canon.id(&s(&p["id"])), number(p, "x") + 0.0, number(p, "y") + 0.0));
    }
    for l in ["lines", "circles", "arcs", "constraints"] {
        for m in f[l].as_array().unwrap() {
            let id = s(&m["id"]);
            let mut line = canon.id(&id);
            for (key, v) in m.as_object().unwrap() {
                if key == "id" { continue; }
                let v = v.as_str().map_or_else(|| v.to_string(), |t| {
                    if t.len() == 8 && ElementId::new(t).is_some() && key != "type" && key != "side" && key != "direction" { canon.id(t) } else { t.to_owned() }
                });
                line.push_str(&format!(" {key}={v}"));
            }
            shape.push(line);
        }
    }
    shape.sort();
    tried.shape = shape.join("|");
    tried.kept = Some((
        before_written.unwrap_or_else(|| sketch.clone()),
        after_written.unwrap_or_else(|| sketch_of(&after_doc).clone()),
        after_json,
    ));
    Ok(tried)
}

fn tally<'a>(answers: impl Iterator<Item = &'a str>) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for a in answers {
        *out.entry(a.to_owned()).or_insert(0) += 1;
    }
    out
}

/// One edit of one sketch, its IDs renamed `RENAMES` ways, and tried again `RETRIES` times
/// with the sketch as it is: the record, and the sketch it made with the sketch's own IDs.
fn pair(name: &str, json: &Json, op: &Op, rng: &mut Rng, solver: &mut SketchWorker) -> Result<(Json, Option<Json>), String> {
    let own: BTreeMap<String, String> = members(json).into_iter().map(|m| (m.clone(), m)).collect();
    let mut runs = Vec::new();
    let mut numbers = Vec::new();
    for i in 0..RENAMES {
        let mut taken = BTreeSet::new();
        let map: BTreeMap<String, String> = own.keys().map(|m| {
            let to = loop {
                let id = rng.id();
                if taken.insert(id.clone()) { break id; }
            };
            (m.clone(), to)
        }).collect();
        let back: BTreeMap<String, String> = map.iter().map(|(a, b)| (b.clone(), a.clone())).collect();
        let tried = try_once(&renamed(json, &map), &op.renamed(&map), &back, rng, solver)?;
        if i < 2 && let Some((before, after, after_json)) = &tried.kept {
            let canon = Canon { back: &back, json: after_json.clone() };
            numbers.push(json!({
                "before": measures(before, solver, &canon, rng),
                "after": measures(after, solver, &canon, rng),
                "light": [light(before, solver), light(after, solver)],
            }));
        }
        runs.push(tried);
    }
    let mut again = Vec::new();
    for _ in 0..(if op.draws() { RETRIES } else { 0 }) {
        again.push(try_once(json, op, &own, rng, solver)?);
    }
    let first = match again.first() {
        Some(_) => again.iter().find(|r| r.answer == "made"),
        None => None,
    };
    let after = first.and_then(|r| r.kept.as_ref()).map(|k| k.2.clone());
    let shapes: BTreeSet<&str> = runs.iter().filter(|r| r.answer == "made").map(|r| r.shape.as_str()).collect();
    let answers = tally(runs.iter().map(|r| r.answer.as_str()));
    let record = json!({
        "name": name,
        "kind": op.kind(),
        "op": format!("{op:?}"),
        "answers": answers,
        "again": tally(again.iter().map(|r| r.answer.as_str())),
        "names": tally(runs.iter().filter(|r| !r.names.is_empty()).map(|r| r.names.join(", ")).collect::<Vec<_>>().iter().map(|x| x.as_str())),
        "shapes": shapes.len(),
        "shape_differs": if shapes.len() > 1 { json!(shapes.iter().take(2).collect::<Vec<_>>()) } else { json!(null) },
        "runs": runs.iter().map(|r| json!({"answer": r.answer, "before": r.before, "after": r.after})).collect::<Vec<_>>(),
        "numbers": numbers,
        "document": if answers.len() > 1 { json.clone() } else { json!(null) },
    });
    Ok((record, after))
}

/// The two sketches crates/silico-sketch/tests/adversarial_sketch_geometry_edits.rs pins as
/// refused, and their edits: #843's, and the cut tangent to two circles at once.
fn by_hand() -> Vec<(String, Json, Vec<Op>)> {
    let doc = |points: Json, lines: Json, circles: Json, arcs: Json, constraints: Json| {
        json!({"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "features": [{
            "id": "s0000001", "type": "sketch", "v": 1, "name": "Hand", "plane": "xy",
            "points": points, "lines": lines, "circles": circles, "arcs": arcs, "constraints": constraints}]})
    };
    let p = |id: &str, x: f64, y: f64| json!({"id": id, "x": x, "y": y, "construction": false});
    let middle = |starts: bool| {
        let mut points = vec![p("pa000001", 15.0, 5.0), p("pa000002", 25.0, 5.0), p("pb000001", 10.0, 0.0), p("pb000002", 30.0, 0.0), p("pc000001", 20.0, 5.0), p("ps000001", 20.0, 0.0)];
        let mut arcs = vec![json!({"id": "na000001", "center": "pc000001", "start": "pa000001", "end": "pa000002", "construction": false})];
        if starts {
            points.push(p("pm000001", 20.0, -3.0));
            points.push(p("pm000002", 17.0, -3.0));
            arcs.push(json!({"id": "ma000001", "center": "pm000001", "start": "ps000001", "end": "pm000002", "construction": false}));
        }
        doc(json!(points), json!([{"id": "nb000001", "from": "pb000001", "to": "pb000002", "construction": false}]), json!([]), json!(arcs), json!([
            {"id": "km000001", "type": "midpoint", "point": "ps000001", "line": "nb000001"},
            {"id": "kh000001", "type": "on", "point": "ps000001", "curve": "na000001"},
            {"id": "kt000001", "type": "tangent", "a": "na000001", "b": "nb000001", "side": "left"}]))
    };
    let round = |pick| Op::Trim { curve: "na000001".to_owned(), pick };
    let picks = || vec![round([24.0, 2.0]), round([16.0, 2.0]), Op::Split { curve: "na000001".to_owned(), at: vec![[20.0, 0.0]] }];
    let contact = |two: bool| {
        let mut points = vec![p("pa000001", 0.0, 0.0), p("pa000002", 40.0, 0.0), p("pc000001", 20.0, 5.0), p("pm000001", 20.0, -3.0), p("pm000002", 17.0, -3.0), p("ps000001", 20.0, 0.0)];
        let mut circles = vec![json!({"id": "ca000001", "center": "pc000001", "radius": 5, "construction": false})];
        let mut constraints = vec![
            json!({"id": "km000001", "type": "tangent_on", "a": "ma000001", "at": "ps000001", "b": "ca000001", "direction": "opposite"}),
            json!({"id": "kh000001", "type": "on", "point": "ps000001", "curve": "na000001"}),
            json!({"id": "kt000001", "type": "tangent", "a": "ca000001", "b": "na000001", "side": "left"})];
        if two {
            points.push(p("pd000001", 20.0, -5.0));
            circles.push(json!({"id": "cb000001", "center": "pd000001", "radius": 5, "construction": false}));
            constraints.push(json!({"id": "kn000001", "type": "tangent_on", "a": "ma000001", "at": "ps000001", "b": "cb000001", "direction": "same"}));
            constraints.push(json!({"id": "kv000001", "type": "tangent", "a": "cb000001", "b": "na000001", "side": "right"}));
        }
        doc(json!(points), json!([{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}]), json!(circles),
            json!([{"id": "ma000001", "center": "pm000001", "start": "ps000001", "end": "pm000002", "construction": false}]), json!(constraints))
    };
    let line = |pick| Op::Trim { curve: "na000001".to_owned(), pick };
    let cuts = || vec![line([30.0, 0.0]), line([10.0, 0.0]), Op::Split { curve: "na000001".to_owned(), at: vec![[20.0, 0.0]] }];
    // A line given twice what it needs once: horizontal, and parallel to a horizontal line,
    // crossed by two uprights.
    let twice = doc(
        json!([p("pa000001", 0.0, 0.0), p("pa000002", 40.0, 0.0), p("pb000001", 0.0, 9.0), p("pb000002", 40.0, 9.0), p("pc000001", 10.0, -3.0), p("pc000002", 10.0, 3.0), p("pd000001", 30.0, -3.0), p("pd000002", 30.0, 3.0)]),
        json!([{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "nb000001", "from": "pb000001", "to": "pb000002", "construction": false},
            {"id": "nc000001", "from": "pc000001", "to": "pc000002", "construction": false}, {"id": "nd000001", "from": "pd000001", "to": "pd000002", "construction": false}]),
        json!([]), json!([]),
        json!([{"id": "ka000001", "type": "horizontal", "line": "na000001"}, {"id": "kb000001", "type": "horizontal", "line": "nb000001"}, {"id": "kp000001", "type": "parallel", "a": "na000001", "b": "nb000001"}]));
    vec![
        ("hand: #843's, no curve at the point".to_owned(), middle(false), picks()),
        ("hand: a curve at the point".to_owned(), middle(true), picks()),
        ("hand: one circle at the contact".to_owned(), contact(false), cuts()),
        ("hand: two circles at the contact".to_owned(), contact(true), cuts()),
        ("hand: a line held level twice".to_owned(), twice, vec![line([20.0, 0.0]), line([5.0, 0.0]), Op::Split { curve: "na000001".to_owned(), at: vec![[20.0, 0.0]] }]),
    ]
}

fn start() -> SketchWorker {
    SketchWorker::start().unwrap()
}

fn ids(out: &str, seed: u64, count: usize, minutes: u64) {
    let file = Mutex::new(std::io::BufWriter::new(std::fs::File::create(out).unwrap()));
    let deadline = Instant::now() + Duration::from_secs(60 * minutes);
    let cases = silico_oracle::generate::sketch_edit_cases(seed, count).unwrap();
    let hand = by_hand();
    let put = |record: &Json| {
        let mut f = file.lock().unwrap();
        writeln!(f, "{record}").unwrap();
        f.flush().unwrap();
    };
    let tried = Mutex::new([0usize; 3]);
    std::thread::scope(|scope| {
        for thread in 0..4usize {
            let (cases, hand, put, tried) = (&cases, &hand, &put, &tried);
            scope.spawn(move || {
                let mut solver = start();
                let mut work: Vec<(String, Json, Vec<Op>)> = Vec::new();
                for (i, h) in hand.iter().enumerate() {
                    if i % 4 == thread { work.push(h.clone()); }
                }
                let mut rng = Rng(seed.wrapping_mul(1000) + 77 * thread as u64);
                let mut mine = cases.iter().enumerate().filter(|(i, _)| i % 4 == thread);
                loop {
                    if Instant::now() > deadline { break; }
                    let (name, json, ops) = match work.pop() {
                        Some(w) => w,
                        None => {
                            let Some((_, case)) = mine.next() else { break };
                            let extra = rng.below(7);
                            let json = constrained(&as_json(&case.document), extra, &mut rng);
                            let Ok(doc) = document(&json) else { continue };
                            let Ok((before, _)) = solved(sketch_of(&doc), &mut solver) else {
                                solver = start();
                                continue;
                            };
                            let mut t = tried.lock().unwrap();
                            t[0] += 1;
                            let repeats = before.diagnosis.as_ref().is_some_and(|d| {
                                !(d.redundant.is_empty() && d.partially_redundant.is_empty() && d.conflicting.is_empty())
                            });
                            if !repeats { continue; }
                            t[1] += 1;
                            drop(t);
                            let ops = edits(&json, &mut rng);
                            (case.name.clone(), json, ops)
                        }
                    };
                    for op in &ops {
                        if Instant::now() > deadline { break; }
                        match pair(&name, &json, op, &mut rng, &mut solver) {
                            Err(e) => {
                                put(&json!({"name": name, "kind": op.kind(), "op": format!("{op:?}"), "failed": e}));
                                solver = start();
                            }
                            Ok((record, after)) => {
                                put(&record);
                                tried.lock().unwrap()[2] += 1;
                                // A split joined again, at each point it made.
                                if let (Op::Split { .. }, Some(after)) = (op, after) {
                                    let had: BTreeSet<String> = members(&json).into_iter().collect();
                                    let point = after["features"][0]["points"].as_array().unwrap().iter()
                                        .map(|p| s(&p["id"])).find(|p| !had.contains(p));
                                    if let Some(point) = point {
                                        let join = Op::Join { point };
                                        match pair(&name, &after, &join, &mut rng, &mut solver) {
                                            Ok((record, _)) => put(&record),
                                            Err(e) => {
                                                put(&json!({"name": name, "kind": "join", "failed": e}));
                                                solver = start();
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            });
        }
    });
    let t = tried.lock().unwrap();
    println!("sketches drawn {}, of them with a constraint flagged {}, edits tried {}", t[0], t[1], t[2]);
}

/// A held end's sketches: a line and a circle held tangent, a point held on both, in the
/// forms a file can say it. `flip` swaps which curve is trimmed: the line, or a half circle.
fn held(form: usize, r: f64, at: f64, point: [f64; 2], center: [f64; 2], radius: f64) -> Json {
    let p = |id: &str, x: f64, y: f64| json!({"id": id, "x": x, "y": y, "construction": false});
    let mut points = vec![p("pa000001", 0.0, 0.0), p("pa000002", 40.0 * r, 0.0), p("pc000001", center[0], center[1]), p("ps000001", point[0], point[1])];
    let mut lines = vec![json!({"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false})];
    let mut circles = vec![];
    let mut arcs = vec![];
    let round = if form == 3 {
        // The round is a half circle, its ends level with its centre: it's what's trimmed.
        points.push(p("pq000001", center[0] - radius, center[1]));
        points.push(p("pq000002", center[0] + radius, center[1]));
        arcs.push(json!({"id": "nr000001", "center": "pc000001", "start": "pq000001", "end": "pq000002", "construction": false}));
        "nr000001"
    } else {
        circles.push(json!({"id": "ca000001", "center": "pc000001", "radius": radius, "construction": true}));
        "ca000001"
    };
    let mut constraints = vec![
        json!({"id": "k1000001", "type": "horizontal", "line": "na000001"}),
        json!({"id": "k2000001", "type": "on", "point": "pa000001", "curve": "x_axis"}),
        json!({"id": "k3000001", "type": "radius", "curve": round, "value": r, "driving": true}),
        json!({"id": "k4000001", "type": "distance_x", "a": "origin", "b": "pc000001", "value": at, "driving": true}),
        json!({"id": "kt000001", "type": "tangent", "a": round, "b": "na000001", "side": "left"}),
        json!({"id": "kh000001", "type": "on", "point": "ps000001", "curve": "na000001"}),
    ];
    if form == 1 {
        // #844's: an arc ends at the point, tangent on the circle there.
        points.push(p("pm000001", point[0], point[1] - 0.6 * r));
        points.push(p("pm000002", point[0] + 0.6 * r, point[1] - 0.6 * r));
        arcs.push(json!({"id": "ma000001", "center": "pm000001", "start": "pm000002", "end": "ps000001", "construction": false}));
        constraints.push(json!({"id": "km000001", "type": "tangent_on", "a": "ma000001", "at": "ps000001", "b": round, "direction": "opposite"}));
    } else if form == 4 {
        // #843's: no curve ends at the point.
        constraints.push(json!({"id": "km000001", "type": "on", "point": "ps000001", "curve": round}));
    } else {
        // A line ends at the point, held on the round too.
        points.push(p("pm000001", point[0] + r, point[1] - r));
        lines.push(json!({"id": "nb000001", "from": "ps000001", "to": "pm000001", "construction": false}));
        constraints.push(json!({"id": "km000001", "type": "on", "point": "ps000001", "curve": round}));
    }
    json!({"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "features": [{
        "id": "s0000001", "type": "sketch", "v": 1, "name": "Held", "plane": "xy",
        "points": points, "lines": lines, "circles": circles, "arcs": arcs, "constraints": constraints}]})
}

fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() { return f64::NAN; }
    sorted[((sorted.len() - 1) as f64 * q).round() as usize]
}

fn contact(out: &str, trials: usize) {
    let mut file = std::io::BufWriter::new(std::fs::File::create(out).unwrap());
    let mut solver = start();
    let mut rng = Rng(844);
    println!("form 1: an arc's end tangent_on the circle and on the line; 2: a line's end on both; 3: as 2, the round trimmed");
    println!("start moved: a dimension changed from an exact drawing; sketched: every point a little off");
    println!("form r start | solved, over 1e-7, over 5e-5 | off the contact: median, 90%, most | sqrt(2 r 1e-10) | trims: shared, beside, beside and made, whole, refused");
    for form in 1..=4 {
        for r in [0.5, 2.0, 5.0, 20.0, 100.0, 500.0] {
            for sketched in [false, true] {
                let mut off = Vec::new();
                let (mut shared, mut beside, mut made_beside, mut whole, mut refused, mut failed) = (0, 0, 0, 0, 0, 0);
                for trial in 0..trials {
                    let new_at = mm3(r * rng.between(12.0, 28.0));
                    let old_at = mm3(new_at + r * rng.between(-3.0, 3.0));
                    let old_r = if rng.coin() { r } else { mm3(r * rng.between(0.6, 1.6)) };
                    let mut slip = || {
                        let size = r * 10f64.powf(rng.between(-5.0, -0.7));
                        if sketched { rng.between(-size, size) } else { 0.0 }
                    };
                    let center = [if sketched { new_at } else { old_at } + slip(), old_r + slip()];
                    let point = [center[0] + slip(), slip()];
                    let json = held(form, r, new_at, point, center, old_r);
                    let doc = match document(&json) {
                        Ok(doc) => doc,
                        Err(e) => {
                            failed += 1;
                            writeln!(file, "{}", json!({"form": form, "r": r, "trial": trial, "gate": e})).unwrap();
                            continue;
                        }
                    };
                    let (before, written) = match solved(sketch_of(&doc), &mut solver) {
                        Ok(x) => x,
                        Err(e) => {
                            writeln!(file, "{}", json!({"form": form, "r": r, "trial": trial, "solver": e})).unwrap();
                            solver = start();
                            continue;
                        }
                    };
                    let Some(saved) = written else {
                        failed += 1;
                        writeln!(file, "{}", json!({"form": form, "r": r, "trial": trial, "unsolved": before.outcome.err().map(|e| e.to_string())})).unwrap();
                        continue;
                    };
                    let place = |sketch: &Sketch, id: &str| {
                        sketch.points.iter().find(|p| p.id.as_str() == id).map(|p| [p.x.mm(), p.y.mm()]).unwrap()
                    };
                    let (a, b) = (place(&saved, "pa000001"), place(&saved, "pa000002"));
                    let (c, held_at) = (place(&saved, "pc000001"), place(&saved, "ps000001"));
                    let length = (b[0] - a[0]).hypot(b[1] - a[1]);
                    let along = [(b[0] - a[0]) / length, (b[1] - a[1]) / length];
                    let t = (c[0] - a[0]) * along[0] + (c[1] - a[1]) * along[1];
                    let foot = [a[0] + t * along[0], a[1] + t * along[1]];
                    let d = (held_at[0] - foot[0]) * along[0] + (held_at[1] - foot[1]) * along[1];
                    off.push(d.abs());
                    // The file as saved, read again.
                    let saved_doc = with_sketch(&doc, saved);
                    let saved_json = as_json(&saved_doc);
                    let saved_doc = document(&saved_json).unwrap();
                    let sketch = sketch_of(&saved_doc);
                    let (again, _) = solved(sketch, &mut solver).unwrap();
                    let mut sides = Vec::new();
                    for side in [-1.0, 1.0] {
                        let (curve, pick) = if form == 3 {
                            let x = std::f64::consts::FRAC_PI_4 * side;
                            ("nr000001", [c[0] + r * x.sin(), c[1] - r * x.cos()])
                        } else {
                            ("na000001", [foot[0] + side * 2.0 * r, foot[1]])
                        };
                        let op = Op::Trim { curve: curve.to_owned(), pick };
                        let edited = match made(&op, sketch, &mut rng, &mut solver) {
                            Err(e) => {
                                refused += 1;
                                sides.push(json!({"side": side, "answer": e}));
                                continue;
                            }
                            Ok(e) => e,
                        };
                        let ends: Option<[ElementId; 2]> = edited.lines.iter().find(|l| l.id.as_str() == curve).map(|l| [l.from.clone(), l.to.clone()])
                            .or_else(|| edited.arcs.iter().find(|l| l.id.as_str() == curve).map(|l| [l.start.clone(), l.end.clone()]));
                        let Some(ends) = ends else {
                            whole += 1;
                            sides.push(json!({"side": side, "answer": "removed whole"}));
                            continue;
                        };
                        if ends.iter().any(|e| e.as_str() == "ps000001") {
                            shared += 1;
                            let (after, _) = solved(&edited, &mut solver).unwrap();
                            sides.push(json!({"side": side, "answer": "shared", "judged": verdict(&again, &after, TRIM).map(|e| e.to_string()),
                                "light": [light(sketch, &mut solver), light(&edited, &mut solver)]}));
                            continue;
                        }
                        beside += 1;
                        let had: BTreeSet<String> = members(&saved_json).into_iter().collect();
                        let new = ends.iter().find(|e| !had.contains(e.as_str())).unwrap().clone();
                        let gap = |sketch: &Sketch| {
                            let (p, q) = (place(sketch, new.as_str()), place(sketch, "ps000001"));
                            (p[0] - q[0]).hypot(p[1] - q[1])
                        };
                        let after_doc = with_sketch(&saved_doc, edited.clone());
                        let gated = validate(&after_doc).is_ok();
                        let (after, after_written) = solved(&edited, &mut solver).unwrap();
                        let answer = verdict(&again, &after, TRIM).map(|e| e.to_string());
                        if gated && answer.is_none() { made_beside += 1; }
                        sides.push(json!({
                            "side": side, "answer": "beside", "gap": gap(&edited), "gated": gated, "judged": answer,
                            "gap_solved": after_written.as_ref().map(gap),
                            "light": [light(sketch, &mut solver), light(&edited, &mut solver)],
                            "still_held_on_it": edited.constraints.iter().any(|c| c.id.as_str() == if form == 3 { "km000001" } else { "kh000001" }),
                            "dofs": [again.diagnosis.as_ref().map(|d| d.dofs), after.diagnosis.as_ref().map(|d| d.dofs)],
                        }));
                    }
                    writeln!(file, "{}", json!({"form": form, "r": r, "sketched": sketched, "trial": trial, "off": d,
                        "tangent_by": (c[0] - foot[0]).hypot(c[1] - foot[1]) - r, "flagged": before.diagnosis.as_ref().map(|d| d.redundant.len() + d.partially_redundant.len()),
                        "sides": sides, "document": if trial < 2 { saved_json.clone() } else { json!(null) }})).unwrap();
                }
                off.sort_by(|a, b| a.total_cmp(b));
                let over = |x: f64| off.iter().filter(|d| **d > x).count();
                println!(
                    "{form} {r} {} | {} of {trials} (failed {failed}), {}, {} | {:.2e} {:.2e} {:.2e} | {:.2e} | {shared} {beside} {made_beside} {whole} {refused}",
                    if sketched { "sketched" } else { "moved" }, off.len(), over(1e-7), over(5e-5),
                    quantile(&off, 0.5), quantile(&off, 0.9), quantile(&off, 1.0), (2.0 * r * 1e-10).sqrt()
                );
            }
        }
    }
    file.flush().unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args[0].as_str() {
        "ids" => ids(&args[1], args[2].parse().unwrap(), args[3].parse().unwrap(), args[4].parse().unwrap()),
        "contact" => contact(&args[1], args[2].parse().unwrap()),
        other => panic!("no {other}"),
    }
}
