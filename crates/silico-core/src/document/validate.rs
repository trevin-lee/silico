//! The validation gate: whether a document's features fit together and the kernel can
//! make each (docs/design/m2.1-document-format.md, D2). Reading checks each value on its
//! own; the gate checks what features say about each other: every ID names one feature,
//! every reference is to a feature before the one making it (so the timeline has no
//! cycles), every solid is consumed at most once (and is a solid: a sketch makes none),
//! every primitive's, fillet's, and chamfer's values are ones the kernel accepts, by the
//! kernel's own rules, every sketch holds together (`sketch_gate`), and every element a
//! fillet or chamfer names is named as Silico names an edge (docs/ports/naming.md), by
//! features before it. Whether a name finds its edge is the rebuild's to say: it's in the
//! base's solid, which only a rebuild makes. A pad, pocket, revolve, or groove
//! (docs/design/m3.6-sketch-features.md, S1) sweeps a sketch before it, which it uses
//! without consuming (any number of features may sweep one sketch), goes a length above 0
//! and at most a kilometre or turns an angle above 0° and at most 360°, and turns about the
//! sketch's x or y axis or a line of the sketch. What only a solve can tell (an axis whose
//! ends the solve brings together) is the rebuild's. A hole (docs/ports/hole.md, section
//! 7.5) drills a sketch before it, which has at most a thousand points that aren't
//! construction (one with none is the rebuild's to refuse: what a sketch lacks for a later
//! feature is the rebuild's, a count past a cap the gate's), and its values are in range
//! and, for a blind hole, draw a profile the kernel takes (`crate::hole`). A construction
//! plane (docs/ports/construction-planes.md, section 7.5) has its values in range and no
//! fingerprint, and every plane named by its ID (a
//! sketch's `plane.feature`, a plane's `method.from`, a mirror's `plane`) is a plane before
//! the feature naming it; a plane has no elements, so no name may name one of its. A feature
//! that depends on a suppressed one is suppressed too (`suppression`). A loft or loft cut
//! (docs/ports/loft.md, section 7) joins two to a thousand sketches before it, none twice,
//! each used as a sketch feature uses its sketch, and a closed one three or more, ruled.
//!
//! Before the features, the parameters (docs/design/m7.0-parameters.md, section 4.2;
//! `parameter_gate`): their names, their count, their expressions, and their values,
//! evaluated, which a document the gate passes carries ([`Checked::parameters`]). Then the
//! materials (docs/design/quantities-and-materials.md, section 5; `material_gate`): their
//! count, their IDs, unlike the features' too, and their values; and the part's `material`,
//! which one of them has. A feature's own `material` is set only where a body starts, on a
//! feature that makes a solid and has no `base`.

use silico_protocol::{
    ChamferSize, MAX_LENGTH, MAX_LOFT_SECTIONS, check_fillet_radius, check_offset, format_number,
};

use std::collections::BTreeMap;

use super::draft::{MAX_DRAFT_NDEG, MIN_DRAFT_NDEG};
use super::field;
use super::index::FeatureIndex;
use super::json::shown;
use super::model::{
    Axis, Document, Extent, ExtentValue, Feature, FeatureId, HelixExtent, HelixTurns, ID_LENGTH,
    NameField, NamingScheme, Operation, PadExtent, PocketExtent, TURN_BILLIONTHS,
};
use super::parameter_gate::Evaluated;
use super::quantity::{Length, Proportion};
use super::sketch::ElementKind as SketchElement;
use crate::expr::Quantity;
use crate::naming::{Maker, Name, OpCode, TypeWord};
use crate::{Error, ErrorCode};

/// How many of a document's problems [`Invalid`] lists; it counts the rest.
pub const PROBLEMS_LISTED: usize = 100;

/// The farthest a pad or pocket may go, and the thickest a shell's wall may be, in
/// nanometres: [`MAX_LENGTH`], a kilometre, each length and a two-sided prism's whole length
/// alike.
const MAX_SWEEP_NM: i64 = (MAX_LENGTH * 1e6) as i64;

/// The most turns a document's helix may make (docs/ports/helix.md, decision 10): fewer
/// than the kernel's [`silico_protocol::MAX_HELIX_TURNS`], 150, which this can be raised to
/// once new stress entries hold it. Named apart from the kernel's, so neither is taken for
/// the other; the grammar of names holds no cap (decision 9, as amended).
pub const MAX_DOCUMENT_HELIX_TURNS: u32 = 100;

/// A helix's last part turn is at least one of this many parts of a turn
/// ([`silico_protocol::MIN_HELIX_PART`], 1e-5), checked in the document's integers: under it,
/// OCCT builds a part turn wrong (docs/ports/helix.md, section 7.3, *Slivers*).
const HELIX_PARTS: i64 = 100_000;

/// The most turns a helix's `turns` may give, in billionths.
const MAX_TURN_BILLIONTHS: i64 = MAX_DOCUMENT_HELIX_TURNS as i64 * TURN_BILLIONTHS;

/// Why a document isn't valid: its problems, in timeline order, as `invalid_input` errors
/// naming the feature and the field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalid {
    errors: Vec<Error>,
    total: u64,
}

impl Invalid {
    /// The first [`PROBLEMS_LISTED`] problems, in timeline order.
    pub fn errors(&self) -> &[Error] {
        &self.errors
    }

    /// How many problems the document has: more than [`errors`](Self::errors) lists only
    /// when there are too many to list.
    pub fn total(&self) -> u64 {
        self.total
    }
}

/// Whether the document's parameters, materials, and features fit together and the kernel
/// can make each feature, or every problem with them: the parameters' first, in list order
/// (each one's name, then its value: `parameter_gate`), then the materials', in list order,
/// and the part's (`material_gate`), then the features', in timeline order. Within a
/// feature, problems come in the order of its fields: its ID, its values, its references.
pub fn validate(document: &Document) -> Result<(), Invalid> {
    gate(document).map(|_| ())
}

/// What the gate passes: the parameters' values, and the document's features with each
/// expression's value in its field (docs/design/m7.0-parameters.md, section 5.1), none if
/// no feature holds an expression.
type Passed = (Evaluated, Option<Vec<Feature>>);

