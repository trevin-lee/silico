//! Sketch-edit cases (M5.10; docs/ports/sketch-edit.md, *The oracle*): a sketch and one edit
//! (`remove`, `unjoin`, `merge`, `split`, or `trim`), applied through Silico's
//! `document::sketch_edit` and through FreeCAD 1.1.3's Sketcher (`delGeometries`, the vertex
//! Delete's `delConstraintOnPoint`, `Coincident` constraints, `split`, and `trim`), each
//! result solved, Silico's through its sketch worker and FreeCAD's by `sketch.solve()`, and
//! compared: the geometry, matched by FreeCAD's geometry IDs (which its edits keep) to
//! Silico's element IDs; which ends are one point; the constraints kept, dropped, and moved,
//! by kind and by what they name; the degrees of freedom; the conflicting and redundant
//! constraints; where the solved points are; and whether each side refuses.
//!
//! The port note is the spec for where they differ. Where it says Silico deliberately
//! departs from FreeCAD, the comparison is made modulo that departure, and every report
//! names the note's anchors it was made modulo ([`NOTE`]): FreeCAD's result is brought to the
//! note's form after its edit (`oracle.py`'s `sketch_edit`, which lists the anchors it
//! applied), or a refusal the note gives Silico is excused ([`Verdict::excused`]). Anything
//! the note doesn't explain is a difference.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;
use std::path::Path;

use serde::{Deserialize, Serialize};
use silico_core::document::sketch_edit::{self, Edited};
use silico_core::document::{
    Checked, Document, ElementId, Form, Operation, Reference, Sketch, read, validate,
};
use silico_core::sketch::{SketchSolution, SketchSolver, Translation};
use silico_core::sketch_judge::{Judged, MERGE, judge};
use silico_protocol::{LENGTH_TOLERANCE, arc_from_points};

use crate::freecad;
use crate::sketch::{
    self, Details, FreecadGeometry, FreecadSketch, FreecadSolved, Ours, SketchCase,
};

/// The directory of sketch-edit cases in an oracle directory.
pub const DIR: &str = "sketch-edits";
/// Its document, each sketch feature a sketch the cases edit.
pub const MODEL: &str = "sketches.silico";
/// Its cases, a JSON list of [`CaseEntry`]s.
pub const CASES: &str = "cases.json";

/// The port note whose lines the reports cite.
pub const NOTE: &str = "docs/ports/sketch-edit.md";

/// How far apart the two sides' stored values (a dimension's value, in mm or radians) may
/// be: both are the value the case wrote, carried by each side's edit.
pub const VALUE_TOLERANCE: f64 = 1e-9;

/// One edit, as Silico's command takes it: members by ID, positions in mm.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Edit {
    Remove {
        members: Vec<String>,
    },
    Unjoin {
        point: String,
        curve: String,
    },
    Merge {
        points: Vec<String>,
    },
    Split {
        curve: String,
        at: Vec<[f64; 2]>,
    },
    Trim {
        curve: String,
        pick: [f64; 2],
    },
    /// `silico_core::extend` (§7): a line's end by a length (mm), an arc's by an angle
    /// (degrees), each written in the case exactly as the document writes it.
    Extend {
        curve: String,
        end: ExtendEnd,
        by: ExtendBy,
    },
}

/// Which end an extend moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtendEnd {
    Start,
    End,
}

/// How far an extend moves the end: a line's in mm, an arc's in degrees.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtendBy {
    Length(f64),
    Angle(f64),
}

impl ExtendBy {
    /// Silico's increment: the number as the document writes it, read exactly (a length to
    /// the nanometre, an angle to the nanodegree), never rounded.
    fn silico(self) -> Result<silico_core::extend::By, String> {
        use silico_core::document::{Angle, Length};
        use silico_core::extend::By;
        match self {
            ExtendBy::Length(mm) => Length::parse(&format!("{mm}"))
                .map(By::Length)
                .map_err(|e| format!("length {mm}: {e}")),
            ExtendBy::Angle(degrees) => Angle::parse(&format!("{degrees}"))
                .map(By::Angle)
                .map_err(|e| format!("angle {degrees}: {e}")),
        }
    }

    /// FreeCAD's increment: mm for a line, radians for an arc (§7, #se-extend-arcs).
    fn freecad(self) -> f64 {
        match self {
            ExtendBy::Length(mm) => mm,
            ExtendBy::Angle(degrees) => degrees.to_radians(),
        }
    }

    fn amount(self) -> f64 {
        match self {
            ExtendBy::Length(v) | ExtendBy::Angle(v) => v,
        }
    }
}

/// A case as its file writes it: the sketch feature it edits, by name.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaseEntry {
    pub name: String,
    pub note: String,
    pub sketch: String,
    pub edit: Edit,
}

/// One case: a document, the sketch feature edited (by index), and the edit.
#[derive(Debug, Clone)]
pub struct EditCase {
    pub name: String,
    pub note: String,
    pub document: Document,
    pub feature: usize,
    pub edit: Edit,
}

impl EditCase {
    /// The sketch the case edits.
    pub fn sketch(&self) -> Result<&Sketch, String> {
        match self
            .document
            .features
            .get(self.feature)
            .map(|f| &f.operation)
        {
            Some(Operation::Sketch(sketch)) => Ok(sketch),
            _ => Err(format!("{}: its feature isn't a sketch", self.name)),
        }
    }
}

/// The cases in `dir`'s [`DIR`]; none if it has none. Each names a sketch of the document,
/// and has a name of its own.
pub fn load(dir: &Path) -> Result<Vec<EditCase>, String> {
    let dir = dir.join(DIR);
    let model = dir.join(MODEL);
    let bytes = match std::fs::read(&model) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("can't read {}: {e}", model.display())),
    };
    let at = |e: String| format!("{}: {e}", model.display());
    let document = read(&bytes).map_err(|e| at(e.to_string()))?;
    let checked = Checked::new(document).map_err(|invalid| {
        let errors: Vec<String> = invalid.errors().iter().map(ToString::to_string).collect();
        at(errors.join("; "))
    })?;
    let document = checked.document().clone();
    let path = dir.join(CASES);
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("can't read {}: {e}", path.display()))?;
    let entries: Vec<CaseEntry> = serde_json::from_str(&text)
        .map_err(|e| format!("{} isn't a list of sketch-edit cases: {e}", path.display()))?;
    if entries.is_empty() {
        return Err(format!("{} has no cases", path.display()));
    }
    let mut names = BTreeSet::new();
    let mut cases = Vec::with_capacity(entries.len());
    for entry in entries {
        if !names.insert(entry.name.clone()) {
            return Err(format!(
                "two sketch-edit cases are named {} ({})",
                entry.name,
                path.display()
            ));
        }
        let feature = document
            .features
            .iter()
            .position(|f| f.name.as_str() == entry.sketch)
            .ok_or_else(|| {
                format!(
                    "case {} edits sketch {}, which {} hasn't",
                    entry.name,
                    entry.sketch,
                    model.display()
                )
            })?;
        let case = EditCase {
            name: entry.name,
            note: entry.note,
            document: document.clone(),
            feature,
            edit: entry.edit,
        };
        case.sketch()?;
        cases.push(case);
    }
    Ok(cases)
}

/// Writes `case` to `dir` (made if it's missing) as `<name>.json`, for review: the sketch
/// feature as the document writes it, the edit (a split's positions, a trim's pick), and
/// what Silico's edit makes of it: its edited sketch feature, what it added, changed, and
/// removed, and each line's and arc's length in it (mm); or its refusal.
pub fn dump(
    case: &EditCase,
    dir: &Path,
    worker: &mut dyn SketchSolver,
) -> Result<std::path::PathBuf, String> {
    let at = |e: String| format!("{}: {e}", case.name);
    let feature = case
        .document
        .features
        .get(case.feature)
        .ok_or_else(|| at("its feature is missing".to_owned()))?;
    let as_json = |f: &silico_core::document::Feature| -> Result<serde_json::Value, String> {
        let text = silico_core::document::write_feature(f).map_err(|e| at(e.to_string()))?;
        serde_json::from_str(&text).map_err(|e| at(e.to_string()))
    };
    let sketch = case.sketch()?;
    let silico = match silico_edit(sketch, &case.edit, worker).map_err(at)? {
        Err(refusal) => serde_json::json!({ "refused": refusal.text }),
        Ok(edited) => {
            let mut changed = feature.clone();
            changed.operation = Operation::Sketch(edited.sketch.clone());
            let shape = Shape::of(&edited.sketch);
            let place = |id: &ElementId| shape.points.get(id.as_str()).copied();
            let mut lengths = BTreeMap::new();
            for l in &edited.sketch.lines {
                if let (Some(a), Some(b)) = (place(&l.from), place(&l.to)) {
                    lengths.insert(l.id.to_string(), libm::hypot(b[0] - a[0], b[1] - a[1]));
                }
            }
            for a in &edited.sketch.arcs {
                if let (Some(c), Some(s), Some(e)) =
                    (place(&a.center), place(&a.start), place(&a.end))
                    && let Some([r, from, to]) = arc_from_points(c, s, e)
                {
                    lengths.insert(a.id.to_string(), r * (to - from));
                }
            }
            let ids = |list: &[ElementId]| list.iter().map(ToString::to_string).collect::<Vec<_>>();
            serde_json::json!({
                "edited": as_json(&changed)?,
                "added": ids(&edited.added),
                "modified": ids(&edited.modified),
                "removed": ids(&edited.removed),
                "lengths": lengths,
            })
        }
    };
    let value = serde_json::json!({
        "case": case.name,
        "sketch": as_json(feature)?,
        "edit": case.edit,
        "silico": silico,
    });
    std::fs::create_dir_all(dir).map_err(|e| format!("can't make {}: {e}", dir.display()))?;
    let path = dir.join(format!("{}.json", case.name));
    let text = serde_json::to_string_pretty(&value).map_err(|e| at(e.to_string()))?;
    std::fs::write(&path, text + "\n")
        .map_err(|e| format!("can't write {}: {e}", path.display()))?;
    Ok(path)
}

/// A refusal of Silico's edit, as its error gives it: what the excusals check against the
/// note's rule (code, the elements it names, the request's field), and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub code: String,
    pub message: String,
    pub elements: Vec<String>,
    pub parameter: Option<String>,
    pub text: String,
}

impl Refusal {
    pub fn of(e: &silico_core::Error) -> Refusal {
        Refusal {
            code: e.code().as_str().to_owned(),
            message: e.message().to_owned(),
            elements: e.elements().to_vec(),
            parameter: e.parameter().map(str::to_owned),
            text: e.to_string(),
        }
    }
}

/// A refusal written by hand (tests): no code, elements, or field, so it matches no rule.
impl From<&str> for Refusal {
    fn from(text: &str) -> Refusal {
        Refusal {
            code: String::new(),
            message: text.to_owned(),
            elements: Vec::new(),
            parameter: None,
            text: text.to_owned(),
        }
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

/// What Silico made of a case.
#[derive(Debug, Clone)]
pub enum SilicoSide {
    /// The edit refused, as its error says.
    Refused(Refusal),
    /// The edit's result, which the validation gate refused.
    Gated(Vec<String>),
    /// The edit's result, through the gate, and its solve.
    Edited(Box<SilicoEdited>),
}

/// Silico's edited sketch, in FreeCAD's model too, and its solve.
#[derive(Debug, Clone)]
pub struct SilicoEdited {
    pub edited: Edited,
    pub model: FreecadSketch,
    pub ours: Ours,
}

/// `n` IDs for new members that `sketch` doesn't hold.
fn fresh(sketch: &Sketch, n: usize) -> Vec<ElementId> {
    let held: BTreeSet<&ElementId> = sketch.elements().map(|(id, _)| id).collect();
    (0..)
        .filter_map(|i: u32| ElementId::new(&format!("w{i:07}")))
        .filter(|id| !held.contains(id))
        .take(n)
        .collect()
}

fn element_id(text: &str) -> Result<ElementId, String> {
    ElementId::new(text).ok_or_else(|| format!("{text:?} isn't an element ID"))
}

/// The most new IDs an edit is offered: a split takes at most 4, a trim fewer than this
/// unless a line carries a dozen constraints to copy.
const MOST_IDS: usize = 64;

/// `edit` applied to `sketch` by Silico's `sketch_edit`, or its refusal. A split or trim is
/// given as many fresh IDs as it asks for, as its own tests give them.
pub fn silico_edit(
    sketch: &Sketch,
    edit: &Edit,
    worker: &mut dyn SketchSolver,
) -> Result<Result<Edited, Refusal>, String> {
    let ids = |list: &[String]| {
        list.iter()
            .map(|s| element_id(s))
            .collect::<Result<Vec<_>, _>>()
    };
    let refused = |e: silico_core::Error| Refusal::of(&e);
    Ok(match edit {
        // A removal's first problem, which the rules check; its text gives them all.
        Edit::Remove { members } => sketch_edit::remove(sketch, &ids(members)?).map_err(|r| {
            let text = r
                .errors
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("; ");
            match r.errors.first() {
                Some(first) => Refusal {
                    text,
                    ..Refusal::of(first)
                },
                None => Refusal::from(text.as_str()),
            }
        }),
        Edit::Unjoin { point, curve } => {
            let new = fresh(sketch, 1);
            let Some(new) = new.into_iter().next() else {
                return Err("no fresh ID is left".to_owned());
            };
            sketch_edit::unjoin(sketch, &element_id(point)?, &element_id(curve)?, new)
                .map_err(refused)
        }
        Edit::Merge { points } => sketch_edit::merge(sketch, &ids(points)?).map_err(refused),
        Edit::Split { curve, at } => {
            let curve = element_id(curve)?;
            asking(|n| sketch_edit::split(sketch, &curve, at, &fresh(sketch, n)))
                .map(|s| s.edited)
                .map_err(refused)
        }
        Edit::Trim { curve, pick } => {
            let curve = element_id(curve)?;
            asking(|n| sketch_edit::trim(sketch, &curve, *pick, &fresh(sketch, n)))
                .map(|t| t.edited)
                .map_err(refused)
        }
        Edit::Extend { curve, end, by } => {
            let end = match end {
                ExtendEnd::Start => silico_core::extend::End::Start,
                ExtendEnd::End => silico_core::extend::End::End,
            };
            silico_core::extend::extend(sketch, &element_id(curve)?, end, by.silico()?, worker)
                .map_err(refused)
        }
    })
}

/// `edit` with as many new IDs as it asks for: the count it refuses passed over.
fn asking<T>(
    edit: impl Fn(usize) -> Result<T, silico_core::Error>,
) -> Result<T, silico_core::Error> {
    let mut last = None;
    for n in 0..=MOST_IDS {
        match edit(n) {
            Err(e) if e.parameter() == Some("ids") && e.message().contains(" needs ") => {
                last = Some(e);
            }
            other => return other,
        }
    }
    match last {
        Some(e) => Err(e),
        None => edit(0),
    }
}

/// What a sketch is, in FreeCAD's terms: each curve's points by FreeCAD's position (1 start,
/// 2 end, 3 centre), each point no curve uses as geometry of its own, and every point's
/// coordinates.
#[derive(Debug, Clone, Default)]
struct Shape {
    members: BTreeMap<String, Member>,
    points: BTreeMap<String, [f64; 2]>,
    radii: BTreeMap<String, f64>,
}

#[derive(Debug, Clone)]
struct Member {
    kind: &'static str,
    at: BTreeMap<i32, String>,
    construction: bool,
}

impl Shape {
    fn of(sketch: &Sketch) -> Shape {
        let mut shape = Shape::default();
        let id = |e: &ElementId| e.as_str().to_owned();
        for l in &sketch.lines {
            shape.members.insert(
                id(&l.id),
                Member {
                    kind: "line",
                    at: BTreeMap::from([(1, id(&l.from)), (2, id(&l.to))]),
                    construction: l.construction,
                },
            );
        }
        for c in &sketch.circles {
            shape.members.insert(
                id(&c.id),
                Member {
                    kind: "circle",
                    at: BTreeMap::from([(3, id(&c.center))]),
                    construction: c.construction,
                },
            );
            shape.radii.insert(id(&c.id), c.radius.mm());
        }
        for a in &sketch.arcs {
            shape.members.insert(
                id(&a.id),
                Member {
                    kind: "arc",
                    at: BTreeMap::from([(1, id(&a.start)), (2, id(&a.end)), (3, id(&a.center))]),
                    construction: a.construction,
                },
            );
        }
        let used: BTreeSet<String> = shape
            .members
            .values()
            .flat_map(|m| m.at.values().cloned())
            .collect();
        for p in &sketch.points {
            shape.points.insert(id(&p.id), [p.x.mm(), p.y.mm()]);
            if !used.contains(p.id.as_str()) {
                shape.members.insert(
                    id(&p.id),
                    Member {
                        kind: "point",
                        at: BTreeMap::from([(1, id(&p.id))]),
                        construction: p.construction,
                    },
                );
            }
        }
        // An arc's radius, from its centre to its start, as FreeCAD's model takes it.
        for a in &sketch.arcs {
            if let (Some(c), Some(s)) = (
                shape.points.get(a.center.as_str()),
                shape.points.get(a.start.as_str()),
            ) {
                shape
                    .radii
                    .insert(id(&a.id), libm::hypot(s[0] - c[0], s[1] - c[1]));
            }
        }
        shape
    }

    /// The point at `member`'s position `pos`.
    fn point(&self, member: &str, pos: i32) -> Option<&String> {
        self.members.get(member).and_then(|m| m.at.get(&pos))
    }

    /// The curves (not points) that use `point`.
    fn users(&self, point: &str) -> Vec<&String> {
        self.members
            .iter()
            .filter(|(_, m)| m.kind != "point" && m.at.values().any(|p| p == point))
            .map(|(id, _)| id)
            .collect()
    }
}

/// A FreeCAD sketch to build, the edit to make on it, and what it's made with.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Job {
    pub geometry: Vec<FreecadGeometry>,
    pub construction: Vec<bool>,
    pub constraints: Vec<JobConstraint>,
    pub edit: FreecadEdit,
}

/// A constraint of a [`Job`]: `Sketcher.Constraint(kind, *ints, value)`, named `s_` and its
/// Silico ID (FreeCAD's names follow constraints its edits copy), none for a coincidence.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct JobConstraint {
    pub kind: &'static str,
    pub ints: Vec<i32>,
    pub value: Option<f64>,
    pub driving: bool,
    pub name: Option<String>,
}

/// A FreeCAD edit, by geometry index (from 0) and position.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FreecadEdit {
    /// `delConstraints` of those named, a `Coincident` between each pair of `rejoin`, then
    /// `delGeometries`.
    Delete {
        geometries: Vec<i32>,
        constraints: Vec<String>,
        /// The ends an end-to-end tangency removed held together, alone: Silico's removal of
        /// a `tangent_at` leaves its point shared (#se-in-silico-a-constraint-is-removed), where
        /// FreeCAD's endpoint `Tangent`, which joins the ends in place of a `Coincident`, leaves
        /// them apart when deleted.
        rejoin: Vec<[i32; 4]>,
    },
    /// The vertex Delete: `delConstraintOnPoint(geometry, position)`.
    Unjoin { geometry: i32, position: i32 },
    /// The Gui's Delete on a curve's end (#se-freecad-s-gui-delete-on-a to
    /// #se-on-any-curve-s-end-it), `delConstraintOnPoint(geometry, position)` as it is, none of the
    /// note's forms for an unjoin applied.
    VertexDelete { geometry: i32, position: i32 },
    /// A `Coincident` between each pair.
    Merge {
        coincidences: Vec<[i32; 4]>,
        /// For points merged from apart: each geometry with the merged points where Silico
        /// places them, at the first's place (#se-the-first-point-the-request-names), which the
        /// harness also builds, merges, and solves, to see FreeCAD's solve from Silico's start.
        placed: Option<Vec<FreecadGeometry>>,
        /// For points merged from apart, where Silico makes the merge: each geometry where
        /// its solve left it, which the harness also builds, merges, and solves, to see
        /// whether FreeCAD's solve takes Silico's answer as one ([`FreecadEdited::answered`]).
        answer: Option<Vec<FreecadGeometry>>,
    },
    /// `split(geometry, at)`, a circle's at each of two positions.
    Split { geometry: i32, at: Vec<[f64; 2]> },
    /// `trim(geometry, pick)`.
    Trim { geometry: i32, pick: [f64; 2] },
    /// `extend(geometry, increment, position)`: a line's end moved through `moveGeometry`'s
    /// drag, an arc's range written (`setRange`), each then solved (§7). A line's moving
    /// end is then written at `target` in each of its `places`, as decision (3) writes
    /// Silico's (#se-extend-built), before the solve.
    Extend {
        geometry: i32,
        increment: f64,
        position: i32,
        target: Option<[f64; 2]>,
        places: Vec<[i32; 2]>,
        /// Set only as a sweep's nudged runs ([`nudge`]) ask it: each geometry where Silico's
        /// solve left it, as a merge's `answer` is.
        answer: Option<Vec<FreecadGeometry>>,
    },
}

/// What FreeCAD is asked for a case: a job, or nothing, since FreeCAD refuses it before any
/// call (its counterpart is a Gui command's refusal, or there is none), as the note says.
#[derive(Debug, Clone, PartialEq)]
pub enum Plan {
    Run { job: Job, modulo: Vec<String> },
    Refuses(String),
}

/// How far inside an arc's sweep, in radians, FreeCAD is given a pick that was outside it.
const INSIDE: f64 = 1e-6;

/// For an arc `curve` picked at `pick` outside its sweep: the point Silico takes it at, its
/// end nearer in angle, moved [`INSIDE`] into the sweep; none for a pick inside, or another
/// curve.
fn inside_sweep(sketch: &Sketch, curve: &str, pick: [f64; 2]) -> Option<[f64; 2]> {
    let arc = sketch.arcs.iter().find(|a| a.id.as_str() == curve)?;
    let shape = Shape::of(sketch);
    let at = |id: &ElementId| shape.points.get(id.as_str()).copied();
    let center = at(&arc.center)?;
    let [r, from, to] = arc_from_points(center, at(&arc.start)?, at(&arc.end)?)?;
    let mut angle = libm::atan2(pick[1] - center[1], pick[0] - center[0]);
    while angle < from {
        angle += TAU;
    }
    if angle <= to || pick == center {
        return None;
    }
    // As Silico's trim places it: the end nearer in angle.
    let placed = if from + TAU - angle < angle - to {
        from + INSIDE
    } else {
        to - INSIDE
    };
    Some([
        center[0] + r * libm::cos(placed),
        center[1] + r * libm::sin(placed),
    ])
}

/// The name a FreeCAD constraint carries for Silico's constraint `id`.
fn fc_name(id: &str) -> String {
    format!("s_{id}")
}

/// The positions in a translated constraint's `ints` that are points (a geometry and a
/// position), by its Silico form: those a shared point's constraint may sit on any curve's
/// end for (a `midpoint`'s line ends and a tangency's ends are the curve's own).
fn point_slots(form: &Form, len: usize) -> Vec<usize> {
    match form {
        Form::HorizontalPoints { .. }
        | Form::VerticalPoints { .. }
        | Form::Distance { .. }
        | Form::DistanceX { .. }
        | Form::DistanceY { .. } => vec![0, 2],
        Form::PointLineDistance { .. } | Form::On { .. } => vec![0],
        Form::Symmetric { .. } if len == 6 => vec![0, 2, 4],
        Form::Symmetric { .. } => vec![0, 2],
        Form::Midpoint { .. } => vec![4],
        _ => Vec::new(),
    }
}

/// FreeCAD's job for `edit` of `sketch`, whose FreeCAD model is `model`, or FreeCAD's
/// refusal.
pub fn plan(sketch: &Sketch, model: &FreecadSketch, edit: &Edit) -> Plan {
    let shape = Shape::of(sketch);
    let index = |id: &str| model.elements.iter().position(|e| e == id);
    let as_i32 = |i: usize| i32::try_from(i).unwrap_or(i32::MAX);
    let mut modulo = Vec::new();
    // The curves the edit takes a point from: a shared point's constraints sit, in FreeCAD's
    // model, on the end of a curve that keeps it, as Silico's stay with the point
    // (#se-shared-points-do-all-of-this, #se-constraints-on-the-original-end-points,
    // #se-trimming-away-a-shared-end-gives, #se-the-other-curves-keep-the-point to
    // #se-the-detached-curve-gets-the-new); FreeCAD's own rules then have nothing to move.
    let (away, line): (BTreeSet<&str>, &str) = match edit {
        Edit::Remove { members } => (
            members.iter().map(String::as_str).collect(),
            "se-shared-points-do-all-of-this",
        ),
        Edit::Unjoin { curve, .. } => (
            BTreeSet::from([curve.as_str()]),
            "se-the-other-curves-keep-the-point",
        ),
        Edit::Trim { curve, .. } => (
            BTreeSet::from([curve.as_str()]),
            "se-trimming-away-a-shared-end-gives",
        ),
        Edit::Split { curve, .. } => (
            BTreeSet::from([curve.as_str()]),
            "se-constraints-on-the-original-end-points",
        ),
        Edit::Merge { .. } | Edit::Extend { .. } => (BTreeSet::new(), ""),
    };
    let rehub = matches!(edit, Edit::Trim { .. });
    let (constraints, moved) = job_constraints(sketch, model, &away, rehub);
    if moved {
        modulo.push(line.to_owned());
    }
    let edit = match edit {
        Edit::Remove { members } => {
            let mut geometries = Vec::new();
            let mut named = Vec::new();
            let removed: BTreeSet<&str> = members.iter().map(String::as_str).collect();
            for member in members {
                if sketch.constraints.iter().any(|c| c.id.as_str() == member) {
                    named.push(fc_name(member));
                } else if let Some(i) = index(member) {
                    geometries.push(as_i32(i));
                } else if shape.points.contains_key(member) {
                    let keeping: Vec<&String> = shape
                        .users(member)
                        .into_iter()
                        .filter(|c| !removed.contains(c.as_str()))
                        .collect();
                    if !keeping.is_empty() {
                        // FreeCAD has no edit that deletes a point curves end at
                        // (#se-freecad-has-no-delete-a-point): its Delete on that vertex, one
                        // curve's end, unjoins it (#se-freecad-s-gui-delete-on-a to
                        // #se-on-any-curve-s-end-it).
                        return match model.places.get(member).and_then(|ps| ps.first()) {
                            Some(&(geometry, position)) => Plan::Run {
                                job: Job {
                                    geometry: model.geometry.clone(),
                                    construction: model
                                        .elements
                                        .iter()
                                        .map(|e| {
                                            shape.members.get(e).is_some_and(|m| m.construction)
                                        })
                                        .collect(),
                                    constraints,
                                    edit: FreecadEdit::VertexDelete { geometry, position },
                                },
                                modulo,
                            },
                            None => Plan::Refuses(format!("FreeCAD has no point {member}")),
                        };
                    }
                } else {
                    return Plan::Refuses(format!("FreeCAD has no member {member}"));
                }
            }
            geometries.sort_unstable();
            geometries.dedup();
            // Coincidences listed first, so 1.1.3's delete doesn't depend on their order
            // (#se-the-result-depends-on-the-order): Silico's constraints have none.
            modulo.push("se-the-result-depends-on-the-order".to_owned());
            // An end-to-end tangency removed whose ends nothing else joins, neither curve
            // removed: Silico's point stays shared (#se-in-silico-a-constraint-is-removed), so
            // FreeCAD's ends are joined again.
            let ends = |c: &JobConstraint| match (c.kind, &c.ints[..]) {
                ("Coincident" | "Tangent" | "Perpendicular", &[ga, pa, gb, pb])
                    if pa != 0 && pb != 0 =>
                {
                    Some(((ga, pa), (gb, pb)))
                }
                _ => None,
            };
            let gone = |c: &JobConstraint| c.name.as_ref().is_some_and(|n| named.contains(n));
            let kept =
                Joins::of_constraints(constraints.iter().filter(|c| !gone(c)).filter_map(ends));
            let rejoin: Vec<[i32; 4]> = constraints
                .iter()
                .filter(|c| gone(c))
                .filter_map(ends)
                .filter(|&((ga, _), (gb, _))| {
                    !geometries.contains(&ga) && !geometries.contains(&gb)
                })
                .filter(|&(a, b)| !kept.joined(a, b))
                .map(|((ga, pa), (gb, pb))| [ga, pa, gb, pb])
                .collect();
            if !rejoin.is_empty() {
                modulo.push("se-in-silico-a-constraint-is-removed".to_owned());
            }
            FreecadEdit::Delete {
                geometries,
                constraints: named,
                rejoin,
            }
        }
        Edit::Unjoin { point, curve } => {
            let place = index(curve).and_then(|g| {
                model
                    .places
                    .get(point)
                    .and_then(|places| places.iter().find(|(pg, _)| *pg == as_i32(g)).copied())
            });
            match place {
                Some((geometry, position)) => FreecadEdit::Unjoin { geometry, position },
                None => {
                    return Plan::Refuses(format!(
                        "curve {curve} doesn't end at or centre on point {point}: there's no vertex to delete"
                    ));
                }
            }
        }
        Edit::Merge { points } => {
            // A point named twice is given to FreeCAD as named: a coincidence of a place with
            // itself, which its Coincident command refuses as already coincident
            // (#se-points-already-coincident-even-through-other).
            let first = |p: &String| model.places.get(p).and_then(|ps| ps.first().copied());
            let Some((kept, others)) = points.split_first() else {
                return Plan::Refuses("a merge of no points".to_owned());
            };
            let Some((kg, kp)) = first(kept) else {
                return Plan::Refuses(format!("FreeCAD has no point {kept}"));
            };
            let mut coincidences = Vec::new();
            for other in others {
                let Some((og, op)) = first(other) else {
                    return Plan::Refuses(format!("FreeCAD has no point {other}"));
                };
                coincidences.push([kg, kp, og, op]);
            }
            FreecadEdit::Merge {
                coincidences,
                placed: placed_geometry(model, &shape, points),
                answer: None,
            }
        }
        Edit::Split { curve, at } => match index(curve) {
            Some(g) => FreecadEdit::Split {
                geometry: as_i32(g),
                at: at.clone(),
            },
            None => return Plan::Refuses(format!("FreeCAD has no geometry {curve}")),
        },
        Edit::Extend { curve, end, by } => match index(curve) {
            Some(g) => {
                // A line's moving end, written at the target after FreeCAD's drag as
                // decision (3) writes Silico's (#se-extend-built), so both solves start alike: at
                // each of FreeCAD's places that are Silico's point.
                let written = written_end(edit, &shape);
                let places = written
                    .as_ref()
                    .map(|(point, _)| {
                        model
                            .elements
                            .iter()
                            .enumerate()
                            .flat_map(|(i, e)| {
                                shape
                                    .members
                                    .get(e)
                                    .into_iter()
                                    .flat_map(|m| m.at.iter())
                                    .filter(|(_, q)| *q == point)
                                    .map(move |(pos, _)| [as_i32(i), *pos])
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                FreecadEdit::Extend {
                    geometry: as_i32(g),
                    increment: by.freecad(),
                    position: match end {
                        ExtendEnd::Start => 1,
                        ExtendEnd::End => 2,
                    },
                    target: written.map(|(_, at)| at),
                    places,
                    answer: None,
                }
            }
            None => return Plan::Refuses(format!("FreeCAD has no geometry {curve}")),
        },
        Edit::Trim { curve, pick } => match index(curve) {
            Some(g) => FreecadEdit::Trim {
                geometry: as_i32(g),
                pick: match inside_sweep(sketch, curve, *pick) {
                    // An arc's pick outside its sweep: Silico places it at the end nearer in
                    // angle, as its projection is, where 1.1.3 removes a middle piece
                    // (#se-an-arc-s-pick-outside-its); FreeCAD is given it there, a hair inside the
                    // sweep.
                    Some(inside) => {
                        modulo.push("se-an-arc-s-pick-outside-its".to_owned());
                        inside
                    }
                    None => *pick,
                },
            },
            None => return Plan::Refuses(format!("FreeCAD has no geometry {curve}")),
        },
    };
    let construction = model
        .elements
        .iter()
        .map(|e| shape.members.get(e).is_some_and(|m| m.construction))
        .collect();
    Plan::Run {
        job: Job {
            geometry: model.geometry.clone(),
            construction,
            constraints,
            edit,
        },
        modulo,
    }
}

/// `model`'s constraints for a job: its coincidences first (FreeCAD's delete then takes the
/// replacement and the transfer target from the same coincidence,
/// #se-the-result-depends-on-the-order), then Silico's, named, each point that sits on the end of a
/// curve in `away` moved to the end of another curve that uses the point, where one does; and, if
/// `rehub` (a trim, which has no repair for it, #se-trimming-away-an-end-that-a), the coincidences
/// of a point whose hub (the end every other is joined to) is such an end joined to another end
/// instead, so a trim that takes the hub's end away doesn't part the curves that keep the point
/// (#se-trimming-away-a-shared-end-gives). And whether any moved.
fn job_constraints(
    sketch: &Sketch,
    model: &FreecadSketch,
    away: &BTreeSet<&str>,
    rehub: bool,
) -> (Vec<JobConstraint>, bool) {
    let forms: BTreeMap<&str, &Form> = sketch
        .constraints
        .iter()
        .map(|c| (c.id.as_str(), &c.form))
        .collect();
    let element = |g: i32| {
        usize::try_from(g)
            .ok()
            .and_then(|g| model.elements.get(g))
            .map(String::as_str)
    };
    let mut moved = false;
    let mut silicos = Vec::new();
    let mut coincidences = Vec::new();
    for c in &model.constraints {
        let mut ints = c.ints.clone();
        if let Some(id) = &c.id
            && let Some(form) = forms.get(id.as_str())
        {
            for slot in point_slots(form, ints.len()) {
                let (Some(&g), Some(&pos)) = (ints.get(slot), ints.get(slot + 1)) else {
                    continue;
                };
                if !element(g).is_some_and(|e| away.contains(e)) {
                    continue;
                }
                let elsewhere = model
                    .places
                    .values()
                    .find(|places| places.contains(&(g, pos)))
                    .and_then(|places| {
                        places
                            .iter()
                            .find(|(pg, _)| !element(*pg).is_some_and(|e| away.contains(e)))
                    });
                if let Some(&(ng, npos)) = elsewhere {
                    ints[slot] = ng;
                    ints[slot + 1] = npos;
                    moved = true;
                }
            }
        }
        if rehub
            && c.id.is_none()
            && let [g0, p0, g, p] = ints[..]
            && element(g0).is_some_and(|e| away.contains(e))
            && let Some(hub) = model
                .places
                .values()
                .find(|places| places.first() == Some(&(g0, p0)))
                .and_then(|places| {
                    places
                        .iter()
                        .find(|(pg, _)| !element(*pg).is_some_and(|e| away.contains(e)))
                })
        {
            ints = if (g, p) == *hub {
                vec![hub.0, hub.1, g0, p0]
            } else {
                vec![hub.0, hub.1, g, p]
            };
            moved = true;
        }
        let made = JobConstraint {
            kind: c.kind,
            ints,
            value: c.value,
            driving: c.driving,
            name: c.id.as_deref().map(fc_name),
        };
        if c.id.is_some() {
            silicos.push(made);
        } else {
            coincidences.push(made);
        }
    }
    coincidences.extend(silicos);
    (coincidences, moved)
}

/// FreeCAD's sketch after an edit, as `oracle.py` reports it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FreecadEdited {
    /// The solve of the sketch as built, before the edit.
    pub before: Diagnosis,
    /// Each geometry's ID before the edit, by index.
    pub ids_before: Vec<i64>,
    /// The geometry after the edit (and the note's forms), before the last solve.
    pub edited: Vec<FcGeometry>,
    /// The geometry after the last solve.
    pub geometry: Vec<FcGeometry>,
    pub constraints: Vec<FcConstraint>,
    /// The last solve.
    pub after: Diagnosis,
    /// The note's anchors whose forms were applied to FreeCAD's result.
    pub applied: Vec<String>,
    /// For points merged from apart, the solve of the sketch with them placed at the first
    /// one's place, as Silico places them, then merged: FreeCAD's solve from Silico's start.
    #[serde(default)]
    pub placed: Option<PlacedSolve>,
    /// For points merged from apart that Silico merges, the solve of the sketch drawn at
    /// Silico's answer, then merged, and for a nudged extend, of the sketch drawn there:
    /// whether FreeCAD's own solve takes that answer as one ([`answer_taken`]).
    #[serde(default)]
    pub answered: Option<PlacedSolve>,
    /// For an extend, where FreeCAD's own edit left the curve's moving end, before the harness
    /// writes it at the target: a line's drag frame ([`SETTLES_OTHERWISE`]'s condition).
    #[serde(default)]
    pub dragged_end: Option<[f64; 2]>,
    /// Where the last solve named one constraint redundant, each other constraint that's a
    /// redundancy beside it, by index from 1: without it, FreeCAD's sketch names that one
    /// again, alone, at the same degrees of freedom, and without both it solves clean there
    /// (#se-which-of-a-redundant-set).
    #[serde(default)]
    pub also_redundant: Vec<usize>,
}

/// FreeCAD's merge of the sketch placed as Silico places it, solved: its solve, and the
/// geometry it leaves, in the model's order (FreeCAD's geometry IDs are that sketch's own).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacedSolve {
    pub solve: Diagnosis,
    pub geometry: Vec<FcGeometry>,
}

/// A solve's result: `solve()`'s code, the degrees of freedom, and constraint indices from 1.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Diagnosis {
    pub code: i32,
    pub dof: i32,
    pub conflicting: Vec<usize>,
    pub redundant: Vec<usize>,
    pub partially_redundant: Vec<usize>,
    pub malformed: Vec<usize>,
}

/// A piece of FreeCAD geometry: its ID, kind, points by position, and radius.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FcGeometry {
    pub id: i64,
    pub kind: String,
    pub points: BTreeMap<String, [f64; 2]>,
    pub radius: Option<f64>,
    pub construction: bool,
}

