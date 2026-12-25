//! A rebuilt document's warnings (docs/design/m4.1-command-api.md, *Warnings*, decision 17):
//! what `check` finds that fails nothing, each in the error contract's shape with a code of
//! its own ([`WarningCode`]). A warning never refuses a command, blocks a save, or sets an
//! exit code.
//!
//! Eight codes, each from the model alone, so a gate's refusal (no model) has none:
//! - `ends_not_joined` (M3.2's D2): ends of a sketch's profile curves (lines and arcs that
//!   aren't construction geometry) that are separate points FreeCAD would join, on the sketch
//!   as it solved: points strictly closer than FreeCAD's joining distance, 1e-7 mm, grouped
//!   with each other and so on through each other, as FreeCAD's wire join chains them
//!   (`BRepLib_MakeWire` grows the tolerance of the vertex it joins an end to: ends at
//!   x = 0, 6e-8, and 1.2e-7 become one vertex, at 6e-8 with a tolerance of 1.6e-7, and an
//!   end at 3.2e-7 stays apart, in FreeCAD 1.1.3, run headless). One warning a group of
//!   points (a cluster), not one a pair, as FreeCAD's missing-coincidence analysis reports
//!   a group (k − 1 missing for a group of k: `SketchAnalysis`, c036128aa0, its tests
//!   6e4c61881b), though that analysis groups only the ends near the first of a run sorted
//!   by position, each axis apart, without chaining. Naming its points alone, which are
//!   what isn't joined (FreeCAD's vertex pair); its cause the largest distance between two
//!   of its points; its suggestion to share one point, the curves ending at the points
//!   named ending at one of them, after, for each curve with both its ends in the cluster,
//!   which sharing one would collapse, the advice to lengthen it (a line, or an arc short
//!   of a half turn) or the sketch gate's for an arc whose ends are one place (an arc past
//!   a half turn), as the profile's refusal of the same ends says
//!   (`profile::collapsing_advice`). The grouping is the profile's ([`crate::profile`]'s
//!   open ends that should be one point), each with its own comparison.
//!
//!   *Scope.* Measured between the points the file holds, as M3.5's profile measures them
//!   and as a fix moves them: FreeCAD measures between the vertices of the edges it builds
//!   from them (a line's end at its start plus its direction times its length, an arc's at
//!   its angles on its circle), which sit some ulps off (an arc's, up to the solve's
//!   convergence), by arithmetic that differs between its platforms; so within that much of
//!   1e-7 the verdict can differ from FreeCAD's. FreeCAD's join also depends on the edges'
//!   order (which vertex the others join to, and how far its tolerance grows), which
//!   grouping through each other mostly matches. FreeCAD's Validate tool finds gaps up to
//!   1e-4 mm by default (`Precision::Confusion()` × 1000, each axis apart, inclusive);
//!   Silico warns only of the gaps FreeCAD's wires would join (1e-7, strictly), and a larger
//!   gap a feature sweeps is M3.5's profile refusal.
//! - `constraints_redundant` (M3.3): a solved sketch's redundant constraints, each agreeing
//!   with the rest (decision 5; one that disagrees is a problem, `over_constrained`, and the
//!   sketch doesn't solve), all of whose equations repeat others' (FreeCAD's "redundant
//!   constraints", which it advises removing): one warning a sketch, naming them all.
//! - `constraints_partially_redundant` (M3.3, its code approved at M4's close): a solved
//!   sketch's constraints only part of whose equations repeat others', agreeing with the
//!   rest (FreeCAD's "partially redundant", which it doesn't advise removing: removing one
//!   frees what only it fixes): one warning a sketch, naming them all, its own code since
//!   its advice is the opposite.
//! - `fingerprint_missing` (the maintainer, 2026-10-26): a feature that built, whose file
//!   stores no fingerprint, so a change in what it builds isn't caught as drift. Only where a
//!   save would store one: a feature that failed, was blocked, couldn't be measured, or
//!   measures past what a fingerprint holds has none to store, and a sketch never holds one.
//!   Nor one an open transaction's edits reached (decision 28): its commit writes its
//!   fingerprint, and `format` is refused there. Outside a transaction a feature carried
//!   from a save that couldn't write its record (it failed, or the kernel faulted) and has
//!   built since is warned of: nothing writes it until the next save, and `format` can.
//!   Judged by what the file stores: a model older than its session's document (the newest
//!   published, after a save that wrote a sketch's solve and so didn't publish) doesn't warn
//!   of a feature that document stores a fingerprint for now
//!   (docs/design/m4.1-warnings-addendum.md).
//! - `fingerprint_incomplete` (Fable's decision, 2026-11-09): a feature that built, whose
//!   stored fingerprint doesn't record a measure a later Silico added, so a change there
//!   isn't caught as drift: today its centre, in a fingerprint written before Silico stored
//!   one (#389), its box there and its centre left out (`Fingerprint::records_center`),
//!   where the solid has material. The rebuild isn't compared on that measure until
//!   `format`, or a commit that reaches the feature, writes it in. Spared as
//!   `fingerprint_missing` is.
//! - `instances_changed_nothing` (docs/design/m6.0-patterns.md, section 4.3; decision 6 of
//!   docs/ports/patterns.md): a pattern or mirror that built, some of whose instances'
//!   copies add or remove nothing (none of their faces in the result, by the history's
//!   fates: none kept, modified, or generating; or each also an earlier input's, section
//!   4.3's rule), one warning a pattern, naming each such instance as `skip` takes it,
//!   sorted as `skip` is, the first hundred and their total, the message naming each
//!   original's, and a hole's copies by their point; from the verdicts the model keeps
//!   (`Model::pattern_verdicts`), uncapped. Not spared inside a transaction: it's the
//!   geometry's, not the file's.
//! - `holes_changed_nothing` (docs/ports/hole.md, section 7.5, decision 8): a hole that
//!   built, some of whose holes remove nothing (none of their faces in the result, or each
//!   also the base's or an earlier hole's, by its cut's history's fates, as a pattern's
//!   instance is judged), one warning a hole, naming
//!   each such hole's point by its ID, bare, as a sketch feature's errors name a sketch's
//!   members, in ID order, the first hundred and their total; its parameter `sketch`. Not
//!   spared inside a transaction, as `instances_changed_nothing` isn't.
//! - `tool_material_dropped` (docs/design/quantities-and-materials.md, section 3.4): a `fuse`
//!   or `common` that built, whose tool's body has a material in force, its own or the part's,
//!   that isn't its base's body's: the body they make is of its base's, so nothing of it is
//!   said to be of the tool's. By each material's ID, from the model's document alone; a tool
//!   with none has none to drop, and what's left after a `cut` is its base's. Its parameter
//!   `tool`. Not spared inside a transaction: no commit mends it.
//!
//! **Order:** by timeline (the document's features, in order), then by code, in
//! [`WarningCode`]'s order (`ends_not_joined`, `constraints_redundant`,
//! `fingerprint_missing`, `constraints_partially_redundant`, `fingerprint_incomplete`,
//! `instances_changed_nothing`, `holes_changed_nothing`, `tool_material_dropped`), then,
//! for a sketch's `ends_not_joined`, by cluster, by its least point ID. The first
//! [`PROBLEMS_LISTED`](crate::document::PROBLEMS_LISTED) are listed, all counted, as
//! problems are. Nothing depends on the order the file lists a sketch's members in.