/// [`validate`], and the parameters' values it evaluated, for a document it passes.
fn gate(document: &Document) -> Result<Passed, Invalid> {
    // The names below are read under the scheme Silico names by (`Name::parse`), the only
    // one a document can record (`NamingScheme`: the reader refuses every other), so no
    // name is read under a scheme other than the one it was written under. A scheme added
    // beside it makes this pattern refutable, and the gate has to say how it reads each.
    let NamingScheme = document.naming;
    let _span =
        tracing::debug_span!("document_validate", features = document.features.len()).entered();

    // The parameters first: they come before the features in the file, and the features'
    // expressions read them.
    let mut problems = Problems::default();
    let evaluated = super::parameter_gate::check(&document.parameters, &mut problems);
    let materials = super::material_gate::check(
        &document.materials,
        document.material.as_ref(),
        &mut problems,
    );
    // Then each feature's expressions, each value put in its field, so every check after
    // reads the values the expressions give (docs/design/m7.0-parameters.md, section 5.1).
    let scope = field::scope(&document.parameters, evaluated.as_slice());
    let mut outcomes = field::settle(document, &scope);
    let settled = field::substituted(&document.features, &mut outcomes);
    let features: &[Feature] = settled.as_deref().unwrap_or(&document.features);

    // Every feature by ID, then by place: each ID's first feature heads its run.
    let mut by_id: Vec<(u64, usize)> = features
        .iter()
        .enumerate()
        .map(|(index, feature)| (key(&feature.id), index))
        .collect();
    by_id.sort_unstable();
    // The first feature with an ID, if any has it.
    let holder = |id: &FeatureId| {
        let key = key(id);
        let at = by_id.partition_point(|&(k, _)| k < key);
        by_id
            .get(at)
            .filter(|&&(k, _)| k == key)
            .map(|&(_, index)| index)
    };
    // Each feature's ID's first feature, and whether another feature has its ID too.
    let mut first = vec![0; features.len()];
    let mut shared = vec![false; features.len()];
    for run in by_id.chunk_by(|a, b| a.0 == b.0) {
        let head = run[0].1;
        for &(_, index) in run {
            first[index] = head;
            shared[index] = run.len() > 1;
        }
    }
    // A feature is named by its ID, or by its place where another feature has the ID too.
    let label = |index: usize| {
        if shared[index] {
            format!("features[{index}]")
        } else {
            features[index].id.to_string()
        }
    };
    let described = |index: usize| {
        format!(
            "{} ({})",
            label(index),
            shown(features[index].name.as_str())
        )
    };
    // From here on, a check's refusal at a field an expression gave is said with the
    // expression and the parameters it read; and one at a field whose expression gave no
    // value, which holds the reader's 0, isn't said at all. Every other check of the
    // feature runs, but those that read such a field with another (section 5.1).
    problems.judge_by(&outcomes, features, &scope, label);

    // Each sketch's elements by ID, sorted once (stably, so each ID's first element heads
    // its run), so an axis is found in its sketch by a search, not a scan: a scan per
    // revolve took revolves × elements (break-it).
    let elements: Vec<Vec<(u64, SketchElement)>> = features
        .iter()
        .map(|feature| match &feature.operation {
            Operation::Sketch(sketch) => {
                let mut elements: Vec<(u64, SketchElement)> = sketch
                    .elements()
                    .map(|(id, kind)| (bytes_key(id.as_str()), kind))
                    .collect();
                elements.sort_by_key(|&(key, _)| key);
                elements
            }
            _ => Vec::new(),
        })
        .collect();
    // The kind of sketch `used`'s first element with ID `id`, if it has one.
    let element_of = |used: usize, id: &str| {
        let list = elements.get(used)?;
        let key = bytes_key(id);
        let at = list.partition_point(|&(k, _)| k < key);
        list.get(at)
            .filter(|&&(k, _)| k == key)
            .map(|&(_, kind)| kind)
    };

    // Each feature's chain's root, for a pattern's originals (in its base's chain).
    let roots = super::pattern_gate::roots(features, &holder);

    // Every feature that has to be suppressed with those the text suppresses, to a fixed
    // point, so a hand edit's every dependent is refused in one check, by place.
    let links = super::suppression::Links::of(features);
    let (_, dependents) = super::suppression::dependents(
        features,
        &links,
        features.iter().map(|f| f.suppressed).collect(),
    );
    let mut dependents = dependents.into_iter().peekable();

    // The feature that consumed each feature's solid, if one has.
    let mut consumer: Vec<Option<usize>> = vec![None; features.len()];
    for (index, feature) in features.iter().enumerate() {
        let refuse = |parameter: &str, message: String, suggestion: String| {
            Error::new(ErrorCode::InvalidInput, message)
                .with_feature(label(index))
                .with_parameter(parameter)
                .with_suggestion(suggestion)
        };

        if first[index] != index {
            problems.add(|| {
                refuse(
                    "id",
                    format!(
                        "id {} is already the ID of {}",
                        feature.id,
                        described(first[index])
                    ),
                    "give this feature an ID of its own".to_owned(),
                )
            });
        } else if let Some(material) = materials.holder(feature.id.as_str()) {
            problems.add(|| {
                refuse(
                    "id",
                    format!("id {} is already the ID of {material}", feature.id),
                    "give this feature an ID of its own".to_owned(),
                )
            });
        }

        // Each of its fields whose expression gave no value, so holds the reader's 0, which
        // no check that reads it with another field may judge (section 5.1).
        let valueless: Vec<&str> = outcomes
            .get(index)
            .into_iter()
            .flatten()
            .filter(|(_, outcome)| !outcome.has_value())
            .map(|(path, _)| path.as_str())
            .collect();
        let has_value = |path: &str| !valueless.contains(&path);

        // Each of its expressions that gave no value, at its field.
        for (path, outcome) in outcomes.get(index).into_iter().flatten() {
            match outcome {
                field::Outcome::Refused(error) => problems.add_own(|| {
                    error
                        .clone()
                        .with_feature(label(index))
                        .with_parameter(path.as_str())
                }),
                field::Outcome::Broken { name } => problems.add_own(|| {
                    let text = feature.expressions.get(path).map_or("", String::as_str);
                    field::broken(text, name, &scope)
                        .with_feature(label(index))
                        .with_parameter(path.as_str())
                }),
                field::Outcome::Settled { .. } | field::Outcome::Unread => {}
            }
        }

        let what = feature.operation.type_name();
        // The kernel's rule for a move holds for each component alone.
        for (axis, written) in feature
            .operation
            .position()
            .into_iter()
            .flatten()
            .enumerate()
        {
            if check_offset([written.mm(), 0.0, 0.0]).is_err() {
                problems.add(|| {
                    refuse(
                        &format!("position.{axis}"),
                        format!(
                            "position.{axis} is {written} mm, farther from the origin than the {} mm (a kilometre) a {what} may be placed",
                            format_number(MAX_LENGTH)
                        ),
                        format!("place the {what} within a kilometre of the origin"),
                    )
                });
            }
        }
        if let Some(primitive) = feature.operation.primitive() {
            let field = |p| feature.operation.document_field(p);
            for invalid in primitive.faults_where(field, |p| has_value(field(p))) {
                problems.add(|| {
                    refuse(
                        invalid.parameter,
                        invalid.message.clone(),
                        format!("give the {what} a valid {}", invalid.parameter),
                    )
                });
            }
        }

        if let Operation::Sketch(sketch) = &feature.operation {
            super::sketch_gate::check(sketch, &refuse, &mut |error| problems.add(|| error));
            if feature.fingerprint.is_some() {
                problems.add(|| {
                    refuse(
                        "fingerprint",
                        "a sketch has a fingerprint, but it makes no solid to measure".to_owned(),
                        "remove the sketch's fingerprint".to_owned(),
                    )
                });
            }
        }

        // A fillet's radius and a chamfer's size, by the kernel's rules.
        let size = match &feature.operation {
            Operation::Fillet { radius, .. } => Some(check_fillet_radius(radius.mm())),
            Operation::Chamfer { size, .. } => Some(
                ChamferSize::Equal {
                    distance: size.distance.mm(),
                }
                .check()
                .map_err(|mut invalid| {
                    invalid.parameter = "size.distance";
                    invalid
                }),
            ),
            _ => None,
        };
        if let Some(Err(invalid)) = size {
            problems.add(|| {
                refuse(
                    invalid.parameter,
                    invalid.message.clone(),
                    format!("give the {what} a valid {}", invalid.parameter),
                )
            });
        }
        // A sweep's extent: each length above 0 and at most a kilometre, and a two-sided
        // prism's whole length too; an angle above 0° and at most a whole turn. Exactly, in
        // the file's integers.
        if let Some(extent) = feature.operation.extent() {
            let mut lengths = Vec::new();
            for (field, value) in extent.values() {
                let parameter = format!("extent.{field}");
                match value {
                    ExtentValue::Length(length) if (1..=MAX_SWEEP_NM).contains(&length.nm()) => {
                        lengths.push(length.nm());
                    }
                    ExtentValue::Length(length) => problems.add(|| {
                        refuse(
                            &parameter,
                            format!(
                                "{what} {parameter} must be a length above 0 mm and at most {} mm (a kilometre), got {length}",
                                format_number(MAX_LENGTH)
                            ),
                            format!("give the {what} a valid {parameter}"),
                        )
                    }),
                    ExtentValue::Angle(angle) if (1..=super::TURN_NDEG).contains(&angle.ndeg()) => {}
                    ExtentValue::Angle(angle) => problems.add(|| {
                        refuse(
                            &parameter,
                            format!(
                                "{what} {parameter} must be an angle above 0° and at most 360°, got {angle}°"
                            ),
                            format!("give the {what} a valid {parameter}"),
                        )
                    }),
                    ExtentValue::Reversed(_) => {}
                    ExtentValue::Turns(turns) if (1..=MAX_TURN_BILLIONTHS).contains(&turns.billionths()) => {}
                    ExtentValue::Turns(turns) => problems.add(|| {
                        refuse(
                            &parameter,
                            format!(
                                "{what} {parameter} must be a number of turns above 0 and at most {MAX_DOCUMENT_HELIX_TURNS}, got {turns}"
                            ),
                            format!("give the {what} a valid {parameter}"),
                        )
                    }),
                }
            }
            // Two sides, each valid alone: the prism is as long as both.
            if let [length, length2] = lengths[..]
                && matches!(
                    extent,
                    Extent::Pad(PadExtent::TwoSides { .. })
                        | Extent::Pocket(PocketExtent::TwoSides { .. })
                )
                && length + length2 > MAX_SWEEP_NM
            {
                problems.add(|| {
                    refuse(
                        "extent",
                        format!(
                            "{what} extent.length and extent.length2 together must be at most {} mm (a kilometre), the prism's length, got {}",
                            format_number(MAX_LENGTH),
                            Length::from_nm(length + length2)
                        ),
                        "shorten extent.length or extent.length2".to_owned(),
                    )
                });
            }
        }
        // A helix's turns, worked out from the file's integers, its values each valid alone:
        // at most 100, a last part turn none or at least 1e-5 of a turn, never snapped, and
        // a derived pitch or height a length a document could hold (docs/ports/helix.md,
        // section 7.4).
        if let Some(Extent::Helix(extent)) = feature.operation.extent()
            && Extent::Helix(extent)
                .values()
                .iter()
                .all(|(_, value)| match *value {
                    ExtentValue::Length(length) => (1..=MAX_SWEEP_NM).contains(&length.nm()),
                    ExtentValue::Turns(turns) => {
                        (1..=MAX_TURN_BILLIONTHS).contains(&turns.billionths())
                    }
                    ExtentValue::Angle(_) | ExtentValue::Reversed(_) => true,
                })
            && let Some(turns) = extent.turns()
        {
            helix_turns(&mut problems, &refuse, what, &feature.id, extent, turns);
        }
        // A hole's values, each alone, then, if they pass, a blind hole's as they draw
        // together, as the kernel would take them (docs/ports/hole.md, section 7.5).
        if let Operation::Hole {
            diameter,
            head,
            extent,
            ..
        } = &feature.operation
        {
            let id = label(index);
            let values = crate::hole::values_refused_where(
                &id,
                *diameter,
                has_value("diameter"),
                *head,
                *extent,
            );
            let alone = values.is_empty();
            for refusal in values {
                problems.add(|| refusal.into_error(&id));
            }
            if alone
                && let super::HoleExtent::Blind {
                    depth, drill_point, ..
                } = *extent
                && let Some(refusal) =
                    crate::hole::blind_refused(&id, *diameter, *head, depth, drill_point)
            {
                problems.add(|| refusal.into_error(&id));
            }
        }
        // A pattern's or mirror's counts, lengths, angles, originals, and instances skipped
        // (docs/design/m6.0-patterns.md, section 4.1).
        super::pattern_gate::check(
            index,
            &super::pattern_gate::Around {
                features,
                holder: &holder,
                roots: &roots,
            },
            &refuse,
            &mut |refusal| problems.add(refusal),
        );
        // The edges a fillet or chamfer names: at least one, each an edge's name, by
        // features before it, none twice.
        if matches!(
            feature.operation,
            Operation::Fillet { .. } | Operation::Chamfer { .. }
        ) && feature.operation.edges().is_empty()
        {
            problems.add(|| {
                refuse(
                    "edges",
                    format!("the {what} names no edges"),
                    format!("name the edges to {what}, as Silico names them"),
                )
            });
        }
        // A shell's thickness, a length above 0 and at most a kilometre, exactly, in the
        // file's integers; and its faces removed: at least one (docs/ports/shell.md,
        // decision 4: OCCT's thick solid of none is its solid offset, not hollowed).
        if let Operation::Shell {
            base,
            faces,
            thickness,
            ..
        } = &feature.operation
        {
            if !(1..=MAX_SWEEP_NM).contains(&thickness.nm()) {
                problems.add(|| {
                    refuse(
                        "thickness",
                        format!(
                            "shell thickness must be a length above 0 mm and at most {} mm (a kilometre), got {thickness}",
                            format_number(MAX_LENGTH)
                        ),
                        "give the shell a valid thickness; to thicken outward, set direction to outside".to_owned(),
                    )
                });
            }
            if faces.is_empty() {
                problems.add(|| {
                    refuse(
                        "faces",
                        format!(
                            "shell {} removes no face: a shell opens its solid where it removes faces",
                            feature.id
                        ),
                        format!(
                            "name at least one face of {base}'s solid to remove, as query or elements gives it"
                        ),
                    )
                });
            }
        }
        // A draft's angle, above OCCT's floor of 1e-4 radians and below a right angle, in
        // the file's nanodegrees; its faces, at least one; and its neutral face, if it names
        // one, not among them: a face drafted about its own plane, which OCCT refuses as
        // parallel (docs/ports/draft.md, section 7.3).
        if let Operation::Draft {
            base,
            faces,
            angle,
            neutral,
            ..
        } = &feature.operation
        {
            if !(MIN_DRAFT_NDEG..=MAX_DRAFT_NDEG).contains(&angle.ndeg()) {
                problems.add(|| {
                    refuse(
                        "angle",
                        format!(
                            "draft angle must be above 1e-4 radians (0.005729578°) and below 90°, got {angle}"
                        ),
                        "give the draft an angle between 0.005729578° and 90°; to lean the faces the other way, set reversed".to_owned(),
                    )
                });
            }
            if faces.is_empty() {
                problems.add(|| {
                    refuse(
                        "faces",
                        format!("draft {} drafts no face", feature.id),
                        format!(
                            "name at least one face of {base}'s solid to draft, as query or elements gives it"
                        ),
                    )
                });
            }
            if let Some(name) = neutral.name()
                && let Some(i) = faces.iter().position(|face| face == name)
            {
                problems.add(|| {
                    refuse(
                        "neutral",
                        format!(
                            "neutral, {}, is faces.{i}, a face the draft drafts: a face can't turn about its own plane",
                            shown(name.as_str())
                        ),
                        "draft the face about another plane, or leave it out of faces".to_owned(),
                    )
                });
            }
        }
        // A plane's values on their own (docs/ports/construction-planes.md, section 7.5); and
        // no fingerprint, since it makes no solid to measure.
        if let Operation::Plane { method, .. } = &feature.operation {
            for (parameter, message, suggestion) in
                super::plane::values_refused(&label(index), method)
            {
                problems.add(|| refuse(&parameter, message, suggestion));
            }
            if feature.fingerprint.is_some() {
                problems.add(|| {
                    refuse(
                        "fingerprint",
                        "a plane has a fingerprint, but it makes no solid to measure".to_owned(),
                        "remove the plane's fingerprint".to_owned(),
                    )
                });
            }
        }
        // The planes it names by ID (a sketch's `plane.feature`, a plane's `method.from`, a
        // mirror's `plane`, a draft's `neutral`): each a plane before it, used, not consumed
        // (section 7.2).
        for (field, target) in feature.operation.planes() {
            let shown_id = shown(target.as_str());
            match holder(target) {
                None => problems.add(|| {
                    refuse(
                        field,
                        format!("{field}, {shown_id}, isn't the ID of any feature"),
                        "use the ID of a plane before this feature, as the outline lists it"
                            .to_owned(),
                    )
                }),
                Some(used) if used == index => problems.add(|| {
                    refuse(
                        field,
                        format!("{field}, {shown_id}, is this feature: a feature can't use itself"),
                        "use the ID of a plane before this feature".to_owned(),
                    )
                }),
                Some(used) if !matches!(features[used].operation, Operation::Plane { .. }) => {
                    problems.add(|| {
                        refuse(
                            field,
                            format!(
                                "{field}, {shown_id}, is {}, a {}, not a plane: only a plane feature is named by its ID here",
                                described(used),
                                features[used].operation.type_name()
                            ),
                            "use the ID of a plane before this feature, or name a planar face of its solid by its stable name"
                                .to_owned(),
                        )
                    });
                }
                Some(used) if used > index => problems.add(|| {
                    refuse(
                        field,
                        format!(
                            "{field}, {shown_id}, is {}, a plane after this one: a feature may use only features before it",
                            described(used)
                        ),
                        format!(
                            "move {} before this {what}, or use another plane",
                            label(used)
                        ),
                    )
                }),
                Some(_) => {}
            }
        }
        let makers = |id: &FeatureId| {
            holder(id)
                .filter(|&h| h < index)
                .and_then(|h| features.get(h))
                .and_then(|f| Maker::of(&f.operation))
        };
        // Each name's first place, to say which an edge named twice repeats.
        let mut first_place: std::collections::BTreeMap<&str, usize> =
            std::collections::BTreeMap::new();
        for (field, stored) in feature.operation.stored_names() {
            let parameter = field.to_string();
            let kinds = field.kinds();
            let wanted: Vec<&str> = kinds.iter().map(|kind| kind.a_word()).collect();
            let wanted = wanted.join(" or ");
            let origin = OriginField::of(field);
            let advice = match &origin {
                Some(origin) => origin.kind_advice,
                None if matches!(field, NameField::Face) => {
                    "write the face's name as Silico names it (feature.type.Face...), of a feature before this sketch"
                }
                None if matches!(field, NameField::Removed(_)) => {
                    "write the face's name as Silico names it (feature.type.Face(...)), of the face of the base's solid to remove"
                }
                None if matches!(field, NameField::Drafted(_)) => {
                    "write the face's name as Silico names it (feature.type.Face(...)), of a face of the base's solid to draft"
                }
                None if matches!(field, NameField::Point(_)) => {
                    "write the vertex's name as Silico names it (feature.type.Vertex(...)), of a feature before this plane, as elements or query gives it"
                }
                None if matches!(field, NameField::SquareTo) => {
                    "name a straight or circular edge as Silico names it (feature.type.Edge(...)), of a feature before this plane, as elements or query gives it"
                }
                None => {
                    "write the edge's name as Silico names it (feature.type.Edge(...)), of a feature before this one"
                }
            };
            // An origin word of the other kind: a plane for a direction, an axis, or a
            // hinge, an axis for a plane.
            if let Some(origin) = &origin
                && let Some((message, suggestion)) = origin.misplaced(&parameter, stored.as_str())
            {
                problems.add(|| refuse(&parameter, message, suggestion));
                continue;
            }
            // An element of a plane, which has none: a plane is named by its ID. A name that
            // begins with one is refused so; one that holds one deeper (a source's, which the
            // parser finds no maker for) is too, once it doesn't parse.
            let plane_before = |at: &usize| {
                *at < index && matches!(features[*at].operation, Operation::Plane { .. })
            };
            let named_plane = super::model::leading_feature(stored)
                .and_then(|plane| holder(&plane))
                .filter(plane_before)
                .or_else(|| {
                    Name::parse(stored.as_str(), &makers).err()?;
                    // Each ID written before a dot, as a maker's is.
                    let text = stored.as_str();
                    text.match_indices('.').find_map(|(dot, _)| {
                        let start = dot.checked_sub(ID_LENGTH)?;
                        let id = FeatureId::new(text.get(start..dot)?)?;
                        holder(&id).filter(plane_before)
                    })
                });
            if let Some(at) = named_plane {
                let plane = &features[at].id;
                problems.add(|| {
                    let instead = if matches!(field, NameField::From | NameField::Plane) {
                        format!("write {plane} alone to use the plane")
                    } else {
                        format!("name an element of a solid; {plane} is used by its ID alone")
                    };
                    refuse(
                        &parameter,
                        format!(
                            "{parameter}, {}, names an element of {}, a plane, which has none: a plane is named by its ID",
                            shown(stored.as_str()),
                            label(at)
                        ),
                        instead,
                    )
                });
                continue;
            }
            match Name::parse(stored.as_str(), &makers) {
                Err(error) => problems.add(|| {
                    if let Some(origin) = &origin {
                        return refuse(
                            &parameter,
                            format!(
                                "{parameter}, {}, is neither {} nor an element's name: {}, at column {}",
                                shown(stored.as_str()),
                                origin.origin_words,
                                error.why,
                                error.column
                            ),
                            origin.parse_advice.to_owned(),
                        );
                    }
                    // Where an edge names a sketch's edge whole, what to write instead.
                    let instead = match field {
                        NameField::Edge(_) => made_of_sketch(
                            stored.as_str(),
                            &feature.operation,
                            features,
                            &makers,
                        ),
                        _ => String::new(),
                    };
                    refuse(
                        &parameter,
                        format!(
                            "{parameter}, {}, isn't {wanted}'s name: {}{instead}, at column {}",
                            shown(stored.as_str()),
                            error.why,
                            error.column
                        ),
                        advice.to_owned(),
                    )
                }),
                Ok(name) if !kinds.contains(&name.kind()) => problems.add(|| {
                    refuse(
                        &parameter,
                        format!(
                            "{parameter}, {}, names {}, not {wanted}",
                            shown(stored.as_str()),
                            name.kind().a_word(),
                        ),
                        advice.to_owned(),
                    )
                }),
                // An operation's element by its number, of a feature that's a primitive now:
                // the word isn't the feature's, and no number of the primitive's is the one
                // the operation's was, so none is suggested.
                Ok(Name::Element {
                    feature: named,
                    made: TypeWord::Operation(op),
                    element,
                }) if matches!(makers(&named), Some(Maker::Itself(_))) => problems.add(|| {
                    let primitive = match makers(&named) {
                        Some(Maker::Itself(primitive)) => primitive.word(),
                        _ => "primitive",
                    };
                    refuse(
                        &parameter,
                        format!(
                            "{parameter}, {}, names {element} of a {}, but {named} is a {primitive}: its elements are another's",
                            shown(stored.as_str()),
                            op.word()
                        ),
                        format!(
                            "name the {} as {named}'s solid names it now (a {primitive}'s elements are `{named}.{primitive}.` and their numbers)",
                            element.kind.word()
                        ),
                    )
                }),
                // Names a rebuild never takes (N3): a duplicate's, and an operation's element
                // by its number, which says nothing of how it came about.
                Ok(name) if unstable(&name) => problems.add(|| {
                    refuse(
                        &parameter,
                        format!(
                            "{parameter}, {}, names {} by a name that doesn't say which: a duplicate (~n) or an operation's element by its number",
                            shown(stored.as_str()),
                            name.kind().a_word()
                        ),
                        format!(
                            "name the {} by how it came about, as Silico names it now",
                            name.kind().word()
                        ),
                    )
                }),
                Ok(_) => {}
            }
            let (i, list, kind) = match field {
                NameField::Edge(i) => (i, "edges", "edge"),
                NameField::Removed(i) | NameField::Drafted(i) => (i, "faces", "face"),
                _ => continue,
            };
            if let Some(&j) = first_place.get(stored.as_str()) {
                problems.add(|| {
                    refuse(
                        &parameter,
                        format!("{parameter} names the {kind} {list}.{j} names"),
                        format!("name each {kind} once"),
                    )
                });
            } else {
                first_place.insert(stored.as_str(), i);
            }
        }

        for (field, target) in feature.operation.inputs() {
            let Some(used) = holder(target) else {
                problems.add(|| {
                    refuse(
                        field,
                        format!("{field} {target} isn't the ID of any feature"),
                        "use the ID of a feature before this one".to_owned(),
                    )
                });
                continue;
            };
            if !features[used].operation.makes_solid() {
                problems.add(|| {
                    refuse(
                        field,
                        format!(
                            "{field} {target} is {}, a {}, which makes no solid for a {what} to use",
                            described(used),
                            features[used].operation.type_name()
                        ),
                        "use a feature that makes a solid".to_owned(),
                    )
                });
            } else if used == index {
                problems.add(|| {
                    refuse(
                        field,
                        format!("{field} {target} is this feature: a feature can't use itself"),
                        "use the ID of a feature before this one".to_owned(),
                    )
                });
            } else if used > index {
                problems.add(|| {
                    refuse(
                        field,
                        format!(
                            "{field} {target} is {}, which comes after this feature: a feature may use only features before it",
                            described(used)
                        ),
                        "move this feature after the one it uses, or use one before it".to_owned(),
                    )
                });
            } else {
                match consumer[used] {
                    Some(earlier) if earlier == index => problems.add(|| {
                        refuse(
                            field,
                            format!(
                                "{field} {target} is base too: a {what} takes two different solids"
                            ),
                            format!("give the {what} a different {field}"),
                        )
                    }),
                    Some(earlier) => problems.add(|| {
                        refuse(
                            field,
                            format!(
                                "{field} {target}'s solid was already consumed by {}: a solid can be used once",
                                described(earlier)
                            ),
                            if first[earlier] != earlier {
                                // Its ID names an earlier feature, so it can't be used by ID.
                                format!(
                                    "give {} an ID of its own and use its result, or use another feature",
                                    label(earlier)
                                )
                            } else {
                                // Its ID names it, even where a later feature has it too.
                                format!(
                                    "use {}'s result, or another feature's",
                                    features[earlier].id
                                )
                            },
                        )
                    }),
                    None => consumer[used] = Some(index),
                }
            }
        }

        // Its `material`: only where a body starts, on a feature that makes a solid and has no
        // `base` (docs/design/quantities-and-materials.md, section 3.3); and the ID of one of
        // the materials, said too of one misplaced, since the ID goes where the material does.
        if let Some(material) = &feature.material {
            if let Some((message, suggestion)) =
                misplaced_material(index, features, &materials, &roots, &holder, &label)
            {
                problems.add(|| refuse("material", message, suggestion));
            }
            if !materials.holds(material) {
                problems.add(|| materials.broken(material).with_feature(label(index)));
            }
        }

        // A feature that depends on a suppressed one is suppressed with it (the M5.0
        // design's `suppress_feature`): its sketch, a maker of a name it stores, or an input
        // it needs with nothing unsuppressed up its chain; or one of those has to be.
        while dependents.next_if(|d| d.at < index).is_some() {}
        if let Some(dependent) = dependents.next_if(|d| d.at == index)
            && let (Some(parent), Some(origin)) = (
                features.get(dependent.parent),
                features.get(dependent.origin),
            )
        {
            problems.add(|| {
                let (parameter, message, suggestion) = super::suppression::unsuppressed_dependent(
                    features,
                    feature,
                    parent,
                    dependent.cause,
                    origin,
                );
                refuse(&parameter, message, suggestion)
            });
        }

        // A sketch a feature uses by `field` (a sketch feature's or hole's `sketch`, a loft's
        // `sections.N`, a sweep's `path`): `id`, held at `held`, a sketch before it, or its one
        // refusal added to `problems`, `after` the advice when it comes later. Each error is
        // made only if it's listed, as every problem's is.
        let used_sketch = |problems: &mut Problems,
                           field: &str,
                           id: &FeatureId,
                           held: Option<usize>,
                           after: &str| {
            let advice = || "use the ID of a sketch before this feature".to_owned();
            match held {
                None => problems.add(|| {
                    refuse(
                        field,
                        format!("{field} {id} isn't the ID of any feature"),
                        advice(),
                    )
                }),
                Some(held) if held == index => problems.add(|| {
                    refuse(
                        field,
                        format!("{field} {id} is this feature: a feature can't use itself"),
                        advice(),
                    )
                }),
                Some(held) if !matches!(features[held].operation, Operation::Sketch(_)) => {
                    problems.add(|| {
                        refuse(
                            field,
                            format!(
                                "{field} {id} is {}, a {}, not a sketch",
                                described(held),
                                features[held].operation.type_name()
                            ),
                            advice(),
                        )
                    });
                }
                Some(held) if held > index => problems.add(|| {
                    refuse(
                        field,
                        format!(
                            "{field} {id} is {}, which comes after this feature: a feature may use only features before it",
                            described(held)
                        ),
                        after.to_owned(),
                    )
                }),
                Some(_) => {}
            }
        };
        // A loft's sections: two or more sketches before it, at most the kernel's thousand,
        // none twice, each used as a sketch feature uses its sketch; and a closed loft of three
        // or more, ruled (docs/ports/loft.md, section 7).
        if let Operation::Loft {
            sections,
            ruled,
            closed,
            ..
        }
        | Operation::LoftCut {
            sections,
            ruled,
            closed,
            ..
        } = &feature.operation
        {
            let count = sections.len();
            if count < 2 {
                problems.add(|| {
                    refuse(
                        "sections",
                        format!(
                            "{what} {} has {count} section{}: a loft joins 2 sections or more",
                            label(index),
                            if count == 1 { "" } else { "s" }
                        ),
                        "add a sketch to sections".to_owned(),
                    )
                });
            } else if count > MAX_LOFT_SECTIONS {
                problems.add(|| {
                    refuse(
                        "sections",
                        format!(
                            "{what} {} has {count} sections: a loft joins at most {MAX_LOFT_SECTIONS}",
                            label(index)
                        ),
                        "loft fewer sections".to_owned(),
                    )
                });
            }
            let mut seen: std::collections::BTreeMap<&str, usize> =
                std::collections::BTreeMap::new();
            for (k, target) in sections.iter().enumerate() {
                let parameter = format!("sections.{k}");
                if let Some(&earlier) = seen.get(target.as_str()) {
                    problems.add(|| {
                        refuse(
                            &parameter,
                            format!(
                                "{parameter} {target} is sections.{earlier} too: a loft joins each section once"
                            ),
                            "name each sketch once, or loft a copy of it".to_owned(),
                        )
                    });
                    continue;
                }
                seen.insert(target.as_str(), k);
                used_sketch(
                    &mut problems,
                    &parameter,
                    target,
                    holder(target),
                    "move this feature after the sketches it lofts, or use a sketch before it",
                );
            }
            if *closed && count < 3 {
                problems.add(|| {
                    refuse(
                        "closed",
                        format!(
                            "{what} {} is closed with {count} section{}: a closed loft joins its last section back to its first, which takes 3 or more",
                            label(index),
                            if count == 1 { "" } else { "s" }
                        ),
                        "add a section, or set closed to false".to_owned(),
                    )
                });
            }
            if *closed && !*ruled {
                problems.add(|| {
                    refuse(
                        "closed",
                        format!(
                            "{what} {} is closed and smooth: OCCT smooths a closed loft with a surface that isn't periodic, creased where it closes",
                            label(index)
                        ),
                        "set ruled to true, or set closed to false".to_owned(),
                    )
                });
            }
        }

        // The sketch a sketch feature or hole uses: a sketch before it. It isn't consumed, so
        // any number of features may use it.
        let Some(target) = feature.operation.sketch() else {
            continue;
        };
        let used = holder(target);
        used_sketch(
            &mut problems,
            "sketch",
            target,
            used,
            "move this feature after the sketch it uses, or use a sketch before it",
        );
        // The line it turns about: one of that sketch's, construction or not. (An axis
        // naming an element of a sketch the feature can't use is still checked against it.)
        let swept =
            used.filter(|&used| used != index)
                .and_then(|used| match &features[used].operation {
                    Operation::Sketch(_) => Some(used),
                    _ => None,
                });
        // A hole's sketch's points: at most a thousand (section 7.5). One with none that
        // isn't construction is the rebuild's to refuse, as a sketch that makes no profile is.
        if let (Operation::Hole { .. }, Some(Operation::Sketch(sketch))) = (
            &feature.operation,
            swept
                .and_then(|used| features.get(used))
                .map(|f| &f.operation),
        ) && let Some(refusal) = crate::hole::too_many_points(target.as_str(), sketch)
        {
            problems.add(|| refusal.into_error(&label(index)));
        }
        if let (Some(Axis::Line(line)), Some(used)) = (feature.operation.axis(), swept) {
            let advice = || "name a line of the sketch, x_axis, or y_axis".to_owned();
            match element_of(used, line.as_str()) {
                Some(SketchElement::Line) => {}
                Some(kind) => problems.add(|| {
                    refuse(
                        "axis",
                        format!(
                            "axis {line} is a {} of sketch {}: a {what} turns about a line",
                            kind.noun(),
                            label(used)
                        ),
                        advice(),
                    )
                }),
                None => problems.add(|| {
                    refuse(
                        "axis",
                        format!(
                            "axis {line} isn't an element of sketch {}: a {what} turns about a line of its sketch, x_axis, or y_axis",
                            label(used)
                        ),
                        advice(),
                    )
                }),
            }
        }
        // A path sweep's path: another sketch before it, not its profile's
        // (docs/ports/sweep.md, section 7). Whether it has curves, and whether they make one
        // chain, is the rebuild's, so the sketch can be edited through a state that has none
        // or doesn't: what a sketch lacks for a later feature is the rebuild's to say, a count
        // past a cap the gate's.
        if let Some(path) = feature.operation.path() {
            let along = holder(path);
            used_sketch(
                &mut problems,
                "path",
                path,
                along,
                "move this feature after the sketch it sweeps along, or use a sketch before it",
            );
            if let Some(along) = along.filter(|&along| along < index)
                && matches!(features[along].operation, Operation::Sketch(_))
                && path == target
            {
                problems.add(|| {
                    refuse(
                        "path",
                        format!(
                            "path {path} is the sketch its profile is, sketch {target}: a {what} sweeps one sketch's profile along another's curves"
                        ),
                        "draw the path in a sketch of its own".to_owned(),
                    )
                });
            }
        }
    }
    problems.into_result().map(|()| (evaluated, settled))
}

