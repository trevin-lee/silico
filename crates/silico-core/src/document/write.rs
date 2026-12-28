//! A document in canonical form (docs/design/m2.1-document-format.md, D7): keys in schema
//! order; an object or array on one line when it holds no object, otherwise one member per
//! line, indented two spaces; `, ` between members on a line and `: ` after keys; strings
//! as written, escaping only `"`, `\`, control characters, the line and paragraph
//! separators, and the bidirectional controls; LF, and a trailing newline.
//! Nothing comes from the bytes a document was read from, so every save writes the same
//! bytes for the same document. Writing stops as soon as the text passes a limit, and
//! borrows the document's strings: a document too large costs no more text than the limit
//! (a small tree of its values, one per feature, is built first, in proportion to it).

use std::fmt::Write as _;

use super::fingerprint::{Fingerprint, Measure};
use super::hole::{DrillPoint, HoleExtent, HoleHead};
use super::material::{Held, Material, MaterialId, in_material_order};
use super::model::{
    Axis, Document, ElementName, Extent, ExtentValue, Feature, FeatureId, FeatureVersion,
    FormatVersion, NamingScheme, Operation, Position, SweepOrientation, Units,
};
use super::parameter::{Parameter, ParameterValue};
use super::pattern::{
    Copies, LinearDirection, PolarDistribution, Skipped, sorted_features, sorted_skip,
};
use super::plane::PlaneMethod;
use super::quantity::{Angle, Length, write_decimal};
use super::sketch::{
    Coordinate, ElementId, ElementKind, Form, Plane, Reference, Sketch, SketchConstraint, id_order,
    in_id_order,
};

/// The text passed the limit it was written to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooLong;

/// The document's canonical text, if it's at most `limit` bytes.
pub fn write(document: &Document, limit: usize) -> Result<String, TooLong> {
    let mut writer = Writer::new(limit, true);
    writer.put(&tree(document), 0)?;
    writer.push("\n")?;
    Ok(writer.out)
}

/// Whether the document's canonical text is at most `limit` bytes: counted as it would be
/// written, without keeping it.
pub fn fits(document: &Document, limit: usize) -> bool {
    let mut writer = Writer::new(limit, false);
    writer.put(&tree(document), 0).is_ok() && writer.push("\n").is_ok()
}

/// The depth the canonical form writes a document's features at: inside its object, and
/// inside the `features` array.
const FEATURE_DEPTH: usize = 2;

/// What the document's text ends with after the features' array opens and its features
/// end: none (`[]`), or the array's last line break, its closing bracket at its depth, and
/// the document's.
const EMPTY_TAIL: &str = "[]\n}\n";
const TAIL: &str = "\n  ]\n}\n";

/// The head of a document of no parameters, no materials, and no `material` of the part's
/// ([`has_bare_head`]): the same for every such document, whose header then holds no value
/// that varies (its format version, units, and naming scheme), so written once.
fn bare_head() -> &'static str {
    static HEAD: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    HEAD.get_or_init(|| {
        let empty = Document {
            silico: FormatVersion,
            units: Units,
            naming: NamingScheme,
            parameters: Vec::new(),
            materials: Vec::new(),
            material: None,
            features: Vec::new(),
        };
        // Unbounded, it can't run out.
        head_of(&empty, usize::MAX).unwrap_or_default()
    })
}

/// Whether `document`'s head is [`bare_head`]'s: every member of the header that varies left
/// out, as [`header`] leaves it out.
fn has_bare_head(document: &Document) -> bool {
    // Taken apart whole, so a member added to the header is a compile error here until a
    // document holding it keeps a head of its own: an undo gives back only what's kept.
    let Document {
        silico: FormatVersion,
        units: Units,
        naming: NamingScheme,
        parameters,
        materials,
        material,
        features: _,
    } = document;
    parameters.is_empty() && materials.is_empty() && material.is_none()
}

/// The canonical form's text before `document`'s features' array: its format version,
/// units, naming scheme, parameters (docs/design/m7.0-parameters.md, section 5.5),
/// materials, and part's material (docs/design/quantities-and-materials.md, section 6), if
/// it's at most `limit` bytes.
fn head_of(document: &Document, limit: usize) -> Result<String, TooLong> {
    let mut members = header(document);
    members.push(("features", Out::Array(Vec::new())));
    let mut writer = Writer::new(limit.saturating_add(EMPTY_TAIL.len()), true);
    writer.put(&Out::Object(members), 0)?;
    writer.push("\n")?;
    // The writer's bound, `limit` and the empty array's close, holds the head to `limit`
    // once that close is taken off. Every text that gets here ends with it: a writer past
    // its bound returned `TooLong` above, and the header always holds `units`, so it's
    // written on lines, its last member `features` as `[]`, then `}` and the line break.
    // So the `None` arm is never taken; were it, `placed` would still refuse a whole text
    // past `limit` by its own total.
    Ok(match writer.out.strip_suffix(EMPTY_TAIL) {
        Some(head) => head.to_owned(),
        None => writer.out,
    })
}

/// A document's canonical text in parts, as [`assemble`] puts it back together: its head,
/// none where it's [`bare_head`]'s, and each feature's text as the
/// canonical form places it (indented, with neither the line break before it nor the comma
/// after it), so a state of it can be kept a part at a time (`super::undo`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Placed {
    pub head: Option<String>,
    pub features: Vec<String>,
}

/// `document`'s canonical text in parts ([`Placed`]), if the whole text, which [`assemble`]
/// puts back together from them as [`write`] writes it, is at most `limit` bytes.
pub(crate) fn placed(document: &Document, limit: usize) -> Result<Placed, TooLong> {
    // The head, each feature with the line break or comma and line break before it, and
    // the array's and the document's close: what `assemble` writes.
    let head = if has_bare_head(document) {
        None
    } else {
        Some(head_of(document, limit)?)
    };
    let mut total = head.as_deref().unwrap_or(bare_head()).len();
    let mut features = Vec::with_capacity(document.features.len());
    for each in &document.features {
        let mut writer = Writer::new(limit.saturating_sub(total), true);
        writer.pad(FEATURE_DEPTH)?;
        writer.put(&self::feature(each), FEATURE_DEPTH)?;
        total += writer.out.len() + 2;
        features.push(writer.out);
    }
    total += if features.is_empty() {
        EMPTY_TAIL.len()
    } else {
        TAIL.len()
    };
    if total > limit {
        return Err(TooLong);
    }
    Ok(Placed { head, features })
}