use std::collections::{BTreeMap, BTreeSet};

use silico_protocol::{LENGTH_TOLERANCE, format_number};

use crate::document::{
    BodyMaterials, Document, ElementId, Feature, FeatureId, Fingerprint, Made, Operation,
    PROBLEMS_LISTED, PatternFeature, Sketch,
};
use crate::pattern::{Nothing, StepVerdict, StepWords};
use crate::profile::{
    Collapsing, CurveKind, collapsing_advice, one_place_groups, sweeps_past_half_turn,
};
use crate::recompute::{Built, FeatureOutcome, Model};
use crate::sketch::SketchSolution;
use crate::{Warning, WarningCode};

/// FreeCAD's joining distance, in millimetres: two edge ends strictly closer than this are
/// joined into one vertex as FreeCAD builds a sketch's wires (`TopoShape::makeElementWires`,
/// whose `BRepBuilderAPI_MakeWire::Add` joins a vertex `l < tolerance` from one already in
/// the wire, each vertex's tolerance `Precision::Confusion()`, 1e-7 mm:
/// `BRepLib_MakeWire.cxx`). OCCT's length tolerance, [`LENGTH_TOLERANCE`].
const FREECAD_WIRE_JOIN: f64 = LENGTH_TOLERANCE;

/// A document's warnings: the first [`PROBLEMS_LISTED`] in order (the module's *Order*),
/// and how many there are, listed or not.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Warnings {
    listed: Vec<Warning>,
    total: u64,
}

impl Warnings {
    /// None.
    pub fn none() -> Self {
        Self::default()
    }

    /// `warnings`, each listed up to the first [`PROBLEMS_LISTED`], all counted: for a
    /// client or a test with warnings of its own to write.
    pub fn of(warnings: impl IntoIterator<Item = Warning>) -> Self {
        let mut all = Self::none();
        for warning in warnings {
            all.push_with(|| warning);
        }
        all
    }

    /// The warnings listed: every one, or the first [`PROBLEMS_LISTED`].
    pub fn listed(&self) -> &[Warning] {
        &self.listed
    }