/// Why the feature at `index` can't have a `material`, and what to do instead, if it can't:
/// it makes no solid, or it has a `base`, so its body starts at another feature, its chain's
/// root (`roots`, each feature's), which is named where the chain reaches one, with the
/// material it holds.
fn misplaced_material(
    index: usize,
    features: &[Feature],
    materials: &super::material_gate::Known<'_>,
    roots: &[usize],
    holder: &dyn Fn(&FeatureId) -> Option<usize>,
    label: &dyn Fn(usize) -> String,
) -> Option<(String, String)> {
    let operation = &features.get(index)?.operation;
    let this = label(index);
    let out = format!("take {this}'s material out (set_field, null)");
    if !operation.makes_solid() {
        return Some((
            format!(
                "{this} is {}, which has no body to give a material",
                crate::error::article(operation.type_name())
            ),
            format!("{out}, and set it on the feature a body starts at"),
        ));
    }
    let base = operation.base()?;
    // The chain's root, if a body does start there: a chain cut short, by a `base` that isn't
    // an earlier solid's, ends at a feature that has one, or that makes none.
    let start = roots.get(index).copied().filter(|&root| {
        features
            .get(root)
            .is_some_and(|root| root.operation.makes_solid() && root.operation.base().is_none())
    });
    let Some(start) = start else {
        return Some((
            format!("{this} builds on {base}, and a body's material is set where the body starts"),
            format!("{out}, and set it on the feature its body starts at"),
        ));
    };
    let message = if holder(base) == Some(start) {
        format!(
            "{this} builds on {base}, where its body starts, and a body's material is set there"
        )
    } else {
        format!(
            "{this} builds on {base}, in a body that starts at {}, whose material is the body's",
            label(start)
        )
    };
    // Where the body's material is and what it is there, never to set this one there: a
    // `base` set on a feature that holds a material is refused here too, and the body it
    // would join keeps its own.
    let there = features
        .get(start)
        .and_then(|start| start.material.as_ref())
        .map_or_else(|| "none".to_owned(), |id| materials.named(id));
    Some((
        message,
        format!(
            "{out}; the body's material is set on {}, which holds {there}",
            label(start)
        ),
    ))
}