/// The canonical text of a document whose head and features [`placed`] gives, as [`write`]
/// writes it: `head` none for [`bare_head`].
pub(crate) fn assemble<'a>(
    head: Option<&str>,
    features: impl ExactSizeIterator<Item = &'a str>,
) -> String {
    let n = features.len();
    let mut out = String::from(head.unwrap_or(bare_head()));
    if n == 0 {
        out.push_str(EMPTY_TAIL);
        return out;
    }
    out.push_str("[\n");
    for (i, text) in features.enumerate() {
        if i > 0 {
            out.push_str(",\n");
        }
        out.push_str(text);
    }
    out.push_str(TAIL);
    out
}

/// `feature`'s canonical text, as a document's canonical form writes it but not indented,
/// with no newline after it (a value, not a file), if it's at most `limit` bytes.
pub fn feature_text(feature: &Feature, limit: usize) -> Result<String, TooLong> {
    let mut writer = Writer::new(limit, true);
    writer.put(&self::feature(feature), 0)?;
    Ok(writer.out)
}

/// `material`'s canonical text, on one line, if it's at most `limit` bytes.
pub fn material_text(material: &Material, limit: usize) -> Result<String, TooLong> {
    let mut writer = Writer::new(limit, true);
    writer.put(&self::material(material), 0)?;
    Ok(writer.out)
}

/// Whether `feature`'s canonical text is at most `limit` bytes.
pub fn feature_fits(feature: &Feature, limit: usize) -> bool {
    Writer::new(limit, false)
        .put(&self::feature(feature), 0)
        .is_ok()
}

/// A value to write: an atom's text (a number, `true`, `false`, `null`), a string
/// (borrowed, or owned), an array, or an object, its keys known when Silico is built or
/// only when it runs. The command API's results are written as these too
/// (`command::wire`), so the two write alike.
pub(crate) enum Out<'a> {
    /// An atom's text, written as it is: never a string, array, or object.
    Raw(String),
    Str(&'a str),
    Owned(String),
    Array(Vec<Out<'a>>),
    /// An array written an item to a line, whatever it holds.
    Lines(Vec<Out<'a>>),
    /// An array of objects, written as an array of them is (an item to a line), each item
    /// made only as it's written and dropped once it is: a list of large items (`meshes`'
    /// bodies), so no more than one item's tree is held at once, and none past the writer's
    /// limit is made. Its items own what they write (`Out<'static>`), so `Out` stays
    /// covariant in `'a`.
    Each(Vec<Box<dyn Fn() -> Out<'static> + 'a>>),
    Object(Vec<(&'static str, Out<'a>)>),
    /// An object whose keys are known only when Silico runs (a JSON Schema's, or a value of
    /// a document's or a request's), in the order given.
    Keyed(Vec<(String, Out<'a>)>),
}

impl Out<'_> {
    /// Whether it is, or holds, an object anywhere inside it.
    fn holds_object(&self) -> bool {
        match self {
            Out::Raw(_) | Out::Str(_) | Out::Owned(_) => false,
            // Written over lines, as an object is.
            Out::Object(_) | Out::Keyed(_) | Out::Lines(_) => true,
            // Its items are objects, made only as they're written: it holds one if it has
            // any, as an array of them does.
            Out::Each(items) => !items.is_empty(),
            Out::Array(items) => items.iter().any(Out::holds_object),
        }
    }

    /// Whether it's written on one line: it holds no object (an object of scalars and
    /// arrays of them counts as holding none).
    fn one_line(&self) -> bool {
        match self {
            Out::Raw(_) | Out::Str(_) | Out::Owned(_) => true,
            Out::Array(items) => !items.iter().any(Out::holds_object),
            Out::Lines(items) => items.is_empty(),
            Out::Each(items) => items.is_empty(),
            Out::Object(members) => !members.iter().any(|(_, v)| v.holds_object()),
            Out::Keyed(members) => !members.iter().any(|(_, v)| v.holds_object()),
        }
    }
}

fn tree(document: &Document) -> Out<'_> {
    let mut members = header(document);
    members.push((
        "features",
        Out::Array(document.features.iter().map(feature).collect()),
    ));
    Out::Object(members)
}

/// The document's members before its features, as the canonical form writes them.
fn header(document: &Document) -> Vec<(&'static str, Out<'_>)> {
    let Document {
        silico: FormatVersion,
        units: Units,
        naming: NamingScheme,
        parameters,
        materials,
        material,
        features: _,
    } = document;
    let mut members = vec![
        ("silico", Out::Raw(FormatVersion::NUMBER.to_string())),
        (
            "units",
            Out::Object(vec![
                ("length", Out::Str(Units::LENGTH)),
                ("resolution", Out::Str(Units::RESOLUTION)),
            ]),
        ),
        // Always written, so a document read without it (saved before M4.0) is saved with it.
        ("naming", Out::Raw(NamingScheme::NUMBER.to_string())),
    ];
    // Left out when there are none (section 3.1), so a document without them keeps its
    // bytes.
    if !parameters.is_empty() {
        members.push((
            "parameters",
            Out::Array(parameters.iter().map(parameter).collect()),
        ));
    }
    // The same of the materials and the part's (docs/design/quantities-and-materials.md,
    // section 3.1).
    if !materials.is_empty() {
        members.push((
            "materials",
            Out::Array(
                in_material_order(materials)
                    .into_iter()
                    .map(self::material)
                    .collect(),
            ),
        ));
    }
    if let Some(material) = material {
        members.push(("material", material_reference(material)));
    }
    members
}

/// `parameter` as the canonical form writes it: one line, its keys in the order section 3.1
/// gives, its note only when it has one.
pub(crate) fn parameter(parameter: &Parameter) -> Out<'_> {
    let Parameter {
        name,
        kind,
        value,
        note,
    } = parameter;
    let mut members = vec![
        ("name", Out::Str(name)),
        ("kind", Out::Str(kind.as_str())),
        (
            "value",
            match value {
                ParameterValue::Length(length) => number(*length),
                ParameterValue::Angle(angle) => self::angle(*angle),
                ParameterValue::Number(decimal) => Out::Raw(decimal.plain().to_owned()),
                ParameterValue::Expression(text) => Out::Str(text),
            },
        ),
    ];
    if let Some(note) = note {
        members.push(("note", Out::Str(note)));
    }
    Out::Object(members)
}

/// `material` as the canonical form writes it: one line, its ID, then each key it has, in
/// the order docs/design/quantities-and-materials.md, section 3.2, gives.
pub(crate) fn material(material: &Material) -> Out<'_> {
    let held = material.held().into_iter().map(|held| match held {
        Held::Number(rule, units) => (
            rule.key,
            Out::Raw(write_decimal(i128::from(units), rule.decimals)),
        ),
        Held::Text(rule, text) => (rule.key, Out::Str(text)),
    });
    Out::Object(
        std::iter::once(("id", material_reference(&material.id)))
            .chain(held)
            .collect(),
    )
}