    /// How many there are, listed or not.
    pub fn total(&self) -> u64 {
        self.total
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.total == 0
    }

    /// The warning `warning` makes counted, and listed if there's room: made only then.
    fn push_with(&mut self, warning: impl FnOnce() -> Warning) {
        self.total += 1;
        if self.listed.len() < PROBLEMS_LISTED {
            self.listed.push(warning());
        }
    }
}

/// `model`'s warnings, in order (the module's *Order*): none of a missing or incomplete
/// fingerprint for a feature in `spared`: the features an open transaction's edits reached,
/// whose commit writes their fingerprints (decision 28), and, for a model older than its
/// session's document, those whose record that document holds now answers what the model
/// would say (docs/design/m4.1-warnings-addendum.md).
pub fn of(model: &Model, spared: &BTreeSet<FeatureId>) -> Warnings {
    let _span = tracing::info_span!("warnings").entered();
    let mut warnings = Warnings::none();
    let materials = body_materials(model.document());
    // The model's features are its document's, in order.
    for (feature, (_, outcome)) in model.document().features.iter().zip(model.features()) {
        let materials = materials.as_ref();
        of_feature(model, feature, outcome, spared, materials, &mut warnings);
    }
    tracing::debug!(total = warnings.total(), "warned");
    warnings
}

/// How many warnings `model` has on each of its features, in its timeline order, each
/// counted whole (where [`of`] lists the document's first [`PROBLEMS_LISTED`]): what the
/// timeline marks each feature with. `spared` as [`of`]'s.
pub fn per_feature(model: &Model, spared: &BTreeSet<FeatureId>) -> Vec<(FeatureId, u64)> {
    let materials = body_materials(model.document());
    model
        .document()
        .features
        .iter()
        .zip(model.features())
        .map(|(feature, (_, outcome))| {
            let mut warnings = Warnings::none();
            let materials = materials.as_ref();
            of_feature(model, feature, outcome, spared, materials, &mut warnings);
            (feature.id.clone(), warnings.total())
        })
        .collect()
}

/// What each of `document`'s bodies is made of, or none for a document of no materials, as
/// most are, none of whose bodies has any.
fn body_materials(document: &Document) -> Option<BodyMaterials<'_>> {
    (!document.materials.is_empty()).then(|| BodyMaterials::of(document))
}

/// `feature`'s warnings, built as `outcome` says, added to `warnings`; `materials` what each
/// body of the model's document is made of ([`body_materials`]).
fn of_feature(
    model: &Model,
    feature: &Feature,
    outcome: &FeatureOutcome,
    spared: &BTreeSet<FeatureId>,
    materials: Option<&BodyMaterials<'_>>,
    warnings: &mut Warnings,
) {
    match (&feature.operation, outcome) {
        (Operation::Sketch(sketch), FeatureOutcome::Sketch(solution)) => {
            ends_not_joined(&feature.id, sketch, solution, warnings);
            constraints_redundant(&feature.id, solution, warnings);
        }
        (_, FeatureOutcome::Built { built, .. }) if !spared.contains(&feature.id) => {
            fingerprint_missing(feature, built, warnings);
            fingerprint_incomplete(feature, built, warnings);
        }
        _ => {}
    }
    // A pattern or hole that built, whatever a transaction reached: its copies or holes that
    // changed nothing, after its fingerprint's warnings, as the codes are ordered.
    if let FeatureOutcome::Built { built, .. } = outcome {
        instances_changed_nothing(model, feature, warnings);
        holes_changed_nothing(model, feature, built, warnings);
        if let Some(materials) = materials {
            tool_material_dropped(model.document(), feature, materials, warnings);
        }
    }
}

/// `tool_material_dropped` (docs/design/quantities-and-materials.md, section 3.4), of a
/// boolean that built: its message says the rule, that the body is of its base's material, and
/// its suggestion where each of the two bodies' is set.
fn tool_material_dropped(
    document: &Document,
    feature: &Feature,
    materials: &BodyMaterials<'_>,
    warnings: &mut Warnings,
) {
    let (Operation::Fuse { base, tool } | Operation::Common { base, tool }) = &feature.operation
    else {
        return;
    };
    let (Some(base_start), Some(tool_start)) = (materials.start(base), materials.start(tool))
    else {
        return;
    };
    let kept = materials.in_force(base);
    let Some(dropped) = materials
        .in_force(tool)
        .filter(|dropped| Some(*dropped) != kept)
    else {
        return;
    };
    warnings.push_with(|| {
        let kept = kept.map_or_else(
            || "and its base has none".to_owned(),
            |kept| document.material_named(kept),
        );
        Warning::new(
            WarningCode::ToolMaterialDropped,
            format!(
                "{}'s body takes its base's material, {kept}, so its tool's, {}, is dropped",
                feature.id,
                document.material_named(dropped)
            ),
        )
        .with_feature(feature.id.as_str())
        .with_parameter("tool")
        .with_suggestion(format!(
            "give both one material, set where each body starts ({} and {}) or on the part; or, if it's made of two, leave them two bodies",
            base_start.id, tool_start.id
        ))
    });
}