/// A FreeCAD constraint: its kind, references (a geometry and a position, 0 for a whole
/// curve), value, and name.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FcConstraint {
    pub kind: String,
    pub refs: Vec<[i32; 2]>,
    pub value: f64,
    pub driving: bool,
    pub name: String,
}

/// What FreeCAD made of a case.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theirs {
    Edited(Box<FreecadEdited>),
    /// Its edit (FreeCAD's own call) raised, as it says.
    Failed(String),
    /// It crashed or hung: its own outcome, never its refusal.
    Lost(String),
    /// The harness's own code around FreeCAD's edit raised: a bug of the oracle's, never
    /// FreeCAD's refusal.
    Harness(String),
}

/// How a case came out: what differs (empty when the two agree modulo the note), what the
/// note excuses, and the note's anchors it was compared modulo.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Verdict {
    pub case: String,
    pub how: Vec<String>,
    pub excused: Vec<String>,
    pub modulo: Vec<String>,
    /// Both sides refused it.
    pub refused: bool,
    /// FreeCAD crashed where the note says it does (splitting a point, #se-split-index-refusals),
    /// and Silico refused it by the note's rule: a crash is FreeCAD's own outcome, never its
    /// refusal.
    pub crashed: bool,
    /// The note's rule Silico's refusal is, if it refused by one.
    pub rule: Option<Rule>,
    /// Silico made the edit: its result through the gate, and its solve succeeding.
    pub made: bool,
    /// FreeCAD's merge failed (-1) and was rolled back, its sketch as the case drew it
    /// ([`rolled_back()`]): the one outcome of FreeCAD's that a [`Shows::VariesMade`] case
    /// leaves uncompared.
    pub rolled_back: bool,
    /// The case itself has a problem, or the harness: its sketch not drawn as it solves or
    /// not solving, FreeCAD's model of it malformed or conflicting before the edit, or the
    /// harness's own code around FreeCAD's edit failing.
    pub problem: bool,
    /// How many of [`Verdict::how`]'s last differences compare where the two solves put
    /// things, which only two solves that both succeeded give (`rerun` compares them against
    /// the runs of FreeCAD whose solve succeeded).
    pub solved: usize,
    /// In an edit whose places the comparison takes only where neither solve moved them
    /// (points merged from apart, a shared arc end, an unreproducible drag), each point
    /// Silico's solve didn't move, and whether FreeCAD's places of it are Silico's, within the
    /// comparison's tolerance, whether or not FreeCAD's solve moved it.
    pub unmoved: BTreeMap<String, bool>,
    /// Of [`Verdict::how`], the differences of such a point, a place FreeCAD's solve didn't
    /// move either but put elsewhere than Silico's, each with the point (a line names its
    /// point and both places, so it's one point's alone).
    pub unmoved_lines: BTreeMap<String, String>,
}

impl std::fmt::Display for Verdict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.case, self.how.join("; "))?;
        if !self.modulo.is_empty() {
            write!(f, " (compared modulo {NOTE}{})", cited(&self.modulo))?;
        }
        Ok(())
    }
}

/// A case of `tests/oracle/sketch-edits` whose difference from FreeCAD the port note doesn't
/// explain, kept for a decision (a fix to the edit, or a line in the note): shown as known,
/// not as agreement, by its whole report, so any other difference in the case still shows;
/// and one that no longer shows is a problem, so the list can't go stale. Or a case FreeCAD
/// answers otherwise run to run, which it's no oracle for.
#[derive(Debug, Clone, PartialEq)]
pub struct Known {
    pub case: &'static str,
    pub shows: Shows,
    pub why: &'static str,
}

/// What a [`Known`] case shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Shows {
    /// This report ([`Verdict::how`], joined by "; "), exactly.
    Difference(&'static str),
    /// Whatever it shows, where Silico's side is still a refusal by this rule (its kind;
    /// what it names isn't compared) and the case itself has no problem: FreeCAD 1.1.3
    /// doesn't answer the case the same every run, so its answer is no oracle, and the case
    /// is shown as known, its report with it, never as an agreement or a difference. Silico's
    /// side otherwise is compared, and the known case a problem.
    Varies(Rule),
    /// A merge Silico makes ([`Verdict::made`]), the case itself without a problem, where
    /// FreeCAD 1.1.3's solve from the points apart fails in some runs and not others: where
    /// it failed and its merge was rolled back ([`Verdict::rolled_back`]), the case is shown
    /// as known, its report with it, never as a difference; where FreeCAD made the merge too,
    /// or crashed, hung, or raised, the two are compared as in any case. Silico not making the
    /// edit, or a problem of the case's, is compared, and the known case a problem.
    VariesMade,
}

/// The case file's differences the note doesn't explain, each reported with its judgment;
/// and the sweep's, by the name a seed gives them, where one is pending a decision.
pub const KNOWN: &[Known] = &[
    // `sketch-edit-sweep --seed 43 --count 500`'s case 229.
    Known {
        case: "edit_43_229",
        shows: Shows::Varies(Rule::MergeSolveFails),
        why: "FreeCAD 1.1.3 isn't the same run to run here, and its success isn't one: points merged from apart, p0000003 kept, its place 33 mm from where p0000001's distance_x and distance_y hold it. FreeCAD's merge solve reports success (0, 10 of 10 runs) with its geometry different in each run, and in one read here its merged places still 33 mm apart. Silico's merge solve starts from the kept point's place (#se-the-first-point-the-request-names) and fails (solve_failed, every solver converging short of the constraints), a refusal the note gives (#se-so-does-any-refusal-of-the, #se-a-solve-that-fails-or-conflicts): named the other way round, the held point first, the merge solves, 21 degrees of freedom",
    },
    // `sketch-edit-sweep --seed 45 --count 500`'s case 93.
    Known {
        case: "edit_45_93",
        shows: Shows::Varies(Rule::MergeGatedTangentOn(String::new())),
        why: "FreeCAD 1.1.3 isn't the same run to run here: a merge after which a tangent_on would put n0000005's end on c0000019, which the edge tangent k0000020 already makes it tangent to, a sketch the gate refuses (#290) and Silico refuses as the merge's (#se-the-merged-sketch-is-gated). FreeCAD makes the merge, its solve succeeding (0) in 8 of 10 runs, at a different place nearly every run, and failing (-1) in 2. The note gives it at #se-the-merged-sketch-is-gated",
    },
    // `sketch-extend-sweep --seed 43 --count 500`'s case 212.
    Known {
        case: "extend_43_212",
        shows: Shows::Varies(Rule::ExtendSolveFails),
        why: "FreeCAD 1.1.3 isn't the same run to run here (#se-a-line-s-end-goes-through): the arc a0000020's start p0000015, which the line n0000016 shares and holds tangent (tangent_at) and parallel to the horizontal n0000005, turned 130.869 degrees on. FreeCAD's setRange moves only the arc's start, and its solve succeeds (0, 10 of 10 runs) at a different place each run (at least six in 10). Silico's write moves the shared point and the line's end with it (#se-a-line-s-end-goes-through), and its solve fails from there, which refuses the extend (#se-an-arc-swept-a-whole-turn): turn it less, or unjoin the end first",
    },
    // `sketch-extend-sweep --seed 45 --count 500`'s case 455.
    Known {
        case: "extend_45_455",
        shows: Shows::Varies(Rule::ExtendGated),
        why: "FreeCAD 1.1.3 isn't the same run to run here: an extend whose result collapses a circle to a radius of 4.9e-11 mm, which the gate refuses and Silico refuses as the edit's (#se-each-result-is-checked-by-the). FreeCAD's drag fails and its extend raises \"Not able to extend geometry\" in 7 of 10 runs, and makes the edit in 3, each at a different place",
    },
    // `sketch-edit-sweep --seed 32 --count 500`'s case 154.
    Known {
        case: "edit_32_154",
        shows: Shows::Varies(Rule::MergeSolveUnbuildable),
        why: "FreeCAD 1.1.3 isn't the same run to run here (#se-so-does-any-refusal-of-the): points merged from apart, whose solve shortens a line to nothing, which Silico refuses (#se-a-line-the-solve-shortens-to); FreeCAD's solve mostly succeeds, its line 5e-13 mm long, and now and then (about 4 of 36 runs) fails (-1), which its Coincident command rolls back; alone in a script, it failed 3 of 20 runs and its 17 solves landed in three different places. Either outcome is the note's, but an answer that varies is no oracle",
    },
    // `sketch-edit-sweep --seed 78 --count 500`'s case 52.
    Known {
        case: "edit_78_52",
        shows: Shows::VariesMade,
        why: "FreeCAD 1.1.3 isn't the same run to run here: points merged from apart, the arc a0000016's end p0000015 onto the circle c0000026's centre p0000025, 31 mm away. Silico places the end at the kept point's place (#se-the-first-point-the-request-names), 27.75 mm from the arc's centre where its radius is 3.475, and its solve from there is clean (the arc's radius 22.05, every constraint held), so it makes the merge; FreeCAD's arc can't hold an end off its circle, so no placed solve compares FreeCAD's from that start, and FreeCAD's own, from the points apart, fails (-1) in 1 of 2 whole sweeps and 1 of 6 runs alone, which its Coincident command rolls back (#se-any-result-whose-solve-is-worse), and is clean in the rest, agreeing: the reverse the note gives (#se-the-reverse-comes-too-points-merged), but an answer that varies is no oracle; where FreeCAD makes the merge, the two are compared",
    },
    // `sketch-edit-sweep --seed 105 --count 500`'s case 102.
    Known {
        case: "edit_105_102",
        shows: Shows::VariesMade,
        why: "FreeCAD 1.1.3 isn't the same run to run here: points merged from apart, which Silico places at the kept point's place (#se-the-first-point-the-request-names) and its solve from there is clean, so it makes the merge; FreeCAD's solve, from the points apart, makes it too in 13 of 13 runs alone, and fails (-1) in 3 of 3 whole sweeps (its allocator's order, docs/ports/sketcher.md:51), which its Coincident command rolls back (#se-any-result-whose-solve-is-worse), but an answer that varies is no oracle; where FreeCAD makes the merge, the two are compared",
    },
    // `sketch-extend-sweep --seed 140 --count 500`'s case 255.
    Known {
        case: "extend_140_255",
        shows: Shows::Varies(Rule::ExtendFrame),
        why: "FreeCAD 1.1.3 isn't the same run to run here: the line n0000005's end p0000001 moved by -7.813 mm, whose drag's solve fails, which Silico refuses (#se-a-frame-that-isn-t-a); FreeCAD's drag fails as well, and its extend raises \"Not able to extend geometry\" (#se-extend-unchecked), in 13 of 13 runs alone and 2 of 3 whole sweeps, and makes the edit (solve 0, 20 degrees of freedom) in the other, but an answer that varies is no oracle",
    },
];

/// Whether `v`'s Silico side is a refusal by a rule of `want`'s kind, whatever it names (a
/// constraint's ID, which a constant can't hold), the case itself without a problem.
fn same_kind(v: &Verdict, want: &Rule) -> bool {
    !v.problem
        && v.rule
            .as_ref()
            .is_some_and(|r| std::mem::discriminant(r) == std::mem::discriminant(want))
}

/// Whether a [`Shows::Varies`] or [`Shows::VariesMade`] case's Silico side, in `v`, is still
/// the one its entry holds it to, so the entry isn't stale, whatever FreeCAD answered.
fn still_varies(shows: &Shows, v: &Verdict) -> bool {
    match shows {
        Shows::Difference(_) => false,
        Shows::Varies(rule) => same_kind(v, rule),
        Shows::VariesMade => !v.problem && v.made,
    }
}

/// Whether `v` is shown as a varying case's known outcome, not compared: a [`Shows::Varies`]
/// case whatever FreeCAD answered, a [`Shows::VariesMade`] one only where FreeCAD's merge
/// was rolled back.
fn shown_as_varying(shows: &Shows, v: &Verdict) -> bool {
    still_varies(shows, v) && (!matches!(shows, Shows::VariesMade) || v.rolled_back)
}

/// Whether [`without_known`] shows `v` as one of `known`, so that it's neither an agreement nor
/// a difference, even where FreeCAD's answer this run is Silico's.
pub fn is_known(v: &Verdict, known: &[Known]) -> bool {
    known.iter().any(|k| {
        k.case == v.case
            && match &k.shows {
                Shows::Difference(difference) => *difference == v.how.join("; "),
                varies => shown_as_varying(varies, v),
            }
    })
}

/// `verdicts` less the [`KNOWN`] differences that showed: the cases that differ, a line for
/// each known one that showed, and a problem for each known one of these cases that didn't.
pub fn without_known(
    verdicts: Vec<Verdict>,
    known: &[Known],
) -> (Vec<Verdict>, Vec<String>, Vec<String>) {
    let (mut differ, mut shown, mut missing) = (Vec::new(), Vec::new(), Vec::new());
    for k in known {
        let Some(v) = verdicts.iter().find(|v| v.case == k.case) else {
            continue;
        };
        let difference = match &k.shows {
            Shows::Difference(difference) => *difference,
            shows if still_varies(shows, v) => continue,
            Shows::Varies(rule) => {
                missing.push(format!(
                    "{}: FreeCAD varies run to run here, but Silico's side is no longer the note's rule {rule:?} ({}); it now reads: {}",
                    k.case,
                    k.why,
                    if v.how.is_empty() {
                        "no difference".to_owned()
                    } else {
                        v.how.join("; ")
                    }
                ));
                continue;
            }
            Shows::VariesMade => {
                missing.push(format!(
                    "{}: FreeCAD varies run to run here, but Silico no longer makes the edit ({}); it now reads: {}",
                    k.case,
                    k.why,
                    if v.how.is_empty() {
                        "no difference".to_owned()
                    } else {
                        v.how.join("; ")
                    }
                ));
                continue;
            }
        };
        if v.how.join("; ") != difference {
            missing.push(format!(
                "{}: its known difference didn't show as it's written ({}); it now reads: {}",
                k.case,
                k.why,
                if v.how.is_empty() {
                    "no difference".to_owned()
                } else {
                    v.how.join("; ")
                }
            ));
        }
    }
    for v in verdicts {
        match known.iter().find(|k| k.case == v.case) {
            Some(k) if shown_as_varying(&k.shows, &v) => {
                let report = if v.how.is_empty() {
                    "agreed this run".to_owned()
                } else {
                    v.how.join("; ")
                };
                shown.push(format!(
                    "known: {}: FreeCAD's answer varies run to run, so it isn't compared ({report}) -- {}",
                    v.case, k.why
                ));
            }
            Some(k) if matches!(k.shows, Shows::Difference(d) if d == v.how.join("; ")) => {
                shown.push(format!("known: {v} -- {}", k.why));
            }
            _ if v.how.is_empty() => {}
            _ => differ.push(v),
        }
    }
    (differ, shown, missing)
}

/// A case prepared: Silico's side done, FreeCAD's planned.
#[derive(Debug, Clone)]
pub struct Prepared {
    pub name: String,
    pub sketch: Sketch,
    pub edit: Edit,
    pub model: FreecadSketch,
    pub silico: SilicoSide,
    pub plan: Plan,
    /// What's wrong with the case itself (a sketch not drawn as it solves).
    pub problems: Vec<String>,
}

/// How far a solve may move a case's points before its sketch is taken as not drawn as it
/// solves, which would make the two sides edit different drawings.
pub const DRAWN_TOLERANCE: f64 = 1e-9;

/// Silico's side of `case`, through `worker`, and FreeCAD's plan.
pub fn prepare(case: &EditCase, worker: &mut dyn SketchSolver) -> Result<Prepared, String> {
    let at = |e: String| format!("{}: {e}", case.name);
    let sketch = case.sketch()?.clone();
    let translation = Translation::new(&sketch).map_err(|e| at(e.to_string()))?;
    let model = sketch::freecad_sketch(&sketch, &translation).map_err(at)?;
    let mut problems = Vec::new();
    let solved = |s: &Sketch, worker: &mut dyn SketchSolver| {
        sketch::silico_solve(
            &SketchCase {
                name: case.name.clone(),
                note: String::new(),
                sketch: s.clone(),
            },
            worker,
        )
    };
    match solved(&sketch, worker) {
        Ok(Ours {
            outcome: Ok(solution),
            ..
        }) => {
            let shape = Shape::of(&sketch);
            for (id, [x, y]) in &solution.points {
                if let Some(p) = shape.points.get(id.as_str())
                    && ((p[0] - x.mm()).abs() > DRAWN_TOLERANCE
                        || (p[1] - y.mm()).abs() > DRAWN_TOLERANCE)
                {
                    problems.push(format!(
                        "the case's sketch isn't drawn as it solves: point {id} at {p:?} solves to [{}, {}]",
                        x.mm(),
                        y.mm()
                    ));
                }
            }
        }
        Ok(Ours {
            outcome: Err(e), ..
        }) => {
            problems.push(format!("the case's sketch doesn't solve: {e}"));
        }
        Err(e) => problems.push(format!("the case's sketch can't be solved: {e}")),
    }
    let silico = match silico_edit(&sketch, &case.edit, worker).map_err(at)? {
        Err(refusal) => SilicoSide::Refused(refusal),
        Ok(edited) => silico_side(&case.document, case.feature, edited, worker).map_err(at)?,
    };
    let silico = merge_judged(&sketch, &case.edit, silico, worker).map_err(at)?;
    let mut plan = plan(&sketch, &model, &case.edit);
    // FreeCAD's end is written at the target only to compare the edit both made: where
    // Silico refuses, the note's excusals read FreeCAD's sketch as its extend left it.
    if !matches!(silico, SilicoSide::Edited(_))
        && let Plan::Run { job, .. } = &mut plan
        && let FreecadEdit::Extend { target, places, .. } = &mut job.edit
    {
        *target = None;
        places.clear();
    }
    if let SilicoSide::Edited(s) = &silico
        && let Ok(solution) = &s.ours.outcome
        && let Edit::Merge { points } = &case.edit
        && let Plan::Run { job, .. } = &mut plan
        && let FreecadEdit::Merge { answer, .. } = &mut job.edit
    {
        *answer = answer_geometry(&model, &Shape::of(&sketch), points, solution);
    }
    Ok(Prepared {
        name: case.name.clone(),
        sketch,
        edit: case.edit.clone(),
        model,
        silico,
        plan,
        problems,
    })
}

/// A job as `oracle.py` reads a case.
#[derive(Serialize)]
struct Sent<'a> {
    sketch_edit: &'a Job,
    /// Seeds how the case is nudged ([`nudge`]): none for the case as it is.
    nudge: Option<u32>,
}

/// Runs `cases` through Silico (`silico-sketch-worker` beside the running executable) and
/// FreeCAD, and gives each case's verdict, in order.
pub fn run(cases: &[EditCase]) -> Result<Vec<Verdict>, String> {
    let (prepared, theirs) = both_sides(cases)?;
    Ok(prepared
        .iter()
        .zip(&theirs)
        .map(|(p, fc)| verdict(p, fc.as_ref()))
        .collect())
}

/// `cases` prepared through Silico (`silico-sketch-worker` beside the running executable),
/// and FreeCAD's outcome of each, in one run of FreeCAD.
fn both_sides(cases: &[EditCase]) -> Result<(Vec<Prepared>, Vec<Option<Theirs>>), String> {
    if cases.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    // Silico's worker first: a missing one is found before FreeCAD's run, not after.
    let mut worker = silico_core::sketch::SketchWorker::start().map_err(|e| e.to_string())?;
    let mut prepared = Vec::with_capacity(cases.len());
    for case in cases {
        prepared.push(prepare(case, &mut worker)?);
    }
    let theirs = freecad_outcomes(&prepared)?;
    Ok((prepared, theirs))
}

/// What FreeCAD made of each prepared case, in order, in one run of FreeCAD: none for a
/// case whose plan refuses.
pub fn freecad_outcomes(prepared: &[Prepared]) -> Result<Vec<Option<Theirs>>, String> {
    let jobs: Vec<Sent> = prepared
        .iter()
        .filter_map(|p| match &p.plan {
            Plan::Run { job, .. } => Some(Sent {
                sketch_edit: job,
                nudge: None,
            }),
            Plan::Refuses(_) => None,
        })
        .collect();
    let mut theirs = if jobs.is_empty() {
        Vec::new()
    } else {
        freecad::run_as(&jobs, Theirs::Lost)?
    }
    .into_iter();
    prepared
        .iter()
        .map(|p| match &p.plan {
            Plan::Run { .. } => theirs
                .next()
                .map(Some)
                .ok_or_else(|| format!("FreeCAD gave no outcome for {}", p.name)),
            Plan::Refuses(_) => Ok(None),
        })
        .collect()
}

/// Silico's side of `sketch` edited as `edited`: through the gate (as `document`'s feature
/// `feature`), in FreeCAD's model, and solved through `worker`.
pub fn silico_side(
    document: &Document,
    feature: usize,
    edited: Edited,
    worker: &mut dyn SketchSolver,
) -> Result<SilicoSide, String> {
    let mut document = document.clone();
    if let Some(f) = document.features.get_mut(feature) {
        f.operation = Operation::Sketch(edited.sketch.clone());
    }
    if let Err(invalid) = validate(&document) {
        return Ok(SilicoSide::Gated(
            invalid.errors().iter().map(ToString::to_string).collect(),
        ));
    }
    let translation = Translation::new(&edited.sketch).map_err(|e| e.to_string())?;
    let model = sketch::freecad_sketch(&edited.sketch, &translation)?;
    let ours = sketch::silico_solve(
        &SketchCase {
            name: String::new(),
            note: String::new(),
            sketch: edited.sketch.clone(),
        },
        worker,
    )?;
    Ok(SilicoSide::Edited(Box::new(SilicoEdited {
        edited,
        model,
        ours,
    })))
}

/// Silico's merge, made and solved, as its command judges it (`sketch_merge`): refused where
/// more of the constraints' equations repeat the others than before it, by the core's rule
/// (`silico_core::sketch_judge`, #se-no-automatic-fix-up, #se-merge-built). A merge whose solve
/// fails or conflicts is refused already, by its rules; any other side is as it came.
fn merge_judged(
    sketch: &Sketch,
    edit: &Edit,
    silico: SilicoSide,
    worker: &mut dyn SketchSolver,
) -> Result<SilicoSide, String> {
    let SilicoSide::Edited(s) = &silico else {
        return Ok(silico);
    };
    if !matches!(edit, Edit::Merge { .. }) || s.ours.outcome.is_err() {
        return Ok(silico);
    }
    let mut judged = |sketch: &Sketch| -> Result<Judged, String> {
        let translation = Translation::new(sketch).map_err(|e| e.to_string())?;
        let answer = translation.solve(worker).map_err(|e| e.to_string())?;
        Judged::read(&translation, &answer, worker).map_err(|e| e.to_string())
    };
    let before = judged(sketch)?;
    let after = judged(&s.edited.sketch)?;
    Ok(match judge(Some(&before), &after, MERGE) {
        Some(worse) => SilicoSide::Refused(Refusal::of(&worse)),
        None => silico,
    })
}

/// Silico's refusal of `p`, if it refused: its edit refused, or, its result through the gate,
/// a merge's solve (#se-no-automatic-fix-up) or an arc extend's failing from the written end
/// (#se-an-arc-swept-a-whole-turn). None for a result the gate refuses, which is no refusal.
fn silico_refused(p: &Prepared) -> Option<String> {
    match &p.silico {
        SilicoSide::Refused(why) => Some(format!("its edit refused: {why}")),
        SilicoSide::Gated(_) => None,
        SilicoSide::Edited(s) => match (&p.edit, &s.ours.outcome) {
            // A merge's solve settles it (#se-no-automatic-fix-up).
            (Edit::Merge { .. }, Err(e)) => Some(format!("its merge's solve refused: {e}")),
            // An arc extend's solve failing from the written end refuses it
            // (#se-an-arc-swept-a-whole-turn).
            (Edit::Extend { .. }, Err(_)) if rule(p) == Some(Rule::ExtendSolveFails) => {
                Some(format!(
                    "its extend's solve refused: {}",
                    s.ours
                        .outcome
                        .as_ref()
                        .err()
                        .map(ToString::to_string)
                        .unwrap_or_default()
                ))
            }
            _ => None,
        },
    }
}

/// How `p` came out, FreeCAD's side `theirs` (none when its plan refuses).
pub fn verdict(p: &Prepared, theirs: Option<&Theirs>) -> Verdict {
    judged(p, theirs, Details::Full)
}