/// Where `text` names a sketch's edge whole (`s.sketch.Edge.<id>`, which the parser
/// refuses: its elements are in no solid), and the fillet's or chamfer's base sweeps that
/// sketch, what to write instead. Where the sweep starts at the sketch's plane (one side,
/// or through all), the edge it made there from that curve, its start (design S4):
/// ` (p.pad.Edge(M s.sketch.Edge.<id>))`, the rim where the sketch lies in the base's face.
/// Where it starts elsewhere (symmetric, two sides), that edge is cut away wherever the
/// base is, so no name is offered that might name nothing: only the form the feature's own
/// edges take. Otherwise nothing.
fn made_of_sketch(
    text: &str,
    operation: &Operation,
    features: &[crate::document::Feature],
    makers: &dyn Fn(&FeatureId) -> Option<Maker>,
) -> String {
    let sketch = text.get(..ID_LENGTH).and_then(FeatureId::new);
    let Some(sketch) = sketch.filter(|s| makers(s) == Some(Maker::By(OpCode::Sketch))) else {
        return String::new();
    };
    let is_edge = text
        .strip_prefix(sketch.as_str())
        .and_then(|rest| rest.strip_prefix(".sketch.Edge."))
        .is_some_and(|id| crate::document::ElementId::new(id).is_some());
    let base = operation
        .inputs()
        .first()
        .and_then(|(_, base)| features.iter().find(|f| &f.id == *base));
    use super::model::TurnExtent;
    match base {
        // A sweep's: a hole names nothing of its sketch's curves.
        Some(base)
            if is_edge
                && base.operation.sketch() == Some(&sketch)
                && matches!(base.operation.made(), super::Made::SketchFeature(_)) =>
        {
            let word = Maker::of(&base.operation).map_or("", |maker| maker.type_word().word());
            let at_its_plane = matches!(
                base.operation.extent(),
                Some(
                    Extent::Pad(PadExtent::OneSide { .. })
                        | Extent::Pocket(
                            PocketExtent::OneSide { .. } | PocketExtent::ThroughAll { .. }
                        )
                        | Extent::Turn(TurnExtent::OneSide { .. })
                        | Extent::Helix(_)
                )
            );
            if at_its_plane {
                format!(" ({}.{word}.Edge(M {text}))", base.id)
            } else {
                format!(
                    " (an edge {} made, as it names it: {}.{word}.Edge(...); its extent, {}, doesn't start at the sketch's plane, so no edge of it is the curve's own)",
                    base.id,
                    base.id,
                    base.operation.extent().map_or("extent", |e| e.type_name())
                )
            }
        }
        _ => String::new(),
    }
}