fn material_reference(id: &MaterialId) -> Out<'_> {
    Out::Str(id.as_str())
}

/// `feature` as the canonical form writes it, inside a document or alone (the command
/// API's results write a feature through this too, `command::wire`).
pub(crate) fn feature(feature: &Feature) -> Out<'_> {
    let Feature {
        id,
        operation,
        version: FeatureVersion,
        name,
        suppressed,
        material,
        note,
        fingerprint,
        expressions,
    } = feature;
    let mut members = vec![
        ("id", reference(id)),
        ("type", Out::Str(operation.type_name())),
        ("v", Out::Raw(FeatureVersion::NUMBER.to_string())),
        ("name", Out::Str(name.as_str())),
    ];
    // Right after its name, and only when true (decision 4): a feature that isn't
    // suppressed is written as it was before the field existed.
    if *suppressed {
        members.push(("suppressed", boolean(true)));
    }
    members.extend(fields(operation));
    if let Some(material) = material {
        members.push(("material", material_reference(material)));
    }
    if let Some(note) = note {
        members.push(("note", Out::Str(note)));
    }
    if let Some(fingerprint) = fingerprint {
        members.push(("fingerprint", self::fingerprint(fingerprint)));
    }
    let mut out = Out::Object(members);
    // Each expression in place of its field's number (docs/design/m7.0-parameters.md,
    // section 3.2).
    // A sketch's places, worked out at its first expression, once.
    let mut sketch_places = None;
    for (path, text) in expressions {
        let written = match operation {
            // A dimension's value, by its constraint's place in the list as written, which
            // writes the constraints in ID order.
            Operation::Sketch(sketch) => {
                let (places, written_at) = sketch_places.get_or_insert_with(|| {
                    (
                        super::field::DimensionPlaces::of(sketch),
                        written_places(&sketch.constraints, |c| &c.id),
                    )
                });
                places
                    .place(path)
                    .and_then(|place| written_at.get(place))
                    .map(|at| format!("constraints.{at}.value"))
            }
            _ => Some(path.clone()),
        };
        if let Some(slot) = written.and_then(|path| at_path(&mut out, &path)) {
            *slot = Out::Str(text);
        }
    }
    out
}

/// Where each of `items` is written, by its place in the list as held: its place in ID
/// order, as [`in_id_order`] writes the list.
fn written_places<T>(items: &[T], id: impl Fn(&T) -> &ElementId) -> Vec<usize> {
    let mut written_at = vec![0; items.len()];
    for (at, held) in id_order(items, id).into_iter().enumerate() {
        if let Some(slot) = written_at.get_mut(held) {
            *slot = at;
        }
    }
    written_at
}

/// The value at `path` (`extent.length`, `directions.0.count`) in `out`, if it has one: an
/// object's member by its key, an array's item by its place. A feature's members are written
/// with the keys the format fixes, never as a [`Out::Keyed`] object, which only the
/// commands' replies hold.
fn at_path<'o, 'a>(out: &'o mut Out<'a>, path: &str) -> Option<&'o mut Out<'a>> {
    let mut here = out;
    for segment in path.split('.') {
        here = match here {
            Out::Object(members) => members
                .iter_mut()
                .find(|(key, _)| *key == segment)
                .map(|(_, value)| value)?,
            Out::Array(items) | Out::Lines(items) => {
                items.get_mut(segment.parse::<usize>().ok()?)?
            }
            Out::Keyed(_) | Out::Raw(_) | Out::Str(_) | Out::Owned(_) | Out::Each(_) => {
                return None;
            }
        };
    }
    Some(here)
}

/// The keys of `feature`'s members, in the order canonical form writes them ([`feature`]):
/// what `diff` orders two features' members by where neither's own order says.
pub(crate) fn feature_keys(feature: &Feature) -> Vec<&'static str> {
    match self::feature(feature) {
        Out::Object(members) => members.into_iter().map(|(key, _)| key).collect(),
        _ => Vec::new(),
    }
}

/// A fingerprint's fields, in schema order: an object of scalars and two arrays, so on one
/// line.
fn fingerprint(fingerprint: &Fingerprint) -> Out<'static> {
    let Fingerprint {
        volume,
        area,
        center,
        bbox,
        faces,
        edges,
        vertices,
    } = fingerprint;
    let mut members = vec![("volume", measure(*volume)), ("area", measure(*area))];
    if let Some(center) = center {
        members.push((
            "center",
            Out::Array(center.iter().map(|&l| number(l)).collect()),
        ));
    }
    if let Some(bbox) = bbox {
        members.push((
            "bbox",
            Out::Array(bbox.iter().map(|&l| number(l)).collect()),
        ));
    }
    members.extend([
        ("faces", Out::Raw(faces.to_string())),
        ("edges", Out::Raw(edges.to_string())),
        ("vertices", Out::Raw(vertices.to_string())),
    ]);
    Out::Object(members)
}