/// As [`verdict`], each difference saying FreeCAD's side as `details` says.
fn judged(p: &Prepared, theirs: Option<&Theirs>, details: Details) -> Verdict {
    let mut v = Verdict {
        case: p.name.clone(),
        how: p.problems.clone(),
        rule: rule(p),
        made: matches!(&p.silico, SilicoSide::Edited(s) if s.ours.outcome.is_ok()),
        rolled_back: rolled_back(p, theirs),
        problem: !p.problems.is_empty(),
        ..Verdict::default()
    };
    if let Plan::Run { modulo, .. } = &p.plan {
        v.modulo.extend(modulo.iter().cloned());
    }
    if let Some(Theirs::Edited(fc)) = theirs {
        v.modulo.extend(fc.applied.iter().cloned());
        // The case's sketch as FreeCAD's model has it, before the edit: what the two edit
        // has to be a sketch FreeCAD reads as Silico does.
        if !fc.before.malformed.is_empty() || !fc.before.conflicting.is_empty() {
            v.problem = true;
            v.how.push(format!(
                "FreeCAD's model of the sketch, before the edit, has malformed constraints {} and conflicting {}",
                details.say(|| format!("{:?}", fc.before.malformed)),
                details.say(|| format!("{:?}", fc.before.conflicting))
            ));
        }
    }
    if let Some(Theirs::Harness(why)) = theirs {
        v.problem = true;
        v.how.push(format!(
            "the harness's FreeCAD side failed, not FreeCAD's edit: {}",
            details.say(|| why.clone())
        ));
        return finish(v);
    }
    // A result the gate refuses is Silico's bug, whatever FreeCAD does: every edit's result
    // has to pass it (#se-every-edit-s-result-has-to, #se-split-refusals-as-data).
    if let SilicoSide::Gated(why) = &p.silico {
        v.how.push(format!(
            "Silico's edit made a sketch the gate refuses, where every edit's result has to pass it ({NOTE}#se-every-edit-s-result-has-to, #se-split-refusals-as-data): {}",
            why.join("; ")
        ));
        return finish(v);
    }
    // FreeCAD's refusal, if it refused: its edit raised, its plan refuses, or (a merge) its
    // Coincident command would refuse what the edit made. A crash or hang is none of these:
    // it's its own outcome, compared on its own.
    // A difference in what kind of outcome the two gave, keyed by its kind alone: whatever
    // FreeCAD's outcome, raised, crashed, made, or refused otherwise, it isn't one the note
    // gives beside Silico's, which is the case's own, the same in every run.
    let apart = |full: String| details.key(|| full, || OUTCOME_APART.to_owned());
    let fc_refusal: Option<String> = match (theirs, &p.plan) {
        (Some(Theirs::Lost(why)), _) => return lost(p, v, why, details),
        (_, Plan::Refuses(why)) => Some(why.clone()),
        (Some(Theirs::Failed(why)), _) => Some(format!("its edit raised: {why}")),
        (Some(Theirs::Edited(fc)), _) => merge_refusal(p, fc),
        (Some(Theirs::Harness(_)), _) | (None, Plan::Run { .. }) => {
            v.how.push(apart(
                "FreeCAD was run on it and gave no outcome".to_owned(),
            ));
            return finish(v);
        }
    };
    let silico_refusal = silico_refused(p);
    match (silico_refusal, fc_refusal) {
        // Two refusals agree only where Silico's is one the note gives, for its reason, and
        // the note doesn't pin FreeCAD's outcome as another than a refusal.
        (Some(ours), Some(theirs_why)) => match rule(p) {
            Some(r) => {
                // FreeCAD's edit raising with the text the note gives it.
                let raised = |text: &str| {
                    matches!(theirs, Some(Theirs::Failed(why)) if why.contains(text))
                };
                let agrees = match r.pinned() {
                    None => true,
                    // A merge FreeCAD's solve fails, which its Coincident command rolls back:
                    // one of the two outcomes the note gives it (#se-so-does-any-refusal-of-the).
                    // A failure (-1) leaves FreeCAD's geometry where it was, so its places are
                    // checked; a solve worse otherwise (constraints redundant, -2) can move it
                    // before the command's rollback, so they aren't.
                    // Only those measured (#se-so-does-any-refusal-of-the): a failure (-1), its
                    // places checked; and, its places not, constraints found redundant (-2) and
                    // nothing else new, or conflicting (-3) and nothing newly malformed.
                    // Or a failure once FreeCAD's coincidence, solved as it's added, had
                    // taken the line Silico names to nothing ([`failed_once_collapsed`]).
                    Some(Pinned::SolvesOrRollsBack) => {
                        rolled_back(p, theirs)
                            || (matches!(theirs, Some(Theirs::Edited(fc)) if measured_rollback(fc))
                                && rolled_back_worse(p, theirs))
                            || (r == Rule::MergeSolveUnbuildable
                                && failed_once_collapsed(p, theirs))
                    }
                    Some(Pinned::RollsBack) if r == Rule::MergeSolveWorse => {
                        rolled_back_worse(p, theirs) && redundant_as_named(p, theirs)
                    }
                    Some(Pinned::RollsBack) => rolled_back_worse(p, theirs),
                    Some(Pinned::Raises(text)) => raised(text),
                    // Only a line's extend drags (#se-extend-lines).
                    Some(Pinned::EditsOrDragFails) => {
                        let line = matches!(&p.edit, Edit::Extend { curve, .. }
                            if Shape::of(&p.sketch).members.get(curve).is_some_and(|m| m.kind == "line"));
                        line && raised("Not able to extend geometry")
                    }
                    // 1.1.3's vertex Delete raises only on an end with no coincidence
                    // (#se-on-a-point-with-no-coincidence).
                    Some(Pinned::UnjoinsVertex) => raised(VERTEX_DELETE_RAISES) && !vertex_shared(p),
                    Some(Pinned::Crashes | Pinned::Edits) => false,
                };
                match r.pinned() {
                    Some(pinned) if !agrees => v.how.push(apart(format!(
                        "both refused, but the note has FreeCAD {} ({NOTE}{}): Silico's refusal ({ours}); FreeCAD's: {theirs_why}",
                        pinned.does(),
                        cited(&r.lines()),
                    ))),
                    _ => {
                        v.refused = true;
                        v.modulo.extend(r.lines().into_iter().map(String::from));
                    }
                }
            }
            None => v.how.push(apart(format!(
                "both refused, but Silico's refusal isn't one the note gives ({ours}); FreeCAD's: {theirs_why}"
            ))),
        },
        (Some(ours), None) => {
            let Some(Theirs::Edited(fc)) = theirs else {
                v.how
                    .push(apart(format!("Silico refused ({ours}); FreeCAD gave nothing")));
                return finish(v);
            };
            match rule(p).and_then(|r| excused(p, &r, fc)) {
                Some(excuse) => v.excused.push(excuse),
                None => v.how.push(apart(format!(
                    "Silico refused ({ours}); FreeCAD made the edit ({})",
                    summary(fc)
                ))),
            }
        }
        (None, Some(theirs_why)) => {
            if let Some(excuse) = implied_on(p, theirs) {
                v.excused.push(excuse);
                v.modulo.extend(["se-an-on-the-merge-makes-hold", "se-any-result-whose-solve-is-worse"].map(String::from));
            } else if let Some((excuse, anchor)) = started_otherwise(p, theirs) {
                v.excused.push(excuse);
                v.modulo.extend(["se-the-first-point-the-request-names", anchor].map(String::from));
            } else {
                v.how.push(apart(format!(
                    "FreeCAD refused ({theirs_why}); Silico made the edit"
                )));
            }
        }
        (None, None) => {
            if let (SilicoSide::Edited(s), Some(Theirs::Edited(fc))) = (&p.silico, theirs) {
                let band = contact_band(p);
                if let Some(band) = &band {
                    v.excused.extend(band.excuses());
                    v.modulo.push("se-where-trim-finds-intersections".to_owned());
                }
                let dragged = match freecad_unreproducible(p) {
                    Some(Unreproducible::Frame(why)) => {
                        v.excused.push(why);
                        true
                    }
                    None => false,
                };
                let merged = merged_apart(p);
                if merged.is_some() {
                    v.excused.push(format!(
                        "points merged from apart: Silico places them, FreeCAD's coincidences are solved ({NOTE}#se-the-first-point-the-request-names); the merged point, and what each solve moves, aren't compared by place"
                    ));
                    v.modulo.push("se-the-first-point-the-request-names".to_owned());
                }
                let shared = shared_arc_end(p);
                if let Some(end) = &shared {
                    v.excused.push(format!(
                        "arc {}'s end {} is another curve's too: Silico's write moves the shared point, so the neighbour's end moves with it before the solve, where FreeCAD's setRange moves only the arc's end and its solve pulls the neighbour after ({NOTE}#se-a-line-s-end-goes-through); FreeCAD's neighbour end is checked where the case drew it before the solve, and after it only points neither solve moved are compared, since FreeCAD 1.1.3 settles the rest otherwise each run",
                        end.arc, end.point
                    ));
                    v.modulo.push("se-a-line-s-end-goes-through".to_owned());
                }
                let settles = settles_otherwise(p, fc);
                if settles {
                    v.excused.push(format!(
                        "harness limit: FreeCAD 1.1.3's solve after its extend, from the end written at the target as Silico's is ({NOTE}#se-extend-built), its drag stopping more than 1e-6 mm short of it, settles the sketch's free places otherwise than Silico's here, its unknowns in another order: so before the solve the places the drag moved aren't compared, but for the moving end, and after it only the points neither solve moved are, by place; the constraints, the degrees of freedom, the diagnostics, and the outcome in full"
                    ));
                }
                let unsettled = Unsettled {
                    merged: merged.as_ref(),
                    band: band.as_ref(),
                    shared: shared.as_ref(),
                    dragged,
                    settles,
                };
                let compared = compare_edited(
                    p,
                    s,
                    fc,
                    &unsettled,
                    details,
                    &mut v.excused,
                    &mut v.modulo,
                );
                v.how.extend(compared.how);
                v.solved = compared.solved.len();
                v.unmoved = compared.unmoved;
                v.unmoved_lines = compared.unmoved_lines;
                v.how.extend(compared.solved);
            }
        }
    }
    finish(v)
}

/// How `p` came out where FreeCAD crashed or hung on it (`why`): its own outcome, never its
/// refusal. It agrees only where Silico refuses it by a rule whose edit the note says FreeCAD
/// 1.1.3 crashes on (splitting a point, #se-split-index-refusals), and FreeCAD crashed as the note
/// says, by a segmentation fault (killed by SIGSEGV, or, on Linux, where its handler catches it,
/// exiting with status 1 after the handler's line: [`freecad::SEGFAULT`]), not otherwise and
/// not by hanging; anything else is a difference. Only how it ended is read, never its output,
/// which a difference says only as `details` says.
fn lost(p: &Prepared, mut v: Verdict, why: &str, details: Details) -> Verdict {
    let crashes = match &p.silico {
        SilicoSide::Refused(_) => rule(p).filter(|r| r.pinned() == Some(Pinned::Crashes)),
        _ => None,
    };
    let ended = why.lines().next().unwrap_or_default();
    let segfault = ended.starts_with("FreeCAD crashed") && ended.contains(freecad::SEGFAULT);
    match crashes {
        Some(r) if segfault => {
            v.crashed = true;
            v.modulo.extend(r.lines().into_iter().map(String::from));
        }
        _ => {
            let silico = match &p.silico {
                SilicoSide::Refused(r) => format!("Silico refused it ({r})"),
                SilicoSide::Edited(s) => match (&p.edit, &s.ours.outcome) {
                    (Edit::Merge { .. }, Err(e)) => {
                        format!("Silico's merge's solve refused it ({e})")
                    }
                    _ => "Silico made the edit".to_owned(),
                },
                SilicoSide::Gated(_) => "Silico's result is gated".to_owned(),
            };
            v.how.push(details.key(
                || format!(
                    "FreeCAD crashed or hung ({why}), its own outcome, never a refusal, which the note gives only for a split of a point ({NOTE}#se-split-index-refusals); {silico}"
                ),
                || OUTCOME_APART.to_owned(),
            ));
        }
    }
    finish(v)
}

/// The note's anchors, as a report cites them after [`NOTE`], each with its line as the note
/// stands: `#se-split-index-refusals (line N), #se-split-refusals-as-data (line M)`.
fn cited(anchors: &[impl AsRef<str>]) -> String {
    let anchors: Vec<String> = anchors
        .iter()
        .map(|a| match note_line(a.as_ref()) {
            Some(line) => format!("#{} (line {line})", a.as_ref()),
            None => format!("#{}", a.as_ref()),
        })
        .collect();
    anchors.join(", ")
}

/// The note's text, whose anchors (such as `<a id="se-merge-built"></a>`) the harness cites.
pub const NOTE_TEXT: &str = include_str!("../../../docs/ports/sketch-edit.md");

/// The line of the note an anchor is on, for a reader, if the note has it.
pub fn note_line(anchor: &str) -> Option<usize> {
    let tag = format!("<a id=\"{anchor}\"></a>");
    NOTE_TEXT
        .lines()
        .position(|l| l.contains(&tag))
        .map(|i| i + 1)
}

/// A difference in the kind of outcome the two sides gave, as [`Details::Keyed`] reads it.
const OUTCOME_APART: &str = "FreeCAD's outcome isn't one the note gives beside Silico's";

fn finish(mut v: Verdict) -> Verdict {
    // In the note's order, as a reader follows them.
    v.modulo
        .sort_by_cached_key(|a| (note_line(a).unwrap_or(usize::MAX), a.clone()));
    v.modulo.dedup();
    v.modulo.retain(|l| !l.is_empty());
    v
}

/// A refusal of Silico's that the note gives: which rule, with what it names.
#[derive(Debug, Clone, PartialEq)]
pub enum Rule {
    /// Splitting a point: the gate's kinds (#se-split-refusals-as-data), where 1.1.3 segfaults
    /// (#se-split-index-refusals).
    SplitNotCurve,
    /// A circle split at one position (decision 3, #se-splitting-a-circle).
    SplitCircleAtOne,
    /// A split position farther than 1e-7 mm off the curve (decision 4,
    /// #se-decision-split-position), by how far.
    SplitOffCurve(f64),
    /// A split position at, past, or within 1e-7 mm of an end (#se-split-refusals-as-data).
    SplitAtEnd,
    /// Trimming a point (#se-5efb8e5e76).
    TrimPoint,
    /// A trim picked at a round's centre (#se-a-pick-at-a-round-s).
    TrimAtCentre,
    /// A trim leaving a constraint no piece can take (decision 2,
    /// #se-where-nothing-can-take-a-constraint, #se-a-constraint-that-no-piece-can).
    NoPieceTakes(String),
    /// Unjoining a point no other curve shares (decision 9, #se-a-tangent-at-between-the-detached).
    UnjoinUnshared,
    /// A merge naming a point twice (#se-points-that-are-already-one-point).
    MergeNamedTwice,
    /// A merge after which a curve uses one point twice (#se-a-merge-after-which-a-curve).
    MergeCollapses,
    /// A merge after which a constraint names one point twice
    /// (#se-a-merge-after-which-a-constraint).
    MergeNamesTwice(String),
    /// A merge whose solve conflicts (#se-no-automatic-fix-up).
    MergeSolveConflicts,
    /// A merge that leaves more of the constraints' equations repeating than before it,
    /// which its command refuses (`silico_core::sketch_judge`, #se-no-automatic-fix-up,
    /// #se-merge-built).
    MergeSolveWorse,
    /// A merge whose solve fails, from the kept point's place (#se-so-does-any-refusal-of-the,
    /// #se-a-solve-that-fails-or-conflicts).
    MergeSolveFails,
    /// A merge from apart whose solve's result Silico can't take (#se-so-does-any-refusal-of-the to
    /// #se-a-line-the-solve-shortens-to).
    MergeSolveUnbuildable,
    /// A merge whose sketch the gate refuses, its curve left 1e-7 mm or less where Silico
    /// places the merged point (#se-the-merged-sketch-is-gated): the curve.
    MergeGated(String),
    /// A merge after which a constraint would hold a curve's own point on that curve, mirror
    /// an end of a line about it, or hold an end tangent on its own curve: the gate's rule
    /// (#se-a-curve-s-own-point-constrained) for the merged sketch
    /// (#se-the-merged-sketch-is-gated), said up front: the constraint.
    MergeHoldsOwn(String),
    /// A merge whose sketch the gate refuses for an edge tangent beside a tangent_on of the
    /// same pair (#290), the tangent_on holding an end of the tangent's other curve on its b
    /// (#se-the-merged-sketch-is-gated): the tangent_on.
    MergeGatedTangentOn(String),
    /// Removing a point curves still use (decision 7, #se-freecad-has-no-delete-a-point).
    RemovePointInUse,
    /// Extending anything but a line or an arc (#se-refuse-anything-but-a-line-or).
    ExtendKind,
    /// Extending by 0 (#se-an-increment-of-0-since-it).
    ExtendZero,
    /// An arc's turn too small to move its end (#se-each-result-is-checked-by-the).
    ExtendTurnTooSmall,
    /// A line's end that stays where it is, its solve not keeping it at the target
    /// (#se-a-line-s-end-that-stays).
    ExtendHeld,
    /// A drag frame that isn't a success (#se-a-frame-that-isn-t-a).
    ExtendFrame,
    /// A result 1e-7 mm or less, or flipped: the request's own target
    /// (#se-an-increment-whose-target-is-1e) or a drag's (#se-a-drag-that-leaves-the-line),
    /// #se-refuse-a-result-of-size-1e.
    ExtendShortOrFlipped,
    /// An arc turned to no sweep at all, which FreeCAD 1.1.3 raises as
    /// `Geom_TrimmedCurve::U1 == U2` (#se-extend-unchecked, #se-refuse-a-result-of-size-1e). OCCT
    /// raises only where its range's two parameters are exactly one; the rule takes a sweep within
    /// 1e-9 rad of none, a band around the float noise between Silico's turn (degrees, converted)
    /// and FreeCAD's range (its own sum of radians), not a tolerance of OCCT's.
    ExtendArcToNothing,
    /// An arc swept a whole turn or more (#se-an-arc-swept-a-whole-turn).
    ExtendWholeTurn,
    /// An arc's extend at an end another curve shares whose solve fails from the written end, or
    /// gives a result that can't be built (#se-an-arc-swept-a-whole-turn).
    ExtendSolveFails,
    /// A result the gate would refuse, refused as the extend's (#se-each-result-is-checked-by-the).
    ExtendGated,
}

impl Rule {
    /// The note's anchors it cites.
    pub fn lines(&self) -> Vec<&'static str> {
        match self {
            Rule::SplitNotCurve => vec!["se-split-index-refusals", "se-split-refusals-as-data"],
            Rule::SplitAtEnd => vec!["se-split-refusals-as-data"],
            Rule::SplitCircleAtOne => vec!["se-splitting-a-circle"],
            Rule::SplitOffCurve(_) => vec!["se-decision-split-position"],
            Rule::TrimPoint => vec!["se-5efb8e5e76"],
            Rule::TrimAtCentre => vec!["se-a-pick-at-a-round-s"],
            Rule::NoPieceTakes(_) => vec![
                "se-where-nothing-can-take-a-constraint",
                "se-a-constraint-that-no-piece-can",
            ],
            Rule::UnjoinUnshared => vec![
                "se-on-a-point-with-no-coincidence",
                "se-a-tangent-at-between-the-detached",
            ],
            Rule::MergeNamedTwice => vec!["se-points-that-are-already-one-point"],
            Rule::MergeCollapses => vec!["se-a-merge-after-which-a-curve"],
            Rule::MergeNamesTwice(_) => vec!["se-a-merge-after-which-a-constraint"],
            Rule::MergeSolveConflicts => vec![
                "se-no-automatic-fix-up",
                "se-a-solve-that-fails-or-conflicts",
            ],
            Rule::MergeSolveWorse => vec!["se-no-automatic-fix-up", "se-merge-built"],
            Rule::MergeSolveUnbuildable => vec![
                "se-so-does-any-refusal-of-the",
                "se-a-tangent-at-or-tangent-on",
                "se-a-line-the-solve-shortens-to",
            ],
            Rule::MergeSolveFails => vec![
                "se-so-does-any-refusal-of-the",
                "se-a-solve-that-fails-or-conflicts",
            ],
            Rule::MergeGated(_) | Rule::MergeGatedTangentOn(_) => {
                vec!["se-the-merged-sketch-is-gated"]
            }
            Rule::MergeHoldsOwn(_) => vec![
                "se-a-curve-s-own-point-constrained",
                "se-the-merged-sketch-is-gated",
            ],
            Rule::RemovePointInUse => vec![
                "se-on-any-curve-s-end-it",
                "se-freecad-has-no-delete-a-point",
            ],
            Rule::ExtendKind => vec!["se-refuse-anything-but-a-line-or"],
            Rule::ExtendZero => vec!["se-an-increment-of-0-since-it"],
            Rule::ExtendTurnTooSmall | Rule::ExtendGated => {
                vec!["se-each-result-is-checked-by-the"]
            }
            Rule::ExtendHeld => vec!["se-a-line-s-end-that-stays"],
            Rule::ExtendFrame => vec!["se-a-frame-that-isn-t-a"],
            Rule::ExtendShortOrFlipped => vec![
                "se-refuse-a-result-of-size-1e",
                "se-an-increment-whose-target-is-1e",
                "se-a-drag-that-leaves-the-line",
            ],
            Rule::ExtendArcToNothing => {
                vec!["se-extend-unchecked", "se-refuse-a-result-of-size-1e"]
            }
            Rule::ExtendWholeTurn | Rule::ExtendSolveFails => vec!["se-an-arc-swept-a-whole-turn"],
        }
    }

    /// What the note says FreeCAD 1.1.3 does with an edit Silico refuses by this rule, where
    /// it pins that: then nothing else of FreeCAD's agrees, a refusal included. None where
    /// any refusal of FreeCAD's is the rule's counterpart (a merge its Coincident command
    /// refuses, #se-points-already-coincident-even-through-other to
    /// #se-any-result-whose-solve-is-worse), or the note gives FreeCAD both a refusal and an edit
    /// (a split at or beyond an end raises, one near it makes a tiny piece,
    /// #se-at-or-beyond-an-end-it to #se-near-an-end-nothing-is-refused; a merge the gate refuses,
    /// #se-the-merged-sketch-is-gated, whose coincidences FreeCAD's solve takes to a curve with
    /// length, or its Coincident command rolls back as a worse solve,
    /// #se-any-result-whose-solve-is-worse). Every extend Silico refuses but a kind FreeCAD 1.1
    /// refuses too (#se-other-kinds-and-the-mid-position), and an arc turned to no sweep, which
    /// OCCT refuses (#se-extend-unchecked), FreeCAD makes, reporting success (#se-extend-unchecked,
    /// #se-an-increment-of-0-since-it to #se-a-line-s-end-that-stays).
    pub fn pinned(&self) -> Option<Pinned> {
        match self {
            Rule::SplitNotCurve => Some(Pinned::Crashes),
            Rule::TrimAtCentre => Some(Pinned::Raises("Unknown C++ exception")),
            Rule::UnjoinUnshared => Some(Pinned::Raises(VERTEX_DELETE_RAISES)),
            Rule::SplitCircleAtOne
            | Rule::SplitOffCurve(_)
            | Rule::TrimPoint
            | Rule::NoPieceTakes(_)
            | Rule::ExtendZero
            | Rule::ExtendTurnTooSmall
            | Rule::ExtendHeld
            | Rule::ExtendWholeTurn
            | Rule::ExtendSolveFails => Some(Pinned::Edits),
            Rule::ExtendKind => Some(Pinned::Raises("Not able to extend geometry")),
            Rule::ExtendArcToNothing => Some(Pinned::Raises("Geom_TrimmedCurve::U1 == U2")),
            Rule::ExtendFrame | Rule::ExtendShortOrFlipped | Rule::ExtendGated => {
                Some(Pinned::EditsOrDragFails)
            }
            Rule::MergeSolveUnbuildable | Rule::MergeSolveFails => Some(Pinned::SolvesOrRollsBack),
            Rule::MergeHoldsOwn(_) | Rule::MergeSolveWorse => Some(Pinned::RollsBack),
            Rule::RemovePointInUse => Some(Pinned::UnjoinsVertex),
            _ => None,
        }
    }
}

/// What FreeCAD 1.1.3's vertex Delete raises on an end with no coincidence
/// (#se-on-a-point-with-no-coincidence).
pub const VERTEX_DELETE_RAISES: &str = "Not able to delete a constraint on point";

/// FreeCAD 1.1.3's outcome as the note pins it for a [`Rule`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pinned {
    /// It crashes, by a segmentation fault (and the harness sees that, never a hang or a
    /// refusal).
    Crashes,
    /// Its edit raises, with this text, as the note gives it (a trim picked at a round's
    /// centre, "Unknown C++ exception", #se-a-pick-at-a-round-s; an unjoin of an end with no
    /// coincidence, [`VERTEX_DELETE_RAISES`], #se-on-a-point-with-no-coincidence; an extend of
    /// anything but a line or an arc, which 1.1 refuses, "Not able to extend geometry",
    /// #se-other-kinds-and-the-mid-position; an arc turned to no sweep, "Geom_TrimmedCurve::U1 ==
    /// U2", #se-extend-unchecked).
    Raises(&'static str),
    /// It makes the edit, and its result is what the note says, which the excusal checks.
    Edits,
    /// It makes the merge, and its solve either succeeds, which the excusal checks, or is
    /// worse than before, which its Coincident command rolls back: a failure (-1), the sketch
    /// as it was before ([`rolled_back`]), or constraints found redundant (-2, `edit_44_310`)
    /// or conflicting (-3, `edit_45_243`; with constraints redundant beside them, `edit_228_451`)
    /// ([`rolled_back_worse`]) (#se-so-does-any-refusal-of-the).
    SolvesOrRollsBack,
    /// Its Coincident command rolls the merge back as a worse solve
    /// (#se-any-result-whose-solve-is-worse), nothing else of the sketch changed
    /// ([`rolled_back_worse`]).
    RollsBack,
    /// It makes the edit, which the excusal checks, or, a line's drag failing, its Python
    /// `extend` raises "Not able to extend geometry", moveGeometry having reported the failure
    /// (#se-extend-unchecked, #se-a-frame-that-isn-t-a).
    EditsOrDragFails,
    /// Its Delete on the vertex (one curve's end at the point) deletes no curve: it unjoins
    /// that end (#se-freecad-s-gui-delete-on-a to #se-on-any-curve-s-end-it), which the excusal
    /// checks, or, on an end with no coincidence, 1.1.3 raises
    /// (#se-on-a-point-with-no-coincidence).
    UnjoinsVertex,
}

impl Pinned {
    fn does(self) -> &'static str {
        match self {
            Pinned::Crashes => "crash, by a segmentation fault",
            Pinned::Raises(_) => "raise as the note gives it",
            Pinned::RollsBack => {
                "make the merge, its solve worse, which the Coincident command rolls back to the sketch before it"
            }
            Pinned::EditsOrDragFails => {
                "make the edit, or raise \"Not able to extend geometry\" where its drag fails"
            }
            Pinned::UnjoinsVertex => {
                "unjoin the vertex its Delete is on, deleting no curve, or raise only where the end has no coincidence"
            }
            Pinned::Edits => "make the edit",
            Pinned::SolvesOrRollsBack => {
                "make the merge, its solve succeeding, or failing (-1) or finding constraints redundant (-2) or conflicting (-3), and rolled back to the sketch before it"
            }
        }
    }
}