/// What a reference field that takes an origin word beside a name (a pattern's direction,
/// axis, or mirror plane, a plane's `from` or hinge, a draft's neutral) says of a stored
/// name it can't take: the origin words it takes, and the advice for a name it can't read
/// and for one of the wrong kind (docs/design/m6.0-patterns.md, section 4.1;
/// docs/ports/construction-planes.md; docs/ports/draft.md).
struct OriginField {
    field: NameField,
    origin_words: &'static str,
    parse_advice: &'static str,
    kind_advice: &'static str,
}

impl OriginField {
    fn of(field: NameField) -> Option<Self> {
        let (origin_words, parse_advice, kind_advice) = match field {
            NameField::Along(_) => (
                "x, y, or z",
                "give x, y, or z (the model's axes; a revolve's x_axis is its sketch's, and +x is a face sketch's x), or name an edge or a face",
                "name a straight edge or a planar face, as elements or query gives it, or give x, y, or z",
            ),
            NameField::Axis => (
                "x, y, or z",
                "give x, y, or z (the model's axes; a revolve's x_axis is its sketch's, and +x is a face sketch's x), or name an edge",
                "name a straight or circular edge, or give x, y, or z; a face's normal is a linear pattern's direction",
            ),
            NameField::Plane => (
                "xy, xz, or yz",
                "give xy, xz, or yz (the origin's planes), a plane's ID, or name a planar face",
                "name a planar face, as elements or query gives it, or give xy, xz, yz, or a plane's ID",
            ),
            NameField::From => (
                "xy, xz, yz, or a plane's ID",
                "give xy, xz, or yz (the origin's planes), a plane's ID, or name a planar face",
                "name a planar face, as elements or query gives it, or give xy, xz, yz, or a plane's ID",
            ),
            NameField::Hinge => (
                "x, y, or z",
                "give x, y, or z (the model's axes through the origin), or name a straight edge",
                "name a straight edge, as elements or query gives it, or give x, y, or z",
            ),
            NameField::Neutral => (
                "xy, xz, or yz",
                "give xy, xz, or yz (the origin's planes), a plane's ID, or name a planar face of the base's solid",
                "name a planar face, as elements or query gives it, or give xy, xz, yz, or a plane's ID",
            ),
            NameField::Edge(_)
            | NameField::Face
            | NameField::Removed(_)
            | NameField::Drafted(_)
            | NameField::Point(_)
            | NameField::SquareTo => return None,
        };
        Some(OriginField {
            field,
            origin_words,
            parse_advice,
            kind_advice,
        })
    }