/// `holes_changed_nothing` (docs/ports/hole.md, section 7.5), of a hole that built, from its
/// cut's history: input 1 the hole at its first point, input k + 1 the hole at its point
/// k + 1, its points in ID order (`hole::hole_points`) of its sketch as the model holds it.
fn holes_changed_nothing(model: &Model, feature: &Feature, built: &Built, warnings: &mut Warnings) {
    let (Operation::Hole { sketch, .. }, Some(history)) = (&feature.operation, &built.history)
    else {
        return;
    };
    let Some(Operation::Sketch(drawn)) = model.feature(sketch).map(|f| &f.operation) else {
        return;
    };
    let points = crate::hole::hole_points(drawn);
    let nothing = crate::pattern::nothing_changed(history, silico_protocol::CopiesOp::Cut);
    let said = |how: Nothing| -> Vec<&ElementId> {
        points
            .iter()
            .enumerate()
            .filter(|(k, _)| nothing.get(k + 1).copied().flatten() == Some(how))
            .map(|(_, point)| *point)
            .collect()
    };
    let (missed, landed) = (said(Nothing::Missed), said(Nothing::Landed));
    // Every point named, in ID order.
    let named: Vec<&ElementId> = points
        .iter()
        .filter(|point| missed.contains(point) || landed.contains(point))
        .copied()
        .collect();
    if named.is_empty() {
        return;
    }
    let plural = named.len() > 1;
    let warning = Warning::new(
        WarningCode::HolesChangedNothing,
        crate::hole::changed_nothing_message(&feature.id, sketch, &missed, &landed),
    )
    .with_feature(feature.id.as_str())
    .with_elements(named.iter().take(PROBLEMS_LISTED).map(ToString::to_string))
    .with_elements_total(named.len() as u64)
    .with_parameter("sketch")
    .with_suggestion(if plural {
        "move the points onto the base, or make them construction if no holes are meant there"
    } else {
        "move the point onto the base, or make it construction if no hole is meant there"
    });
    warnings.push_with(|| warning);
}

/// `instances_changed_nothing` (docs/design/m6.0-patterns.md, section 4.3), of a pattern
/// or mirror that built, from the verdicts the model keeps, uncapped, which the `pattern`
/// read gives every one of ([`changed_nothing_warning`]).
fn instances_changed_nothing(model: &Model, feature: &Feature, warnings: &mut Warnings) {
    let (Some(verdicts), Made::Pattern(kind)) = (
        model.pattern_verdicts(&feature.id),
        feature.operation.made(),
    ) else {
        return;
    };
    if let Some(warning) = changed_nothing_warning(&feature.id, kind, verdicts) {
        warnings.push_with(|| warning);
    }
}

/// Pattern `id`'s warning, of type `kind`, from its steps' `verdicts`: naming each instance a
/// step of one of its originals changed nothing of (none of its copy's faces in the result,
/// or each also an earlier input's, by the history's fates, section 4.3's rule), each once,
/// sorted as `skip` is, the first [`PROBLEMS_LISTED`] and their total, the message naming
/// each original's where there are several. Its parameter is `skip`, where its elements
/// paste; a mirror's, which has no `skip`, is `copies` (section 4.3). Where a hole is named,
/// its suggestion adds that skip takes an instance whole, every hole of it (a mirror's, that
/// taking the hole out of copies does). None if no step changed nothing of any.
pub(crate) fn changed_nothing_warning(
    id: &FeatureId,
    kind: PatternFeature,
    verdicts: &[StepVerdict],
) -> Option<Warning> {
    let steps: Vec<StepWords<'_>> = verdicts
        .iter()
        .map(|v| StepWords {
            original: v.original.as_ref(),
            fuses: v.op == silico_protocol::CopiesOp::Fuse,
            points: &v.points,
            idle: &v.idle,
        })
        .collect();
    let message = crate::pattern::changed_nothing_message(id, kind.word(), &steps)?;
    let instances: BTreeSet<&crate::naming::Instance> = verdicts
        .iter()
        .flat_map(|v| v.changed_nothing.iter())
        .collect();
    let warning = Warning::new(WarningCode::InstancesChangedNothing, message)
        .with_feature(id.as_str())
        .with_elements(
            instances
                .iter()
                .take(PROBLEMS_LISTED)
                .map(ToString::to_string),
        )
        .with_elements_total(instances.len() as u64);
    // A hole named: skipping an instance, or taking the hole out of a mirror's copies,
    // takes every hole of it (Fable, 2026-12-04).
    let hole = verdicts
        .iter()
        .any(|v| !v.points.is_empty() && !v.idle.is_empty());
    let (parameter, suggestion, whole) = if kind == PatternFeature::Mirror {
        (
            "copies",
            "take the original out of copies if it isn't meant; a copy inside the base, or a pocket's copy that misses it, is built exactly as asked",
            "; taking a hole out of copies takes every hole of it",
        )
    } else {
        (
            "skip",
            "lower count or add them to skip if they aren't meant; a copy inside the base, or a pocket's copy that misses it, is built exactly as asked",
            "; skip takes an instance whole, with every hole of it",
        )
    };
    Some(warning.with_parameter(parameter).with_suggestion(if hole {
        format!("{suggestion}{whole}")
    } else {
        suggestion.to_owned()
    }))
}