/// The rule Silico's refusal of `p` is, if it's one the note gives: checked against the
/// refusal itself (its code, the elements it names, the request's field) and against the
/// sketch (what it names is so), never inferred from the case alone.
pub fn rule(p: &Prepared) -> Option<Rule> {
    let shape = Shape::of(&p.sketch);
    let r = match &p.silico {
        SilicoSide::Refused(r) => r,
        SilicoSide::Edited(s) => {
            let Err(e) = &s.ours.outcome else {
                return None;
            };
            if matches!(p.edit, Edit::Extend { .. }) {
                // An arc's end another curve shares: Silico's write moves the shared point, where
                // FreeCAD's setRange moves only the arc's end (#se-a-line-s-end-goes-through), so
                // the two solves start apart, and Silico's can fail from there (`extend_43_212`)
                // or give a result that can't be built (a curve collapsed, `extend_158_266`). At
                // an end no other curve shares, the two start alike, so either is a difference.
                let fails = matches!(
                    e.code(),
                    silico_core::ErrorCode::SolveFailed | silico_core::ErrorCode::InvalidResult
                );
                return (fails && shared_arc_end(p).is_some()).then_some(Rule::ExtendSolveFails);
            }
            if !matches!(p.edit, Edit::Merge { .. }) {
                return None;
            }
            return match e.code() {
                silico_core::ErrorCode::OverConstrained => Some(Rule::MergeSolveConflicts),
                silico_core::ErrorCode::SolveFailed => Some(Rule::MergeSolveFails),
                silico_core::ErrorCode::InvalidResult if merged_apart(p).is_some() => {
                    Some(Rule::MergeSolveUnbuildable)
                }
                _ => None,
            };
        }
        SilicoSide::Gated(_) => return None,
    };
    // A merge its command judges worse: more of the constraints' equations repeating the others
    // than before it, those its solve finds redundant named.
    if matches!(p.edit, Edit::Merge { .. })
        && r.code == "over_constrained"
        && r.message.starts_with("after the merge, ")
        && r.message.contains(" of the constraints' equations repeat")
        && !r.elements.is_empty()
        && r.elements
            .iter()
            .all(|id| p.sketch.constraints.iter().any(|k| k.id.as_str() == id))
    {
        return Some(Rule::MergeSolveWorse);
    }
    if r.code != "invalid_input"
        && !(r.code == "invalid_result" && matches!(p.edit, Edit::Extend { .. }))
    {
        return None;
    }
    let field = r.parameter.as_deref().unwrap_or_default();
    let names = |want: &[&str]| {
        r.elements
            .iter()
            .map(String::as_str)
            .eq(want.iter().copied())
    };
    let index =
        |prefix: &str| -> Option<usize> { field.strip_prefix(prefix).and_then(|n| n.parse().ok()) };
    let kind = |id: &str| shape.members.get(id).map(|m| m.kind);
    match &p.edit {
        Edit::Split { curve, at } => {
            if field == "curve" && names(&[curve]) && kind(curve) == Some("point") {
                return Some(Rule::SplitNotCurve);
            }
            if field == "at" && names(&[curve]) && kind(curve) == Some("circle") && at.len() != 2 {
                return Some(Rule::SplitCircleAtOne);
            }
            let position = *at.get(index("at.")?)?;
            if names(&[curve]) && r.message.contains("farther than 1e-7 mm") {
                let off = off_curve(&shape, curve, position)?;
                return (off > LENGTH_TOLERANCE).then_some(Rule::SplitOffCurve(off));
            }
            match &r.elements[..] {
                [c, end] if c == curve && near_end(&shape, curve, end, position) => {
                    Some(Rule::SplitAtEnd)
                }
                _ => None,
            }
        }
        Edit::Trim { curve, pick } => {
            if field == "curve" && names(&[curve]) && kind(curve) == Some("point") {
                return Some(Rule::TrimPoint);
            }
            if field != "pick" {
                return None;
            }
            let member = shape.members.get(curve)?;
            if names(&[curve]) && matches!(member.kind, "arc" | "circle") {
                let center = shape.points.get(member.at.get(&3)?)?;
                return (pick == center).then_some(Rule::TrimAtCentre);
            }
            let [constraint, c] = &r.elements[..] else {
                return None;
            };
            if c != curve {
                return None;
            }
            let curve_ref = Reference::Element(element_id(curve).ok()?);
            let form = &p
                .sketch
                .constraints
                .iter()
                .find(|k| k.id.as_str() == constraint)?
                .form;
            let cannot = match form {
                Form::Symmetric { about, .. } => *about == curve_ref && member.kind == "line",
                Form::Tangent { a, b, .. } => {
                    matches!(member.kind, "arc" | "circle") && (*a == curve_ref || *b == curve_ref)
                }
                _ => false,
            };
            cannot.then(|| Rule::NoPieceTakes(constraint.clone()))
        }
        Edit::Unjoin { point, curve } => (field == "point"
            && names(&[point, curve])
            && shape.users(point).len() < 2
            && shape.users(point).contains(&curve))
        .then_some(Rule::UnjoinUnshared),
        Edit::Merge { points } => {
            if let Some(n) = index("points.") {
                return (points[..n.min(points.len())].contains(points.get(n)?)
                    && names(&[points.get(n)?.as_str()]))
                .then_some(Rule::MergeNamedTwice);
            }
            if field != "points" {
                return None;
            }
            let merged: BTreeSet<&str> = points.iter().map(String::as_str).collect();
            let constraint = |id: &str| p.sketch.constraints.iter().find(|k| k.id.as_str() == id);
            // The merged sketch gated (#se-the-merged-sketch-is-gated), naming the request's points
            // first and, last, a line its placement (every merged point at the first one's place)
            // leaves 1e-7 mm or less.
            if r.message.contains("would leave a sketch the gate refuses") {
                let named_first = r.elements.len() > points.len()
                    && r.elements[..points.len()].iter().eq(points.iter());
                let placed = |id: &String| {
                    let id = if merged.contains(id.as_str()) {
                        &points[0]
                    } else {
                        id
                    };
                    shape.points.get(id).copied()
                };
                let collapsed = r.elements.last().and_then(|last| {
                    let member = shape.members.get(last)?;
                    (member.kind == "line").then_some(())?;
                    let (a, b) = (placed(member.at.get(&1)?)?, placed(member.at.get(&2)?)?);
                    (libm::hypot(b[0] - a[0], b[1] - a[1]) <= LENGTH_TOLERANCE)
                        .then(|| last.clone())
                });
                if let Some(rule) = collapsed.filter(|_| named_first).map(Rule::MergeGated) {
                    return Some(rule);
                }
                // An edge tangent beside a tangent_on of the same pair, the gate's rule (#290)
                // for the merged sketch (#se-the-merged-sketch-is-gated): the tangent_on, named
                // last, holds an end of the tangent's other curve, once the merge's, on its b.
                let tangent_on = r.elements.last().and_then(|last| {
                    let Form::TangentOn { at, b, .. } = &constraint(last)?.form else {
                        return None;
                    };
                    let after = |id: &str| {
                        if merged.contains(id) {
                            points[0].clone()
                        } else {
                            id.to_owned()
                        }
                    };
                    let (at, b) = (after(at.element()?.as_str()), b.element()?.as_str());
                    let pairs = p.sketch.constraints.iter().any(|k| {
                        let Form::Tangent { a: x, b: y, .. } = &k.form else {
                            return false;
                        };
                        let (Some(x), Some(y)) = (x.element(), y.element()) else {
                            return false;
                        };
                        let ending = if x.as_str() == b {
                            y.as_str()
                        } else if y.as_str() == b {
                            x.as_str()
                        } else {
                            return false;
                        };
                        r.message.contains(&format!("constraint {}", k.id))
                            && shape.members.get(ending).is_some_and(|m| {
                                m.kind != "point"
                                    && [1, 2]
                                        .iter()
                                        .filter_map(|pos| m.at.get(pos))
                                        .any(|q| after(q) == at)
                            })
                    });
                    (pairs && r.message.contains("a tangent_on puts point")).then(|| last.clone())
                });
                return tangent_on
                    .filter(|_| named_first)
                    .map(Rule::MergeGatedTangentOn);
            }
            // A constraint the merge would make hold a curve's own point on it, mirror an end
            // of a line about it, or hold an end tangent on its own curve: what the gate
            // refuses of the merged sketch (#se-a-curve-s-own-point-constrained,
            // #se-the-merged-sketch-is-gated), said up front, naming the constraint.
            if r.message.contains("would make constraint")
                && let Some(id) = r.elements.first()
                && let Some(k) = constraint(id)
            {
                let as_merged = |reference: &Reference| {
                    reference.element().map(|e| {
                        if merged.contains(e.as_str()) {
                            points[0].clone()
                        } else {
                            e.as_str().to_owned()
                        }
                    })
                };
                let of = |point: &Reference, curve: &Reference| {
                    let (Some(point), Some(curve)) = (as_merged(point), curve.element()) else {
                        return false;
                    };
                    shape.members.get(curve.as_str()).is_some_and(|m| {
                        m.kind != "point"
                            && m.at.values().any(|q| {
                                let q = if merged.contains(q.as_str()) {
                                    &points[0]
                                } else {
                                    q
                                };
                                *q == point
                            })
                    })
                };
                let holds = match &k.form {
                    Form::On { point, curve }
                    | Form::Midpoint { point, line: curve }
                    | Form::PointLineDistance {
                        point, line: curve, ..
                    } => of(point, curve),
                    Form::Symmetric { a, b, about } => of(a, about) || of(b, about),
                    Form::TangentOn { at, b, .. } => of(at, b),
                    _ => false,
                };
                if holds {
                    return Some(Rule::MergeHoldsOwn(id.clone()));
                }
            }
            // A curve using two of the merged points, named last.
            if let Some(last) = r.elements.last()
                && let Some(member) = shape.members.get(last)
                && member.kind != "point"
                && member
                    .at
                    .values()
                    .filter(|q| merged.contains(q.as_str()))
                    .count()
                    >= 2
            {
                return Some(Rule::MergeCollapses);
            }
            match &r.elements[..] {
                [id, _kept] => {
                    let form = &constraint(id)?.form;
                    let named = point_references(form)
                        .into_iter()
                        .filter(|reference| {
                            reference
                                .element()
                                .is_some_and(|e| merged.contains(e.as_str()))
                        })
                        .count();
                    (named >= 2).then(|| Rule::MergeNamesTwice(id.clone()))
                }
                _ => None,
            }
        }
        Edit::Extend { curve, end, by } => extend_rule(&shape, r, curve, *end, *by),
        Edit::Remove { members } => {
            let n = index("members.")?;
            let point = members.get(n)?;
            let keeping = shape.users(point).into_iter().any(|c| !members.contains(c));
            (r.elements.first() == Some(point) && keeping).then_some(Rule::RemovePointInUse)
        }
    }
}

/// The rule an extend's refusal `r` is, checked against what it names and the sketch.
fn extend_rule(
    shape: &Shape,
    r: &Refusal,
    curve: &str,
    end: ExtendEnd,
    by: ExtendBy,
) -> Option<Rule> {
    let member = shape.members.get(curve)?;
    let field = r.parameter.as_deref().unwrap_or_default();
    let at = |pos: i32| {
        member
            .at
            .get(&pos)
            .and_then(|id| shape.points.get(id))
            .copied()
    };
    let moving = member
        .at
        .get(&match end {
            ExtendEnd::Start => 1,
            ExtendEnd::End => 2,
        })
        .cloned();
    let names_curve = r.elements.first().map(String::as_str) == Some(curve);
    if field == "curve" {
        return (names_curve
            && !matches!(member.kind, "line" | "arc")
            && r.message.contains("only a line or an arc"))
        .then_some(Rule::ExtendKind);
    }
    if field != "by" || !names_curve {
        return None;
    }
    // The arc's sweep, and the turn asked for, in radians.
    let arc = || -> Option<(f64, f64, f64)> {
        let (c, s, e) = (at(3)?, at(1)?, at(2)?);
        let [radius, from, to] = arc_from_points(c, s, e)?;
        Some((radius, to - from, by.amount().to_radians()))
    };
    // An increment of 0, or a turn too small to move the end: refused as input. (A line its
    // constraints hold also "changes nothing", but as a result: below.)
    if r.code == "invalid_input" && r.message.contains("changes nothing") {
        if by.amount() == 0.0 {
            return Some(Rule::ExtendZero);
        }
        let (radius, _, turn) = arc()?;
        // A turn that moves the end by far less than the coordinates' last bits.
        return (member.kind == "arc" && radius * turn.abs() <= 1e-9)
            .then_some(Rule::ExtendTurnTooSmall);
    }
    if r.code == "invalid_result" {
        let names_end = r
            .elements
            .get(1)
            .is_some_and(|e| Some(e) == moving.as_ref());
        if !(member.kind == "line" && names_end) {
            return None;
        }
        // A drag that didn't end in a frame: its solve ending otherwise, or reaching geometry
        // that can't be built. Its code and the line and end it names are the held line's
        // too, so only its words ("the drag") tell it apart.
        if r.message.contains("the drag") {
            return Some(Rule::ExtendFrame);
        }
        // A line whose end stays where it is (#se-a-line-s-end-that-stays): the result, naming
        // the line and its moving end and nothing else, whatever its words.
        return (r.elements.len() == 2).then_some(Rule::ExtendHeld);
    }
    if r.message.contains("long or flipped") {
        return match member.kind {
            "line" => Some(Rule::ExtendShortOrFlipped),
            "arc" => {
                let (radius, sweep, turn) = arc()?;
                // No sweep left, within the float noise of the two sides' radians.
                if (sweep + turn).abs() <= 1e-9 {
                    return Some(Rule::ExtendArcToNothing);
                }
                // A sweep left of nothing or less is 1e-7 mm or less along it too.
                (radius * (sweep + turn) <= LENGTH_TOLERANCE).then_some(Rule::ExtendShortOrFlipped)
            }
            _ => None,
        };
    }
    if r.message.contains("a whole turn or more") {
        let (radius, sweep, turn) = arc()?;
        let swept = sweep + turn;
        return (swept >= TAU || radius * (TAU - swept).abs() <= LENGTH_TOLERANCE)
            .then_some(Rule::ExtendWholeTurn);
    }
    r.message
        .contains("a sketch the gate refuses")
        .then_some(Rule::ExtendGated)
}

/// The points a constraint names, where it can name two: a constraint that names one point
/// (`on`, `midpoint`, a point's distance from a line, a tangency at a point) can't name two
/// of a merge's.
fn point_references(form: &Form) -> Vec<&Reference> {
    match form {
        Form::HorizontalPoints { a, b }
        | Form::VerticalPoints { a, b }
        | Form::Distance { a, b, .. }
        | Form::DistanceX { a, b, .. }
        | Form::DistanceY { a, b, .. } => vec![a, b],
        Form::Symmetric { a, b, about } => vec![a, b, about],
        _ => Vec::new(),
    }
}

/// Whether `position` is at, past, or within 1e-7 mm of `curve`'s end `end`, along it.
fn near_end(shape: &Shape, curve: &str, end: &str, position: [f64; 2]) -> bool {
    let Some(member) = shape.members.get(curve) else {
        return false;
    };
    let at = |pos: i32| {
        member
            .at
            .get(&pos)
            .and_then(|id| shape.points.get(id))
            .copied()
    };
    let is_start = member.at.get(&1).is_some_and(|s| s == end);
    let is_end = member.at.get(&2).is_some_and(|s| s == end);
    if !(is_start || is_end) {
        return false;
    }
    match member.kind {
        "line" => {
            let (Some(a), Some(b)) = (at(1), at(2)) else {
                return false;
            };
            let length = libm::hypot(b[0] - a[0], b[1] - a[1]);
            let t = ((position[0] - a[0]) * (b[0] - a[0]) + (position[1] - a[1]) * (b[1] - a[1]))
                / length;
            if is_start {
                t <= LENGTH_TOLERANCE
            } else {
                t >= length - LENGTH_TOLERANCE
            }
        }
        "arc" => {
            let (Some(c), Some(s), Some(e)) = (at(3), at(1), at(2)) else {
                return false;
            };
            let Some([r, from, to]) = arc_from_points(c, s, e) else {
                return false;
            };
            // Both angles are atan2's, in [-pi, pi]: a turn on is never short of `from`.
            let mut angle = libm::atan2(position[1] - c[1], position[0] - c[0]);
            if angle < from {
                angle += TAU;
            }
            // Past the sweep is past an end; within it, by arc length from that end.
            angle > to
                || (is_start && r * (angle - from) <= LENGTH_TOLERANCE)
                || (is_end && r * (to - angle) <= LENGTH_TOLERANCE)
        }
        _ => false,
    }
}

/// Why Silico's refusal by `rule` of an edit FreeCAD made is the note's, if FreeCAD's side
/// is what the note says it is: none where it isn't, which is then a difference.
fn excused(p: &Prepared, rule: &Rule, fc: &FreecadEdited) -> Option<String> {
    let curve = match &p.edit {
        Edit::Split { curve, .. } | Edit::Trim { curve, .. } => Some(curve.as_str()),
        _ => None,
    };
    match rule {
        Rule::SplitCircleAtOne => circle_opened(p, fc, curve?).then(|| format!(
            "a circle split at one position: Silico refuses it (decision 3, {NOTE}#se-splitting-a-circle), FreeCAD makes one arc whose ends aren't joined (#se-a-circle-gives-one-arc-from)"
        )),
        Rule::SplitOffCurve(off) => split_at_projections(p, fc, curve?).then(|| format!(
            "a split position {off:e} mm off the curve: Silico refuses it (decision 4, {NOTE}#se-decision-split-position), FreeCAD splits at its projection (#se-split-position)"
        )),
        Rule::SplitAtEnd => {
            let shortest = fc
                .edited
                .iter()
                .filter_map(curve_length)
                .fold(f64::INFINITY, f64::min);
            (shortest <= LENGTH_TOLERANCE).then(|| {
                format!(
                    "a split within 1e-7 mm of an end: Silico refuses it ({NOTE}#se-split-refusals-as-data), FreeCAD 1.1.3 makes a piece {shortest:e} mm long (#se-near-an-end-nothing-is-refused)"
                )
            })
        }
        Rule::TrimPoint => deleted_alone(p, fc, curve?).then(|| format!(
            "a trim of a point: Silico refuses it ({NOTE}#se-5efb8e5e76), FreeCAD 1.1.3 deletes it (#se-what-may-be-trimmed)"
        )),
        Rule::NoPieceTakes(id) => {
            let dropped = !fc.constraints.iter().any(|c| c.name == fc_name(id));
            dropped.then(|| {
                format!(
                    "constraint {id} no piece can take: Silico refuses the trim (decision 2, {NOTE}#se-where-nothing-can-take-a-constraint, #se-a-constraint-that-no-piece-can), FreeCAD drops it"
                )
            })
        }
        // A symmetric the merge would make mirror an end of its line about the line, which
        // Silico's gate refuses by design: FreeCAD 1.1.3's merge made, its coincidences at one
        // place, its solve succeeding (0; and, as its Coincident command doesn't refuse it,
        // nothing newly redundant, conflicting, or malformed), every curve, point, and
        // constraint of the case's kept and none made (#se-a-symmetric-about-its-own-line). A
        // midpoint the merge would put at an end of its own line, where FreeCAD's merge is made
        // only by taking that line to 1e-7 mm or less ([`collapsed_by_freecad`],
        // #se-a-merge-freecad-makes-by-collapsing). No other of the rule's constraints: FreeCAD's
        // merge is measured making none of them.
        Rule::MergeHoldsOwn(id) => {
            let constraint = p.sketch.constraints.iter().find(|k| k.id.as_str() == id)?;
            match &constraint.form {
                Form::Symmetric { .. } => (fc.after.code == 0
                    && merged_by_freecad(p, fc)
                    && kept_but_merged(p, fc, false))
                .then(|| format!(
                    "a merge after which the symmetric {id} would mirror an end of its line about the line: Silico's gate refuses it by design ({NOTE}#se-a-curve-s-own-point-constrained, #se-the-merged-sketch-is-gated), where FreeCAD 1.1.3's merge solves, holding the symmetry's other point at that end (#se-a-symmetric-about-its-own-line)"
                )),
                // A midpoint the merge puts at an end of its own line holds the line's two ends
                // at one place: FreeCAD's Symmetric of the ends about the point solves only by
                // taking the line to nothing.
                Form::Midpoint { line, .. } => {
                    let line = line.element()?.as_str();
                    let length = collapsed_by_freecad(p, fc, line)?;
                    Some(format!(
                        "a merge after which the midpoint {id} would hold an end of its own line {line}: Silico refuses it ({NOTE}#se-an-on-the-merge-makes-hold, #se-a-curve-s-own-point-constrained), where FreeCAD 1.1.3's merge solves only by taking {line} to {length:e} mm, a line no profile can use (#se-a-merge-freecad-makes-by-collapsing)"
                    ))
                }
                _ => None,
            }
        }
        Rule::MergeGated(curve) => {
            // FreeCAD's coincidences solve to a curve longer than 1e-7 mm, where Silico's
            // placement collapses it.
            let solved = solved_geometry(p, fc, curve)?;
            if curve_length(solved).is_some_and(|l| l > LENGTH_TOLERANCE) {
                return Some(format!(
                    "points merged from apart, whose placement leaves {curve} 1e-7 mm or less, a sketch the gate refuses: Silico refuses the merge ({NOTE}#se-the-merged-sketch-is-gated), where FreeCAD's coincidences solve to a curve with length"
                ));
            }
            // Or FreeCAD's merge is made, collapsing that curve as Silico's placement does.
            let length = collapsed_by_freecad(p, fc, curve)?;
            Some(format!(
                "points merged from apart, whose placement leaves {curve} 1e-7 mm or less, a sketch the gate refuses: Silico refuses the merge ({NOTE}#se-the-merged-sketch-is-gated), where FreeCAD 1.1.3's merge solves only by taking {curve} to {length:e} mm, a line no profile can use (#se-a-merge-freecad-makes-by-collapsing)"
            ))
        }
        // A line tangent to an arc at one end, the merge joining their other ends: a line
        // tangent to a circle meets it only where it touches, so the two ends are one place
        // only where the line has no length ([`tangent_chord`]).
        Rule::MergeSolveWorse => {
            let chord = tangent_chord(p)?;
            let length = chord.collapsed(&fc.geometry)?;
            (fc.after.code == 0 && merged_by_freecad(p, fc) && kept_but_merged(p, fc, false))
                .then(|| {
                    format!(
                        "a merge after which line {} would be a chord of {}, the arc its tangent_at {} makes it touch at its end: Silico refuses it, its solve finding the tangency redundant ({NOTE}#se-no-automatic-fix-up, #se-merge-built), where FreeCAD 1.1.3's merge solves only by taking {} to {length:e} mm, nothing within its solver's convergence (#se-a-merge-freecad-makes-by-collapsing)",
                        chord.line, chord.arc, chord.tangent, chord.line
                    )
                })
        }
        // The gate's rule (#290): the tangent_on makes the pair tangent where the end lies
        // already. FreeCAD 1.1.3 keeps both tangencies, and its solve can hold them.
        Rule::MergeGatedTangentOn(id) => (fc.after.code == 0
            && merged_by_freecad(p, fc)
            && kept_but_merged(p, fc, false))
        .then(|| {
            format!(
                "a merge that would leave an edge tangent beside the tangent_on {id} of its pair: Silico's gate refuses the sketch, and so the merge ({NOTE}#se-the-merged-sketch-is-gated), where FreeCAD 1.1.3 keeps both, and its solve holds them"
            )
        }),
        Rule::ExtendZero | Rule::ExtendTurnTooSmall | Rule::ExtendHeld => {
            // FreeCAD reports success with the end where it was.
            let still = fc_untouched(p, fc);
            still.then(|| {
                format!(
                    "an extend that moves nothing: Silico refuses it ({NOTE}#{}), FreeCAD reports success with nothing moved",
                    match rule {
                        Rule::ExtendZero => "se-an-increment-of-0-since-it",
                        Rule::ExtendHeld => "se-a-line-s-end-that-stays",
                        _ => "se-each-result-is-checked-by-the",
                    }
                )
            })
        }
        Rule::ExtendShortOrFlipped => {
            let Edit::Extend { curve, by, .. } = &p.edit else {
                return None;
            };
            let shape = Shape::of(&p.sketch);
            let member = shape.members.get(curve)?;
            // An arc the rule has already found swept to nothing or less.
            if member.kind != "line" {
                return Some(format!(
                    "an extend leaving the curve 1e-7 mm or less, or flipped: Silico refuses it ({NOTE}#se-refuse-a-result-of-size-1e, #se-a-drag-that-leaves-the-line), FreeCAD's is unchecked (#se-extend-unchecked)"
                ));
            }
            let at = |pos: i32| member.at.get(&pos).and_then(|id| shape.points.get(id));
            let (a, b) = (at(1)?, at(2)?);
            // A line whose own target, its length and the increment, is 1e-7 mm or less or
            // flipped: Silico refuses the request before any drag (#se-refuse-a-result-of-size-1e,
            // #se-an-increment-whose-target-is-1e), where FreeCAD drags toward it and keeps what
            // the line's constraints leave (Worker 1, #270).
            if libm::hypot(b[0] - a[0], b[1] - a[1]) + by.amount() <= LENGTH_TOLERANCE {
                return Some(format!(
                    "an extend whose own target leaves the line 1e-7 mm or less, or flipped: Silico refuses the request before any drag ({NOTE}#se-refuse-a-result-of-size-1e, #se-an-increment-whose-target-is-1e), whatever FreeCAD's drag makes of it"
                ));
            }
            // A sound target, the drag's own result refused: FreeCAD's line left 1e-7 mm or
            // less, or running the other way.
            let now = extend_geometry(p, fc)?;
            let (c, d) = (now.points.get("1")?, now.points.get("2")?);
            let length = libm::hypot(d[0] - c[0], d[1] - c[1]);
            let same_way = (d[0] - c[0]) * (b[0] - a[0]) + (d[1] - c[1]) * (b[1] - a[1]) > 0.0;
            if length <= LENGTH_TOLERANCE || !same_way {
                return Some(format!(
                    "an extend leaving the curve 1e-7 mm or less, or flipped: Silico refuses it ({NOTE}#se-refuse-a-result-of-size-1e, #se-a-drag-that-leaves-the-line), FreeCAD's is unchecked (#se-extend-unchecked)"
                ));
            }
            // A sound target whose drag Silico refuses (the line taken to nothing on its
            // way): 1.1.3's drag fails, leaves the sketch as it was, and returns success
            // (#se-extend-unchecked).
            fc_untouched(p, fc).then(|| {
                format!(
                    "an extend whose drag would take the line to nothing: Silico refuses it ({NOTE}#se-refuse-a-result-of-size-1e, #se-a-drag-that-leaves-the-line), FreeCAD 1.1.3's drag fails, leaves the sketch as it was, and returns success (#se-extend-unchecked)"
                )
            })
        }
        // FreeCAD's solve after its extend succeeds, its arc before the solve as the request
        // names it.
        Rule::ExtendSolveFails => (fc.after.code == 0 && arc_as_requested(p, fc)).then(|| {
            format!(
                "an extend whose solve fails, or gives a result the file can't hold, from the written end: Silico refuses it ({NOTE}#se-an-arc-swept-a-whole-turn), where FreeCAD's solve succeeds"
            )
        }),
        Rule::ExtendWholeTurn => range_wrapped(p, fc).then(|| format!(
            "an arc extended a whole turn or more: Silico refuses it ({NOTE}#se-an-arc-swept-a-whole-turn), FreeCAD's range wraps (#se-extend-unchecked)"
        )),
        Rule::ExtendFrame => {
            // A drag frame the worker can't build (a neighbour collapsed), where FreeCAD's
            // drag returns success with the collapse in it (#se-a-frame-that-isn-t-a,
            // #se-each-result-is-checked-by-the).
            let degenerate = fc.edited.iter().any(|g| {
                curve_length(g).is_some_and(|l| l <= LENGTH_TOLERANCE)
                    || g.radius.is_some_and(|r| r <= LENGTH_TOLERANCE)
            });
            if degenerate {
                return Some(format!(
                    "an extend whose drag reaches geometry that can't be built: Silico refuses it ({NOTE}#se-a-frame-that-isn-t-a, #se-each-result-is-checked-by-the), FreeCAD's drag makes it, a curve 1e-7 mm or less"
                ));
            }
            // 1.1.3's drag that would collapse a neighbour fails, leaves the sketch as it was,
            // and returns success (#se-extend-unchecked, #se-a-frame-that-isn-t-a).
            let left = fc_untouched(p, fc);
            left.then(|| {
                format!(
                    "an extend whose drag reaches geometry that can't be built: Silico refuses it ({NOTE}#se-a-frame-that-isn-t-a, #se-each-result-is-checked-by-the), FreeCAD 1.1.3's drag fails, leaves the sketch as it was, and returns success (#se-extend-unchecked, #se-a-frame-that-isn-t-a)"
                )
            })
        }
        Rule::ExtendGated => {
            // FreeCAD makes what the gate refuses: a curve 1e-7 mm or less, or a radius.
            let degenerate = fc.geometry.iter().any(|g| {
                curve_length(g).is_some_and(|l| l <= LENGTH_TOLERANCE)
                    || g.radius.is_some_and(|r| r <= LENGTH_TOLERANCE)
            });
            if degenerate {
                return Some(format!(
                    "an extend whose result the gate refuses: Silico refuses it as the edit's ({NOTE}#se-each-result-is-checked-by-the), FreeCAD makes it, a curve or radius 1e-7 mm or less"
                ));
            }
            let shape = Shape::of(&p.sketch);
            // A line's end sent to a neighbour's far end, which FreeCAD's drag leaves where it
            // was: the gate refuses the neighbour, of no length there, before the solve that
            // would say whether the end stays (#se-a-line-s-end-that-stays).
            if let Some(neighbour) = collapsed_at_target(p, &shape)
                && fc_untouched(p, fc)
            {
                return Some(format!(
                    "an extend that would take {neighbour} to no length, whose end stays where it is: Silico refuses it as the edit's ({NOTE}#se-each-result-is-checked-by-the, #se-a-line-s-end-that-stays), FreeCAD reports success with nothing moved"
                ));
            }
            // An arc's end another curve shares, whose move the gate refuses, naming that end:
            // Silico's write takes the neighbour's end with it, where FreeCAD's setRange moves
            // only the arc's and its solve settles them otherwise (#se-a-line-s-end-goes-through).
            let at_shared_end = shared_arc_end(p).is_some_and(|end| {
                let neighbours: Vec<&String> = shape
                    .users(&end.point)
                    .into_iter()
                    .filter(|c| **c != end.arc)
                    .collect();
                matches!(&p.silico, SilicoSide::Refused(r)
                    if r.elements.contains(&end.point)
                        && r.elements.iter().any(|e| neighbours.contains(&e)))
            });
            at_shared_end.then(|| {
                format!(
                    "an extend whose result the gate refuses: Silico refuses it as the edit's ({NOTE}#se-each-result-is-checked-by-the), its write taking the neighbour's end with the arc's shared one, where FreeCAD's setRange moves only the arc's end and its solve settles them otherwise (#se-a-line-s-end-goes-through)"
                )
            })
        }
        // FreeCAD's coincidences solve: its solve after the edit succeeds, every coincidence
        // made, and each pair's places at one place.
        Rule::MergeSolveUnbuildable => {
            (fc.after.code == 0 && merged_by_freecad(p, fc)).then(|| format!(
            "points merged from apart, whose solve Silico refuses as a result it can't take ({NOTE}#se-so-does-any-refusal-of-the to #se-a-line-the-solve-shortens-to), where FreeCAD's coincidences solve"
        ))
        }
        Rule::MergeSolveFails => (merged_apart(p).is_some()
            && fc.after.code == 0
            && merged_by_freecad(p, fc))
        .then(|| {
            format!(
                "a merge whose solve fails from the kept point's place: Silico refuses it ({NOTE}#se-so-does-any-refusal-of-the, #se-a-solve-that-fails-or-conflicts), where FreeCAD's coincidences solve"
            )
        }),
        // The request's order is the seed (Fable, 2026-10-29): a solve that conflicts from
        // the kept point's place refuses the merge, as one that fails does. Only points
        // merged from apart: points together start both solvers alike.
        Rule::MergeSolveConflicts => (merged_apart(p).is_some()
            && fc.after.code == 0
            && merged_by_freecad(p, fc))
        .then(|| {
            format!(
                "a merge whose solve conflicts from the kept point's place: Silico refuses it ({NOTE}#se-no-automatic-fix-up, #se-a-solve-that-fails-or-conflicts), where FreeCAD's coincidences solve"
            )
        }),
        Rule::RemovePointInUse => {
            vertex_unjoined(p, fc).then(|| format!(
                "removing a point curves use: Silico refuses it ({NOTE}#se-freecad-has-no-delete-a-point, decision 7), FreeCAD's Delete on the vertex unjoins that curve's end and deletes no curve (#se-freecad-s-gui-delete-on-a to #se-on-any-curve-s-end-it)"
            ))
        }
        _ => None,
    }
}

/// Why Silico's merge, made, is the note's where FreeCAD's Coincident command rolls it back:
/// it drops an `on` the merge makes hold a line's or an arc's own end on it, as implied
/// (decision 13b, #se-an-on-the-merge-makes-hold), listing it in `removed`, where FreeCAD's merge
/// keeps that `PointOnObject` and its solve finds exactly it newly redundant (-2, nothing else
/// new), which the command rolls back (#se-any-result-whose-solve-is-worse): every curve and point
/// kept and none made, and the constraints the case's and the merge's coincidences ([`restored`]).
/// Its places aren't checked, as [`rolled_back_worse`] doesn't: a merge from apart's solve that
/// finds a constraint redundant has already moved the merged ends, which the command's rollback,
/// which the harness doesn't run, puts back. Anything else is a difference.
fn implied_on(p: &Prepared, theirs: Option<&Theirs>) -> Option<String> {
    let (Edit::Merge { points }, SilicoSide::Edited(s), Some(Theirs::Edited(fc))) =
        (&p.edit, &p.silico, theirs)
    else {
        return None;
    };
    s.ours.outcome.as_ref().ok()?;
    let shape = Shape::of(&p.sketch);
    let kept = points.first()?;
    let as_merged = |id: &str| -> String {
        if points.iter().any(|q| q == id) {
            kept.clone()
        } else {
            id.to_owned()
        }
    };
    // The `on`s Silico's merge removed that, merged, hold an end of their own curve.
    let dropped: Vec<&str> = s
        .edited
        .removed
        .iter()
        .map(ElementId::as_str)
        .filter(|id| {
            p.sketch
                .constraints
                .iter()
                .find(|k| k.id.as_str() == *id)
                .is_some_and(|k| {
                    let Form::On { point, curve } = &k.form else {
                        return false;
                    };
                    let (Some(point), Some(curve)) = (point.element(), curve.element()) else {
                        return false;
                    };
                    shape.members.get(curve.as_str()).is_some_and(|m| {
                        matches!(m.kind, "line" | "arc")
                            && [1, 2]
                                .iter()
                                .filter_map(|pos| m.at.get(pos))
                                .any(|q| as_merged(q) == as_merged(point.as_str()))
                    })
                })
        })
        .collect();
    let [on] = dropped[..] else {
        return None;
    };
    // FreeCAD's PointOnObject for it, by its name, from 1, and the solve's new lists.
    let index = fc
        .constraints
        .iter()
        .position(|c| c.kind == "PointOnObject" && c.name == fc_name(on))?
        + 1;
    let new = |after: &[usize], before: &[usize]| -> Vec<usize> {
        after
            .iter()
            .filter(|i| !before.contains(i))
            .copied()
            .collect()
    };
    let (b, a) = (&fc.before, &fc.after);
    (b.code == 0
        && a.code == -2
        && new(&a.redundant, &b.redundant) == [index]
        && new(&a.conflicting, &b.conflicting).is_empty()
        && new(&a.malformed, &b.malformed).is_empty()
        && restored(p, theirs, false))
    .then(|| {
        format!(
            "a merge that drops the `on` {on} it makes hold its own curve's end, as implied: Silico's merge removes it ({NOTE}#se-an-on-the-merge-makes-hold), where FreeCAD's keeps it, its solve finding it redundant, which its Coincident command rolls back (#se-any-result-whose-solve-is-worse)"
        )
    })
}