/// The operation's own fields, in schema order.
fn fields(operation: &Operation) -> Vec<(&'static str, Out<'_>)> {
    match operation {
        Operation::Box {
            position,
            length,
            width,
            height,
        } => vec![
            ("position", point(position)),
            ("length", number(*length)),
            ("width", number(*width)),
            ("height", number(*height)),
        ],
        Operation::Cylinder {
            position,
            radius,
            height,
        } => vec![
            ("position", point(position)),
            ("radius", number(*radius)),
            ("height", number(*height)),
        ],
        Operation::Sphere { position, radius } => {
            vec![("position", point(position)), ("radius", number(*radius))]
        }
        Operation::Cone {
            position,
            radius1,
            radius2,
            height,
        } => vec![
            ("position", point(position)),
            ("radius1", number(*radius1)),
            ("radius2", number(*radius2)),
            ("height", number(*height)),
        ],
        Operation::Torus {
            position,
            radius1,
            radius2,
        } => vec![
            ("position", point(position)),
            ("radius1", number(*radius1)),
            ("radius2", number(*radius2)),
        ],
        Operation::Fuse { base, tool }
        | Operation::Cut { base, tool }
        | Operation::Common { base, tool } => {
            vec![("base", reference(base)), ("tool", reference(tool))]
        }
        Operation::Sketch(sketch) => self::sketch(sketch),
        Operation::Fillet {
            base,
            edges,
            radius,
        } => vec![
            ("base", reference(base)),
            names("edges", edges),
            ("radius", number(*radius)),
        ],
        Operation::Chamfer { base, edges, size } => vec![
            ("base", reference(base)),
            names("edges", edges),
            (
                "size",
                Out::Object(vec![("distance", number(size.distance))]),
            ),
        ],
        Operation::Shell {
            base,
            faces,
            thickness,
            direction,
            join,
        } => vec![
            ("base", reference(base)),
            names("faces", faces),
            ("thickness", number(*thickness)),
            ("direction", Out::Str(direction.as_str())),
            ("join", Out::Str(join.as_str())),
        ],
        Operation::Draft {
            base,
            faces,
            angle,
            neutral,
            reversed,
        } => vec![
            ("base", reference(base)),
            names("faces", faces),
            ("angle", self::angle(*angle)),
            ("neutral", Out::Str(neutral.as_str())),
            ("reversed", boolean(*reversed)),
        ],
        Operation::Pad {
            base,
            sketch,
            extent,
        } => sketch_feature(base.as_ref(), sketch, None, Extent::Pad(*extent)),
        Operation::Pocket {
            base,
            sketch,
            extent,
        } => sketch_feature(Some(base), sketch, None, Extent::Pocket(*extent)),
        Operation::Revolve {
            base,
            sketch,
            axis,
            extent,
        } => sketch_feature(base.as_ref(), sketch, Some(axis), Extent::Turn(*extent)),
        Operation::Groove {
            base,
            sketch,
            axis,
            extent,
        } => sketch_feature(Some(base), sketch, Some(axis), Extent::Turn(*extent)),
        Operation::Helix {
            base,
            sketch,
            axis,
            extent,
            hand,
        } => {
            let mut fields =
                sketch_feature(base.as_ref(), sketch, Some(axis), Extent::Helix(*extent));
            fields.push(("hand", Out::Str(hand.as_str())));
            fields
        }
        Operation::HelixCut {
            base,
            sketch,
            axis,
            extent,
            hand,
        } => {
            let mut fields = sketch_feature(Some(base), sketch, Some(axis), Extent::Helix(*extent));
            fields.push(("hand", Out::Str(hand.as_str())));
            fields
        }
        Operation::Sweep {
            base,
            sketch,
            path,
            orientation,
        } => sweep(base.as_ref(), sketch, path, *orientation),
        Operation::SweepCut {
            base,
            sketch,
            path,
            orientation,
        } => sweep(Some(base), sketch, path, *orientation),
        Operation::LinearPattern {
            base,
            copies,
            directions,
            skip,
        } => vec![
            ("base", reference(base)),
            ("copies", self::copies(copies)),
            (
                "directions",
                Out::Array(directions.iter().map(direction).collect()),
            ),
            skipped(skip),
        ],
        Operation::PolarPattern {
            base,
            copies,
            axis,
            reversed,
            distribution,
            count,
            skip,
        } => vec![
            ("base", reference(base)),
            ("copies", self::copies(copies)),
            ("axis", Out::Str(axis.as_str())),
            ("reversed", boolean(*reversed)),
            ("distribution", polar_distribution(*distribution)),
            ("count", Out::Raw(count.to_string())),
            skipped(skip),
        ],
        Operation::Mirror {
            base,
            copies,
            plane,
        } => vec![
            ("base", reference(base)),
            ("copies", self::copies(copies)),
            ("plane", Out::Str(plane.as_str())),
        ],
        Operation::Hole {
            base,
            sketch,
            diameter,
            head,
            extent,
        } => vec![
            ("base", reference(base)),
            ("sketch", reference(sketch)),
            ("diameter", number(*diameter)),
            ("head", hole_head(*head)),
            ("extent", hole_extent(*extent)),
        ],
        Operation::Loft {
            base,
            sections,
            ruled,
            closed,
        } => loft(base.as_ref(), sections, *ruled, *closed),
        Operation::LoftCut {
            base,
            sections,
            ruled,
            closed,
        } => loft(Some(base), sections, *ruled, *closed),
        Operation::Plane { method, reversed } => vec![
            ("method", plane_method(method)),
            ("reversed", boolean(*reversed)),
        ],
    }
}

/// A plane's `method`: its form, then its fields in the order the design gives them, on one
/// line (so the plane is written a member to a line, as it holds an object).
fn plane_method(method: &PlaneMethod) -> Out<'_> {
    let mut members = vec![("type", Out::Str(method.type_name()))];
    match method {
        PlaneMethod::Offset { from, distance } => {
            members.extend([
                ("from", Out::Str(from.as_str())),
                ("distance", number(*distance)),
            ]);
        }
        PlaneMethod::Angle { from, hinge, angle } => {
            members.extend([
                ("from", Out::Str(from.as_str())),
                ("hinge", Out::Str(hinge.as_str())),
                ("angle", self::angle(*angle)),
            ]);
        }
        PlaneMethod::ThreePoints { points } => {
            members.push(names("points", points));
        }
        PlaneMethod::NormalToEdge { edge, at } => {
            members.extend([
                ("edge", Out::Str(edge.as_str())),
                ("at", Out::Raw(at.to_string())),
            ]);
        }
    }
    Out::Object(members)
}

/// A hole's `head`: its form, then its values, on one line.
fn hole_head(head: HoleHead) -> Out<'static> {
    let mut members = vec![("type", Out::Str(head.type_name()))];
    match head {
        HoleHead::None => {}
        HoleHead::Counterbore { diameter, depth } => {
            members.extend([("diameter", number(diameter)), ("depth", number(depth))]);
        }
        HoleHead::Countersink { diameter, angle } => {
            members.extend([
                ("diameter", number(diameter)),
                ("angle", self::angle(angle)),
            ]);
        }
    }
    Out::Object(members)
}

/// A hole's `extent`: its form, then its values, a blind hole's drill point an object of
/// its own, on one line (so its extent a member to a line, as it holds an object).
fn hole_extent(extent: HoleExtent) -> Out<'static> {
    let mut members = vec![("type", Out::Str(extent.type_name()))];
    match extent {
        HoleExtent::Blind {
            depth,
            drill_point,
            reversed,
        } => {
            let mut point = vec![("type", Out::Str(drill_point.type_name()))];
            if let DrillPoint::Angle { angle, depth_to } = drill_point {
                point.extend([
                    ("angle", self::angle(angle)),
                    ("depth_to", Out::Str(depth_to.as_str())),
                ]);
            }
            members.extend([
                ("depth", number(depth)),
                ("drill_point", Out::Object(point)),
                ("reversed", boolean(reversed)),
            ]);
        }
        HoleExtent::ThroughAll { reversed } => members.push(("reversed", boolean(reversed))),
    }
    Out::Object(members)
}