/// The distance between two points as FreeCAD measures it when it joins a sketch's wires
/// (`gp_Pnt::Distance` on the sketch's own coordinates, z 0): the square root of the sum of
/// the squared differences, each step rounded as a double, in that order. Not
/// `silico_protocol::distance`, the profile's and the kernel's (`libm`'s `hypot`), which
/// can round otherwise in the last bit, and so join otherwise at 1e-7.
fn freecad_distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    (dx * dx + dy * dy).sqrt()
}

/// Whether FreeCAD joins two ends `distance` apart (by [`freecad_distance`]): strictly
/// closer than [`FREECAD_WIRE_JOIN`].
fn freecad_joins(distance: f64) -> bool {
    distance < FREECAD_WIRE_JOIN
}

/// An end of the sketch's profile curves: the point, where it solved, and the curves that end
/// there, in ID order.
struct End<'a> {
    point: &'a ElementId,
    at: [f64; 2],
    curves: Vec<&'a ElementId>,
}

/// A profile curve of the sketch: its kind, the points it ends at, and, for an arc, whether
/// it sweeps past a half turn as it solved ([`sweeps_past_half_turn`]).
struct Curve<'a> {
    kind: CurveKind,
    ends: [&'a ElementId; 2],
    past_half_turn: bool,
}

/// Each cluster of `sketch`'s curve ends FreeCAD would join that aren't one point, a warning
/// each (the module's `ends_not_joined`), by its least point ID.
fn ends_not_joined(
    id: &FeatureId,
    sketch: &Sketch,
    solution: &SketchSolution,
    warnings: &mut Warnings,
) {
    // The profile curves, by ID, and each point one ends at, by ID, with the curves ending
    // there.
    let lines = sketch.lines.iter().filter(|l| !l.construction).map(|l| {
        let ends = [&l.from, &l.to];
        let kind = CurveKind::Line;
        let past_half_turn = false;
        (
            &l.id,
            Curve {
                kind,
                ends,
                past_half_turn,
            },
        )
    });
    let arcs = sketch.arcs.iter().filter(|a| !a.construction).map(|a| {
        let ends = [&a.start, &a.end];
        let kind = CurveKind::Arc;
        let solved = [&a.center, &a.start, &a.end].map(|point| solution.point(point));
        let past_half_turn = match solved {
            [Some(c), Some(s), Some(e)] => sweeps_past_half_turn(c, s, e),
            // A point the solve doesn't have ends at no place, so in no cluster.
            _ => false,
        };
        (
            &a.id,
            Curve {
                kind,
                ends,
                past_half_turn,
            },
        )
    });
    let curves: BTreeMap<&ElementId, Curve<'_>> = lines.chain(arcs).collect();
    let mut at: BTreeMap<&ElementId, Vec<&ElementId>> = BTreeMap::new();
    for (&id, curve) in &curves {
        for point in curve.ends {
            at.entry(point).or_default().push(id);
        }
    }
    // In the points' ID order, so each cluster is too, and the clusters by their least.
    let ends: Vec<End<'_>> = at
        .into_iter()
        .filter_map(|(point, mut curves)| {
            curves.sort();
            curves.dedup();
            Some(End {
                point,
                at: solution.point(point)?,
                curves,
            })
        })
        .collect();
    if ends.len() < 2 {
        return;
    }
    let _span =
        tracing::debug_span!("ends_not_joined", sketch = id.as_str(), ends = ends.len()).entered();
    let places: Vec<[f64; 2]> = ends.iter().map(|end| end.at).collect();
    let all: Vec<usize> = (0..ends.len()).collect();
    let clusters = one_place_groups(&all, &places, |p, q| freecad_joins(freecad_distance(p, q)));
    for cluster in clusters.iter().filter(|cluster| cluster.len() >= 2) {
        warnings.push_with(|| cluster_warning(id, &ends, &curves, cluster));
    }
}