/// Whether FreeCAD's merge, refused for a worse solve, is the measured one for Silico's
/// [`Rule::MergeSolveWorse`]. FreeCAD's solve from the points apart: constraints found
/// redundant (-2), nothing newly conflicting or malformed, and every constraint Silico's
/// refusal names among those FreeCAD newly finds redundant (by its name, `s_` and the ID), so
/// a redundancy of other constraints isn't taken for it; or found conflicting (-3), nothing
/// newly malformed, and every constraint Silico's refusal names among those FreeCAD newly finds
/// redundant or conflicting. And, for points merged from apart, FreeCAD's solve of the same
/// merge from Silico's start, the kept point's place ([`FreecadEdited::placed`]), worse in one
/// of the same two ways by the same constraints: a solve that's clean from where Silico's
/// starts says Silico's refusal is wrong, whatever FreeCAD's own start gives (the merge's
/// solve is a function of where it starts, #se-the-first-point-the-request-names). Either code
/// by the named constraints agrees: both refuse the merge as worse than the sketch before it
/// (the sweeps' edit_169_486, FreeCAD's -3 in 3 of 3 runs alone and its nights' sweeps,
/// conflicting [3, 6, 10, 14, 15]; it has no placed solve, so only FreeCAD's own start is
/// compared there). edit_175_299 and edit_158_347, once measured here as -3 (a symmetric
/// conflicting and every other constraint redundant), are collapsed symmetries: Silico's solve
/// left the pair a few ulps apart and its load diagnosed there, as FreeCAD's solve after its
/// coincidence does, each reading every row dependent. Silico refuses them as collapsed now, and
/// FreeCAD's form, the symmetric conflicting beside every other constraint redundant, is
/// [`measured_rollback`]'s (-3, with constraints redundant beside the conflict).
fn redundant_as_named(p: &Prepared, theirs: Option<&Theirs>) -> bool {
    let (SilicoSide::Refused(r), Some(Theirs::Edited(fc))) = (&p.silico, theirs) else {
        return false;
    };
    let b = &fc.before;
    let new = |after: &[usize], before: &[usize]| -> Vec<usize> {
        after
            .iter()
            .filter(|i| !before.contains(i))
            .copied()
            .collect()
    };
    let names = |indices: Vec<usize>| -> BTreeSet<String> {
        indices
            .into_iter()
            .filter_map(|i| i.checked_sub(1).and_then(|i| fc.constraints.get(i)))
            .map(|c| c.name.trim_start_matches("s_").to_owned())
            .collect()
    };
    // Whether a solve of the merge is worse than the sketch's before it by the constraints
    // Silico names.
    let worse_as_named = |a: &Diagnosis| {
        let (redundant, conflicting) = (
            new(&a.redundant, &b.redundant),
            new(&a.conflicting, &b.conflicting),
        );
        let named: BTreeSet<String> = match a.code {
            -2 if conflicting.is_empty() => names(redundant),
            -3 if !conflicting.is_empty() => names(redundant)
                .union(&names(conflicting))
                .cloned()
                .collect(),
            _ => return false,
        };
        new(&a.malformed, &b.malformed).is_empty()
            && !r.elements.is_empty()
            && r.elements.iter().all(|id| named.contains(id))
    };
    worse_as_named(&fc.after)
        && fc.placed.as_ref().is_none_or(|placed| {
            worse_as_named(&placed.solve)
                || (placed.solve.code == 0
                    && tangent_chord(p).is_some_and(|c| c.collapsed(&placed.geometry).is_some()))
        })
}

/// A line a merge would make a chord of the arc it's tangent to at one end
/// ([`tangent_chord`]): the line, the arc, and the tangency, by ID, and the line's and the
/// arc's places in the model's geometry.
struct TangentChord {
    line: String,
    arc: String,
    tangent: String,
    line_at: usize,
    arc_at: usize,
}

impl TangentChord {
    /// How long the line is in `geometry`, FreeCAD's in the model's order, where the chord it
    /// is keeps its tangency within the comparison's tolerance for a point's place: its far
    /// end, on the arc's circle, off the line's tangent there by at most 1e-8 mm. That is its
    /// length squared over the circle's diameter, never its length: a tangency holds a chord's
    /// far end only to the second order, so FreeCAD's solve, which takes a residual of 1e-10 as
    /// solved, ends with the line up to 3.6e-5 mm long and that end 9.3e-11 mm off
    /// (`edit_265_143`, its arc's radius 6.956; `edit_255_49`'s 1.0e-10; 60 runs each). None for
    /// a line longer than that.
    fn collapsed(&self, geometry: &[FcGeometry]) -> Option<f64> {
        let length = curve_length(geometry.get(self.line_at)?)?;
        let radius = geometry.get(self.arc_at)?.radius?;
        (length * length / (2.0 * radius) <= sketch::TOLERANCE).then_some(length)
    }
}

/// For a merge Silico refuses as finding one constraint redundant, the `tangent_at` of a line
/// and an arc at an end they share, where the merge joins their other ends too: a line tangent
/// to a circle meets it only at the contact, so no solution leaves that line any length
/// (`edit_255_49`, `edit_265_143`; #se-a-merge-freecad-makes-by-collapsing).
fn tangent_chord(p: &Prepared) -> Option<TangentChord> {
    let (Edit::Merge { points }, SilicoSide::Refused(r)) = (&p.edit, &p.silico) else {
        return None;
    };
    let [tangent] = &r.elements[..] else {
        return None;
    };
    let k = p
        .sketch
        .constraints
        .iter()
        .find(|k| k.id.as_str() == tangent)?;
    let Form::TangentAt { a, b, at, .. } = &k.form else {
        return None;
    };
    let shape = Shape::of(&p.sketch);
    let (a, b, at) = (a.element()?, b.element()?, at.element()?);
    let kind = |id: &ElementId| shape.members.get(id.as_str()).map(|m| m.kind);
    let (line, arc) = match (kind(a)?, kind(b)?) {
        ("line", "arc") => (a, b),
        ("arc", "line") => (b, a),
        _ => return None,
    };
    // Each one's end that isn't the contact, as the merge names it.
    let far = |curve: &ElementId| -> Option<&String> {
        let m = shape.members.get(curve.as_str())?;
        let (start, end) = (m.at.get(&1)?, m.at.get(&2)?);
        let far = if start == at.as_str() { end } else { start };
        if points.contains(far) {
            points.first()
        } else {
            Some(far)
        }
    };
    let index = |id: &ElementId| p.model.elements.iter().position(|e| e == id.as_str());
    (far(line)? == far(arc)?).then_some(TangentChord {
        line: line.as_str().to_owned(),
        arc: arc.as_str().to_owned(),
        tangent: tangent.clone(),
        line_at: index(line)?,
        arc_at: index(arc)?,
    })
}

/// Why Silico's merge, made, is the note's where FreeCAD's Coincident command rolls it back
/// for a conflict or a failure only its own start makes: points merged from apart, which
/// Silico's solve, from the kept point's place (#se-the-first-point-the-request-names), takes
/// clean, where FreeCAD's, from the points apart, finds constraints conflicting (-3) where its
/// solve before didn't, or fails (-1, `edit_246_225`: nothing newly redundant, conflicting, or
/// malformed, and its places as drawn), and its solve of the same merge from the kept point's
/// place is clean (no code, and nothing redundant, conflicting, or malformed that the solve
/// before didn't find), with Silico's degrees of freedom. A merged point at a double root, such
/// as a tangent contact, which each solver reaches within its convergence
/// (#se-so-does-any-refusal-of-the; `edit_90_328`, measured by Worker 1, 2026-10-30); or a start
/// from which none of FreeCAD's solvers, DogLeg then LM, BFGS, and SQP, reaches the solution
/// (`edit_246_225`, 2026-12-17).
/// Or, where FreeCAD's solve from the kept point's place isn't clean either, or its sketch can't
/// be drawn there, its solve of the merge from Silico's own answer is, and leaves every place
/// where Silico put it: Silico's answer is one by FreeCAD's own solver, which reaches it from
/// neither start (#se-a-merge-freecads-start-hides; `edit_105_133` and `edit_335_5`).
/// Places aren't compared otherwise: from the same start, the two solvers settle an
/// under-constrained sketch's free places each its own way (docs/ports/sketcher.md:51; in
/// `edit_90_328` the rectangle lands at x = -2.98 in Silico's and -5.19 in FreeCAD's), as for any
/// merge from apart (#se-the-first-point-the-request-names). Anything else is a difference.
fn started_otherwise(p: &Prepared, theirs: Option<&Theirs>) -> Option<(String, &'static str)> {
    let (
        Edit::Merge { .. },
        SilicoSide::Edited(s),
        Some(Theirs::Edited(fc)),
        Plan::Run { job, .. },
    ) = (&p.edit, &p.silico, theirs, &p.plan)
    else {
        return None;
    };
    s.ours.outcome.as_ref().ok()?;
    merged_apart(p)?;
    let new = |after: &[usize], before: &[usize]| after.iter().any(|i| !before.contains(i));
    let b = &fc.before;
    let (as_well, anchor) = if fc
        .placed
        .as_ref()
        .is_some_and(|placed| clean_as_silicos(s, fc, placed))
    {
        (
            "its solve of the same merge from the kept point's place is clean too (#se-so-does-any-refusal-of-the)",
            "se-so-does-any-refusal-of-the",
        )
    } else if let FreecadEdit::Merge {
        answer: Some(answer),
        ..
    } = &job.edit
        && answer_taken(s, fc, answer)
    {
        (
            "its solve of the same merge from Silico's answer is clean and leaves every place there (#se-a-merge-freecads-start-hides)",
            "se-a-merge-freecads-start-hides",
        )
    } else {
        return None;
    };
    let a = &fc.after;
    // Conflicting (-3, `edit_90_328`), or failing (-1, `edit_246_225`) with nothing newly
    // redundant, conflicting, or malformed and every place as drawn, as a failed solve leaves
    // them ([`rolled_back`]).
    let how = if a.code == -3 && new(&a.conflicting, &b.conflicting) {
        "finds constraints conflicting"
    } else if a.code == -1
        && !new(&a.redundant, &b.redundant)
        && !new(&a.conflicting, &b.conflicting)
        && !new(&a.malformed, &b.malformed)
        && rolled_back(p, theirs)
    {
        "fails"
    } else {
        return None;
    };
    Some((
        format!(
            "points merged from apart, whose solve Silico takes clean from the kept point's place ({NOTE}#se-the-first-point-the-request-names), where FreeCAD's, from the points apart, {how}, which its Coincident command rolls back (#se-any-result-whose-solve-is-worse); {as_well}"
        ),
        anchor,
    ))
}

/// Whether FreeCAD's `solve` is clean, nothing redundant, conflicting, or malformed that the
/// case's own solve didn't find, at Silico's degrees of freedom.
fn clean_as_silicos(s: &SilicoEdited, fc: &FreecadEdited, solve: &PlacedSolve) -> bool {
    let new = |after: &[usize], before: &[usize]| after.iter().any(|i| !before.contains(i));
    let (b, d) = (&fc.before, &solve.solve);
    b.code == 0
        && d.code == 0
        && !new(&d.redundant, &b.redundant)
        && !new(&d.conflicting, &b.conflicting)
        && !new(&d.malformed, &b.malformed)
        && d.dof == s.ours.dofs
}

/// Whether FreeCAD's own solve takes Silico's answer as one: the sketch drawn at it, as
/// `answer` has it, solves clean and stays where it was drawn.
fn answer_taken(s: &SilicoEdited, fc: &FreecadEdited, answer: &[FreecadGeometry]) -> bool {
    fc.answered.as_ref().is_some_and(|answered| {
        clean_as_silicos(s, fc, answered) && left_where_drawn(answer, &answered.geometry)
    })
}

/// Whether each of `geometry`, FreeCAD's after a solve, is where `drawn` drew it, in order:
/// every place, and a round's radius, within the comparison's tolerance.
fn left_where_drawn(drawn: &[FreecadGeometry], geometry: &[FcGeometry]) -> bool {
    drawn.len() == geometry.len()
        && drawn.iter().zip(geometry).all(|(d, g)| {
            let at = |pos: &str, want: [f64; 2]| g.points.get(pos).is_some_and(|q| near(want, *q));
            let sized = |want: f64| {
                g.radius
                    .is_some_and(|r| (r - want).abs() <= sketch::TOLERANCE)
            };
            match *d {
                FreecadGeometry::Point { at: want } => at("1", want),
                FreecadGeometry::Line { start, end } => at("1", start) && at("2", end),
                FreecadGeometry::Circle { center, radius } => at("3", center) && sized(radius),
                FreecadGeometry::Arc {
                    center,
                    radius,
                    from,
                    to,
                } => {
                    let end = |angle: f64| {
                        [
                            center[0] + radius * libm::cos(angle),
                            center[1] + radius * libm::sin(angle),
                        ]
                    };
                    at("3", center) && sized(radius) && at("1", end(from)) && at("2", end(to))
                }
            }
        })
}

/// Whether FreeCAD's merge of `p` failed its solve (-1, where the sketch before it solved)
/// and is rolled back to just what it was before, as its Coincident command does
/// (#se-any-result-whose-solve-is-worse, #se-so-does-any-refusal-of-the): its geometry where the
/// case drew it, every curve and point kept and none made, each place, radius, and construction as
/// drawn; and its constraints the case's, as FreeCAD was given them, and the merge's coincidences,
/// which the rollback takes off. Anything else (a partial merge, a solve that moved something,
/// another failure) isn't the rollback.
pub fn rolled_back(p: &Prepared, theirs: Option<&Theirs>) -> bool {
    matches!(theirs, Some(Theirs::Edited(fc)) if fc.before.code == 0 && fc.after.code == -1)
        && restored(p, theirs, true)
}

/// Whether FreeCAD's merge of `p` fails its solve (-1), nothing newly redundant, conflicting, or
/// malformed, once the solve its coincidence is added with had taken to 1e-7 mm or less a line
/// that Silico's refusal says its own solve does (`edit_322_208`'s n0000005, 2.2e-9 mm in
/// FreeCAD's and 2.3e-10 in Silico's; #se-a-line-the-solve-shortens-to): a worse solve its
/// Coincident command rolls back ([`rolled_back_worse`]), its places the collapse's, not the
/// case's.
fn failed_once_collapsed(p: &Prepared, theirs: Option<&Theirs>) -> bool {
    let (Some(Theirs::Edited(fc)), SilicoSide::Edited(s)) = (theirs, &p.silico) else {
        return false;
    };
    let Err(refused) = &s.ours.outcome else {
        return false;
    };
    let new = |after: &[usize], before: &[usize]| after.iter().any(|i| !before.contains(i));
    let (b, a) = (&fc.before, &fc.after);
    let collapsed = p.model.elements.iter().zip(&fc.geometry).any(|(id, g)| {
        g.kind == "line"
            && refused.elements().contains(id)
            && curve_length(g).is_some_and(|l| l <= LENGTH_TOLERANCE)
    });
    a.code == -1
        && !new(&a.redundant, &b.redundant)
        && !new(&a.conflicting, &b.conflicting)
        && !new(&a.malformed, &b.malformed)
        && collapsed
        && rolled_back_worse(p, theirs)
}

/// Whether FreeCAD's merge's solve is worse than before in one of the two ways measured
/// besides a failure (#se-so-does-any-refusal-of-the): constraints found redundant (-2,
/// `edit_44_310`) and none newly conflicting or malformed, or found conflicting (-3, `edit_45_243`)
/// and none newly malformed, with constraints newly redundant beside them or not (`edit_228_451`
/// and `edit_231_130`, 9 of 9 runs alone and their nights' runs; `edit_44_310`, `edit_52_493`,
/// `edit_78_227`, `edit_84_352`, and `edit_121_137` in some runs): either way the merge's solve
/// is worse, which its Coincident command rolls back (#se-any-result-whose-solve-is-worse), as
/// Silico's refusal does.
fn measured_rollback(fc: &FreecadEdited) -> bool {
    let new = |after: &[usize], before: &[usize]| after.iter().any(|i| !before.contains(i));
    let (b, a) = (&fc.before, &fc.after);
    let (redundant, conflicting, malformed) = (
        new(&a.redundant, &b.redundant),
        new(&a.conflicting, &b.conflicting),
        new(&a.malformed, &b.malformed),
    );
    !malformed
        && match a.code {
            -2 => redundant && !conflicting,
            -3 => conflicting,
            _ => false,
        }
}

/// Whether FreeCAD's merge of `p` made a solve worse than the one before it (a code other
/// than 0, or a constraint redundant, conflicting, or malformed that wasn't), which its
/// Coincident command rolls back (#se-any-result-whose-solve-is-worse), with nothing else of the
/// sketch changed: every curve and point kept and none made, and the constraints the case's and the
/// merge's coincidences ([`restored`]). Its places aren't checked: a solve that finds a constraint
/// redundant (-2) can still move the geometry, which the command's rollback then puts back, and the
/// harness doesn't run the command, only FreeCAD's merge and solve.
pub fn rolled_back_worse(p: &Prepared, theirs: Option<&Theirs>) -> bool {
    let Some(Theirs::Edited(fc)) = theirs else {
        return false;
    };
    let new = |after: &[usize], before: &[usize]| after.iter().any(|i| !before.contains(i));
    let (b, a) = (&fc.before, &fc.after);
    let worse = b.code == 0
        && (a.code != 0
            || new(&a.conflicting, &b.conflicting)
            || new(&a.redundant, &b.redundant)
            || new(&a.malformed, &b.malformed));
    worse && restored(p, theirs, false)
}

/// Whether FreeCAD's merge of `p`, rolled back, gives back just the sketch as it was: each
/// curve and point kept and none made, and, if `places`, each place, radius, and
/// construction as drawn; and its constraints the case's, as FreeCAD was given them, with
/// their values (a reference's only if `places`, [`kept_but_merged`]), and the merge's
/// coincidences, which the rollback takes off.
fn restored(p: &Prepared, theirs: Option<&Theirs>, places: bool) -> bool {
    matches!(theirs, Some(Theirs::Edited(fc)) if kept_but_merged(p, fc, places))
}

/// Whether FreeCAD's merge of `p`, `fc`, kept every curve and point and made none, and, if
/// `places`, each place, radius, and construction as drawn; and has the case's constraints, as
/// FreeCAD was given them, with their values, and the merge's coincidences: a merge made, its
/// solve aside, or rolled back, its coincidences not yet taken off ([`restored`]). A reference
/// dimension's value is compared only with `places`: references are left out of FreeCAD's
/// solves, and the harness reports each one's value measured from FreeCAD's geometry after the
/// edit (`reference_value` in oracle.py, #se-references-left-out), geometry that the solve
/// `SketchObjectPy::addConstraint` runs moves before the harness's own solve finds the merge
/// worse, a merge the Coincident command would roll back. So where
/// the merge moved the geometry, a reference measures the moved geometry, not the case's
/// (`edit_247_350`: a reference length of 33.593 read 14.982 once the merge moved the line's
/// end). With `places`, the geometry is the case's to 1e-8 mm, and so is what a reference
/// measures.
fn kept_but_merged(p: &Prepared, fc: &FreecadEdited, places: bool) -> bool {
    let Plan::Run { job, .. } = &p.plan else {
        return false;
    };
    let FreecadEdit::Merge { coincidences, .. } = &job.edit else {
        return false;
    };
    let shape = Shape::of(&p.sketch);
    let drawn = |g: &FcGeometry| as_drawn(p, &shape, fc, g);
    let ids = |list: &[FcGeometry]| list.iter().map(|g| g.id).collect::<Vec<_>>();
    if ids(&fc.geometry) != fc.ids_before
        || ids(&fc.edited) != fc.ids_before
        || (places && !(fc.geometry.iter().all(drawn) && fc.edited.iter().all(drawn)))
    {
        return false;
    }
    // Each constraint by what it is, and its value where FreeCAD was given one.
    type Made = ((String, Vec<[i32; 2]>, bool, String), Option<f64>);
    let mut given: Vec<Made> = job
        .constraints
        .iter()
        .map(|c| {
            let key = (
                c.kind.to_owned(),
                pairs(c.kind, &c.ints),
                c.driving,
                c.name.clone().unwrap_or_default(),
            );
            (key, c.value)
        })
        .chain(coincidences.iter().map(|&[g1, p1, g2, p2]| {
            let key = (
                "Coincident".to_owned(),
                vec![[g1, p1], [g2, p2]],
                true,
                String::new(),
            );
            (key, None)
        }))
        .collect();
    let mut found: Vec<Made> = fc
        .constraints
        .iter()
        .map(|c| {
            let key = (c.kind.clone(), c.refs.clone(), c.driving, c.name.clone());
            (key, Some(c.value))
        })
        .collect();
    given.sort_by(|a, b| a.0.cmp(&b.0));
    found.sort_by(|a, b| a.0.cmp(&b.0));
    given.len() == found.len()
        && given.iter().zip(&found).all(|((key, want), (got, value))| {
            // A reference's value is the geometry's, which only `places` holds as drawn.
            let driving = key.2;
            key == got
                && match (want, value) {
                    (Some(want), Some(value)) if driving || places => {
                        (want - value).abs() <= VALUE_TOLERANCE
                    }
                    _ => true,
                }
        })
}

/// Whether FreeCAD's geometry `g` (after a merge's edit, `fc`) is where `p`'s case drew it:
/// the member of its ID before the edit, each of its places, its radius, its kind, and its
/// construction, within 1e-8 mm.
fn as_drawn(p: &Prepared, shape: &Shape, fc: &FreecadEdited, g: &FcGeometry) -> bool {
    let Some(member) = fc
        .ids_before
        .iter()
        .position(|id| *id == g.id)
        .and_then(|i| p.model.elements.get(i))
    else {
        return false;
    };
    let Some(m) = shape.members.get(member) else {
        return false;
    };
    let places = g.points.iter().all(|(pos, at)| {
        // A lone point's one place is itself ([`Shape::of`]).
        let point = pos.parse::<i32>().ok().and_then(|pos| m.at.get(&pos));
        point
            .and_then(|q| shape.points.get(q))
            .is_some_and(|q| near(*q, *at))
    });
    let radius = match (g.radius, shape.radii.get(member)) {
        (Some(r), Some(drawn)) => (r - drawn).abs() <= sketch::TOLERANCE,
        (None, None) => true,
        _ => false,
    };
    g.kind == m.kind && places && radius && g.construction == m.construction
}

/// A place of FreeCAD's model: a geometry index and a position.
type Place = (i32, i32);

/// The vertex FreeCAD's Delete is on (the job's geometry and position), and every other place
/// of FreeCAD's model joined to it before the edit.
fn vertex_deleted(p: &Prepared) -> Option<(Place, Vec<Place>)> {
    let Plan::Run { job, .. } = &p.plan else {
        return None;
    };
    let FreecadEdit::VertexDelete { geometry, position } = job.edit else {
        return None;
    };
    let vertex = (geometry, position);
    let others = p
        .model
        .places
        .values()
        .find(|places| places.contains(&vertex))
        .map(|places| places.iter().copied().filter(|q| *q != vertex).collect())
        .unwrap_or_default();
    Some((vertex, others))
}

/// Whether the vertex FreeCAD's Delete is on is shared in its model: joined to another place
/// (a coincidence there).
fn vertex_shared(p: &Prepared) -> bool {
    vertex_deleted(p).is_some_and(|(_, others)| !others.is_empty())
}

/// Whether FreeCAD's Delete on the job's vertex did what the note says
/// (#se-freecad-s-gui-delete-on-a to #se-on-any-curve-s-end-it, #se-that-one-curve-s-end-leaves):
/// every geometry kept where the case drew it, nothing made, and that end joined to none of the
/// places it was joined to any more.
fn vertex_unjoined(p: &Prepared, fc: &FreecadEdited) -> bool {
    let Some(((g, pos), others)) = vertex_deleted(p) else {
        return false;
    };
    let shape = Shape::of(&p.sketch);
    let ids = |list: &[FcGeometry]| list.iter().map(|g| g.id).collect::<Vec<_>>();
    let joins = Joins::of(fc);
    ids(&fc.edited) == fc.ids_before
        && fc.edited.iter().all(|e| as_drawn(p, &shape, fc, e))
        && others.iter().all(|other| !joins.joined((g, pos), *other))
}

/// The ID FreeCAD gave the case's member `member` before the edit, by its index in the model.
fn id_before(p: &Prepared, fc: &FreecadEdited, member: &str) -> Option<i64> {
    let i = p.model.elements.iter().position(|e| e == member)?;
    fc.ids_before.get(i).copied()
}

/// `member`'s FreeCAD geometry after its last solve, by the ID it had before the edit.
fn solved_geometry<'a>(
    p: &Prepared,
    fc: &'a FreecadEdited,
    member: &str,
) -> Option<&'a FcGeometry> {
    let id = id_before(p, fc, member)?;
    fc.geometry.iter().find(|g| g.id == id)
}

/// How long FreeCAD's merge of `p`, `fc`, leaves the line `line`, where it makes the merge by
/// taking that line to 1e-7 mm or less (#se-a-merge-freecad-makes-by-collapsing): its solve
/// clean (0), its coincidences made at one place ([`merged_by_freecad`]), every curve and point
/// kept and none made, the case's constraints and the merge's coincidences ([`kept_but_merged`]),
/// and `line` a line its solve leaves 1e-7 mm or less. None otherwise.
fn collapsed_by_freecad(p: &Prepared, fc: &FreecadEdited, line: &str) -> Option<f64> {
    let solved = solved_geometry(p, fc, line)?;
    if solved.kind != "line"
        || fc.after.code != 0
        || !merged_by_freecad(p, fc)
        || !kept_but_merged(p, fc, false)
    {
        return None;
    }
    curve_length(solved).filter(|l| *l <= LENGTH_TOLERANCE)
}

/// Whether FreeCAD's merge made its coincidences, each of the job's in FreeCAD's constraints
/// (or the end-to-end tangency the Coincident command puts in its place,
/// #se-tangency-substitution), and its solve put each pair's places at one place, within 1e-8 mm.
fn merged_by_freecad(p: &Prepared, fc: &FreecadEdited) -> bool {
    let Plan::Run { job, .. } = &p.plan else {
        return false;
    };
    let FreecadEdit::Merge { coincidences, .. } = &job.edit else {
        return false;
    };
    let place = |g: i32, pos: i32| {
        usize::try_from(g)
            .ok()
            .and_then(|i| fc.geometry.get(i))
            .and_then(|geo| geo.points.get(&pos.to_string()).copied())
    };
    coincidences.iter().all(|&[g1, p1, g2, p2]| {
        let made = fc.constraints.iter().any(|c| {
            matches!(c.kind.as_str(), "Coincident" | "Tangent")
                && (c.refs == [[g1, p1], [g2, p2]] || c.refs == [[g2, p2], [g1, p1]])
        });
        let together = match (place(g1, p1), place(g2, p2)) {
            (Some(a), Some(b)) => near(a, b),
            _ => false,
        };
        made && together
    })
}

/// For a line's extend by a length: its moving end, and the target Silico writes it at, as
/// `silico_core::extend` works it (#se-extend-built): the end moved along the line, away from the
/// other end, by the increment's share of the line's length, from the end's own coordinates.
fn written_end(edit: &Edit, before: &Shape) -> Option<(String, [f64; 2])> {
    let Edit::Extend { curve, end, by } = edit else {
        return None;
    };
    let member = before.members.get(curve).filter(|m| m.kind == "line")?;
    let silico_core::extend::By::Length(by) = by.silico().ok()? else {
        return None;
    };
    let (moving, other) = match end {
        ExtendEnd::Start => (1, 2),
        ExtendEnd::End => (2, 1),
    };
    let moving = member.at.get(&moving)?;
    let (p, q) = (
        *before.points.get(moving)?,
        *before.points.get(member.at.get(&other)?)?,
    );
    let along = by.mm() / libm::hypot(p[0] - q[0], p[1] - q[1]);
    Some((
        moving.clone(),
        [p[0] + (p[0] - q[0]) * along, p[1] + (p[1] - q[1]) * along],
    ))
}

/// The neighbour a line's extend by a length would leave with none, named in Silico's refusal
/// of it: a line from the moving end to the extend's target, within the gate's 1e-7 mm.
fn collapsed_at_target<'a>(p: &'a Prepared, before: &Shape) -> Option<&'a String> {
    let (end, target) = written_end(&p.edit, before)?;
    let SilicoSide::Refused(refusal) = &p.silico else {
        return None;
    };
    refusal.elements.iter().find(|e| {
        before.members.get(*e).is_some_and(|m| {
            m.kind == "line"
                && m.at.values().any(|q| *q == end)
                && m.at.values().any(|q| {
                    before.points.get(q).is_some_and(|q| {
                        libm::hypot(q[0] - target[0], q[1] - target[1]) <= LENGTH_TOLERANCE
                    })
                })
        })
    })
}

/// Whether FreeCAD's extend of an arc a whole turn or more wrapped its range, as the note
/// says (#se-extend-unchecked): its arc after the edit, before the solve, with the centre and
/// radius it had, its other end where it was, and its sweep the sweep it had plus the turn, less
/// whole turns, within 1e-8 mm along the arc.
fn range_wrapped(p: &Prepared, fc: &FreecadEdited) -> bool {
    let Edit::Extend { curve, by, end } = &p.edit else {
        return false;
    };
    let shape = Shape::of(&p.sketch);
    let drawn = |pos: i32| {
        shape
            .point(curve, pos)
            .and_then(|q| shape.points.get(q))
            .copied()
    };
    let (Some(c), Some(s), Some(e), Some(arc)) =
        (drawn(3), drawn(1), drawn(2), extend_geometry(p, fc))
    else {
        return false;
    };
    let at = |k: &str| arc.points.get(k).copied();
    let (Some(c2), Some(s2), Some(e2)) = (at("3"), at("1"), at("2")) else {
        return false;
    };
    // Each sweep as its ends' angles about the centre give it, a whole turn's ambiguity
    // left to the comparison: an arc whose ends meet sweeps 0 or a whole turn alike.
    let sweep = |c: [f64; 2], s: [f64; 2], e: [f64; 2]| {
        libm::atan2(e[1] - c[1], e[0] - c[0]) - libm::atan2(s[1] - c[1], s[0] - c[0])
    };
    let radius = libm::hypot(s[0] - c[0], s[1] - c[1]);
    let wrapped = libm::remainder(
        sweep(c2, s2, e2) - (sweep(c, s, e) + by.amount().to_radians()),
        TAU,
    );
    let on_circle =
        |q: [f64; 2]| (libm::hypot(q[0] - c2[0], q[1] - c2[1]) - radius).abs() <= sketch::TOLERANCE;
    // The end not extended stays where it was.
    let kept = match end {
        ExtendEnd::Start => near(e2, e),
        ExtendEnd::End => near(s2, s),
    };
    arc.kind == "arc"
        && kept
        && near(c2, c)
        && on_circle(s2)
        && on_circle(e2)
        && arc
            .radius
            .is_some_and(|r| (r - radius).abs() <= sketch::TOLERANCE)
        && radius * wrapped.abs() <= sketch::TOLERANCE
}