/// A pattern's or mirror's `copies`: its form, and for `features` its originals sorted by
/// ID, a set (docs/design/m6.0-patterns.md, section 2.1), on one line.
fn copies(copies: &Copies) -> Out<'_> {
    let mut members = vec![("type", Out::Str(copies.type_name()))];
    if let Copies::Features { features } = copies {
        members.push((
            "features",
            Out::Array(
                sorted_features(features)
                    .into_iter()
                    .map(reference)
                    .collect(),
            ),
        ));
    }
    Out::Object(members)
}

/// One of a linear pattern's directions: a member to a line, as it holds its distribution.
fn direction(direction: &LinearDirection) -> Out<'_> {
    let LinearDirection {
        along,
        reversed,
        distribution,
        count,
    } = direction;
    Out::Object(vec![
        ("along", Out::Str(along.as_str())),
        ("reversed", boolean(*reversed)),
        (
            "distribution",
            Out::Object(vec![
                ("type", Out::Str(distribution.type_name())),
                ("length", number(distribution.length())),
            ]),
        ),
        ("count", Out::Raw(count.to_string())),
    ])
}

/// A polar pattern's `distribution`, on one line.
fn polar_distribution(distribution: PolarDistribution) -> Out<'static> {
    Out::Object(vec![
        ("type", Out::Str(distribution.type_name())),
        ("angle", angle(distribution.angle())),
    ])
}

/// A pattern's `skip`, its instances sorted (section 3's order), a set, an instance to a
/// line ([`ITEM_LISTS`]), each on one line.
fn skipped(skip: &[Skipped]) -> (&'static str, Out<'_>) {
    let items = sorted_skip(skip)
        .into_iter()
        .map(|instance| {
            Out::Array(
                instance
                    .offsets()
                    .iter()
                    .map(|offset| Out::Raw(offset.to_string()))
                    .collect(),
            )
        })
        .collect();
    ("skip", field_list("skip", items))
}

/// A sweep's or sweep cut's fields: its base, if it has one, its profile's sketch, its path,
/// and its orientation.
fn sweep<'a>(
    base: Option<&'a FeatureId>,
    sketch: &'a FeatureId,
    path: &'a FeatureId,
    orientation: SweepOrientation,
) -> Vec<(&'static str, Out<'a>)> {
    let mut fields = Vec::new();
    if let Some(base) = base {
        fields.push(("base", reference(base)));
    }
    fields.push(("sketch", reference(sketch)));
    fields.push(("path", reference(path)));
    fields.push(("orientation", Out::Str(orientation.as_str())));
    fields
}

/// A pad's, pocket's, revolve's, groove's, or helix's fields, in schema order: its base, if
/// it has one, its sketch, its axis, if it turns, and its extent, an object of scalars on one
/// line (a helix's hand follows).
fn sketch_feature<'a>(
    base: Option<&'a FeatureId>,
    sketch: &'a FeatureId,
    axis: Option<&'a Axis>,
    extent: Extent,
) -> Vec<(&'static str, Out<'a>)> {
    let mut fields = Vec::new();
    if let Some(base) = base {
        fields.push(("base", reference(base)));
    }
    fields.push(("sketch", reference(sketch)));
    if let Some(axis) = axis {
        fields.push(("axis", Out::Str(axis.as_str())));
    }
    let mut members = vec![("type", Out::Str(extent.type_name()))];
    members.extend(extent.values().into_iter().map(|(field, value)| {
        (
            field,
            match value {
                ExtentValue::Length(length) => number(length),
                ExtentValue::Angle(value) => angle(value),
                ExtentValue::Reversed(reversed) => boolean(reversed),
                ExtentValue::Turns(turns) => Out::Raw(turns.to_string()),
            },
        )
    }));
    fields.push(("extent", Out::Object(members)));
    fields
}

/// A loft's or loft cut's fields, in schema order: its base, if it has one, its sections in
/// the loft's order (an order, not a set) on one line, and whether it's ruled and closed.
fn loft<'a>(
    base: Option<&'a FeatureId>,
    sections: &'a [FeatureId],
    ruled: bool,
    closed: bool,
) -> Vec<(&'static str, Out<'a>)> {
    let mut fields = Vec::new();
    if let Some(base) = base {
        fields.push(("base", reference(base)));
    }
    fields.extend([
        (
            "sections",
            Out::Array(sections.iter().map(reference).collect()),
        ),
        ("ruled", boolean(ruled)),
        ("closed", boolean(closed)),
    ]);
    fields
}