/// The warning of `cluster`, indices into `ends` in ID order: its points (the first
/// [`PROBLEMS_LISTED`] of them, all counted), which are what isn't joined; its cause the
/// largest distance between two of its points. A curve (of `profile`, the sketch's) with
/// both its ends in the cluster would collapse if they were one point, so its suggestion is
/// first the advice for it, as the profile's refusal of the same ends says
/// ([`collapsing_advice`]).
fn cluster_warning(
    id: &FeatureId,
    ends: &[End<'_>],
    profile: &BTreeMap<&ElementId, Curve<'_>>,
    cluster: &[usize],
) -> Warning {
    let points: Vec<&ElementId> = cluster.iter().map(|&i| ends[i].point).collect();
    // The curves ending at the points, each once, by ID: not named, only looked through for
    // those the suggestion advises on.
    let mut curves: Vec<&ElementId> = cluster
        .iter()
        .flat_map(|&i| ends[i].curves.iter().copied())
        .collect();
    curves.sort();
    curves.dedup();
    let both_ends: Vec<Collapsing<&str>> = curves
        .iter()
        .filter_map(|&c| {
            let curve = profile.get(c)?;
            let both = curve.ends.iter().all(|end| points.contains(end));
            both.then_some(Collapsing {
                id: c.as_str(),
                kind: curve.kind,
                past_half_turn: curve.past_half_turn,
            })
        })
        .collect();
    let mut farthest = 0.0_f64;
    for (k, &i) in cluster.iter().enumerate() {
        for &j in &cluster[k + 1..] {
            farthest = farthest.max(freecad_distance(ends[i].at, ends[j].at));
        }
    }
    let n = points.len();
    let cause = if n == 2 {
        format!(
            "the points are {} mm apart, closer than FreeCAD's joining distance of {} mm",
            format_number(farthest),
            format_number(FREECAD_WIRE_JOIN)
        )
    } else {
        format!(
            "the points are at most {} mm apart, each closer than FreeCAD's joining distance \
             of {} mm to another of them",
            format_number(farthest),
            format_number(FREECAD_WIRE_JOIN)
        )
    };
    Warning::new(
        WarningCode::EndsNotJoined,
        format!(
            "{n} points that end curves are at one place but aren't one point, so the \
             profile is open there"
        ),
    )
    .with_feature(id.as_str())
    .with_elements(points.iter().take(PROBLEMS_LISTED).map(|e| e.as_str()))
    .with_elements_total(n as u64)
    .with_cause(cause)
    .with_suggestion(if both_ends.is_empty() {
        SHARE_ONE_POINT.to_owned()
    } else {
        collapsing_advice(&both_ends, SHARE_ONE_POINT)
    })
}

/// `ends_not_joined`'s suggestion: alone, or, after the advice for each curve with both its
/// ends in the cluster, after "then " ([`collapsing_advice`]).
const SHARE_ONE_POINT: &str =
    "share one point: make the curves that end at the points named end at one of them";

/// A solved sketch's redundant constraints, which agree with the rest: one warning naming
/// those all of whose equations repeat others' (`constraints_redundant`), then one naming
/// those only part of whose equations do (`constraints_partially_redundant`), the first
/// hundred of each, all counted, in ID order.
fn constraints_redundant(id: &FeatureId, solution: &SketchSolution, warnings: &mut Warnings) {
    let redundant = &solution.redundant;
    let n = redundant.len();
    if n > 0 {
        warnings.push_with(|| {
            // FreeCAD's "Sketch with redundant constraints", "Remove the following redundant
            // constraints:" (`SketchObject::execute`, `appendRedundantMsg`), in Silico's words.
            let message = if n == 1 {
                "a constraint of the sketch is redundant: it repeats what its other \
                 constraints already fix, and agrees with them"
                    .to_owned()
            } else {
                format!(
                    "{n} constraints of the sketch are redundant: they repeat what its other \
                     constraints already fix, and agree with them"
                )
            };
            Warning::new(WarningCode::ConstraintsRedundant, message)
                .with_feature(id.as_str())
                .with_elements(redundant.keys().take(PROBLEMS_LISTED).map(|c| c.as_str()))
                .with_elements_total(n as u64)
                .with_cause(
                    "the solver solved the sketch without the equations they repeat, and each \
                     holds on the solution",
                )
                .with_suggestion(
                    "remove the constraints named, or make a dimension among them a reference \
                     (`driving: false`), keeping the sketch as constrained as it is",
                )
        });
    }
    let partly = &solution.partially_redundant;
    let n = partly.len();
    if n > 0 {
        warnings.push_with(|| {
            // FreeCAD's "Some constraints in combination are partially redundant"
            // (`TaskSketcherMessages`), which it shows apart from the redundant ones, with no
            // advice to remove them (65fb44df6c, b01313c0d8), in Silico's words.
            let message = if n == 1 {
                "a constraint of the sketch is partly redundant: only part of what it fixes \
                 is repeated by its other constraints, and that part agrees with them"
                    .to_owned()
            } else {
                format!(
                    "{n} constraints of the sketch are partly redundant: only part of what each \
                     fixes is repeated by its other constraints, and that part agrees with them"
                )
            };
            Warning::new(WarningCode::ConstraintsPartiallyRedundant, message)
                .with_feature(id.as_str())
                .with_elements(partly.keys().take(PROBLEMS_LISTED).map(|c| c.as_str()))
                .with_elements_total(n as u64)
                .with_cause(
                    "the solver solved the sketch without the equations of theirs that repeat \
                     others, and each holds on the solution",
                )
                .with_suggestion(
                    "review the constraints named: each also fixes what no other constraint \
                     does, so removing one would loosen the sketch",
                )
        });
    }
}

/// `feature`'s `fingerprint_incomplete` (the module's), if it built as `built` and the
/// fingerprint its file stores doesn't record a measure a save would store: its centre, in
/// a fingerprint written before Silico stored one ([`Fingerprint::records_center`]), of a
/// solid with material in it.
fn fingerprint_incomplete(feature: &Feature, built: &Built, warnings: &mut Warnings) {
    let Some(stored) = &feature.fingerprint else {
        return;
    };
    let rebuilt = built.summary().and_then(Fingerprint::of);
    if stored.records_center() || rebuilt.is_none_or(|rebuilt| rebuilt.center.is_none()) {
        return;
    }
    warnings.push_with(|| {
        Warning::new(
            WarningCode::FingerprintIncomplete,
            format!(
                "{} built, but its stored fingerprint doesn't record its center, so a change \
                 there isn't caught as drift",
                feature.id
            ),
        )
        .with_feature(feature.id.as_str())
        .with_parameter("fingerprint.center")
        .with_suggestion("format the document to store it")
    });
}

/// `feature`'s `fingerprint_missing` (the module's), if it built as `built` and a save
/// would store a fingerprint its file doesn't hold.
fn fingerprint_missing(feature: &Feature, built: &Built, warnings: &mut Warnings) {
    if feature.fingerprint.is_some() || built.summary().and_then(Fingerprint::of).is_none() {
        return;
    }
    warnings.push_with(|| {
        Warning::new(
            WarningCode::FingerprintMissing,
            format!(
                "{} built, but its file stores no fingerprint, so a change in what it builds \
                 isn't caught as drift",
                feature.id
            ),
        )
        .with_feature(feature.id.as_str())
        .with_parameter("fingerprint")
        .with_suggestion("format the document to store it")
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::naming::Instance;
    use silico_protocol::CopiesOp;

    fn id(text: &str) -> FeatureId {
        FeatureId::new(text).unwrap()
    }

    fn verdict(original: Option<&str>, op: CopiesOp, nothing: &[&[u32]]) -> StepVerdict {
        StepVerdict {
            original: original.map(id),
            op,
            solids: 1,
            base_solids: 1,
            off_base: Vec::new(),
            changed_nothing: nothing.iter().map(|o| Instance::new(o).unwrap()).collect(),
            points: std::sync::Arc::from([]),
            idle: nothing
                .iter()
                .map(|o| crate::pattern::Idle {
                    instance: Instance::new(o).unwrap(),
                    hole: 0,
                    how: crate::pattern::Nothing::Missed,
                })
                .collect(),
        }
    }

    #[test]
    fn a_hole_named_adds_that_skip_or_copies_takes_every_hole_of_it() {
        // Fable, 2026-12-04: where a hole's copy is named, the suggestion adds what skip, or
        // a mirror's copies, takes; a hole step that named nothing adds nothing.
        let points: std::sync::Arc<[ElementId]> = std::sync::Arc::from(
            ["pb000001", "pb000002"]
                .map(|p| ElementId::new(p).unwrap())
                .as_slice(),
        );
        let hole = |idle: Vec<crate::pattern::Idle>| StepVerdict {
            original: Some(id("h0000001")),
            op: CopiesOp::Cut,
            solids: 1,
            base_solids: 1,
            off_base: Vec::new(),
            changed_nothing: idle.iter().map(|i| i.instance.clone()).collect(),
            points: std::sync::Arc::clone(&points),
            idle,
        };
        let landed = vec![crate::pattern::Idle {
            instance: Instance::new(&[1]).unwrap(),
            hole: 1,
            how: crate::pattern::Nothing::Landed,
        }];
        let mirror = changed_nothing_warning(
            &id("m0000001"),
            PatternFeature::Mirror,
            &[hole(landed.clone())],
        )
        .unwrap();
        assert_eq!(
            mirror.message(),
            "mirror m0000001: the copy of the hole at point pb000002 in instance 1 removes nothing (each of its faces in the result is also the base's or an earlier copy's)"
        );
        assert_eq!(
            mirror.suggestion(),
            Some(
                "take the original out of copies if it isn't meant; a copy inside the base, or a pocket's copy that misses it, is built exactly as asked; taking a hole out of copies takes every hole of it"
            )
        );
        // A hole of one point is a hole too: its point named, and skip's words added.
        let single = StepVerdict {
            points: std::sync::Arc::from(&points[..1]),
            ..hole(vec![crate::pattern::Idle {
                instance: Instance::new(&[3]).unwrap(),
                hole: 0,
                how: crate::pattern::Nothing::Missed,
            }])
        };
        let one =
            changed_nothing_warning(&id("t0000002"), PatternFeature::Linear, &[single]).unwrap();
        assert_eq!(
            one.message(),
            "linear_pattern t0000002: the copy of the hole at point pb000001 in instance 3 removes nothing (none of its faces is in the result)"
        );
        assert!(
            one.suggestion().is_some_and(
                |s| s.ends_with("; skip takes an instance whole, with every hole of it")
            ),
            "{:?}",
            one.suggestion()
        );
        // A pocket's copy named beside a hole step that named nothing: no word of holes.
        let pocket = verdict(Some("q0000001"), CopiesOp::Cut, &[&[2]]);
        let linear = changed_nothing_warning(
            &id("t0000001"),
            PatternFeature::Linear,
            &[hole(Vec::new()), pocket],
        )
        .unwrap();
        assert_eq!(
            linear.suggestion(),
            Some(
                "lower count or add them to skip if they aren't meant; a copy inside the base, or a pocket's copy that misses it, is built exactly as asked"
            )
        );
    }

    #[test]
    fn a_mirrors_warning_names_copies_where_a_patterns_names_skip() {
        // Section 4.3: a mirror has no `skip`, so its warning's parameter is `copies`, with
        // its own suggestion; a pattern's is `skip`. A fuse step's copy "adds nothing".
        let mirror = changed_nothing_warning(
            &id("m0000003"),
            PatternFeature::Mirror,
            &[verdict(None, CopiesOp::Fuse, &[&[1]])],
        )
        .unwrap();
        assert_eq!(mirror.code(), WarningCode::InstancesChangedNothing);
        assert_eq!(
            mirror.message(),
            "mirror m0000003: the copy of instance 1 adds nothing (none of its faces is in the result)"
        );
        assert_eq!(mirror.parameter(), Some("copies"));
        assert_eq!(
            mirror.suggestion(),
            Some(
                "take the original out of copies if it isn't meant; a copy inside the base, or a pocket's copy that misses it, is built exactly as asked"
            )
        );
        assert_eq!(mirror.elements(), ["1"]);
        let polar = changed_nothing_warning(
            &id("t0000004"),
            PatternFeature::Polar,
            &[verdict(None, CopiesOp::Cut, &[&[3]])],
        )
        .unwrap();
        assert_eq!(polar.parameter(), Some("skip"));
        assert!(
            polar
                .message()
                .starts_with("polar_pattern t0000004: the copy of instance 3 removes nothing")
        );
        // No step changed nothing: no warning.
        assert!(
            changed_nothing_warning(
                &id("t0000004"),
                PatternFeature::Polar,
                &[verdict(None, CopiesOp::Cut, &[])]
            )
            .is_none()
        );
    }

    #[test]
    fn several_originals_list_each_instance_once_sorted_as_skip_is() {
        // Two steps: a pocket's copies 17 to 19 change nothing, then a pad's 3, 17, and 2,1:
        // listed once each, in `skip`'s order (2,1 before 3), counted once each; the message
        // names each original's.
        let warning = changed_nothing_warning(
            &id("t0000009"),
            PatternFeature::Linear,
            &[
                verdict(Some("q0000009"), CopiesOp::Cut, &[&[17], &[18], &[19]]),
                verdict(Some("p0000009"), CopiesOp::Fuse, &[&[2, 1], &[3], &[17]]),
            ],
        )
        .unwrap();
        assert_eq!(warning.elements(), ["2,1", "3", "17", "18", "19"]);
        assert_eq!(warning.elements_total(), 5);
        assert_eq!(
            warning.message(),
            "linear_pattern t0000009: the copies of q0000009's instances 17, 18, and 19 remove nothing (no face of theirs is in the result); the copies of p0000009's instances 2,1, 3, and 17 add nothing (no face of theirs is in the result)"
        );
    }
}