    /// What's said of `text`, stored at `parameter`, if it's an origin word of the other
    /// kind: a plane for a direction or an axis (its normal, with its sense, is offered) or
    /// for a hinge, an axis for a plane (the plane square to it is).
    fn misplaced(&self, parameter: &str, text: &str) -> Option<(String, String)> {
        let shown = shown(text);
        match self.field {
            NameField::Along(_) | NameField::Axis => {
                let (axis, reversed) =
                    super::pattern::origin_normal(super::pattern::origin_plane(text)?);
                let normal = if reversed {
                    format!("{}, with reversed true", axis.as_str())
                } else {
                    axis.as_str().to_owned()
                };
                let (is, named) = match self.field {
                    NameField::Axis => (
                        "an axis is x, y, or z, or a straight or circular edge by its name",
                        "name an edge",
                    ),
                    _ => (
                        "a direction is x, y, or z, or a straight edge or a planar face by its name",
                        "name an edge or a face",
                    ),
                };
                Some((
                    format!("{parameter}, {shown}, is an origin plane: {is}"),
                    format!("give the plane's normal, {normal}, or {named}"),
                ))
            }
            NameField::Plane | NameField::From | NameField::Neutral => {
                let square = super::OriginAxis::new(text)?.square_plane();
                let is = match self.field {
                    NameField::Plane => {
                        "a mirror plane is xy, xz, yz, a plane's ID, or a planar face by its name"
                    }
                    NameField::Neutral => {
                        "a neutral plane is xy, xz, yz, a plane's ID, or a planar face by its name"
                    }
                    _ => {
                        "a plane is built from xy, xz, yz, a plane's ID, or a planar face by its name"
                    }
                };
                Some((
                    format!("{parameter}, {shown}, is an origin axis: {is}"),
                    format!(
                        "give the plane square to it, {}, or name a planar face",
                        square.as_str()
                    ),
                ))
            }
            NameField::Hinge => {
                super::pattern::origin_plane(text)?;
                Some((
                    format!(
                        "{parameter}, {shown}, is an origin plane: a hinge is x, y, or z, or a straight edge by its name"
                    ),
                    "give x, y, or z, an axis lying in the plane the angle is measured from, or name a straight edge".to_owned(),
                ))
            }
            NameField::Edge(_)
            | NameField::Face
            | NameField::Removed(_)
            | NameField::Drafted(_)
            | NameField::Point(_)
            | NameField::SquareTo => None,
        }
    }
}

/// Whether `name` is one no map holds stable: a duplicate's (`~n`), or names, at its top or
/// anywhere inside, an operation's element by its number (as the name writes it:
/// `m3tq8v0z.cut.Edge5`).
fn unstable(name: &Name) -> bool {
    let mut stack = vec![name];
    while let Some(name) = stack.pop() {
        match name {
            Name::Duplicate { .. } => return true,
            // A sketch's only region is named `Face1`, by design (S4): stable.
            Name::Element {
                made: TypeWord::Operation(op),
                ..
            } if *op != OpCode::Sketch => {
                return true;
            }
            _ => stack.extend(name.parts().into_iter().map(std::sync::Arc::as_ref)),
        }
    }
    false
}

// An ID's key is its characters' bytes as one number, so no two IDs share a key and keys
// sort as IDs do. Every character is ASCII, so an ID of up to 8 characters fits.
const _: () = assert!(ID_LENGTH <= 8);

fn key(id: &FeatureId) -> u64 {
    bytes_key(id.as_str())
}

/// An ID's characters' bytes as one number, a feature's or a sketch element's alike: the
/// reader takes only IDs of [`ID_LENGTH`] ASCII characters.
fn bytes_key(id: &str) -> u64 {
    id.bytes().fold(0, |key, byte| (key << 8) | u64::from(byte))
}

/// A document the validation gate passed: the only kind recompute takes, so nothing is
/// rebuilt from a document whose references haven't been checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    document: Document,
    /// Its features' places by ID, so [`Checked::feature`] doesn't scan the timeline: a
    /// function of the document's IDs alone, so two checked documents are equal exactly
    /// when their documents are.
    index: FeatureIndex,
    /// Its parameters' values, as the gate evaluated them: a function of the document too.
    parameters: Evaluated,
}

impl Checked {
    /// `document`, if it passes the gate ([`validate`]); every problem with it if not.
    pub fn new(document: Document) -> Result<Self, Invalid> {
        Self::try_new(document).map_err(|(_, invalid)| invalid)
    }

    /// `document`, if it passes the gate; if not, the document back with every problem with
    /// it, for a client that keeps a document the gate refuses (a session holds one, so it
    /// can be mended). It comes back boxed: the refusal is a pointer and its problems.
    pub fn try_new(document: Document) -> Result<Self, (Box<Document>, Invalid)> {
        match gate(&document) {
            Ok((parameters, settled)) => {
                let mut document = document;
                // Each expression's value in its field: nothing past the gate reads an
                // expression (docs/design/m7.0-parameters.md, section 5.1).
                if let Some(features) = settled {
                    document.features = features;
                }
                // A pattern's `copies.features` and `skip` are sets, held as the file writes
                // them once the gate takes them, so `skip.N` names the same instance in the
                // model as in the text (docs/design/m6.0-patterns.md, section 2.1).
                for feature in &mut document.features {
                    if feature.operation.copies().is_some() {
                        feature.operation = feature.operation.in_written_order();
                    }
                }
                Ok(Checked {
                    index: FeatureIndex::new(document.features.iter().map(|f| &f.id)),
                    document,
                    parameters,
                })
            }
            Err(invalid) => Err((Box::new(document), invalid)),
        }
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn into_document(self) -> Document {
        self.document
    }

    /// Each parameter's name and value, in list order, as the gate evaluated them: never
    /// rounded (docs/design/m7.0-parameters.md, section 2.7), and a [`Scope`] for the
    /// expressions that read them.
    ///
    /// [`Scope`]: crate::expr::Scope
    pub fn parameters(&self) -> &[(String, Quantity)] {
        self.parameters.as_slice()
    }

    /// The feature whose ID is `id`, found by its index, not a scan of the timeline; or, as
    /// [`Document::feature`] refuses it, naming `feature`, why there's none: a checked
    /// document has no ID twice.
    pub fn feature(&self, id: &FeatureId) -> Result<&Feature, Error> {
        self.place(id)
            .and_then(|place| self.document.features.get(place))
            .ok_or_else(|| super::model::no_feature(id))
    }

    /// The place of the feature `id` in the timeline, from 0, if the document has it: found
    /// by its index, in at most ⌈log₂ n⌉ + 1 comparisons of IDs for n features. The one
    /// index of the document's features: a model built from it, whose features are its
    /// features in order, finds its own by it too.
    pub(crate) fn place(&self, id: &FeatureId) -> Option<usize> {
        self.index
            .get(id, |place| self.document.features.get(place).map(|f| &f.id))
    }
}

/// Problems as they're found: the first [`PROBLEMS_LISTED`] made into errors, the rest
/// only counted, so a document with a problem in every feature costs no more to refuse
/// than to read.
#[derive(Default)]
pub(super) struct Problems {
    errors: Vec<Error>,
    total: u64,
    /// Each feature that holds an expression, by the label its refusals name it by, and what
    /// its expressions came to ([`judge_by`](Self::judge_by)).
    fields: BTreeMap<String, Judged>,
    /// The parameters the features' expressions read, for the causes [`told`](Self::told)
    /// tells: set once a feature holds an expression.
    scope: field::Owned,
    /// Whether a feature has a field whose expression gave no value: so each refusal is
    /// made as it's found, to see whether it's of such a feature's field, and counted only
    /// if not.
    valueless: bool,
}

/// What a feature's expressions came to, for the refusals of its fields.
struct Judged {
    /// Each field whose expression gave no value, so holds the reader's 0.
    valueless: Vec<String>,
    /// Each field whose expression gave a value, and what its cause is worded from
    /// ([`field::cause`]): the expression, and its value before rounding.
    causes: BTreeMap<String, (String, Quantity)>,
}

impl Problems {
    pub(super) fn add(&mut self, error: impl FnOnce() -> Error) {
        if self.valueless {
            // A field holds the reader's 0: each refusal is built to learn whether it's said,
            // but only those listed are told their causes.
            let error = error();
            if self.dropped(&error) {
                return;
            }
            self.total += 1;
            if self.errors.len() < PROBLEMS_LISTED {
                let error = self.told(error);
                self.errors.push(error);
            }
            return;
        }
        // No field holds the reader's 0, so every refusal is said: only those listed are
        // built.
        self.total += 1;
        if self.errors.len() < PROBLEMS_LISTED {
            let error = self.told(error());
            self.errors.push(error);
        }
    }

    /// A refusal [`add`](Self::add)s as it is, unjudged: an expression's own.
    fn add_own(&mut self, error: impl FnOnce() -> Error) {
        self.total += 1;
        if self.errors.len() < PROBLEMS_LISTED {
            self.errors.push(error());
        }
    }

    /// Each feature that holds an expression, by `label`, the name its refusals give it
    /// from its place, with what its expressions came to (`outcomes`, in timeline order),
    /// for [`add`](Self::add) to judge each refusal by from here on: a refusal at a field
    /// whose expression gave no value dropped, and one at a field an expression gave told
    /// its cause.
    fn judge_by(
        &mut self,
        outcomes: &[Vec<(String, field::Outcome)>],
        features: &[Feature],
        scope: &field::Values<'_>,
        label: impl Fn(usize) -> String,
    ) {
        if outcomes.iter().any(|outcomes| !outcomes.is_empty()) {
            self.scope = scope.owned();
        }
        for (index, (feature, outcomes)) in features.iter().zip(outcomes).enumerate() {
            if outcomes.is_empty() {
                continue;
            }
            let mut judged = Judged {
                valueless: Vec::new(),
                causes: BTreeMap::new(),
            };
            for (path, outcome) in outcomes {
                if !outcome.has_value() {
                    judged.valueless.push(path.clone());
                } else if let field::Outcome::Settled { quantity, .. } = outcome
                    && let Some(text) = feature.expressions.get(path)
                {
                    judged
                        .causes
                        .insert(path.clone(), (text.clone(), *quantity));
                }
            }
            self.valueless |= !judged.valueless.is_empty();
            self.fields.insert(label(index), judged);
        }
    }