/// A sketch's plane, and each of its lists as the file writes it, by the kind of element
/// it holds, in the format's order ([`ElementKind::ALL`]).
fn sketch_lists(sketch: &Sketch) -> (&Plane, [(ElementKind, Vec<Out<'_>>); 5]) {
    let lists = sketch_members(sketch)
        .map(|(kind, items)| (kind, items.into_iter().map(|(_, item)| item).collect()));
    (&sketch.plane, lists)
}

/// Each of a sketch's lists as the file writes it, by the kind of element it holds, in the
/// format's order ([`ElementKind::ALL`]), each member beside its ID: what the file writes,
/// and what a read that adds to each member writes (the `sketch` read's states). Taken apart
/// whole, so a field added to a sketch is a compile error here until the file, and the
/// outline, say it.
pub(crate) fn sketch_members(sketch: &Sketch) -> [(ElementKind, Vec<(&ElementId, Out<'_>)>); 5] {
    let Sketch {
        plane: _,
        points,
        lines,
        circles,
        arcs,
        constraints,
    } = sketch;
    ElementKind::ALL.map(|kind| {
        let items = match kind {
            ElementKind::Point => in_id_order(points, |p| &p.id)
                .into_iter()
                .map(|p| {
                    (
                        &p.id,
                        Out::Object(vec![
                            ("id", element(&p.id)),
                            ("x", coordinate(p.x)),
                            ("y", coordinate(p.y)),
                            ("construction", boolean(p.construction)),
                        ]),
                    )
                })
                .collect(),
            ElementKind::Line => in_id_order(lines, |l| &l.id)
                .into_iter()
                .map(|l| {
                    (
                        &l.id,
                        Out::Object(vec![
                            ("id", element(&l.id)),
                            ("from", element(&l.from)),
                            ("to", element(&l.to)),
                            ("construction", boolean(l.construction)),
                        ]),
                    )
                })
                .collect(),
            ElementKind::Circle => in_id_order(circles, |c| &c.id)
                .into_iter()
                .map(|c| {
                    (
                        &c.id,
                        Out::Object(vec![
                            ("id", element(&c.id)),
                            ("center", element(&c.center)),
                            ("radius", coordinate(c.radius)),
                            ("construction", boolean(c.construction)),
                        ]),
                    )
                })
                .collect(),
            ElementKind::Arc => in_id_order(arcs, |a| &a.id)
                .into_iter()
                .map(|a| {
                    (
                        &a.id,
                        Out::Object(vec![
                            ("id", element(&a.id)),
                            ("center", element(&a.center)),
                            ("start", element(&a.start)),
                            ("end", element(&a.end)),
                            ("construction", boolean(a.construction)),
                        ]),
                    )
                })
                .collect(),
            ElementKind::Constraint => in_id_order(constraints, |c| &c.id)
                .into_iter()
                .map(|c| (&c.id, constraint(c)))
                .collect(),
        };
        (kind, items)
    })
}

/// A sketch's fields (D5 of docs/design/m3.2-sketch-format.md): each list sorted by ID,
/// one element per line.
fn sketch(sketch: &Sketch) -> Vec<(&'static str, Out<'_>)> {
    let (plane, lists) = sketch_lists(sketch);
    let mut fields = vec![("plane", plane_out(plane))];
    fields.extend(
        lists
            .into_iter()
            .map(|(kind, items)| (kind.list(), Out::Array(items))),
    );
    fields
}

/// A sketch's `plane` as the file writes it: an origin plane's word, a face plane's object,
/// its `face`, `x`, and `reversed` in that order, or a plane feature's, its `feature`, `x`,
/// and `reversed` in that order, each always written (`reversed` too, `false` included, as
/// an extent's is), on one line.
fn plane_out(plane: &Plane) -> Out<'_> {
    match plane {
        Plane::Origin(origin) => Out::Str(origin.as_str()),
        Plane::Face(face) => Out::Object(vec![
            ("face", Out::Str(face.face.as_str())),
            ("x", Out::Str(face.x.word())),
            ("reversed", boolean(face.reversed)),
        ]),
        Plane::Feature(on) => Out::Object(vec![
            ("feature", reference(&on.feature)),
            ("x", Out::Str(on.x.word())),
            ("reversed", boolean(on.reversed)),
        ]),
    }
}

/// A sketch's `plane` as the file writes it ([`plane_out`]), as text: an origin plane's
/// word unquoted (`xy`), as a solve's key has always held it, and a face plane's object as
/// its one line of canonical JSON.
pub(crate) fn plane_text(plane: &Plane) -> String {
    match plane {
        Plane::Origin(origin) => origin.as_str().to_owned(),
        Plane::Face(_) | Plane::Feature(_) => {
            let mut writer = Writer::new(usize::MAX, true);
            // Unbounded, it can't run out.
            let _ = writer.put(&plane_out(plane), 0);
            writer.out
        }
    }
}

/// Each of a sketch's points, lines, circles, arcs, and constraints, in the order the file
/// writes them, as its kind (`point`, ...) and its one line of canonical JSON: for an
/// outline, where an edit to one element changes its line alone.
pub(crate) fn sketch_elements(sketch: &Sketch) -> Vec<(&'static str, String)> {
    sketch_elements_shown(sketch, None)
}

/// [`sketch_elements`], each constraint whose place in the list `shown` gives a text for
/// written with that text in place of its `value`, as it stands: the outline's dimension
/// driven by an expression, the expression and its value (docs/design/m7.0-parameters.md,
/// section 6.4).
pub(crate) fn sketch_elements_shown(
    sketch: &Sketch,
    shown: Option<&dyn Fn(usize) -> Option<String>>,
) -> Vec<(&'static str, String)> {
    let mut elements = Vec::new();
    // Each constraint's place in the list as held, in the order written (ID order).
    let held_places = match shown {
        Some(_) => id_order(&sketch.constraints, |c| &c.id),
        None => Vec::new(),
    };
    for (kind, items) in sketch_members(sketch) {
        for (written, (_, mut item)) in items.into_iter().enumerate() {
            if kind == ElementKind::Constraint
                && let Some(shown) = shown
                && let Some(text) = held_places.get(written).copied().and_then(shown)
                && let Out::Object(members) = &mut item
                && let Some((_, value)) = members.iter_mut().find(|(key, _)| *key == "value")
            {
                *value = Out::Raw(text);
            }
            let item = &item;
            let mut writer = Writer::new(usize::MAX, true);
            // With no limit, writing can't fail: it fails only past its limit.
            let _ = writer.put(item, 0);
            elements.push((kind.noun(), writer.out));
        }
    }
    elements
}

/// A constraint: its ID, its type, then its form's fields in schema order.
fn constraint(constraint: &SketchConstraint) -> Out<'_> {
    let mut members = vec![
        ("id", element(&constraint.id)),
        ("type", Out::Str(constraint.form.type_name())),
    ];
    let length = |l: &Length| number(*l);
    let driving = |d: &bool| boolean(*d);
    members.extend(match &constraint.form {
        Form::Horizontal { line } | Form::Vertical { line } => vec![("line", r(line))],
        Form::HorizontalPoints { a, b }
        | Form::VerticalPoints { a, b }
        | Form::Parallel { a, b }
        | Form::Perpendicular { a, b }
        | Form::Equal { a, b } => vec![("a", r(a)), ("b", r(b))],
        Form::Length {
            line,
            value,
            driving: d,
        } => vec![
            ("line", r(line)),
            ("value", length(value)),
            ("driving", driving(d)),
        ],
        Form::Distance {
            a,
            b,
            value,
            driving: d,
        }
        | Form::DistanceX {
            a,
            b,
            value,
            driving: d,
        }
        | Form::DistanceY {
            a,
            b,
            value,
            driving: d,
        } => vec![
            ("a", r(a)),
            ("b", r(b)),
            ("value", length(value)),
            ("driving", driving(d)),
        ],
        Form::PointLineDistance {
            point,
            line,
            value,
            side,
            driving: d,
        } => vec![
            ("point", r(point)),
            ("line", r(line)),
            ("value", length(value)),
            ("side", Out::Str(side.as_str())),
            ("driving", driving(d)),
        ],
        Form::On { point, curve } => vec![("point", r(point)), ("curve", r(curve))],
        Form::Angle {
            a,
            b,
            reversed,
            value,
            driving: d,
        } => {
            // `reversed` only as true, after `b` (one spelling, as a feature's `suppressed`).
            let mut out = vec![("a", r(a)), ("b", r(b))];
            if *reversed {
                out.push(("reversed", boolean(true)));
            }
            out.extend([("value", angle(*value)), ("driving", driving(d))]);
            out
        }
        Form::Radius {
            curve,
            value,
            driving: d,
        }
        | Form::Diameter {
            curve,
            value,
            driving: d,
        } => vec![
            ("curve", r(curve)),
            ("value", length(value)),
            ("driving", driving(d)),
        ],
        Form::Tangent { a, b, side } => {
            vec![("a", r(a)), ("b", r(b)), ("side", Out::Str(side.as_str()))]
        }
        Form::TangentOn {
            a,
            at,
            b,
            direction,
        } => vec![
            ("a", r(a)),
            ("at", r(at)),
            ("b", r(b)),
            ("direction", Out::Str(direction.as_str())),
        ],
        Form::TangentAt {
            a,
            b,
            at,
            direction,
        } => vec![
            ("a", r(a)),
            ("b", r(b)),
            ("at", r(at)),
            ("direction", Out::Str(direction.as_str())),
        ],
        Form::Symmetric { a, b, about } => {
            vec![("a", r(a)), ("b", r(b)), ("about", r(about))]
        }
        Form::Midpoint { point, line } => vec![("point", r(point)), ("line", r(line))],
    });
    Out::Object(members)
}

fn r(reference: &Reference) -> Out<'_> {
    Out::Str(reference.as_str())
}

fn element(id: &ElementId) -> Out<'_> {
    Out::Str(id.as_str())
}