/// Whether FreeCAD's arc after its extend, before the solve, is the one the request names
/// (#se-extend-arcs): its centre, radius, and other end as drawn, and the end extended turned by
/// the request's angle about the centre (the start back, the end on), within 1e-8 mm.
fn arc_as_requested(p: &Prepared, fc: &FreecadEdited) -> bool {
    let Edit::Extend { curve, end, by } = &p.edit else {
        return false;
    };
    let shape = Shape::of(&p.sketch);
    let drawn = |pos: i32| {
        shape
            .point(curve, pos)
            .and_then(|q| shape.points.get(q))
            .copied()
    };
    let (Some(c), Some(s), Some(e), Some(arc)) =
        (drawn(3), drawn(1), drawn(2), extend_geometry(p, fc))
    else {
        return false;
    };
    let at = |k: &str| arc.points.get(k).copied();
    let (Some(c2), Some(s2), Some(e2)) = (at("3"), at("1"), at("2")) else {
        return false;
    };
    let radius = libm::hypot(s[0] - c[0], s[1] - c[1]);
    let turned = |q: [f64; 2], by: f64| {
        let angle = libm::atan2(q[1] - c[1], q[0] - c[0]) + by;
        [
            c[0] + radius * libm::cos(angle),
            c[1] + radius * libm::sin(angle),
        ]
    };
    let turn = by.amount().to_radians();
    let ends = match end {
        ExtendEnd::Start => near(s2, turned(s, -turn)) && near(e2, e),
        ExtendEnd::End => near(e2, turned(e, turn)) && near(s2, s),
    };
    arc.kind == "arc"
        && ends
        && near(c2, c)
        && arc
            .radius
            .is_some_and(|r| (r - radius).abs() <= sketch::TOLERANCE)
}

/// `member`'s FreeCAD geometry after the edit, before the solve, by the ID it had before.
fn edited_geometry<'a>(
    p: &Prepared,
    fc: &'a FreecadEdited,
    member: &str,
) -> Option<&'a FcGeometry> {
    let id = id_before(p, fc, member)?;
    fc.edited.iter().find(|g| g.id == id)
}

/// The geometry FreeCAD's edit made: what has an ID it hadn't before.
fn made_geometry(fc: &FreecadEdited) -> Vec<&FcGeometry> {
    fc.edited
        .iter()
        .filter(|g| !fc.ids_before.contains(&g.id))
        .collect()
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() <= sketch::TOLERANCE && (a[1] - b[1]).abs() <= sketch::TOLERANCE
}

/// Whether FreeCAD's split of circle `curve` at one position made what the note says
/// (#se-a-circle-gives-one-arc-from): one arc in the circle's place (its ID, centre and radius),
/// nothing more, opening at the position's projection onto the circle, its start and end at one
/// place and not joined.
fn circle_opened(p: &Prepared, fc: &FreecadEdited, curve: &str) -> bool {
    let shape = Shape::of(&p.sketch);
    let (Some(arc), Some(centre), Some(radius)) = (
        edited_geometry(p, fc, curve),
        shape.point(curve, 3).and_then(|c| shape.points.get(c)),
        shape.radii.get(curve),
    ) else {
        return false;
    };
    let at = |k: &str| arc.points.get(k).copied();
    let (Some(start), Some(end), Some(c)) = (at("1"), at("2"), at("3")) else {
        return false;
    };
    let Some(g) = fc
        .geometry
        .iter()
        .position(|solved| solved.id == arc.id)
        .and_then(|i| i32::try_from(i).ok())
    else {
        return false;
    };
    // It opens at the split position's projection onto the circle
    // (#se-a-circle-gives-one-arc-from).
    let opens = match &p.edit {
        Edit::Split { at, .. } => at
            .first()
            .and_then(|q| projection(&shape, curve, *q))
            .is_some_and(|q| near(start, q)),
        _ => false,
    };
    arc.kind == "arc"
        && opens
        && made_geometry(fc).is_empty()
        && near(start, end)
        && near(c, *centre)
        && arc
            .radius
            .is_some_and(|r| (r - radius).abs() <= sketch::TOLERANCE)
        && !Joins::of(fc).joined((g, 1), (g, 2))
}

/// Whether FreeCAD's split of `curve` made what the note says (#se-split-position): two pieces of
/// its kind (a circle's arcs), the one keeping its ID and one new, which meet, an end of each, at
/// each split position's projection onto the curve; a line's or an arc's far ends where they
/// were, and an arc's pieces about its centre with its radius.
fn split_at_projections(p: &Prepared, fc: &FreecadEdited, curve: &str) -> bool {
    let Edit::Split { at, .. } = &p.edit else {
        return false;
    };
    let shape = Shape::of(&p.sketch);
    let Some(kind) = shape.members.get(curve).map(|m| match m.kind {
        "circle" => "arc",
        other => other,
    }) else {
        return false;
    };
    let (Some(kept), [made]) = (edited_geometry(p, fc, curve), &made_geometry(fc)[..]) else {
        return false;
    };
    let ends = |g: &FcGeometry| -> Vec<[f64; 2]> {
        ["1", "2"]
            .iter()
            .filter_map(|k| g.points.get(*k).copied())
            .collect()
    };
    let meet = |q: [f64; 2]| {
        ends(kept).iter().any(|e| near(*e, q)) && ends(made).iter().any(|e| near(*e, q))
    };
    let drawn = |pos: i32| {
        shape
            .point(curve, pos)
            .and_then(|q| shape.points.get(q))
            .copied()
    };
    let at_pos = |g: &FcGeometry, k: &str, want: Option<[f64; 2]>| matches!((g.points.get(k), want), (Some(a), Some(b)) if near(*a, b));
    // A line's or an arc's far ends where they were: the kept piece from the curve's start,
    // the new one to its end. An arc's pieces, and a circle's, on its circle.
    let far_ends = shape.members.get(curve).is_some_and(|m| m.kind == "circle")
        || (at_pos(kept, "1", drawn(1)) && at_pos(made, "2", drawn(2)));
    let on_circle = kind != "arc"
        || [kept, made].iter().all(|g| {
            at_pos(g, "3", drawn(3))
                && matches!((g.radius, shape.radii.get(curve)), (Some(r), Some(want)) if (r - want).abs() <= sketch::TOLERANCE)
        });
    kept.kind == kind
        && made.kind == kind
        && far_ends
        && on_circle
        && !at.is_empty()
        && at
            .iter()
            .all(|position| projection(&shape, curve, *position).is_some_and(meet))
}

/// Whether FreeCAD's trim of the lone point `point` deleted it, as the note says 1.1.3 does
/// (#se-what-may-be-trimmed): it's gone, and every other geometry is kept where the case drew it,
/// nothing made.
fn deleted_alone(p: &Prepared, fc: &FreecadEdited, point: &str) -> bool {
    let Some(i) = p.model.elements.iter().position(|e| e == point) else {
        return false;
    };
    let Some(&gone) = fc.ids_before.get(i) else {
        return false;
    };
    let left: BTreeSet<i64> = fc.edited.iter().map(|g| g.id).collect();
    let kept: BTreeSet<i64> = fc
        .ids_before
        .iter()
        .copied()
        .filter(|id| *id != gone)
        .collect();
    let shape = Shape::of(&p.sketch);
    left == kept && fc.edited.iter().all(|g| as_drawn(p, &shape, fc, g))
}

/// A trim's curves within decision 6's band of tangency to the trimmed one: Silico counts a
/// contact within 1e-7 mm as a cut, FreeCAD 1.1.3's intersector one within 1e-12
/// (#se-where-trim-finds-intersections), so the two may cut the trimmed curve at different places.
#[derive(Debug)]
struct Band {
    /// The trimmed curve.
    trimmed: String,
    /// Each curve in the band, and its gap from tangent, in mm.
    near: BTreeMap<String, f64>,
}

impl Band {
    /// The note's excuse for each curve in the band.
    fn excuses(&self) -> Vec<String> {
        self.near
            .iter()
            .map(|(other, gap)| {
                format!(
                    "{other} is {gap:e} mm from tangent to {}: Silico's trim counts that contact as a cut, FreeCAD 1.1.3's doesn't (decision 6, {NOTE}#se-where-trim-finds-intersections); the two curves, the trimmed one's pieces, their points, and what names them aren't compared",
                    self.trimmed
                )
            })
            .collect()
    }
}

/// For a trim, the curves whose gap from the trimmed one, as a tangency, is in decision 6's
/// band (#se-where-trim-finds-intersections), if any is.
fn contact_band(p: &Prepared) -> Option<Band> {
    let Edit::Trim { curve, .. } = &p.edit else {
        return None;
    };
    let shape = Shape::of(&p.sketch);
    let trimmed = Geometry2::of(&shape, curve)?;
    let near: BTreeMap<String, f64> = shape
        .members
        .keys()
        .filter(|id| *id != curve)
        .filter_map(|other| {
            let gap = tangency_gap(trimmed, Geometry2::of(&shape, other)?)?;
            (gap > 1e-12 && gap <= LENGTH_TOLERANCE).then(|| (other.clone(), gap))
        })
        .collect();
    (!near.is_empty()).then(|| Band {
        trimmed: curve.clone(),
        near,
    })
}

#[derive(Clone, Copy)]
enum Geometry2 {
    Line([f64; 2], [f64; 2]),
    Round([f64; 2], f64),
}

impl Geometry2 {
    /// `id`'s carrier in `shape`: a line through its ends, or a round's circle.
    fn of(shape: &Shape, id: &str) -> Option<Geometry2> {
        let m = shape.members.get(id)?;
        let at = |pos: i32| m.at.get(&pos).and_then(|p| shape.points.get(p)).copied();
        match m.kind {
            "line" => Some(Geometry2::Line(at(1)?, at(2)?)),
            "arc" | "circle" => Some(Geometry2::Round(at(3)?, *shape.radii.get(id)?)),
            _ => None,
        }
    }
}

/// How far `a` and `b` are from tangent, as decision 6 measures a contact
/// (#se-where-trim-finds-intersections): a line's distance from a round's centre less its
/// radius; two rounds' distance apart less the sum of their radii, or their difference,
/// whichever is nearer (0 for two on one circle). None for two lines, which only cross.
fn tangency_gap(a: Geometry2, b: Geometry2) -> Option<f64> {
    match (a, b) {
        (Geometry2::Line(p, q), Geometry2::Round(c, r))
        | (Geometry2::Round(c, r), Geometry2::Line(p, q)) => {
            let (ux, uy) = (q[0] - p[0], q[1] - p[1]);
            let off = (ux * (c[1] - p[1]) - uy * (c[0] - p[0])).abs() / libm::hypot(ux, uy);
            Some((off - r).abs())
        }
        (Geometry2::Round(c, r), Geometry2::Round(d, q)) => {
            let apart = libm::hypot(d[0] - c[0], d[1] - c[1]);
            Some(((apart - (r + q)).abs()).min((apart - (r - q).abs()).abs()))
        }
        (Geometry2::Line(..), Geometry2::Line(..)) => None,
    }
}

/// Whether FreeCAD's sketch after its edit (before the last solve) has every point of every
/// geometry where the case drew it: what "leaves the sketch as it was" and "nothing moved"
/// say, checked whole, not at the extended end alone.
fn fc_untouched(p: &Prepared, fc: &FreecadEdited) -> bool {
    let shape = Shape::of(&p.sketch);
    fc.edited.len() == fc.ids_before.len()
        && fc.edited.iter().all(|g| {
            let member = fc
                .ids_before
                .iter()
                .position(|id| *id == g.id)
                .and_then(|i| p.model.elements.get(i))
                .and_then(|e| shape.members.get(e));
            let element = fc
                .ids_before
                .iter()
                .position(|id| *id == g.id)
                .and_then(|i| p.model.elements.get(i));
            let radius_kept = match (g.radius, element.and_then(|e| shape.radii.get(e))) {
                (Some(r), Some(was)) => (r - was).abs() <= sketch::TOLERANCE,
                (None, _) => true,
                (Some(_), None) => false,
            };
            radius_kept
                && member.is_some_and(|m| {
                    g.points.iter().all(|(pos, at)| {
                        pos.parse::<i32>()
                            .ok()
                            .and_then(|n| m.at.get(&n))
                            .and_then(|id| shape.points.get(id))
                            .is_some_and(|was| {
                                libm::hypot(at[0] - was[0], at[1] - was[1]) <= sketch::TOLERANCE
                            })
                    })
                })
        })
}

/// A place as a report shows it: to the nanometre (well inside the comparison's 1e-8 mm),
/// so the last bits of a solve, which can change run to run, don't change the report.
fn shown(at: [f64; 2]) -> [f64; 2] {
    at.map(|v| (v * 1e9).round() / 1e9 + 0.0)
}

/// Where FreeCAD 1.1.3's result isn't reproducible run to run, found by running the same case
/// in several FreeCAD runs (a harness limit, not the note's): its solver's path through an
/// under-determined system changes with the run.
enum Unreproducible {
    /// A line's drag FreeCAD takes to one of two frames by its process's state
    /// ([`FRAME_VARIES`]), where Silico's whole frame is the one recorded ([`frame_pinned`]:
    /// every point at both coordinates): no place or radius before the solve is compared, and after it only points neither solve moved;
    /// the constraints, the degrees of freedom, the diagnostics, and the outcome in full.
    Frame(String),
}

/// A line's extend whose drag FreeCAD 1.1.3 takes to one of two frames by its process's state,
/// not by the case, and Silico's frame, the other of them: every point its drag moved, by ID,
/// at both coordinates, as Silico's edited sketch has it before the solve.
struct FrameVaries {
    case: &'static str,
    moved: &'static [(&'static str, [f64; 2])],
}

/// The extends whose drag FreeCAD 1.1.3 takes to one of two frames run to run. `extend_146_424`
/// (#328, investigated 2026-11-16): the drag passes through the tail line's flip, and FreeCAD
/// orders its unknowns by memory address (docs/ports/sketcher.md:51), which picks the solution
/// it lands in, p0000012 at x 36.259989762 with the tangent arc a0000017's radius 4.877007391, or
/// at x 35.873736898 with radius 3.947421693, switching with unrelated state (sketches opened
/// before, constraints renamed, a centre's y one ulp off; its smallest reproduction is n0000005
/// horizontal, n0000013 parallel, and the tangent arc). FreeCAD gave the first in the night's
/// sweep and in runs alone, and the second in whole sweeps (2026-11-16, the CI VM). Silico's is
/// the second, every run, pinned here whole ([`frame_pinned`]): the seven points its drag moved
/// (the extend's `modified`), each coordinate within [`DRAG_BAND`] of the value recorded from
/// its edited sketch, so a change of Silico's frame is compared.
const FRAME_VARIES: &[FrameVaries] = &[FrameVaries {
    case: "extend_146_424",
    moved: &[
        ("p0000001", [-19.89140000000732, -0.6069999999994561]),
        ("p0000002", [54.388, -0.607]),
        ("p0000003", [54.38800000003654, 24.471]),
        ("p0000012", [35.87373689791268, -0.6069999999994561]),
        ("p0000015", [35.87373689791268, -4.554421692847473]),
        ("p0000016", [37.09852620417462, -0.801818706061701]),
        ("p0000030", [17.24830000001461, -0.6069999999994561]),
    ],
}];

/// Whether Silico's edited sketch, before the solve, is the frame `f` records: the same points
/// as the case's drawing, each moved one within [`DRAG_BAND`] of its recorded place in both
/// coordinates, and every other within it of where the case drew it. An arc's radius is its
/// centre's distance to its start, both points, so it's pinned with them. A circle's radius is
/// its own, and no entry's case has a circle (the entries' test holds them to that), so none is
/// pinned.
fn frame_pinned(p: &Prepared, s: &SilicoEdited, f: &FrameVaries) -> bool {
    let (drawn, edited) = (Shape::of(&p.sketch), Shape::of(&s.edited.sketch));
    let within = |a: [f64; 2], b: [f64; 2]| {
        (a[0] - b[0]).abs() <= DRAG_BAND && (a[1] - b[1]).abs() <= DRAG_BAND
    };
    let same_points = drawn.points.keys().eq(edited.points.keys());
    let placed =
        edited.points.iter().all(
            |(id, at)| match f.moved.iter().find(|(moved, _)| moved == id) {
                Some((_, recorded)) => within(*at, *recorded),
                None => drawn.points.get(id).is_some_and(|d| within(*at, *d)),
            },
        );
    same_points && placed
}

/// How far apart the two sides' points a line's drag moved may be, in mm, before the solve
/// and after it:
/// FreeCAD 1.1.3's drag lands short of its target otherwise each run, as its
/// unknowns' order follows its allocator (docs/ports/sketcher.md:51). Measured in 10 runs
/// each, the two sides apart by up to 1.61e-7 mm (the extend sweep's `extend_43_425`) and
/// 3.00e-7 mm (`extend_45_412`), before the solve and after it alike; the band covers that,
/// 1.67 times the most measured and below the document's 1 nm, and applies to every line's
/// extend, as the cause is general.
const DRAG_BAND: f64 = 5e-7;

/// The extend cases at an arc's shared end whose FreeCAD solve after setRange fails (-1) in
/// some runs and not in others, each measured in 10 runs (#se-a-line-s-end-goes-through):
/// `extend_32_115` failed 5, the seed-43 sweep's `extend_43_274` 5, and the seed-42 sweep's
/// `extend_42_165` 5; and the seed-140 sweep's `extend_140_36`, which failed in 1 of 3 whole
/// sweeps and solved in 13 of 13 runs alone. The case file's (`extend_arc_start_with_tangent`,
/// `extend_arc_order_probe`) and the seed-32 sweep's 22 others solved in all 10, so a failure
/// there is a difference.
const SOLVE_VARIES: &[&str] = &[
    "extend_32_115",
    "extend_43_274",
    "extend_42_165",
    "extend_140_36",
];

/// The sweep's line extends whose constraints hold the moving end off the target, so both
/// drags stop short (FreeCAD's 7.585, 0.657, 1.000, 2.919, 0.387, 3.641, and 0.890 mm)
/// and both solves start from an end written far from where the constraints allow
/// (#se-extend-built). A held drag pins only its moving end, and the solve from far off has far
/// to go, so what the constraints leave free lands where each solver's path takes it, which
/// follows the order of its unknowns, FreeCAD's set by its allocator
/// (docs/ports/sketcher.md:51), never Silico's.
/// Measured alone, 3 runs each, with references left out of FreeCAD's solves
/// (#se-references-left-out): `extend_44_183` apart in 3 of 3, `extend_44_305` in 1 of 3,
/// `extend_84_412` in 1 of 3, and the nightly sweep's `extend_185_300` in 2 of 3, each
/// varying run to run (and in whole sweeps: `extend_44_183` 2 of 3, `extend_44_305` 1 of 3,
/// `extend_84_412` 3 of 4); `extend_225_186` in 3 of 3, the same each run but not Silico's,
/// the cause there inferred, not measured (the two drags pin and solve alike, DogLeg with one
/// pin per point, so the order is what's left). Their moving ends agree within 6e-8 mm, and
/// what the drag moved besides lands apart, by up to 0.32 mm before the solve
/// (`extend_225_186`'s arc a0000019) and 1.0 mm after it (`extend_185_300`'s p0000026 and
/// p0000027). (`extend_225_221`, apart in a sweep before references were left out, agrees
/// since, alone in 3 of 3 and in its sweep, so it isn't listed.) Measured on the CI VM,
/// 2026-12-17, alone, as it is and with glibc's malloc tuned otherwise (`GLIBC_TUNABLES`
/// `glibc.malloc.tcache_count` 0, 1, or 2, or `glibc.malloc.top_pad=0`, 5 runs each):
/// `extend_247_150` apart in its night's sweep and its 3 reruns, in 3 of 5 runs alone as it is
/// and 3 of 20 tuned, and agreeing in a sweep of cases 0 to 150 (Silico's p0000002 at
/// (16.577215626, -18.784683059) in every run, FreeCAD's otherwise at (16.742127913,
/// -18.489914101), both on the 29.435 mm circle its driving length leaves it); `extend_242_354`
/// apart in its night's sweep and 3 reruns on a hosted runner, agreeing in 5 of 5 runs alone
/// as it is and apart in 3 of 20 tuned. (`extend_239_445`, once listed here, was no limit:
/// both drags leave its end where it was, the whole 4.263 mm short, and Silico refuses it now,
/// #se-a-line-s-end-that-stays.) A harness limit, taken only where FreeCAD's own drag
/// left the end farther than [`DRAG_SHORT`] from the target ([`settles_otherwise`]): before the
/// solve the places and radii the drag moved aren't compared, but for the moving end, written
/// at the target on both sides; after it only the points neither solve moved are, by place;
/// the constraints, the degrees of freedom, the diagnostics, and the outcome in full.
const SETTLES_OTHERWISE: &[&str] = &[
    "extend_44_183",
    "extend_44_305",
    "extend_84_412",
    "extend_185_300",
    "extend_225_186",
    "extend_242_354",
    "extend_247_150",
];

/// How far FreeCAD's drag must leave a line's end from its target for [`SETTLES_OTHERWISE`]'s
/// limit to be taken: it only sorts the listed cases, whose drags were measured 0.387 mm or
/// more short, from a drag that reaches the target. It is no test of an end held by its
/// constraints: a drag stalls short of targets they allow, and slips past a nanometre far
/// from the origin (#se-extend-built).
const DRAG_SHORT: f64 = 1e-6;

/// Whether `p` is one of [`SETTLES_OTHERWISE`]'s extends and FreeCAD's own drag, its end read
/// before the harness writes it (`dragged_end`), left that end farther than [`DRAG_SHORT`]
/// from the request's target, as the list's cases were measured. A case on the list whose
/// FreeCAD drag reaches the target isn't excused.
fn settles_otherwise(p: &Prepared, fc: &FreecadEdited) -> bool {
    let far = || {
        let (_, target) = written_end(&p.edit, &Shape::of(&p.sketch))?;
        let [x, y] = fc.dragged_end?;
        Some(libm::hypot(x - target[0], y - target[1]) > DRAG_SHORT)
    };
    SETTLES_OTHERWISE.contains(&p.name.as_str()) && far() == Some(true)
}

/// How Silico made a line's extend that its own rule refuses by FreeCAD's drag, which leaves the
/// end where it was, to the gate's 1e-7 mm: its solve doesn't keep the end at the target either
/// (#se-a-line-s-end-that-stays). Nothing else shows it: both ends are written at the target
/// before the solves compared, so FreeCAD's solve, which its own extend wouldn't have run from
/// there, throws the sketch about as Silico's does (`extend_254_479` and 184 more over seeds 1
/// to 340, of which the places of 8 told).
fn held_but_made(p: &Prepared, s: &SilicoEdited, fc: &FreecadEdited) -> Option<String> {
    let before = Shape::of(&p.sketch);
    let (end, target) = written_end(&p.edit, &before)?;
    let start = *before.points.get(&end)?;
    let far = |a: [f64; 2], b: [f64; 2]| libm::hypot(a[0] - b[0], a[1] - b[1]) > LENGTH_TOLERANCE;
    let id = element_id(&end).ok()?;
    let solved = s.ours.outcome.as_ref().ok().and_then(|o| o.point(&id));
    let made = !far(fc.dragged_end?, start)
        && far(target, start)
        && solved.is_none_or(|at| far(at, target));
    made.then(|| {
        format!(
            "Silico made an extend whose end {end} FreeCAD's drag leaves where it was, and which Silico's solve doesn't keep at the target: the note refuses it ({NOTE}#se-a-line-s-end-that-stays)"
        )
    })
}

/// What an edit leaves unsettled, whose places or curves the comparison takes only where
/// both sides settle them alike: points merged from apart (#se-the-first-point-the-request-names),
/// a trim's curves within decision 6's band (#se-where-trim-finds-intersections), an extended arc's
/// shared end (#se-a-line-s-end-goes-through), and a line's drag a reference dimension reaches (a
/// harness limit).
#[derive(Clone, Copy)]
struct Unsettled<'a> {
    merged: Option<&'a BTreeSet<String>>,
    band: Option<&'a Band>,
    shared: Option<&'a SharedArcEnd>,
    dragged: bool,
    /// A line's extend whose solve, from the end written at the target, FreeCAD settles
    /// otherwise run to run ([`SETTLES_OTHERWISE`]).
    settles: bool,
}

impl Unsettled<'_> {
    /// Whether places are left unsettled, so that after the solve only the points neither
    /// solve moved are compared. A band's curves aren't compared at all, and every other
    /// place is, so it isn't one.
    fn any(&self) -> bool {
        self.merged.is_some() || self.shared.is_some() || self.dragged || self.settles
    }
}

/// An extended arc's end another curve shares (#se-a-line-s-end-goes-through): the point, and the
/// arc.
pub struct SharedArcEnd {
    pub point: String,
    pub arc: String,
}

/// For an extend of an arc at an end another curve shares, that end: Silico's write moves
/// the shared point, so the neighbour's end moves with it before the solve, where FreeCAD's
/// setRange moves only the arc's (#se-a-line-s-end-goes-through). Only what follows from that goes
/// uncompared: the neighbour's end before the solve, and places after it (where FreeCAD 1.1.3's own
/// result varies run to run, #se-a-line-s-end-goes-through).
fn shared_arc_end(p: &Prepared) -> Option<SharedArcEnd> {
    let Edit::Extend { curve, end, .. } = &p.edit else {
        return None;
    };
    let shape = Shape::of(&p.sketch);
    let member = shape.members.get(curve)?;
    if member.kind != "arc" {
        return None;
    }
    let point = member.at.get(&match end {
        ExtendEnd::Start => 1,
        ExtendEnd::End => 2,
    })?;
    (shape.users(point).len() > 1).then(|| SharedArcEnd {
        point: point.clone(),
        arc: curve.clone(),
    })
}

fn freecad_unreproducible(p: &Prepared) -> Option<Unreproducible> {
    let Edit::Extend { curve, .. } = &p.edit else {
        return None;
    };
    let shape = Shape::of(&p.sketch);
    let member = shape.members.get(curve)?;
    let (Some(f), SilicoSide::Edited(s), "line") = (
        FRAME_VARIES.iter().find(|f| f.case == p.name),
        &p.silico,
        member.kind,
    ) else {
        return None;
    };
    frame_pinned(p, s, f).then(|| {
            Unreproducible::Frame(format!(
                "harness limit: FreeCAD 1.1.3's drag of line {curve} lands on one of two frames by its process's state, not by the case, and Silico's is the other, each of the {} points it moved where FRAME_VARIES records it, so the places it settles aren't compared: none before the solve, and after it only points neither solve moved; the constraints, the degrees of freedom, the diagnostics, and the outcome in full",
                f.moved.len()
            ))
    })
}

/// Why the one constraint Silico's solve names redundant, where FreeCAD's names another, is a
/// difference of naming alone, if it is: each side names exactly one, at the same degrees of
/// freedom, and Silico's, as FreeCAD's sketch has it (`to_model`, FreeCAD's index to the
/// model's), is a redundancy beside FreeCAD's there ([`FreecadEdited::also_redundant`]): without
/// it FreeCAD names its own again, and without both it solves clean at those degrees of freedom
/// (#se-which-of-a-redundant-set). None otherwise, the two naming one constraint included.
fn redundant_beside(
    ours: &Ours,
    theirs: &FreecadSolved,
    fc: &FreecadEdited,
    to_model: &BTreeMap<usize, usize>,
    model: &FreecadSketch,
) -> Option<String> {
    let ([named], [their], true) = (
        &ours.redundant[..],
        &theirs.redundant[..],
        ours.dofs == theirs.dof,
    ) else {
        return None;
    };
    let theirs_named = model
        .constraints
        .get(their.checked_sub(1)?)?
        .id
        .as_deref()?;
    let oi = model
        .constraints
        .iter()
        .position(|c| c.id.as_deref() == Some(named.as_str()))?;
    let ti = to_model.iter().find(|&(_, &o)| o == oi).map(|(&t, _)| t)?;
    fc.also_redundant.contains(&(ti + 1)).then(|| format!(
        "which redundancy is named: Silico's solve names {named} and FreeCAD's {theirs_named}; without {named}, FreeCAD's sketch names {theirs_named} again, and without both it solves clean, at the same degrees of freedom ({NOTE}#se-which-of-a-redundant-set): Silico's shared points order the solver's pivots otherwise"
    ))
}

/// What Silico's solve says where it refuses a solution for a side: its refusal's message.
const SIDE_REFUSAL: &str = "the solution puts a point or a circle on the other side of its line from the side its constraint gives";

/// Why Silico's solve of its edit refusing the side of each line–circle (or arc) tangency it
/// names is FreeCAD 1.1.3's tangency having no side, if it is: FreeCAD's solve succeeded
/// (`theirs`), and puts each named tangency's circle centre on the other side of its line from
/// the side Silico's constraint stores, by more than the comparison's tolerance
/// (#se-a-tangency-s-side). None for any other refusal, a constraint named that isn't such a
/// tangency, or a centre FreeCAD puts on the stored side or on the line.
fn unsigned_tangency(s: &SilicoEdited, theirs: &FreecadSolved) -> Option<String> {
    let Err(e) = &s.ours.outcome else {
        return None;
    };
    if e.code() != silico_core::ErrorCode::InvalidResult
        || !e.message().starts_with(SIDE_REFUSAL)
        || e.elements().is_empty()
        || theirs.code != 0
    {
        return None;
    }
    let sketch = &s.edited.sketch;
    let shape = Shape::of(sketch);
    let place = |member: &str, pos: i32| {
        let id = shape.members.get(member)?.at.get(&pos)?;
        theirs.points.get(id.as_str()).copied()
    };
    for id in e.elements() {
        let k = sketch.constraints.iter().find(|k| k.id.as_str() == id)?;
        let Form::Tangent {
            a: Reference::Element(a),
            b: Reference::Element(b),
            side,
        } = &k.form
        else {
            return None;
        };
        let left = match side {
            silico_core::document::TangentSide::Left => true,
            silico_core::document::TangentSide::Right => false,
            _ => return None,
        };
        let kind = |m: &ElementId| shape.members.get(m.as_str()).map(|m| m.kind);
        let (line, round) = match (kind(a)?, kind(b)?) {
            ("line", "circle" | "arc") => (a, b),
            ("circle" | "arc", "line") => (b, a),
            _ => return None,
        };
        let (from, to, centre) = (
            place(line.as_str(), 1)?,
            place(line.as_str(), 2)?,
            place(round.as_str(), 3)?,
        );
        let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
        let length = libm::hypot(dx, dy);
        if length <= LENGTH_TOLERANCE {
            return None;
        }
        // The centre's distance from the line, left of it (facing from its start) positive.
        let d = (dx * (centre[1] - from[1]) - dy * (centre[0] - from[0])) / length;
        let other_side = if left {
            d < -sketch::TOLERANCE
        } else {
            d > sketch::TOLERANCE
        };
        if !other_side {
            return None;
        }
    }
    Some(format!(
        "a tangency's side: Silico's solve refuses a solution with the circle on the other side of the line from the side its constraint stores ({NOTE}#se-a-tangency-s-side), where FreeCAD 1.1.3's line–circle tangency has no side and its solve puts the circle there ({})",
        e.elements().join(", ")
    ))
}

/// The extended curve in FreeCAD's result, after its edit (before the last solve).
fn extend_geometry<'a>(p: &Prepared, fc: &'a FreecadEdited) -> Option<&'a FcGeometry> {
    let Edit::Extend { curve, .. } = &p.edit else {
        return None;
    };
    edited_geometry(p, fc, curve)
}

/// For a merge of `points` from apart (any farther than 1e-8 mm from the first): FreeCAD's
/// geometry, `model`'s, with each merged point where Silico's merge places it, at the first
/// one's place (#se-the-first-point-the-request-names); an arc as Silico's model takes one from its
/// points. None for points together, or a geometry that can't be so placed: a line it collapses, an
/// arc of no sweep, or an arc whose placed ends aren't at one radius from its centre (FreeCAD's arc
/// can't hold such an end where Silico's is, so no placed solve compares them).
fn placed_geometry(
    model: &FreecadSketch,
    shape: &Shape,
    points: &[String],
) -> Option<Vec<FreecadGeometry>> {
    let kept = *shape.points.get(points.first()?)?;
    if !drawn_apart(shape, points) {
        return None;
    }
    let place = |id: &String| -> Option<[f64; 2]> {
        if points.contains(id) {
            Some(kept)
        } else {
            shape.points.get(id).copied()
        }
    };
    geometry_where(model, shape, place, |id| shape.radii.get(id).copied())
}