    /// Whether `error` goes unsaid: a refusal at a field whose expression gave no value,
    /// whose check read the reader's 0 where a value should be (that expression's own
    /// refusal, or its parameter's, says why). Every other refusal of the feature is said,
    /// so a refusal lists each at once (section 4).
    fn dropped(&self, error: &Error) -> bool {
        let (Some(feature), Some(parameter)) = (error.feature(), error.parameter()) else {
            return false;
        };
        self.fields
            .get(feature)
            .is_some_and(|judged| judged.valueless.iter().any(|path| path == parameter))
    }

    /// `error` as it's told: at a field an expression gave, with the expression's cause
    /// (section 4.3's last row), after the refusal's own cause and `; ` where it has one
    /// (Fable, 2026-12-19). The join isn't idempotent, so each refusal is told once.
    fn told(&self, error: Error) -> Error {
        let (Some(feature), Some(parameter)) = (error.feature(), error.parameter()) else {
            return error;
        };
        let Some((text, quantity)) = self
            .fields
            .get(feature)
            .and_then(|judged| judged.causes.get(parameter))
        else {
            return error;
        };
        let Some(cause) = field::cause(text, *quantity, &self.scope) else {
            return error;
        };
        let cause = match error.cause() {
            Some(own) => format!("{own}; {cause}"),
            None => cause,
        };
        error.with_cause(cause)
    }

    fn into_result(self) -> Result<(), Invalid> {
        if self.total == 0 {
            Ok(())
        } else {
            Err(Invalid {
                errors: self.errors,
                total: self.total,
            })
        }
    }
}

/// The turns nearest `billionths` that the gate takes, rounded `up` or down: a whole
/// number of turns, or one with at least a hundred-thousandth of one more, above 0 and at
/// most 100; `None` where there's none that side. So no suggestion offers turns the gate
/// would refuse.
pub(crate) fn takeable_turns(billionths: i128, up: bool) -> Option<Proportion> {
    let per = i128::from(TURN_BILLIONTHS);
    let least = per / i128::from(HELIX_PARTS);
    // Turns outside the range round into it from their side, if that's toward it.
    let billionths = if up {
        billionths.max(1)
    } else {
        billionths.min(i128::from(MAX_TURN_BILLIONTHS))
    };
    let (whole, rest) = (billionths.div_euclid(per), billionths.rem_euclid(per));
    let taken = if rest == 0 || rest >= least {
        billionths
    } else if up {
        whole * per + least
    } else {
        whole * per
    };
    if (1..=i128::from(MAX_TURN_BILLIONTHS)).contains(&taken) {
        i64::try_from(taken).ok().map(Proportion::from_billionths)
    } else {
        None
    }
}

/// The largest pitch, in whole nanometres, at most `steepest`, that the gate takes for a
/// `pitch_height` helix `height` nanometres high: at most 100 turns, its last part turn none
/// or at least 1e-5 of one; `None` where there's none (a height over 100 of `steepest`).
/// Where `steepest` leaves a sliver of `n` whole turns, the largest in its band of `n`
/// turns that doesn't is H / (n + 1e-5), rounded down.
pub(crate) fn takeable_pitch(height: i64, steepest: i64) -> Option<i64> {
    let (h, s) = (i128::from(height), i128::from(steepest));
    let parts = i128::from(HELIX_PARTS);
    let takes = |p: i128| {
        p >= 1 && h <= i128::from(MAX_DOCUMENT_HELIX_TURNS) * p && {
            let rest = h % p;
            rest == 0 || rest * parts >= p
        }
    };
    let pitch = if takes(s) {
        s
    } else {
        h * parts / ((h / s.max(1)) * parts + 1)
    };
    (pitch <= s && takes(pitch))
        .then(|| i64::try_from(pitch).ok())
        .flatten()
}

/// A turn form's derived length problem: what's wrong with it, and the suggestion, each
/// turns it offers ones the gate takes.
struct Derived {
    wrong: String,
    suggestion: String,
}

/// A helix's turns, by its extent's form, each problem added to `problems`: more than 100
/// (`pitch_height`'s; the turn forms' range is their `turns`'), a derived pitch or height a
/// document couldn't hold, and a last part turn under 1e-5 of one.
fn helix_turns(
    problems: &mut Problems,
    refuse: &impl Fn(&str, String, String) -> Error,
    what: &str,
    id: &FeatureId,
    extent: HelixExtent,
    turns: HelixTurns,
) {
    let HelixTurns {
        whole,
        rest,
        per_turn,
        ..
    } = turns;
    let per = i128::from(TURN_BILLIONTHS);
    let km = i128::from(MAX_SWEEP_NM);
    match extent {
        HelixExtent::PitchHeight { pitch, height, .. } => {
            let p = pitch.nm();
            if height.nm() > i64::from(MAX_DOCUMENT_HELIX_TURNS) * p {
                problems.add(|| {
                    refuse(
                        "extent.height",
                        format!(
                            "{what} extent.height {height} mm at a pitch of {pitch} mm makes more than {MAX_DOCUMENT_HELIX_TURNS} turns, the most a helix may make"
                        ),
                        format!(
                            "make the height at most {} mm, or the pitch larger",
                            Length::from_nm(i64::from(MAX_DOCUMENT_HELIX_TURNS) * p)
                        ),
                    )
                });
                return;
            }
        }
        HelixExtent::PitchTurns {
            pitch, turns: t, ..
        } => {
            let p = i128::from(pitch.nm());
            let derived = if turns.height.above(MAX_SWEEP_NM) {
                // The most turns that keep the height within a kilometre, rounded down.
                Some(Derived {
                    wrong: format!(
                        "more than the {} mm (a kilometre) a helix may rise",
                        format_number(MAX_LENGTH)
                    ),
                    suggestion: match takeable_turns(km * per / p, false) {
                        Some(most) => {
                            format!("make the turns at most {most}, or the pitch smaller")
                        }
                        None => "make the pitch smaller".to_owned(),
                    },
                })
            } else {
                None
            };
            if let Some(Derived { wrong, suggestion }) = derived {
                problems.add(|| {
                    refuse(
                        "extent.turns",
                        format!(
                            "{what} extent.turns {t} at a pitch of {pitch} mm makes a height of {} mm, {wrong}",
                            turns.height.text()
                        ),
                        suggestion,
                    )
                });
                return;
            }
        }
        HelixExtent::HeightTurns {
            height, turns: t, ..
        } => {
            let h = i128::from(height.nm()) * per;
            let derived = if turns.pitch.above(MAX_SWEEP_NM) {
                // The fewest turns that keep the pitch within a kilometre, rounded up.
                Some(Derived {
                    wrong: format!(
                        "more than the {} mm (a kilometre) a helix's pitch may be",
                        format_number(MAX_LENGTH)
                    ),
                    suggestion: match takeable_turns((h + km - 1) / km, true) {
                        Some(fewest) => {
                            format!("make the turns at least {fewest}, or the height smaller")
                        }
                        None => "make the height smaller".to_owned(),
                    },
                })
            } else if turns.pitch.under(1) {
                // The most turns that keep the pitch a nanometre at least, rounded down.
                Some(Derived {
                    wrong: "under the 0.000001 mm (a nanometre) a helix's pitch may be".to_owned(),
                    suggestion: match takeable_turns(h, false) {
                        Some(most) => {
                            format!("make the turns at most {most}, or the height larger")
                        }
                        None => "make the height larger".to_owned(),
                    },
                })
            } else {
                None
            };
            if let Some(Derived { wrong, suggestion }) = derived {
                problems.add(|| {
                    refuse(
                        "extent.turns",
                        format!(
                            "{what} extent.height {height} mm in extent.turns {t} makes a pitch of {} mm, {wrong}",
                            turns.pitch.text()
                        ),
                        suggestion,
                    )
                });
                return;
            }
        }
    }
    if rest == 0 || rest * HELIX_PARTS >= per_turn {
        return;
    }
    let least = whole * per_turn + (per_turn + HELIX_PARTS - 1) / HELIX_PARTS;
    let word = if whole == 1 { "turn" } else { "turns" };
    // The turn forms' least part turn after the whole ones is offered only where the length
    // it derives is one the gate takes: P · T within a kilometre, or H / T a nanometre at
    // least. `pitch_height`'s refusal is its own.
    let least_taken = match extent {
        HelixExtent::PitchHeight { pitch, .. } => {
            let p = pitch.nm();
            problems.add(|| {
                refuse(
                    "extent.height",
                    format!(
                        "{what} {id}'s last part turn is {} of a turn, {} mm of its {pitch} mm pitch; a part turn must be at least 0.00001",
                        part_of_turn(rest, p),
                        Length::from_nm(rest)
                    ),
                    if whole == 0 {
                        format!("make the height at least {} mm", Length::from_nm(least))
                    } else if least > MAX_SWEEP_NM {
                        // The next part turn the gate takes is past a kilometre.
                        format!(
                            "a height of {} mm ({whole} {word})",
                            Length::from_nm(whole * p)
                        )
                    } else {
                        format!(
                            "a height of {} mm ({whole} {word}), or at least {} mm",
                            Length::from_nm(whole * p),
                            Length::from_nm(least)
                        )
                    },
                )
            });
            return;
        }
        HelixExtent::PitchTurns { pitch, .. } => {
            i128::from(pitch.nm()) * i128::from(least) <= km * per
        }
        HelixExtent::HeightTurns { height, .. } => {
            i128::from(least) <= i128::from(height.nm()) * per
        }
    };
    let least = Proportion::from_billionths(least);
    problems.add(|| {
        refuse(
            "extent.turns",
            format!(
                "{what} {id}'s last part turn is {} of a turn; a part turn must be at least 0.00001",
                part_of_turn(rest, per_turn)
            ),
            match (whole, least_taken) {
                (0, _) => format!("make the turns at least {least}"),
                (_, true) => format!("make the turns {whole}, or at least {least}"),
                (_, false) => format!("make the turns {whole}"),
            },
        )
    });
}

/// `rest` of a turn of `pitch`, `0 < rest < pitch` (in nanometres, or a turn's billionths),
/// as a decimal fraction of a turn for a message, by long division in integers to its third
/// significant digit, cut there, its trailing zeros dropped: 1 of 1000000 is `0.000001`.
fn part_of_turn(rest: i64, pitch: i64) -> String {
    let mut digits = String::from("0.");
    let (mut remainder, mut significant) = (rest, 0);
    while remainder > 0 && significant < 3 {
        remainder *= 10;
        let digit = remainder / pitch;
        remainder %= pitch;
        if digit > 0 || significant > 0 {
            significant += 1;
        }
        digits.push(char::from(b'0' + digit as u8));
    }
    let kept = digits.trim_end_matches('0').len();
    digits.truncate(kept);
    digits
}

#[cfg(test)]
mod tests {
    /// The gate's least part turn, in integers, is the kernel's.
    #[test]
    fn a_part_turns_parts_are_the_kernels_least_part() {
        assert_eq!(
            1.0 / super::HELIX_PARTS as f64,
            silico_protocol::MIN_HELIX_PART
        );
    }