/// A sketch's coordinate: the shortest decimal that reads back as its `f64`, `-0` as
/// itself.
pub(crate) fn coordinate(c: Coordinate) -> Out<'static> {
    Out::Raw(c.to_string())
}

pub(crate) fn boolean(b: bool) -> Out<'static> {
    Out::Raw(if b { "true" } else { "false" }.to_owned())
}

/// A length: millimetres, a plain decimal of at most 6 places.
pub(crate) fn number(length: Length) -> Out<'static> {
    Out::Raw(length.to_string())
}

/// An angle: degrees, a plain decimal of at most 9 places.
pub(crate) fn angle(angle: Angle) -> Out<'static> {
    Out::Raw(angle.to_string())
}

/// An area or a volume: a plain decimal of at most 6 places.
pub(crate) fn measure(measure: Measure) -> Out<'static> {
    Out::Raw(measure.to_string())
}

/// A point's three lengths, `[x, y, z]`.
pub(crate) fn point(position: &Position) -> Out<'static> {
    Out::Array(position.iter().map(|&l| number(l)).collect())
}

/// The lists a person adds to and removes from one item at a time, which the canonical form
/// writes an item to a line, so an edit to one is a line of the diff ([`field_list`]): a
/// fillet's and a chamfer's `edges`, a pattern's `skip` (Fable, 2026-11-10), and a shell's
/// `faces`, as a fillet's edges (M6.10's format review).
pub(crate) const ITEM_LISTS: &[&str] = &["edges", "skip", "faces"];

/// The list `items`, the value of a feature's field `field`, laid out as the canonical form
/// lays that field out: an item to a line for one of [`ITEM_LISTS`], otherwise on one line
/// where it holds no object. The one place that decides it, for the document's writer
/// ([`names`]) and for what `set_field` gives back of a field (`command::wire::Json::field`).
pub(crate) fn field_list<'a>(field: &str, items: Vec<Out<'a>>) -> Out<'a> {
    if ITEM_LISTS.contains(&field) {
        Out::Lines(items)
    } else {
        Out::Array(items)
    }
}

/// The member `field` of a feature, the element names `names`, laid out by [`field_list`].
fn names<'a>(field: &'static str, names: &'a [ElementName]) -> (&'static str, Out<'a>) {
    let items = names.iter().map(|n| Out::Str(n.as_str())).collect();
    (field, field_list(field, items))
}

fn reference(id: &FeatureId) -> Out<'_> {
    Out::Str(id.as_str())
}

/// How a value is written: in canonical form, an object or array on one line when it holds
/// no object, otherwise a member to a line (M2.1's D7, with no trailing newline: a response
/// is a value, not a file); or all on one line, for a transport that takes one message a line
/// (MCP's stdio). Either way, the same members in the same order with the same numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Canonical,
    OneLine,
}

/// `value` written in `layout` with no trailing newline, if it's at most `limit` bytes: as
/// the command API writes its requests and results (docs/design/m4.1-command-api.md,
/// section 2's *Layout*). Writing stops as soon as the text passes the limit.
pub(crate) fn text(value: &Out<'_>, layout: Layout, limit: usize) -> Result<String, TooLong> {
    let mut writer = Writer::new(limit, true);
    writer.one_line = layout == Layout::OneLine;
    writer.put(value, 0)?;
    Ok(writer.out)
}

/// How many bytes `value` is written in, in `layout`, as [`text`] would write it with no
/// limit: counted, never kept, so a value too long to hold is measured all the same.
pub(crate) fn length(value: &Out<'_>, layout: Layout) -> usize {
    let mut writer = Writer::new(usize::MAX, false);
    writer.one_line = layout == Layout::OneLine;
    // Unbounded, it can't run out.
    let _ = writer.put(value, 0);
    writer.len
}

/// Canonical text, written (or only counted) up to a limit.
struct Writer {
    out: String,
    /// The text's bytes so far, kept or not.
    len: usize,
    limit: usize,
    /// Whether the text is kept, or only counted.
    keep: bool,
    /// Whether everything is written on one line, as a transport that takes one message a
    /// line needs (the command API's, design section 2).
    one_line: bool,
}

impl Writer {
    fn new(limit: usize, keep: bool) -> Self {
        Writer {
            out: String::new(),
            len: 0,
            limit,
            keep,
            one_line: false,
        }
    }

    fn check(&self) -> Result<(), TooLong> {
        if self.len > self.limit {
            Err(TooLong)
        } else {
            Ok(())
        }
    }

    fn push(&mut self, text: &str) -> Result<(), TooLong> {
        self.len += text.len();
        if self.keep {
            self.out.push_str(text);
        }
        self.check()
    }

    fn push_char(&mut self, c: char) {
        self.len += c.len_utf8();
        if self.keep {
            self.out.push(c);
        }
    }