/// For a merge of `points` from apart that Silico makes: FreeCAD's geometry, `model`'s, where
/// Silico's `solution` left it, each merged point at the first one's place. None as
/// [`placed_geometry`]'s is.
fn answer_geometry(
    model: &FreecadSketch,
    shape: &Shape,
    points: &[String],
    solution: &SketchSolution,
) -> Option<Vec<FreecadGeometry>> {
    if !drawn_apart(shape, points) {
        return None;
    }
    let place = |id: &String| {
        let id = if points.contains(id) {
            points.first()?
        } else {
            id
        };
        solution.point(&element_id(id).ok()?)
    };
    geometry_where(model, shape, place, |id| {
        solution.radius(&element_id(id).ok()?)
    })
}

/// Whether any of `points` is drawn farther than the comparison's tolerance from the first.
fn drawn_apart(shape: &Shape, points: &[String]) -> bool {
    let Some((kept, others)) = points.split_first() else {
        return false;
    };
    let Some(kept) = shape.points.get(kept) else {
        return false;
    };
    others
        .iter()
        .filter_map(|q| shape.points.get(q))
        .any(|q| !near(*q, *kept))
}

/// FreeCAD's geometry, `model`'s, with each point where `place` puts it and each circle's radius
/// `radius`'s; an arc as Silico's model takes one from its points. None for a geometry that
/// can't be so drawn: a line of no length, an arc of no sweep, or an arc whose ends aren't at one
/// radius from its centre.
fn geometry_where(
    model: &FreecadSketch,
    shape: &Shape,
    place: impl Fn(&String) -> Option<[f64; 2]>,
    radius: impl Fn(&str) -> Option<f64>,
) -> Option<Vec<FreecadGeometry>> {
    model
        .elements
        .iter()
        .map(|e| {
            let m = shape.members.get(e)?;
            let at = |pos: i32| place(m.at.get(&pos)?);
            Some(match m.kind {
                // A line of no length can't be built.
                "line" => {
                    let (start, end) = (at(1)?, at(2)?);
                    if near(start, end) {
                        return None;
                    }
                    FreecadGeometry::Line { start, end }
                }
                "circle" => FreecadGeometry::Circle {
                    center: at(3)?,
                    radius: radius(e)?,
                },
                // An arc whose ends lie at one radius from its centre, so that FreeCAD's arc
                // has them where Silico's points are; an end the placement puts off the arc's
                // circle (an arc's end merged with a point at another radius, or its centre
                // moved), which Silico's arc holds and FreeCAD's can't, isn't drawn.
                "arc" => {
                    let (center, start, end) = (at(3)?, at(1)?, at(2)?);
                    let [radius, from, to] = arc_from_points(center, start, end)?;
                    let off = libm::hypot(end[0] - center[0], end[1] - center[1]) - radius;
                    if off.abs() > sketch::TOLERANCE {
                        return None;
                    }
                    FreecadGeometry::Arc {
                        center,
                        radius,
                        from,
                        to,
                    }
                }
                "point" => FreecadGeometry::Point { at: at(1)? },
                _ => return None,
            })
        })
        .collect()
}

/// For a merge of points apart (farther than the comparison's tolerance): the point they
/// become. Silico places it at the first named point's coordinates; FreeCAD's coincidences
/// are solved (#se-the-first-point-the-request-names).
fn merged_apart(p: &Prepared) -> Option<BTreeSet<String>> {
    let Edit::Merge { points } = &p.edit else {
        return None;
    };
    let shape = Shape::of(&p.sketch);
    let kept_id = points.first()?;
    let kept = shape.points.get(kept_id)?;
    points[1..]
        .iter()
        .filter_map(|q| shape.points.get(q))
        .any(|q| libm::hypot(q[0] - kept[0], q[1] - kept[1]) > sketch::TOLERANCE)
        .then(|| BTreeSet::from([kept_id.clone()]))
}

/// A line of what FreeCAD made: its curves and constraints, counted.
fn summary(fc: &FreecadEdited) -> String {
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    for g in &fc.geometry {
        *kinds.entry(g.kind.as_str()).or_default() += 1;
    }
    let kinds: Vec<String> = kinds.iter().map(|(k, n)| format!("{n} {k}")).collect();
    format!(
        "{}, {} constraints, solve {} with {} degrees of freedom",
        kinds.join(", "),
        fc.constraints.len(),
        fc.after.code,
        fc.after.dof
    )
}

/// For a merge, whether FreeCAD's Coincident command would refuse what the coincidences
/// made: a curve whose two ends or centre and end are now one
/// (#se-a-coincidence-that-would-bring-two, #20771), or a solve worse than before, which it rolls
/// back (#se-any-result-whose-solve-is-worse).
fn merge_refusal(p: &Prepared, fc: &FreecadEdited) -> Option<String> {
    if !matches!(p.edit, Edit::Merge { .. }) {
        return None;
    }
    // Points already coincident (#se-points-already-coincident-even-through-other): a place named
    // with itself, or two the sketch FreeCAD was given already joins.
    if let Plan::Run { job, .. } = &p.plan
        && let FreecadEdit::Merge { coincidences, .. } = &job.edit
    {
        let given = Joins::of_constraints(
            job.constraints
                .iter()
                .filter(|c| matches!(c.kind, "Coincident" | "Tangent" | "Perpendicular"))
                .filter_map(|c| match c.ints[..] {
                    [ga, pa, gb, pb] if pa != 0 && pb != 0 => Some(((ga, pa), (gb, pb))),
                    _ => None,
                }),
        );
        if coincidences
            .iter()
            .any(|&[g1, p1, g2, p2]| (g1, p1) == (g2, p2) || given.joined((g1, p1), (g2, p2)))
        {
            return Some(format!(
                "FreeCAD's Coincident command refuses points already coincident ({NOTE}#se-points-already-coincident-even-through-other)"
            ));
        }
    }
    let joins = Joins::of(fc);
    for (i, g) in fc.geometry.iter().enumerate() {
        let places: Vec<i32> = g.points.keys().filter_map(|k| k.parse().ok()).collect();
        let g = i32::try_from(i).unwrap_or(i32::MAX);
        for (n, a) in places.iter().enumerate() {
            for b in &places[n + 1..] {
                if joins.joined((g, *a), (g, *b)) {
                    return Some(format!(
                        "FreeCAD's Coincident command refuses a coincidence that collapses geometry {g} ({NOTE}#se-a-coincidence-that-would-bring-two)"
                    ));
                }
            }
        }
    }
    let new = |after: &[usize], before: &[usize]| after.iter().any(|i| !before.contains(i));
    let (b, a) = (&fc.before, &fc.after);
    if (a.code != 0 && b.code == 0)
        || new(&a.conflicting, &b.conflicting)
        || new(&a.redundant, &b.redundant)
        || new(&a.malformed, &b.malformed)
    {
        return Some(format!(
            "FreeCAD's Coincident command rolls back a worse solve ({NOTE}#se-any-result-whose-solve-is-worse): solve {} with conflicting {:?}, redundant {:?}, malformed {:?}",
            a.code, a.conflicting, a.redundant, a.malformed
        ));
    }
    None
}

/// How far `position` is from `curve` of `shape` (a line extended, a round's circle).
fn off_curve(shape: &Shape, curve: &str, position: [f64; 2]) -> Option<f64> {
    let member = shape.members.get(curve)?;
    let p = |pos: i32| {
        member
            .at
            .get(&pos)
            .and_then(|id| shape.points.get(id))
            .copied()
    };
    match member.kind {
        "line" => {
            let (a, b) = (p(1)?, p(2)?);
            let (ux, uy) = (b[0] - a[0], b[1] - a[1]);
            let cross = ux * (position[1] - a[1]) - uy * (position[0] - a[0]);
            Some(cross.abs() / libm::hypot(ux, uy))
        }
        "arc" | "circle" => {
            let c = p(3)?;
            let r = *shape.radii.get(curve)?;
            Some((libm::hypot(position[0] - c[0], position[1] - c[1]) - r).abs())
        }
        _ => None,
    }
}

/// `position`'s projection onto `curve` of `shape` (a line extended, a round's circle).
fn projection(shape: &Shape, curve: &str, position: [f64; 2]) -> Option<[f64; 2]> {
    let member = shape.members.get(curve)?;
    let p = |pos: i32| {
        member
            .at
            .get(&pos)
            .and_then(|id| shape.points.get(id))
            .copied()
    };
    match member.kind {
        "line" => {
            let (a, b) = (p(1)?, p(2)?);
            let (ux, uy) = (b[0] - a[0], b[1] - a[1]);
            let t = ((position[0] - a[0]) * ux + (position[1] - a[1]) * uy) / (ux * ux + uy * uy);
            Some([a[0] + t * ux, a[1] + t * uy])
        }
        "arc" | "circle" => {
            let c = p(3)?;
            let r = *shape.radii.get(curve)?;
            let (dx, dy) = (position[0] - c[0], position[1] - c[1]);
            let d = libm::hypot(dx, dy);
            (d > 0.0).then(|| [c[0] + r * dx / d, c[1] + r * dy / d])
        }
        _ => None,
    }
}

/// A line's or an arc's length.
fn curve_length(g: &FcGeometry) -> Option<f64> {
    let at = |k: &str| g.points.get(k).copied();
    match g.kind.as_str() {
        "line" => {
            let (a, b) = (at("1")?, at("2")?);
            Some(libm::hypot(b[0] - a[0], b[1] - a[1]))
        }
        "arc" => {
            let (s, e, c) = (at("1")?, at("2")?, at("3")?);
            let [r, from, to] = arc_from_points(c, s, e)?;
            Some(r * (to - from))
        }
        _ => None,
    }
}

/// A trim's tie between two cutters at one place (#se-of-cuts-within-1e-7-mm): FreeCAD's new end
/// held `on` a cutter, `other`, that Silico's isn't, where Silico's end is held by the cutter its
/// rank takes, `taken`: FreeCAD's constraints of it left uncompared (`theirs`), and Silico's
/// (`ours`). With `tangency`, Silico's tangency with `taken` is the end's and FreeCAD's that
/// tangency edge to edge (rank 2); without, Silico's end is `on` `taken` (rank 3 or 4). With
/// `held`, `taken` is the cutter's end itself, which the case holds on the curve (rank 1): one
/// point of Silico's, two of FreeCAD's.
struct TrimTie {
    theirs: Vec<Key>,
    ours: Vec<Key>,
    taken: String,
    other: String,
    tangency: bool,
    held: bool,
}

/// For a trim, a tie between two cutters at one of its new ends (#se-of-cuts-within-1e-7-mm):
/// FreeCAD's new end `on` a cutter `x` that Silico's isn't held on, both cutters passing within
/// 1e-7 mm of the end's place as drawn, and either Silico makes its tangency with another cutter
/// `y` the end's where FreeCAD keeps it edge to edge (rank 2), or Silico's end is `on` another
/// cutter `y`, each side's end held `on` one cutter alone and neither cutter held to the trimmed
/// curve by the case (no end of it `on` or `tangent_on` the curve, and no edge `tangent` with it:
/// each a crossing or a contact, ranks 3 and 4, `edit_241_132`), but not Silico's on a contact
/// where FreeCAD's is on a crossing, which the rule decides ([`touches`]). Which of a tie of one
/// rank Silico takes isn't re-derived here: its order is the core's, at float noise
/// (`sketch_trim`'s tests pin it). Or Silico's new end is a cutter's own, which the case holds on
/// the curve (rank 1), where FreeCAD's is another there ([`held_end_tie`]). None for anything
/// else. `apart` has each point of Silico's that FreeCAD has as several, by the curves of each.
fn trim_tie(
    p: &Prepared,
    before: &Shape,
    after: &Shape,
    ours: &BTreeMap<Key, Vec<usize>>,
    theirs: &BTreeMap<Key, Vec<usize>>,
    apart: &BTreeMap<String, Vec<Vec<String>>>,
) -> Option<TrimTie> {
    let Edit::Trim { curve: trimmed, .. } = &p.edit else {
        return None;
    };
    // Whether the case holds `cutter` to the trimmed curve: an end of it `on` the curve or
    // `tangent_on` it, or an edge `tangent` between them (ranks 1 and 2).
    let held = |cutter: &str| {
        let ends: Vec<&String> = before
            .members
            .get(cutter)
            .map(|m| [1, 2].iter().filter_map(|pos| m.at.get(pos)).collect())
            .unwrap_or_default();
        let is = |r: &Reference, id: &str| r.element().is_some_and(|e| e.as_str() == id);
        let an_end = |r: &Reference| ends.iter().any(|e| is(r, e));
        p.sketch.constraints.iter().any(|k| match &k.form {
            Form::On { point, curve } => an_end(point) && is(curve, trimmed),
            Form::TangentOn { at, b, .. } => an_end(at) && is(b, trimmed),
            Form::Tangent { a, b, .. } => {
                (is(a, cutter) && is(b, trimmed)) || (is(a, trimmed) && is(b, cutter))
            }
            _ => false,
        })
    };
    // The `on`s a side holds `w` by.
    let ons = |keys: &BTreeMap<Key, Vec<usize>>, w: &str| {
        keys.keys()
            .filter(|k| k.kind == "PointOnObject" && k.refs.first().is_some_and(|r| r == w))
            .count()
    };
    theirs.keys().find_map(|join| {
        let [w, x] = &join.refs[..] else {
            return None;
        };
        if join.kind != "PointOnObject" || ours.contains_key(join) {
            return None;
        }
        if before.points.contains_key(w) {
            return held_end_tie(p, before, after, ours, theirs, apart.get(w)?, join);
        }
        let at = *after.points.get(w)?;
        let near =
            |cutter: &str| off_curve(before, cutter, at).is_some_and(|off| off <= LENGTH_TOLERANCE);
        let end_ref = |r: &String| r.strip_suffix(&format!("@{w}")).map(str::to_owned);
        let tangent = ours.keys().find_map(|end| {
            if end.kind != "Tangent" || theirs.contains_key(end) {
                return None;
            }
            let curve = end.refs.iter().find_map(end_ref)?;
            let y = end.refs.iter().find(|r| end_ref(r).is_none())?;
            let mut refs = vec![curve, y.clone()];
            refs.sort();
            let edge = Key {
                kind: "Tangent".to_owned(),
                refs,
                driving: end.driving,
            };
            (y != x && theirs.contains_key(&edge) && near(x) && near(y)).then(|| TrimTie {
                theirs: vec![join.clone(), edge],
                ours: vec![end.clone()],
                taken: y.clone(),
                other: x.clone(),
                tangency: true,
                held: false,
            })
        });
        tangent.or_else(|| {
            if ons(ours, w) != 1 || ons(theirs, w) != 1 || !near(x) || held(x) {
                return None;
            }
            ours.keys().find_map(|on| {
                let [v, y] = &on.refs[..] else {
                    return None;
                };
                // Silico's rule takes a crossing before a contact: its end on a contact where
                // FreeCAD's is on a crossing breaks the rule, no tie (the other way round is
                // the rule's departure from FreeCAD's tie-break, and excused).
                let rule_breaks = touches(before, y, trimmed) && !touches(before, x, trimmed);
                (on.kind == "PointOnObject"
                    && v == w
                    && y != x
                    && !theirs.contains_key(on)
                    && near(y)
                    && !held(y)
                    && !rule_breaks)
                    .then(|| TrimTie {
                        theirs: vec![join.clone()],
                        ours: vec![on.clone()],
                        taken: y.clone(),
                        other: x.clone(),
                        tangency: false,
                        held: false,
                    })
            })
        })
    })
}

/// A trim's tie at a cutter's end `w` the case holds on the trimmed curve, by an `on` or a
/// `tangent_on` (rank 1, #se-of-cuts-within-1e-7-mm): Silico's new end is `w`, its `on` implied and
/// its tangency the piece's end's, where FreeCAD 1.1.3's tie-break holds a new end of its own,
/// `join`ed on another curve `x` passing within 1e-7 mm of `w`, and keeps what held `w` on the
/// curve (`edit_364_89`). `apart` is FreeCAD's two points there, by their curves: the new end is
/// the piece's alone.
fn held_end_tie(
    p: &Prepared,
    before: &Shape,
    after: &Shape,
    ours: &BTreeMap<Key, Vec<usize>>,
    theirs: &BTreeMap<Key, Vec<usize>>,
    apart: &[Vec<String>],
    join: &Key,
) -> Option<TrimTie> {
    let Edit::Trim { curve: trimmed, .. } = &p.edit else {
        return None;
    };
    let ([w, x], [a, b]) = (&join.refs[..], apart) else {
        return None;
    };
    let ends_at = |shape: &Shape, curve: &str| {
        shape
            .members
            .get(curve)
            .is_some_and(|m| [1, 2].iter().any(|pos| m.at.get(pos) == Some(w)))
    };
    // A cutter's end, not a point alone held on the curve, which cuts nothing.
    let cutters_end = before
        .members
        .iter()
        .any(|(id, m)| id != trimmed && m.kind != "point" && ends_at(before, id));
    let piece = [a, b].into_iter().find_map(|curves| match &curves[..] {
        [one]
            if (one == trimmed || !before.members.contains_key(one))
                && !ends_at(before, one)
                && ends_at(after, one) =>
        {
            Some(one)
        }
        _ => None,
    })?;
    let near = off_curve(before, x, *after.points.get(w)?)? <= LENGTH_TOLERANCE;
    if x == piece || ends_at(before, x) || !cutters_end || !near {
        return None;
    }
    let key = |kind: &str, refs: [String; 2]| Key {
        kind: kind.to_owned(),
        refs: refs.to_vec(),
        driving: true,
    };
    let is = |r: &Reference, id: &str| r.element().is_some_and(|e| e.as_str() == id);
    // What held the end on the curve, FreeCAD's of the piece and Silico's of the piece's end.
    let (kept, end) = p.sketch.constraints.iter().find_map(|k| match &k.form {
        Form::On { point, curve } if is(point, w) && is(curve, trimmed) => {
            Some((key("PointOnObject", [w.clone(), piece.clone()]), None))
        }
        Form::TangentOn { a, at, b, .. } if is(at, w) && is(b, trimmed) => {
            let cutter = a.element()?;
            let tangent = |piece: String| {
                let mut refs = [piece, format!("{cutter}@{w}")];
                refs.sort();
                key("Tangent", refs)
            };
            Some((
                tangent(piece.clone()),
                Some(tangent(format!("{piece}@{w}"))),
            ))
        }
        _ => None,
    })?;
    let only = |k: &Key, side: &BTreeMap<Key, Vec<usize>>, other: &BTreeMap<Key, Vec<usize>>| {
        side.contains_key(k) && !other.contains_key(k)
    };
    (only(&kept, theirs, ours) && end.as_ref().is_none_or(|end| only(end, ours, theirs))).then(
        || TrimTie {
            theirs: vec![join.clone(), kept],
            ours: end.into_iter().collect(),
            taken: w.clone(),
            other: x.clone(),
            tangency: false,
            held: true,
        },
    )
}

/// Whether the carriers of `cutter` and `curve` in `shape` touch, tangent, or are one, each
/// within 1e-7 mm, as the core's trim tells a contact (or an overlap) from a crossing
/// (#se-of-cuts-within-1e-7-mm): two lines along one another; a line and a round whose
/// centre is its radius from the line; two rounds touching outside or inside, or on one
/// circle. False for anything it can't measure.
fn touches(shape: &Shape, cutter: &str, curve: &str) -> bool {
    let (Some(a), Some(b)) = (Geometry2::of(shape, cutter), Geometry2::of(shape, curve)) else {
        return false;
    };
    match (a, b) {
        (Geometry2::Line(p, q), Geometry2::Line(..)) => [p, q]
            .iter()
            .all(|end| off_curve(shape, curve, *end).is_some_and(|off| off <= LENGTH_TOLERANCE)),
        _ => tangency_gap(a, b).is_some_and(|gap| gap <= LENGTH_TOLERANCE),
    }
}

/// Which of FreeCAD's places are one point: joined by a `Coincident`, or by an end-to-end
/// `Tangent` or `Perpendicular`, which implies one.
struct Joins {
    places: BTreeMap<(i32, i32), usize>,
    root: Vec<usize>,
}

impl Joins {
    /// The places `pairs` join, each pair one join.
    fn of_constraints(pairs: impl Iterator<Item = ((i32, i32), (i32, i32))>) -> Joins {
        let mut joins = Joins {
            places: BTreeMap::new(),
            root: Vec::new(),
        };
        for (a, b) in pairs {
            joins.join(a, b);
        }
        joins
    }

    fn of(fc: &FreecadEdited) -> Joins {
        let mut joins = Joins {
            places: BTreeMap::new(),
            root: Vec::new(),
        };
        for (i, geometry) in fc.geometry.iter().enumerate() {
            let g = i32::try_from(i).unwrap_or(i32::MAX);
            for pos in geometry.points.keys() {
                if let Ok(pos) = pos.parse::<i32>() {
                    joins.node((g, pos));
                }
            }
        }
        for c in &fc.constraints {
            let ends = matches!(c.kind.as_str(), "Coincident" | "Tangent" | "Perpendicular");
            if let [[ga, pa], [gb, pb]] = c.refs[..]
                && ends
                && pa != 0
                && pb != 0
            {
                joins.join((ga, pa), (gb, pb));
            }
        }
        joins
    }

    fn node(&mut self, place: (i32, i32)) -> usize {
        if let Some(&n) = self.places.get(&place) {
            return n;
        }
        let n = self.root.len();
        self.root.push(n);
        self.places.insert(place, n);
        n
    }

    fn find(&mut self, mut n: usize) -> usize {
        while self.root[n] != n {
            n = self.root[n];
        }
        n
    }

    fn join(&mut self, a: (i32, i32), b: (i32, i32)) {
        let (a, b) = (self.node(a), self.node(b));
        let (ra, rb) = (self.find(a), self.find(b));
        self.root[ra] = rb;
    }

    fn joined(&self, a: (i32, i32), b: (i32, i32)) -> bool {
        let find = |mut n: usize| {
            while self.root[n] != n {
                n = self.root[n];
            }
            n
        };
        match (self.places.get(&a), self.places.get(&b)) {
            (Some(&a), Some(&b)) => find(a) == find(b),
            _ => false,
        }
    }

    /// Each group of places joined, in order of their first place.
    fn groups(&self) -> Vec<Vec<(i32, i32)>> {
        let find = |mut n: usize| {
            while self.root[n] != n {
                n = self.root[n];
            }
            n
        };
        let mut groups: BTreeMap<usize, Vec<(i32, i32)>> = BTreeMap::new();
        for (place, &n) in &self.places {
            groups.entry(find(n)).or_default().push(*place);
        }
        groups.into_values().collect()
    }
}

/// The kinds whose references are a set, not a sequence.
fn unordered(kind: &str) -> bool {
    matches!(
        kind,
        "Coincident" | "Equal" | "Parallel" | "Perpendicular" | "Tangent" | "Distance"
    ) || kind == "Horizontal"
        || kind == "Vertical"
}

const DIMENSIONS: &[&str] = &[
    "Distance",
    "DistanceX",
    "DistanceY",
    "Radius",
    "Diameter",
    "Angle",
];

/// A constraint as both sides are compared: its kind, what it names in Silico's terms (a
/// curve by ID, a point by ID, a curve's end as `curve@point`), and whether it drives.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    kind: String,
    refs: Vec<String>,
    driving: bool,
}

impl std::fmt::Display for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}({})", self.kind, self.refs.join(", "))?;
        if !self.driving {
            write!(f, " (reference)")?;
        }
        Ok(())
    }
}

/// Names a FreeCAD place in Silico's terms, given which Silico member each geometry index
/// is (`member`) and what the edited sketch is (`shape`), through `renamed` (a merge's
/// points, each to the one it became).
fn name_place(
    shape: &Shape,
    member: &dyn Fn(i32) -> Option<String>,
    renamed: &BTreeMap<String, String>,
    g: i32,
    pos: i32,
    end: bool,
) -> String {
    match (g, pos) {
        (-1, 1) => return "origin".to_owned(),
        (-1, 0) => return "x_axis".to_owned(),
        (-2, 0) => return "y_axis".to_owned(),
        _ => {}
    }
    let Some(m) = member(g) else {
        return format!("FreeCAD's geometry {g}");
    };
    if pos == 0 {
        return m;
    }
    let m = renamed.get(&m).cloned().unwrap_or(m);
    let point = match shape.members.get(&m) {
        Some(Member { kind: "point", .. }) => Some(m.clone()),
        Some(_) => shape.point(&m, pos).cloned(),
        None if shape.points.contains_key(&m) => Some(m.clone()),
        None => None,
    };
    match point {
        Some(p) if end && shape.members.get(&m).is_some_and(|x| x.kind != "point") => {
            format!("{m}@{p}")
        }
        Some(p) => p,
        None => format!("{m}.{pos}"),
    }
}

/// A reference as what it names: an angle's are its lines, whatever end FreeCAD's
/// start-point form takes each from ([`angle_reversed`] says which way).
fn named_ref(kind: &str, [g, p]: [i32; 2]) -> [i32; 2] {
    if kind == "Angle" { [g, 0] } else { [g, p] }
}

/// Whether an angle's references take one line from its end (its start-point form with an
/// odd number of ends: `reversed`, the same equation whichever line it is).
fn angle_reversed(kind: &str, refs: &[[i32; 2]]) -> bool {
    kind == "Angle" && refs.iter().filter(|[_, p]| *p == 2).count() % 2 == 1
}

fn key(
    kind: &str,
    refs: &[[i32; 2]],
    driving: bool,
    name: &dyn Fn(i32, i32, bool) -> String,
) -> Key {
    let ends = matches!(kind, "Tangent" | "Perpendicular");
    let mut named: Vec<String> = refs
        .iter()
        .map(|&r| {
            let [g, p] = named_ref(kind, r);
            name(g, p, ends)
        })
        .collect();
    if angle_reversed(kind, refs) {
        named.push("reversed".to_owned());
    }
    if unordered(kind) {
        named.sort();
    } else if kind == "Symmetric" && named.len() == 3 {
        named[..2].sort();
    }
    Key {
        kind: kind.to_owned(),
        refs: named,
        driving,
    }
}

/// A translated constraint's references as pairs: which of its `ints` are a geometry and a
/// position, and which a whole curve (position 0), by FreeCAD's argument forms.
fn pairs(kind: &str, ints: &[i32]) -> Vec<[i32; 2]> {
    let pattern: &[bool] = match (kind, ints.len()) {
        // true: a geometry and a position; false: a curve.
        ("Coincident" | "DistanceX" | "DistanceY", 4) => &[true, true],
        ("Horizontal" | "Vertical" | "Distance" | "Radius" | "Diameter", 1) => &[false],
        ("Horizontal" | "Vertical" | "Distance", 4) => &[true, true],
        ("Distance" | "PointOnObject", 3) => &[true, false],
        ("Parallel" | "Perpendicular" | "Equal" | "Angle" | "Tangent", 2) => &[false, false],
        // An angle with start points (`reversed`): each line and the end it's taken from.
        ("Angle", 4) => &[true, true],
        ("Tangent", 3) => &[true, false],
        ("Tangent", 4) => &[true, true],
        ("Symmetric", 5) => &[true, true, false],
        ("Symmetric", 6) => &[true, true, true],
        _ => &[],
    };
    let mut out = Vec::new();
    let mut i = 0;
    for &point in pattern {
        match (point, ints.get(i), ints.get(i + 1)) {
            (true, Some(&g), Some(&p)) => {
                out.push([g, p]);
                i += 2;
            }
            (false, Some(&g), _) => {
                out.push([g, 0]);
                i += 1;
            }
            _ => {}
        }
    }
    out
}

/// What a trim in decision 6's band leaves uncompared (#se-where-trim-finds-intersections):
/// Silico's members (the trimmed curve, its pieces, and the curves in the band), FreeCAD's geometry
/// for them by ID, and the points only they use. Empty for any other edit.
#[derive(Default)]
struct Touched {
    members: BTreeSet<String>,
    ids: BTreeSet<i64>,
    points: BTreeSet<String>,
}

impl Touched {
    /// Whether a reference to a curve's place `pos` (0 the curve itself) names what's
    /// touched: a touched curve itself or at its end (`end`, a tangency's), or a point of one
    /// that no untouched curve uses. `point` is the place's point as the edited sketch names
    /// it, which a FreeCAD piece Silico hasn't leaves unnamed. An untouched curve's point is
    /// compared, whatever else uses it.
    fn names(&self, curve_touched: bool, pos: i32, end: bool, point: &str, after: &Shape) -> bool {
        curve_touched
            && (pos == 0 || end || self.points.contains(point) || !after.points.contains_key(point))
    }
}