    use proptest::prelude::*;

    /// Whether the gate takes `pitch_height` `h` at `p`, in nanometres: at most 100 turns,
    /// the last part none or at least 1e-5 of one.
    fn takes_pitch(h: i128, p: i128) -> bool {
        p >= 1 && h <= 100 * p && (h % p == 0 || h % p * 100_000 >= p)
    }

    /// Whether the gate takes turns of `t` billionths: above 0, at most 100, the last part
    /// none or at least 1e-5 of one.
    fn takes_turns(t: i128) -> bool {
        (1..=100_000_000_000).contains(&t)
            && (t % 1_000_000_000 == 0 || t % 1_000_000_000 >= 10_000)
    }

    /// Turns in billionths, whole and a rest, a sliver's rest (1 to 9999) as often as a
    /// whole number's and a taken part's, from just under 0 to just past 100.
    fn turns() -> impl Strategy<Value = i128> {
        (
            -1i128..=101,
            prop_oneof![Just(0i128), 1i128..10_000, 10_000i128..1_000_000_000],
        )
            .prop_map(|(whole, rest)| whole * 1_000_000_000 + rest)
    }

    /// A height and a steepest pitch, in nanometres: the height `n` of the pitch and a
    /// rest, none, a sliver's (under 1e-5 of the pitch), or any, `n` from 0 to past 100.
    fn heights() -> impl Strategy<Value = (i64, i64)> {
        (1i64..10_000_000_000, 0i64..=101, 0u8..3, any::<u64>()).prop_map(
            |(steepest, n, kind, random)| {
                let random = i64::try_from(random >> 1).unwrap_or(0);
                let rest = match kind {
                    0 => 0,
                    1 => random % (steepest / 100_000).max(1),
                    _ => random % steepest,
                };
                ((n * steepest + rest).clamp(1, 1_000_000_000_000), steepest)
            },
        )
    }

    proptest! {
        /// `takeable_turns` names turns the gate takes, the nearest on its side: none
        /// between it and the turns it was given is taken.
        #[test]
        fn takeable_turns_are_taken_and_nearest(t in turns(), up: bool) {
            match super::takeable_turns(t, up) {
                Some(turns) => {
                    let got = i128::from(turns.billionths());
                    prop_assert!(takes_turns(got), "{t} {up} -> {got}");
                    // On its side of the turns given, or of the range's end past them.
                    let from = if up { t.max(1) } else { t.min(100_000_000_000) };
                    prop_assert!(if up { got >= from } else { got <= from }, "{t} {up} -> {got}");
                    let (low, high) = if up { (from - 1, got) } else { (got, from + 1) };
                    // Of the turns strictly between, none is taken: at most one part turn
                    // of 10^4 billionths apart, so check its ends and the whole between.
                    for between in [low + 1, high - 1, (high / 1_000_000_000) * 1_000_000_000] {
                        if low < between && between < high {
                            prop_assert!(!takes_turns(between), "{t} {up} -> {got}, {between}");
                        }
                    }
                }
                // None only where nothing on that side is in the range: past 100 turns
                // up, or under the least part turn down.
                None => prop_assert!(
                    if up { t > 100_000_000_000 } else { t < 10_000 },
                    "{t} {up} -> None"
                ),
            }
        }

        /// `takeable_pitch` names the largest pitch the gate takes, every one between it and
        /// the steepest refused, by brute force over small heights (a steepest of at least
        /// 10^5 nm, where a sliver can be a whole nanometre).
        #[test]
        fn takeable_pitch_is_the_largest(
            (s, n, rest) in (
                100_000i64..200_000,
                0i64..=30,
                prop_oneof![Just(0i64), 1i64..3, 0i64..100_000],
            )
        ) {
            // `n` turns of the steepest and a rest: none, a sliver, or any.
            let h = (n * s + rest).max(1);
            if let Some(p) = super::takeable_pitch(h, s) {
                let (h, p, s) = (i128::from(h), i128::from(p), i128::from(s));
                prop_assert!(
                    ((p + 1)..=s).all(|q| !takes_pitch(h, q)),
                    "{h} {s} -> {p}"
                );
            }
        }

        /// `takeable_pitch` names a pitch the gate takes, at most the steepest; and where it
        /// names none, no pitch at most the steepest could do (over 100 turns).
        #[test]
        fn takeable_pitch_is_taken((h, s) in heights()) {
            match super::takeable_pitch(h, s) {
                Some(p) => {
                    prop_assert!(p <= s, "{h} {s} -> {p}");
                    prop_assert!(takes_pitch(i128::from(h), i128::from(p)), "{h} {s} -> {p}");
                    // The largest: the next nanometre up is past the steepest or not taken.
                    prop_assert!(
                        p == s || !takes_pitch(i128::from(h), i128::from(p) + 1),
                        "{h} {s} -> {p}"
                    );
                    // Where the steepest is taken, it's the one named.
                    if takes_pitch(i128::from(h), i128::from(s)) {
                        prop_assert_eq!(p, s);
                    }
                }
                None => prop_assert!(i128::from(h) > 100 * i128::from(s), "{h} {s} -> None"),
            }
        }
    }

    /// Every problem the gate finds in a document of `features`, under naming scheme 11:
    /// each one's parameter, message, and suggestion.
    fn problems(features: &[&str]) -> Vec<(String, String, String)> {
        let text = format!(
            r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, "features": [{}]}}"#,
            features.join(", ")
        );
        let document = crate::document::read(text.as_bytes()).unwrap();
        let Err(invalid) = super::validate(&document) else {
            return Vec::new();
        };
        invalid
            .errors()
            .iter()
            .map(|e| {
                (
                    e.parameter().unwrap_or_default().to_owned(),
                    e.message().to_owned(),
                    e.suggestion().unwrap_or_default().to_owned(),
                )
            })
            .collect()
    }

    /// A 10 mm cube at the origin, `b0000001`: its elements Face1 to Face6, Edge1 to
    /// Edge12, and Vertex1 to Vertex8.
    const CUBE: &str = r#"{"id": "b0000001", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 10, "width": 10, "height": 10}"#;

    /// A plane `w0000001` by `method` (its JSON).
    fn plane(method: &str) -> String {
        format!(
            r#"{{"id": "w0000001", "type": "plane", "v": 1, "name": "Datum", "method": {method}, "reversed": false}}"#
        )
    }

    #[test]
    fn a_planes_point_or_edge_of_the_wrong_kind_is_told_the_kind_its_method_takes() {
        // docs/ports/construction-planes.md: three_points takes three vertices, and
        // normal_to_edge a straight or circular edge. A name of another kind is refused
        // naming the kind it is, and told the kind its field takes, never another field's.
        let points = plane(
            r#"{"type": "three_points", "points": ["b0000001.box.Vertex1", "b0000001.box.Edge1", "b0000001.box.Vertex3"]}"#,
        );
        assert_eq!(
            problems(&[CUBE, &points]),
            [(
                "method.points.1".to_owned(),
                r#"method.points.1, "b0000001.box.Edge1", names an edge, not a vertex"#.to_owned(),
                "write the vertex's name as Silico names it (feature.type.Vertex(...)), of a feature before this plane, as elements or query gives it".to_owned(),
            )]
        );
        let edge = plane(r#"{"type": "normal_to_edge", "edge": "b0000001.box.Face1", "at": 0.5}"#);
        assert_eq!(
            problems(&[CUBE, &edge]),
            [(
                "method.edge".to_owned(),
                r#"method.edge, "b0000001.box.Face1", names a face, not an edge"#.to_owned(),
                "name a straight or circular edge as Silico names it (feature.type.Edge(...)), of a feature before this plane, as elements or query gives it".to_owned(),
            )]
        );
    }

    #[test]
    fn a_plane_naming_an_element_of_itself_names_no_feature_before_it() {
        // A plane is named by its ID, and only a plane before its user (construction-planes
        // note, section 7.2), so a name of an element of a plane before it is refused as
        // naming a plane's element, which it has none of. A plane's own ID in its own name
        // is no plane before it: it's no feature before it at all, and refused so, as any
        // name of a later or missing feature is.
        let itself =
            plane(r#"{"type": "normal_to_edge", "edge": "w0000001.plane.Edge1", "at": 0.5}"#);
        assert_eq!(
            problems(&[CUBE, &itself]),
            [(
                "method.edge".to_owned(),
                r#"method.edge, "w0000001.plane.Edge1", isn't an edge's name: no feature w0000001 before this one, at column 1"#.to_owned(),
                "name a straight or circular edge as Silico names it (feature.type.Edge(...)), of a feature before this plane, as elements or query gives it".to_owned(),
            )]
        );
    }
}