    fn put(&mut self, value: &Out<'_>, indent: usize) -> Result<(), TooLong> {
        match value {
            Out::Raw(text) => self.push(text),
            Out::Str(text) => self.quote(text),
            Out::Owned(text) => self.quote(text),
            Out::Array(items) | Out::Lines(items) => {
                if items.is_empty() {
                    self.push("[]")
                } else if self.one_line || value.one_line() {
                    self.push("[")?;
                    for (i, item) in items.iter().enumerate() {
                        if i > 0 {
                            self.push(", ")?;
                        }
                        self.put(item, indent)?;
                    }
                    self.push("]")
                } else {
                    self.push("[\n")?;
                    for (i, item) in items.iter().enumerate() {
                        self.pad(indent + 1)?;
                        self.put(item, indent + 1)?;
                        self.push(if i + 1 < items.len() { ",\n" } else { "\n" })?;
                    }
                    self.pad(indent)?;
                    self.push("]")
                }
            }
            Out::Each(makes) => {
                if makes.is_empty() {
                    self.push("[]")
                } else if self.one_line {
                    self.push("[")?;
                    for (i, make) in makes.iter().enumerate() {
                        if i > 0 {
                            self.push(", ")?;
                        }
                        self.put(&make(), indent)?;
                    }
                    self.push("]")
                } else {
                    self.push("[\n")?;
                    for (i, make) in makes.iter().enumerate() {
                        self.pad(indent + 1)?;
                        self.put(&make(), indent + 1)?;
                        self.push(if i + 1 < makes.len() { ",\n" } else { "\n" })?;
                    }
                    self.pad(indent)?;
                    self.push("]")
                }
            }
            Out::Object(members) => self.object(value, members, indent),
            Out::Keyed(members) => self.object(value, members, indent),
        }
    }

    /// An object's members, `value` the object.
    fn object<K: AsRef<str>>(
        &mut self,
        value: &Out<'_>,
        members: &[(K, Out<'_>)],
        indent: usize,
    ) -> Result<(), TooLong> {
        if members.is_empty() {
            self.push("{}")
        } else if self.one_line || value.one_line() {
            self.push("{")?;
            for (i, (key, member)) in members.iter().enumerate() {
                if i > 0 {
                    self.push(", ")?;
                }
                self.quote(key.as_ref())?;
                self.push(": ")?;
                self.put(member, indent)?;
            }
            self.push("}")
        } else {
            self.push("{\n")?;
            for (i, (key, member)) in members.iter().enumerate() {
                self.pad(indent + 1)?;
                self.quote(key.as_ref())?;
                self.push(": ")?;
                self.put(member, indent + 1)?;
                self.push(if i + 1 < members.len() { ",\n" } else { "\n" })?;
            }
            self.pad(indent)?;
            self.push("}")
        }
    }

    fn pad(&mut self, indent: usize) -> Result<(), TooLong> {
        for _ in 0..indent {
            self.push("  ")?;
        }
        Ok(())
    }

    /// `text` as a JSON string, escaping `"`, `\`, and the control characters (C0, DEL, and
    /// C1: the short escapes where JSON has them, `\u00xx` otherwise), the line and
    /// paragraph separators U+2028 and U+2029, so no character in a string breaks a line
    /// for any tool that reads the file by lines, and the bidirectional marks, embeddings,
    /// overrides, and isolates, so no string reorders how the rest of its line shows in a
    /// diff (Trojan Source, CVE-2021-42574).
    fn quote(&mut self, text: &str) -> Result<(), TooLong> {
        self.push_char('"');
        for c in text.chars() {
            match c {
                '"' => self.push("\\\"")?,
                '\\' => self.push("\\\\")?,
                '\n' => self.push("\\n")?,
                '\r' => self.push("\\r")?,
                '\t' => self.push("\\t")?,
                '\u{8}' => self.push("\\b")?,
                '\u{c}' => self.push("\\f")?,
                c if (c as u32) < 0x20 || escaped(c) => {
                    let mut escape = String::with_capacity(6);
                    // Writing to a String can't fail.
                    let _ = write!(escape, "\\u{:04x}", c as u32);
                    self.push(&escape)?;
                }
                c => {
                    self.push_char(c);
                    self.check()?;
                }
            }
        }
        self.push("\"")
    }
}

/// Whether `c` is written as an escape though JSON doesn't require it (see `quote`).
fn escaped(c: char) -> bool {
    matches!(c as u32, 0x7f..=0x9f | 0x2028 | 0x2029) || super::json::bidi_control(c)
}

#[cfg(test)]
mod tests {
    use super::{Layout, Out, text};

    /// An object of a number and an array of numbers, `n` its number: an item of the kind
    /// `meshes` writes a body at a time.
    fn item(n: usize) -> Out<'static> {
        Out::Object(vec![
            ("n", Out::Raw(n.to_string())),
            (
                "list",
                Out::Array(vec![Out::Raw("1".to_owned()), Out::Raw("2".to_owned())]),
            ),
        ])
    }

    /// `items` items, as an array and as one made an item at a time, in an object, as a
    /// result holds its bodies.
    fn both(items: usize) -> (Out<'static>, Out<'static>) {
        let array = Out::Object(vec![("bodies", Out::Array((0..items).map(item).collect()))]);
        let each = Out::Object(vec![(
            "bodies",
            Out::Each(
                (0..items)
                    .map(|n| Box::new(move || item(n)) as Box<dyn Fn() -> Out<'static>>)
                    .collect(),
            ),
        )]);
        (array, each)
    }

    #[test]
    fn an_array_made_an_item_at_a_time_is_written_as_the_array_of_its_items() {
        for items in 0..=3 {
            let (array, each) = both(items);
            for layout in [Layout::Canonical, Layout::OneLine] {
                assert_eq!(
                    text(&each, layout, usize::MAX),
                    text(&array, layout, usize::MAX),
                    "{items} items, {layout:?}"
                );
            }
        }
        // By hand, one line: items between ", ", no line broken.
        let (_, each) = both(2);
        let line = text(&each, Layout::OneLine, usize::MAX).unwrap();
        assert_eq!(
            line,
            r#"{"bodies": [{"n": 0, "list": [1, 2]}, {"n": 1, "list": [1, 2]}]}"#
        );
        assert!(!line.contains('\n'));
        // Canonical: an item to a line.
        assert_eq!(
            text(&each, Layout::Canonical, usize::MAX).unwrap(),
            "{\n  \"bodies\": [\n    {\"n\": 0, \"list\": [1, 2]},\n    {\"n\": 1, \"list\": [1, 2]}\n  ]\n}"
        );
        // Stopped at the limit, as the array is.
        let (array, each) = both(3);
        for limit in [0, 10, 40, 60] {
            assert_eq!(
                text(&each, Layout::OneLine, limit).is_err(),
                text(&array, Layout::OneLine, limit).is_err(),
                "{limit}"
            );
        }
    }
}