/// How Silico's edited sketch and FreeCAD's differ, both edited and solved, but for what
/// `unsettled` leaves unsettled, each difference saying FreeCAD's side as `details` says.
fn compare_edited(
    p: &Prepared,
    s: &SilicoEdited,
    fc: &FreecadEdited,
    unsettled: &Unsettled<'_>,
    details: Details,
    excused: &mut Vec<String>,
    modulo: &mut Vec<String>,
) -> Compared {
    let Unsettled {
        merged,
        band,
        shared,
        dragged,
        settles,
    } = *unsettled;
    let mut how = Vec::new();
    how.extend(held_but_made(p, s, fc));
    let before = Shape::of(&p.sketch);
    // A split construction circle: FreeCAD 1.1.3's pieces aren't construction, where every
    // piece of Silico's keeps it (#se-the-start-side-piece-keeps-the). Its pieces only: the
    // circle's ID, kept by its start-side piece, and the curves the split made.
    let split_circle = match &p.edit {
        Edit::Split { curve, .. }
            if before
                .members
                .get(curve)
                .is_some_and(|m| m.kind == "circle" && m.construction) =>
        {
            Some(curve.as_str())
        }
        _ => None,
    };
    let after = Shape::of(&s.edited.sketch);
    let renamed: BTreeMap<String, String> = match &p.edit {
        Edit::Merge { points } => match points.split_first() {
            Some((kept, others)) => others.iter().map(|o| (o.clone(), kept.clone())).collect(),
            None => BTreeMap::new(),
        },
        _ => BTreeMap::new(),
    };
    // FreeCAD's geometry IDs to Silico's members: those it had before, by the model's
    // order; the new ones, in order, to Silico's new curves, in the order its edit made them.
    let mut by_id: BTreeMap<i64, String> = BTreeMap::new();
    for (i, id) in fc.ids_before.iter().enumerate() {
        if let Some(e) = p.model.elements.get(i) {
            by_id.insert(*id, e.clone());
        }
    }
    let new_fc: Vec<i64> = fc
        .geometry
        .iter()
        .map(|g| g.id)
        .filter(|id| !fc.ids_before.contains(id))
        .collect();
    let new_ours: Vec<String> = s
        .edited
        .added
        .iter()
        .map(|id| id.as_str().to_owned())
        .filter(|id| {
            after.members.get(id).is_some_and(|m| m.kind != "point")
                && !before.members.contains_key(id)
        })
        .collect();
    // A trim in the band: the trimmed curve, its pieces on both sides, and the curves in the
    // band, and the points only they use, aren't compared (#se-where-trim-finds-intersections).
    let mut touched = Touched::default();
    if let Some(band) = band {
        touched.members = new_ours
            .iter()
            .chain(std::iter::once(&band.trimmed))
            .chain(band.near.keys())
            .cloned()
            .collect();
        touched.ids = new_fc.iter().copied().collect();
        for (i, id) in fc.ids_before.iter().enumerate() {
            if p.model
                .elements
                .get(i)
                .is_some_and(|e| touched.members.contains(e))
            {
                touched.ids.insert(*id);
            }
        }
        let used = |want: bool| -> BTreeSet<String> {
            [&before, &after]
                .iter()
                .flat_map(|shape| shape.members.iter())
                .filter(|(id, _)| touched.members.contains(*id) == want)
                .flat_map(|(_, m)| m.at.values().cloned())
                .collect()
        };
        let elsewhere = used(false);
        touched.points = used(true)
            .into_iter()
            .filter(|point| !elsewhere.contains(point))
            .collect();
    }
    if new_fc.len() == new_ours.len() {
        for (id, ours) in new_fc.iter().zip(&new_ours) {
            by_id.insert(*id, ours.clone());
        }
    } else if band.is_none() {
        how.push(format!(
            "Silico's edit made {} new curves ({}), FreeCAD's {}",
            new_ours.len(),
            new_ours.join(", "),
            details.say(|| new_fc.len().to_string())
        ));
    }
    let fc_member = |g: i32| -> Option<String> {
        usize::try_from(g)
            .ok()
            .and_then(|i| fc.geometry.get(i))
            .and_then(|geo| by_id.get(&geo.id).cloned())
    };
    let fc_name_place =
        |g: i32, pos: i32, end: bool| name_place(&after, &fc_member, &renamed, g, pos, end);
    let fc_touched = |g: i32| {
        usize::try_from(g)
            .ok()
            .and_then(|i| fc.geometry.get(i))
            .is_some_and(|geo| touched.ids.contains(&geo.id))
    };
    // Whether a FreeCAD reference names what's touched.
    let fc_touches = |&[g, pos]: &[i32; 2], end: bool| {
        touched.names(
            fc_touched(g),
            pos,
            end,
            &fc_name_place(g, pos, false),
            &after,
        )
    };
    // The elements: each of Silico's curves and lone points has FreeCAD geometry, of its
    // kind and construction, and FreeCAD has nothing more.
    let mut seen = BTreeSet::new();
    for (i, g) in fc.geometry.iter().enumerate() {
        if touched.ids.contains(&g.id) {
            if let Some(m) = by_id.get(&g.id) {
                seen.insert(renamed.get(m).unwrap_or(m).clone());
            }
            continue;
        }
        let Some(m) = by_id.get(&g.id) else {
            how.push(format!(
                "FreeCAD has a {} ({}) that Silico hasn't",
                details.say(|| g.kind.clone()),
                details.say(|| format!("{:?}", g.points))
            ));
            continue;
        };
        let m = renamed.get(m).unwrap_or(m);
        seen.insert(m.clone());
        match after.members.get(m) {
            Some(member) => {
                if member.kind != g.kind {
                    how.push(format!(
                        "Silico's {m} is a {}, FreeCAD's a {}",
                        member.kind,
                        details.say(|| g.kind.clone())
                    ));
                }
                let piece = split_circle
                    .is_some_and(|circle| m == circle || new_ours.iter().any(|n| n == m));
                if piece && member.construction && !g.construction {
                    excused.push(format!(
                        "Silico's {m} is construction, FreeCAD's isn't: FreeCAD 1.1.3's split of a construction circle drops it, where Silico's pieces keep it ({NOTE}#se-the-start-side-piece-keeps-the)"
                    ));
                    modulo.push("se-the-start-side-piece-keeps-the".to_owned());
                } else if member.construction != g.construction {
                    how.push(format!(
                        "Silico's {m} is {}construction, FreeCAD's {}",
                        if member.construction { "" } else { "not " },
                        details.say(|| if g.construction { "is" } else { "isn't" }.to_owned())
                    ));
                }
            }
            // A lone point of FreeCAD's that Silico's curves now use (a split at it).
            None if g.kind == "point" && after.points.contains_key(m) => {}
            None => how.push(format!(
                "FreeCAD keeps {} {m} (geometry {}), which Silico's edit removed",
                details.say(|| g.kind.clone()),
                details.say(|| i.to_string())
            )),
        }
    }
    for (m, member) in &after.members {
        if !seen.contains(m) && !touched.members.contains(m) {
            how.push(format!(
                "Silico has {} {m}, which FreeCAD hasn't",
                member.kind
            ));
        }
    }
    // Which ends are one point (D2: a Silico shared point is FreeCAD's coincident ends,
    // #se-share-a-point): each of Silico's points one group of FreeCAD's places, each group one
    // point.
    let joins = Joins::of(fc);
    let describe = |(g, pos): (i32, i32)| -> String {
        let role = match pos {
            1 => "start",
            2 => "end",
            3 => "centre",
            _ => "edge",
        };
        match fc_member(g) {
            Some(m) => format!("{m}'s {role}"),
            None if g < 0 => format!("FreeCAD's {g}"),
            None => format!("FreeCAD's geometry {g}'s {role}"),
        }
    };
    let mut groups_of: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    // The places on touched curves left out: an untouched curve's are compared, so a point
    // it shares with a touched one is too.
    let groups: Vec<Vec<(i32, i32)>> = joins
        .groups()
        .into_iter()
        .map(|group| group.into_iter().filter(|&(g, _)| !fc_touched(g)).collect())
        .collect();
    for (n, group) in groups.iter().enumerate() {
        let points: BTreeSet<String> = group
            .iter()
            .map(|&(g, pos)| fc_name_place(g, pos, false))
            .filter(|name| after.points.contains_key(name) || name == "origin")
            .collect();
        if points.len() > 1 {
            let places: Vec<String> = group.iter().map(|&pl| describe(pl)).collect();
            how.push(format!(
                "FreeCAD joins {}, which are Silico's points {} apart ({NOTE}#se-share-a-point)",
                details.say(|| places.join(", ")),
                points.into_iter().collect::<Vec<_>>().join(", ")
            ));
        }
        for point in group.iter().map(|&(g, pos)| fc_name_place(g, pos, false)) {
            let list = groups_of.entry(point).or_default();
            if !list.contains(&n) {
                list.push(n);
            }
        }
    }
    let apart = |point: &str, list: &[usize]| {
        let split: Vec<String> = list
            .iter()
            .filter_map(|&n| groups.get(n))
            .map(|g| {
                let places: Vec<String> = g.iter().map(|&pl| describe(pl)).collect();
                format!("[{}]", places.join(", "))
            })
            .collect();
        format!(
            "Silico's point {point} is one point, which FreeCAD has apart: {} ({NOTE}#se-share-a-point)",
            details.say(|| split.join(" "))
        )
    };
    groups_of.retain(|point, list| list.len() > 1 && after.points.contains_key(point));
    for (point, list) in &groups_of {
        how.push(apart(point, list));
    }
    // Where the edit put things, before either solve: every point but a merge's from
    // apart, which Silico places and FreeCAD's coincidences pull
    // (#se-the-first-point-the-request-names). FreeCAD solves as it adds a constraint, so a merge's
    // FreeCAD side before the solve is the sketch as it was: its points where the case drew them.
    let exempt = |point: &str| merged.is_some_and(|m| m.contains(point));
    // A line's extend through the drag (#se-a-line-s-end-goes-through): the points Silico's drag
    // moved (the same every run), which FreeCAD's drag settles otherwise each run, short of its
    // target by up to DRAG_BAND (docs/ports/sketcher.md:51), so they compare within that band,
    // before the solve and after it; every other point at the comparison's tolerance, FreeCAD's
    // moving one Silico's drag didn't a difference.
    let drag_moved: BTreeSet<String> = match &p.edit {
        Edit::Extend { curve, .. }
            if !dragged && before.members.get(curve).is_some_and(|m| m.kind == "line") =>
        {
            let moved = |at: [f64; 2], drawn: [f64; 2]| {
                (at[0] - drawn[0]).abs() > sketch::TOLERANCE
                    || (at[1] - drawn[1]).abs() > sketch::TOLERANCE
            };
            after
                .points
                .iter()
                .filter(|(id, at)| before.points.get(*id).is_some_and(|d| moved(**at, *d)))
                .map(|(id, _)| id.clone())
                .collect()
        }
        _ => BTreeSet::new(),
    };
    let within = |point: &str| {
        if drag_moved.contains(point) {
            DRAG_BAND
        } else {
            sketch::TOLERANCE
        }
    };
    // The circles and arcs whose points Silico's drag moved: their radii too.
    let drag_rounds: BTreeSet<String> = after
        .members
        .iter()
        .filter(|(_, m)| matches!(m.kind, "arc" | "circle"))
        .filter(|(_, m)| m.at.values().any(|q| drag_moved.contains(q)))
        .map(|(id, _)| id.clone())
        .collect();
    let round_within = |member: &str| {
        if drag_rounds.contains(member) {
            DRAG_BAND
        } else {
            sketch::TOLERANCE
        }
    };
    // A line's extend writes its moving end at the request's target exactly, after the drag
    // (Fable's decision 3, #299, #se-extend-built): the new length along the line from the other
    // end, worked from the end itself. FreeCAD's drag stops where it stops, short of the target
    // where constraints hold the end, so the harness writes FreeCAD's end at the target too
    // (`edit_extend`, the plan's `target`), and both solves start alike: Silico's is checked
    // at the target exactly, and compared with FreeCAD's within the drag's band as the rest
    // of the frame is.
    let written_end = written_end(&p.edit, &before);
    if let Some((end, target)) = &written_end
        && let Some(ours) = after.points.get(end)
        && ours != target
    {
        how.push(format!(
            "after the edit, before the solve, Silico's {end}, the line's moving end, is at {ours:?}, not the request's target {target:?} exactly ({NOTE}#se-extend-built)"
        ));
    }
    if merged.is_some() {
        for (id, ours) in &after.points {
            if exempt(id) {
                continue;
            }
            if let Some(drawn) = before.points.get(id)
                && ((ours[0] - drawn[0]).abs() > sketch::TOLERANCE
                    || (ours[1] - drawn[1]).abs() > sketch::TOLERANCE)
            {
                how.push(format!(
                    "after the edit, before the solve, Silico's point {id} is at {ours:?}, where FreeCAD's merge starts it from {drawn:?}"
                ));
            }
        }
    } else if !dragged {
        // (A drag FreeCAD lands on another frame of: no place before the solve compares.)
        for (i, g) in fc.edited.iter().enumerate() {
            let gi = i32::try_from(i).unwrap_or(i32::MAX);
            if touched.ids.contains(&g.id) {
                continue;
            }
            for (pos, at) in &g.points {
                let Ok(pos) = pos.parse::<i32>() else {
                    continue;
                };
                let point = fc_name_place(gi, pos, false);
                // A drag its constraints hold short ([`SETTLES_OTHERWISE`]) leaves what it moved
                // where its solver's path takes it, which FreeCAD's unknowns' order takes
                // elsewhere than Silico's: those places aren't compared before the solve, but
                // for the moving end, written at the target on both sides.
                let moving_end = written_end.as_ref().is_some_and(|(end, _)| *end == point);
                if exempt(&point) || (settles && drag_moved.contains(&point) && !moving_end) {
                    continue;
                }
                // The shared arc end's neighbour, which FreeCAD's setRange leaves where the case
                // drew it (#se-a-line-s-end-goes-through); the arc's own end there is compared with
                // Silico's point.
                if let Some(end) = shared
                    && end.point == point
                    && fc_member(gi).as_deref() != Some(end.arc.as_str())
                {
                    if let Some(drawn) = before.points.get(&point)
                        && libm::hypot(at[0] - drawn[0], at[1] - drawn[1]) > sketch::TOLERANCE
                    {
                        how.push(format!(
                            "after the edit, before the solve, FreeCAD's {} is at {}, not where the case drew it, {:?}, as its setRange leaves the neighbour's end (#se-a-line-s-end-goes-through)",
                            details.say(|| describe((gi, pos))),
                            details.say(|| format!("{:?}", shown(*at))),
                            shown(*drawn)
                        ));
                    }
                    continue;
                }
                if let Some(ours) = after.points.get(&point)
                    && ((ours[0] - at[0]).abs() > within(&point)
                        || (ours[1] - at[1]).abs() > within(&point))
                {
                    how.push(format!(
                        "after the edit, before the solve, Silico's point {point} is at {:?}, FreeCAD's {} at {}",
                        shown(*ours),
                        details.say(|| describe((gi, pos))),
                        details.say(|| format!("{:?}", shown(*at)))
                    ));
                }
            }
            if let (Some(m), Some(r)) = (fc_member(gi), g.radius)
                && !(settles && drag_rounds.contains(&m))
                && let Some(ours) = after.radii.get(&m)
                && (ours - r).abs() > round_within(&m)
            {
                how.push(format!(
                    "after the edit, before the solve, Silico's {m} has radius {ours}, FreeCAD's {}",
                    details.say(|| r.to_string())
                ));
            }
        }
    }
    // The constraints, by what they are and name.
    let model = &s.model;
    let ours_member = |g: i32| -> Option<String> {
        usize::try_from(g)
            .ok()
            .and_then(|i| model.elements.get(i))
            .cloned()
    };
    let none = BTreeMap::new();
    let ours_name =
        |g: i32, pos: i32, end: bool| name_place(&after, &ours_member, &none, g, pos, end);
    let ours_touches = |&[g, pos]: &[i32; 2], end: bool| {
        let curve = ours_member(g).is_some_and(|m| touched.members.contains(&m));
        touched.names(curve, pos, end, &ours_name(g, pos, false), &after)
    };
    let ends = |kind: &str| matches!(kind, "Tangent" | "Perpendicular");
    // Silico's constraints that name what's touched, by ID, and FreeCAD's, by index: neither
    // compared.
    let mut ours_touched: BTreeSet<String> = BTreeSet::new();
    let mut theirs_touched: BTreeSet<usize> = BTreeSet::new();
    let mut ours_keys: BTreeMap<Key, Vec<usize>> = BTreeMap::new();
    for (i, c) in model.constraints.iter().enumerate() {
        let Some(id) = &c.id else {
            continue;
        };
        let refs = pairs(c.kind, &c.ints);
        if refs
            .iter()
            .any(|&r| ours_touches(&named_ref(c.kind, r), ends(c.kind)))
        {
            ours_touched.insert(id.clone());
            continue;
        }
        let k = key(c.kind, &refs, c.driving, &ours_name);
        ours_keys.entry(k).or_default().push(i);
    }
    let mut theirs_keys: BTreeMap<Key, Vec<usize>> = BTreeMap::new();
    for (i, c) in fc.constraints.iter().enumerate() {
        if c.kind == "Coincident" {
            continue;
        }
        if c.refs
            .iter()
            .any(|&r| fc_touches(&named_ref(&c.kind, r), ends(&c.kind)))
        {
            theirs_touched.insert(i);
            continue;
        }
        let k = key(&c.kind, &c.refs, c.driving, &fc_name_place);
        theirs_keys.entry(k).or_default().push(i);
    }
    // A trim whose new end two cutters cut within 1e-7 mm of (Fable, 2026-10-30 and 2026-12-17,
    // #se-of-cuts-within-1e-7-mm): Silico holds it on the cutter its rank takes, the tangency made
    // the end's (rank 2) or `on` it (rank 3 or 4), or it's the cutter's own end (rank 1); FreeCAD
    // 1.1.3 on another, by a tie-break that's ID or float noise, a tangency kept edge to edge.
    // That join, and the tangency's form, aren't compared; everything else is.
    let curves_apart: BTreeMap<String, Vec<Vec<String>>> = groups_of
        .iter()
        .map(|(point, list)| {
            let curves = list.iter().filter_map(|&n| groups.get(n)).map(|group| {
                group
                    .iter()
                    .map(|&(g, _)| fc_member(g).unwrap_or_else(|| describe((g, 0))))
                    .collect()
            });
            (point.clone(), curves.collect())
        })
        .collect();
    let mut held_end = None;
    if let Some(tie) = trim_tie(p, &before, &after, &ours_keys, &theirs_keys, &curves_apart) {
        if tie.held
            && let Some(list) = groups_of.get(&tie.taken)
        {
            let said = apart(&tie.taken, list);
            how.retain(|h| *h != said);
            held_end = Some(tie.taken.clone());
        }
        for k in &tie.theirs {
            theirs_keys.remove(k);
        }
        for k in &tie.ours {
            ours_keys.remove(k);
        }
        excused.push(if tie.held {
            format!(
                "a trimmed end that two cutters cut at one place: Silico's is the cutter's own end {}, which the case holds on the curve, FreeCAD 1.1.3's another there, held on {}, by its tie-break, a stated departure ({NOTE}#se-of-cuts-within-1e-7-mm); that the two are one point, that join, and what held the end aren't compared",
                tie.taken, tie.other
            )
        } else if tie.tangency {
            format!(
                "a trimmed end that two cutters cut at one place: Silico holds it on {}, which its tangency names, FreeCAD 1.1.3 on {}, by its tie-break, a stated departure ({NOTE}#se-of-cuts-within-1e-7-mm); that join and the tangency's form aren't compared",
                tie.taken, tie.other
            )
        } else {
            format!(
                "a trimmed end that two cutters neither held to the curve cut at one place: Silico holds it on {}, by its rank's order, FreeCAD 1.1.3 on {}, by its tie-break, a stated departure ({NOTE}#se-of-cuts-within-1e-7-mm); that join isn't compared",
                tie.taken, tie.other
            )
        });
        modulo.push("se-of-cuts-within-1e-7-mm".to_owned());
    }
    // FreeCAD's index to the model's, for the matched.
    let mut to_model: BTreeMap<usize, usize> = BTreeMap::new();
    let keys: BTreeSet<&Key> = ours_keys.keys().chain(theirs_keys.keys()).collect();
    for k in keys {
        let o = ours_keys.get(k).map_or(&[][..], Vec::as_slice);
        let t = theirs_keys.get(k).map_or(&[][..], Vec::as_slice);
        for (&oi, &ti) in o.iter().zip(t) {
            to_model.insert(ti, oi);
            let (oc, tc) = (&model.constraints[oi], &fc.constraints[ti]);
            if DIMENSIONS.contains(&oc.kind)
                && oc.driving
                && let Some(v) = oc.value
                && (v - tc.value).abs() > VALUE_TOLERANCE
            {
                how.push(format!(
                    "{k} is {v} in Silico's ({}), {} in FreeCAD's",
                    oc.id.as_deref().unwrap_or("?"),
                    details.say(|| tc.value.to_string())
                ));
            }
        }
        for &oi in o.iter().skip(t.len()) {
            how.push(format!(
                "Silico has {k} ({}), FreeCAD hasn't",
                model.constraints[oi].id.as_deref().unwrap_or("?")
            ));
        }
        for &ti in t.iter().skip(o.len()) {
            let name = fc.constraints[ti].name.trim_start_matches("s_");
            let named = if name.is_empty() {
                String::new()
            } else {
                format!(" (from {name})")
            };
            how.push(format!(
                "FreeCAD has {}, Silico hasn't",
                details.say(|| format!("{k}{named}"))
            ));
        }
    }
    // The solve, by the sketch oracle's rules, FreeCAD's results in the model's terms.
    let shift = |list: &[usize]| -> Vec<usize> {
        list.iter()
            .filter_map(|&i| {
                i.checked_sub(1)
                    .and_then(|i| to_model.get(&i))
                    .map(|m| m + 1)
            })
            .collect()
    };
    for (name, list) in [
        ("conflicting", &fc.after.conflicting),
        ("redundant", &fc.after.redundant),
        ("partially redundant", &fc.after.partially_redundant),
        ("malformed", &fc.after.malformed),
    ] {
        for &i in list {
            let Some(c) = i.checked_sub(1).and_then(|i| fc.constraints.get(i)) else {
                continue;
            };
            if c.kind != "Coincident"
                && !to_model.contains_key(&(i - 1))
                && !theirs_touched.contains(&(i - 1))
            {
                let k = key(&c.kind, &c.refs, c.driving, &fc_name_place);
                how.push(format!(
                    "FreeCAD finds its {}, which Silico hasn't, {}",
                    details.say(|| k.to_string()),
                    details.say(|| name.to_owned())
                ));
            }
        }
    }
    let mut points = BTreeMap::new();
    for (i, g) in fc.geometry.iter().enumerate() {
        let gi = i32::try_from(i).unwrap_or(i32::MAX);
        for (pos, at) in &g.points {
            if let Ok(pos) = pos.parse::<i32>() {
                points.entry(fc_name_place(gi, pos, false)).or_insert(*at);
            }
        }
    }
    let mut radii = BTreeMap::new();
    for circle in model.circles.keys() {
        let found = fc
            .geometry
            .iter()
            .enumerate()
            .find(|(i, _)| {
                fc_member(i32::try_from(*i).unwrap_or(i32::MAX)).as_ref() == Some(circle)
            })
            .and_then(|(_, geo)| geo.radius);
        if let Some(r) = found {
            radii.insert(circle.clone(), r);
        }
    }
    let mut values = vec![None; model.constraints.len()];
    for (&ti, &oi) in &to_model {
        if let (Some(v), Some(c)) = (values.get_mut(oi), fc.constraints.get(ti)) {
            *v = Some(c.value);
        }
    }
    let theirs = FreecadSolved {
        code: fc.after.code,
        dof: fc.after.dof,
        conflicting: shift(&fc.after.conflicting),
        redundant: shift(&fc.after.redundant),
        partially_redundant: shift(&fc.after.partially_redundant),
        malformed: shift(&fc.after.malformed),
        points,
        radii,
        values,
    };
    // Silico's solve less what's touched: its touched constraints in no list, its touched
    // points and radii not compared.
    let mut ours = s.ours.clone();
    for list in [
        &mut ours.conflicting,
        &mut ours.redundant,
        &mut ours.partially_redundant,
    ] {
        list.retain(|id| !ours_touched.contains(id));
    }
    if let Ok(solution) = &mut ours.outcome {
        solution.points.retain(|id, _| {
            !touched.points.contains(id.as_str()) && !drag_moved.contains(id.as_str())
        });
        solution.radii.retain(|id, _| {
            !touched.members.contains(id.as_str()) && !drag_rounds.contains(id.as_str())
        });
    }
    // At an extended arc's shared end, in the cases measured to vary (SOLVE_VARIES), FreeCAD
    // 1.1.3's solve after setRange fails (-1) in some runs and not in others
    // (#se-a-line-s-end-goes-through): a harness limit where Silico's solved. Only the failure is
    // excused: the degrees of freedom and the diagnostics, found before FreeCAD solves, are still
    // compared, and after the solve the points neither solve moved, a failed solve leaving
    // FreeCAD's where setRange put them.
    let flaky = shared.filter(|_| {
        SOLVE_VARIES.contains(&p.name.as_str()) && fc.after.code == -1 && s.ours.outcome.is_ok()
    });
    if let Some(end) = flaky {
        excused.push(format!(
            "harness limit: FreeCAD 1.1.3's solve after setRange moved arc {}'s shared end {} failed, as it does in some runs and not in others here ({NOTE}#se-a-line-s-end-goes-through); Silico's solved, so FreeCAD's outcome isn't compared, but its diagnostics are, and after the solve the points neither solve moved",
            end.arc, end.point
        ));
    }
    // Silico's solve refusing a line–circle tangency's side, where FreeCAD 1.1.3's tangency has
    // none and its solve puts the circle on the other side (#se-a-tangency-s-side): only that
    // refusal is excused, as a failure of FreeCAD's would be; the degrees of freedom and the
    // diagnostics are still compared.
    let unsigned = unsigned_tangency(s, &theirs);
    if let Some(why) = &unsigned {
        excused.push(why.clone());
        modulo.push("se-a-tangency-s-side".to_owned());
    }
    let theirs = FreecadSolved {
        code: if flaky.is_some() {
            0
        } else if unsigned.is_some() {
            -1
        } else {
            theirs.code
        },
        ..theirs
    };
    let (mut outcome, mut solved) =
        sketch::compare_outcomes_apart(model, &ours, &theirs, !unsettled.any(), details);
    // One constraint redundant on each side, at the same degrees of freedom, Silico's a
    // redundancy beside FreeCAD's in FreeCAD's sketch: without it FreeCAD names its own again,
    // and without both it solves clean (#se-which-of-a-redundant-set). Which of the two is
    // named isn't compared.
    if let Some(why) = redundant_beside(&ours, &theirs, fc, &to_model, model) {
        outcome.retain(|line| !line.starts_with("redundant ["));
        excused.push(why);
        modulo.push("se-which-of-a-redundant-set".to_owned());
    }
    how.extend(outcome);
    // FreeCAD's two ends at a tie's held end, which its sketch doesn't join: `theirs`, one place a
    // point, has the first alone, so the other is compared after the solve here.
    if let (Some(end), Ok(solution), 0) = (&held_end, &ours.outcome, theirs.code)
        && !unsettled.any()
        && let Some(at) = ElementId::new(end).and_then(|id| solution.point(&id))
    {
        let first = theirs.points.get(end);
        for (i, g) in fc.geometry.iter().enumerate() {
            let gi = i32::try_from(i).unwrap_or(i32::MAX);
            for (pos, place) in &g.points {
                if let Ok(pos) = pos.parse::<i32>()
                    && fc_name_place(gi, pos, false) == *end
                    && Some(place) != first
                    && !near(at, *place)
                {
                    solved.push(format!(
                        "after the solve, Silico's point {end} is at {:?}, FreeCAD's {} at {}",
                        shown(at),
                        details.say(|| describe((gi, pos))),
                        details.say(|| format!("{:?}", shown(*place)))
                    ));
                }
            }
        }
    }
    // The points the drag moved, and the radii of the curves they're on, after the solve,
    // within its band; none where FreeCAD's solve settles them otherwise run to run.
    if let (Ok(solution), 0, false) = (&s.ours.outcome, theirs.code, settles) {
        for point in &drag_moved {
            let Some(id) = ElementId::new(point) else {
                continue;
            };
            let (Some(ours), Some(at)) = (solution.points.get(&id), theirs.points.get(point))
            else {
                solved.push(format!(
                    "after the solve, Silico's point {point}, which the drag moved, has no place on one side: Silico's {:?}, FreeCAD's {}",
                    solution.points.get(&id).map(|q| [q[0].mm(), q[1].mm()]),
                    details.say(|| format!("{:?}", theirs.points.get(point)))
                ));
                continue;
            };
            let ours = [ours[0].mm(), ours[1].mm()];
            if (ours[0] - at[0]).abs() > DRAG_BAND || (ours[1] - at[1]).abs() > DRAG_BAND {
                solved.push(format!(
                    "after the solve, Silico's point {point}, which the drag moved, is at {:?}, FreeCAD's at {}, farther apart than the drag's band ({DRAG_BAND:e} mm)",
                    shown(ours),
                    details.say(|| format!("{:?}", shown(*at)))
                ));
            }
        }
        // A circle's radius, which both solves give; an arc's follows from its points.
        for round in drag_rounds
            .iter()
            .filter(|r| model.circles.contains_key(*r))
        {
            let Some(id) = ElementId::new(round) else {
                continue;
            };
            let (Some(ours), Some(r)) = (solution.radii.get(&id), theirs.radii.get(round)) else {
                solved.push(format!(
                    "after the solve, Silico's {round}, whose points the drag moved, has no radius on one side: Silico's {:?}, FreeCAD's {}",
                    solution.radii.get(&id).map(|r| r.mm()),
                    details.say(|| format!("{:?}", theirs.radii.get(round)))
                ));
                continue;
            };
            if (ours.mm() - r).abs() > DRAG_BAND {
                solved.push(format!(
                    "after the solve, Silico's {round}, whose points the drag moved, has radius {}, FreeCAD's {}, farther apart than the drag's band ({DRAG_BAND:e} mm)",
                    ours.mm(),
                    details.say(|| r.to_string())
                ));
            }
        }
    }
    // An unsettled edit: after the solve, every point neither solve moved, but the merged
    // one (#se-the-first-point-the-request-names); what the solves move from different starts, or
    // settle otherwise each run, isn't compared by place.
    let none_merged = BTreeSet::new();
    let mut unmoved = BTreeMap::new();
    let mut unmoved_lines = BTreeMap::new();
    if let (true, Ok(solution), 0) = (unsettled.any(), &s.ours.outcome, theirs.code) {
        let merged = merged.unwrap_or(&none_merged);
        let near = |a: [f64; 2], b: [f64; 2]| {
            (a[0] - b[0]).abs() <= sketch::TOLERANCE && (a[1] - b[1]).abs() <= sketch::TOLERANCE
        };
        // Each point's places in FreeCAD's result: whether its solves left it where the case
        // drew it and where its edit put it, and where it is. A point its edit moved and its
        // solve took back to where it was drawn (an extended arc's shared end,
        // #se-a-line-s-end-goes-through) is one its solve moved.
        type Places = Vec<(bool, [f64; 2])>;
        let mut places: BTreeMap<String, Places> = BTreeMap::new();
        for (i, solved) in fc.geometry.iter().enumerate() {
            let gi = i32::try_from(i).unwrap_or(i32::MAX);
            for (pos, at) in &solved.points {
                let Ok(n) = pos.parse::<i32>() else {
                    continue;
                };
                let id = fc_name_place(gi, n, false);
                if let Some(was) = before.points.get(&id) {
                    let put = fc
                        .edited
                        .iter()
                        .find(|g| g.id == solved.id)
                        .and_then(|g| g.points.get(pos));
                    let left = near(*was, *at) && put.is_none_or(|put| near(*put, *at));
                    places.entry(id).or_default().push((left, *at));
                }
            }
        }
        for (id, [x, y]) in &solution.points {
            let ours = [x.mm(), y.mm()];
            let Some(start) = after.points.get(id.as_str()) else {
                continue;
            };
            let Some(theirs) = places.get(id.as_str()) else {
                continue;
            };
            // Each solve left it within 1e-8 mm of its start, so the two are within twice that
            // of each other where the starts are one (`edit_52_349`: 8e-9 one way and 9e-9 the
            // other); farther, the edit started them apart.
            let alike = |a: [f64; 2], b: [f64; 2]| {
                (a[0] - b[0]).abs() <= 2.0 * sketch::TOLERANCE
                    && (a[1] - b[1]).abs() <= 2.0 * sketch::TOLERANCE
            };
            if merged.contains(id.as_str()) || !near(ours, *start) {
                continue;
            }
            // A point Silico's solve didn't move: whether FreeCAD's places of it are Silico's,
            // whether or not FreeCAD's solve moved it, for the sweeps' reruns.
            let agrees = theirs.iter().all(|(_, at)| alike(ours, *at));
            unmoved.insert(id.as_str().to_owned(), agrees);
            if theirs.iter().any(|(left, _)| !left) {
                continue;
            }
            if let Some((_, at)) = theirs.iter().find(|(_, at)| !alike(ours, *at)) {
                let line = format!(
                    "after the solve, Silico's point {id}, which neither solve moved, is at {ours:?}, FreeCAD's at {}",
                    details.say(|| format!("{at:?}"))
                );
                unmoved_lines.insert(line.clone(), id.as_str().to_owned());
                solved.push(line);
            }
        }
    }
    Compared {
        how,
        solved,
        unmoved,
        unmoved_lines,
    }
}

/// How Silico's edited sketch and FreeCAD's differ: in all but where the solves put things,
/// and in that, which only two solves that both succeeded give; and, in an unsettled edit,
/// each point Silico's solve didn't move ([`Verdict::unmoved`], [`Verdict::unmoved_lines`]).
struct Compared {
    how: Vec<String>,
    solved: Vec<String>,
    unmoved: BTreeMap<String, bool>,
    unmoved_lines: BTreeMap<String, String>,
}

#[path = "sketch_edit_nudge.rs"]
pub mod nudge;
#[path = "sketch_edit_rerun.rs"]
pub mod rerun;

#[cfg(test)]
#[path = "sketch_edit_tests.rs"]
mod tests;
