//! Edits of what a document is made of (docs/design/quantities-and-materials.md, sections
//! 3.3, 5, and 6): a key of one of its materials set, the part's `material` set, and a
//! material removed, while nothing names it; and which bodies' materials an edit of the
//! features changed without naming one. Each edit is given the document the session holds and
//! gives what it did, and the state it leads to ([`Candidate`], made as every edit's is, so
//! refused with the gate's words where the gate refuses it), or none where nothing changes.

use super::Problems;
use super::edit::{Candidate, FieldValues, candidate, shown_field};
use super::session::{BodyMaterial, FieldOf};
use crate::document::json::{self, Member, Node, Plain, Value};
use crate::document::{
    self, BodyMaterials, Document, FeatureId, MATERIAL_KEYS, Material, MaterialId,
};
use crate::{Error, ErrorCode};

/// The field that names a material by its ID: the document's own, the one `set_field` sets with
/// `feature` null (the part's material), and a feature's (its body's).
pub(super) const MATERIAL: &str = "material";

/// What a material's required key is: the one an edit can't take out.
const NAME: &str = "name";

/// The refusal of a `set_field` that names no field it sets.
fn no_field(message: String, suggestion: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidInput, message)
        .with_parameter("field")
        .with_suggestion(suggestion)
}

/// What `material` holds at `key`, as the document writes it; `null` where it holds nothing.
pub(super) fn held(material: &Material, key: &str) -> Plain {
    material
        .held()
        .iter()
        .find(|held| held.key() == key)
        .map_or(Plain::Null, document::Held::written)
}

/// `material`, an ID or none, as `set_field` gives it before and after.
pub(super) fn reference(material: Option<&MaterialId>) -> Plain {
    material.map_or(Plain::Null, |id| Plain::String(id.to_string()))
}

/// `field`, a key of the material at `at` among `document`'s, set to `value`, read as the
/// document reads that key: any but its ID, and `null` for any but its name takes it out.
pub(super) fn set(
    document: &Document,
    at: usize,
    material: &Material,
    field: &str,
    mut value: Node,
) -> Result<(FieldValues, Option<Candidate>), Problems> {
    if field.split('.').next() == Some("id") {
        return Err(Problems::from(no_field(
            "a material's id can't be set".to_owned(),
            "add a material with the ID you want, and remove this one",
        )));
    }
    if !MATERIAL_KEYS.contains(&field) {
        return Err(Problems::from(
            no_field(
                format!("a material has no field {}", shown_field(field)),
                "name one of the material's fields",
            )
            .with_candidates(MATERIAL_KEYS),
        ));
    }
    let mut tree = document::tree(document::write_material(material)?.as_bytes())?;
    json::unplace(&mut tree);
    json::unplace(&mut value);
    if let Value::Object(members) = &mut tree.value {
        members.retain(|member| member.key != field);
        if value.value != Value::Null || field == NAME {
            members.push(Member {
                key: field.to_owned(),
                at: json::At::UNPLACED,
                value,
            });
        }
    }
    let set = document::read_material(tree)?;
    let values = FieldValues {
        of: FieldOf::Material(material.id.clone()),
        before: held(material, field),
        after: held(&set, field),
        path: field.to_owned(),
        materials: Vec::new(),
    };
    if set == *material {
        return Ok((values, None));
    }
    let mut edited = document.clone();
    if let Some(slot) = edited.materials.get_mut(at) {
        *slot = set;
    }
    Ok((values, Some(candidate(&edited, "value")?)))
}

/// The part's material set to the one `value` is the ID of, or to none for `null`: the one
/// field of `document`'s own that `set_field` sets.
pub(super) fn set_part(
    document: &Document,
    field: &str,
    mut value: Node,
) -> Result<(FieldValues, Option<Candidate>), Problems> {
    if field != MATERIAL {
        return Err(Problems::from(not_the_parts(document, field)));
    }
    json::unplace(&mut value);
    let material = match value.value {
        Value::Null => None,
        _ => Some(document::read_part_material(value)?),
    };
    let values = FieldValues {
        of: FieldOf::Part,
        before: reference(document.material.as_ref()),
        after: reference(material.as_ref()),
        path: field.to_owned(),
        materials: Vec::new(),
    };
    if material == document.material {
        return Ok((values, None));
    }
    let mut edited = document.clone();
    edited.material = material;
    Ok((values, Some(candidate(&edited, "value")?)))
}

/// The refusal of `field`, given with `feature` null, which sets the part's `material`
/// alone: what does set it, where it's one of `document`'s own members or a path into one, as
/// the gate names one; or that the document has no such field, which is most likely a
/// feature's with the feature left out.
fn not_the_parts(document: &Document, field: &str) -> Error {
    let mut segments = field.split('.');
    let suggestion = match (segments.next(), segments.next(), segments.next(), segments.next()) {
        // The path the gate's refusals of a material give: `materials.s355j216.density`.
        (Some("materials"), Some(id), Some(key), None)
            if MATERIAL_KEYS.contains(&key)
                && document.materials.iter().any(|held| held.id.as_str() == id) =>
        {
            format!(
                "give feature \"{id}\" and field \"{key}\": a material's key is set by the material's ID"
            )
        }
        // SEAM (QM.4): `add_material` adds one, and this names it.
        (Some("materials"), ..) => {
            "give feature the ID of the material whose key you mean, or add one with replace_text"
                .to_owned()
        }
        (Some("parameters"), ..) => {
            "use add_parameter, set_parameter, rename_parameter, or remove_parameter, or replace_text"
                .to_owned()
        }
        (Some("features"), ..) => {
            "give feature the ID of the feature whose field you mean, or add one with add_feature"
                .to_owned()
        }
        (Some("silico" | "units" | "naming"), ..) => {
            "replace_text sets it, with the document's whole text".to_owned()
        }
        _ => {
            return no_field(
                format!("the document has no field {} of its own", shown_field(field)),
                "give feature the ID of the feature or material whose field it is: null is for the part's material alone",
            )
            .with_candidates([MATERIAL]);
        }
    };
    no_field(
        format!("{} isn't set with set_field", shown_field(field)),
        suggestion,
    )
}

/// The material at `at` among `document`'s, `material`, removed: its place among them as the
/// document writes them, in ID order, from 0, and the state it leads to. Refused while the
/// part or a feature names it: an error for each, the part's first and then the features' in
/// timeline order, at the `material` that does.
pub(super) fn remove(
    document: &Document,
    at: usize,
    material: &Material,
) -> Result<(usize, Candidate), Problems> {
    let id = &material.id;
    let called = document.material_named(id);
    let mut problems = Problems::none();
    if document.material.as_ref() == Some(id) {
        problems.push(
            Error::new(
                ErrorCode::InvalidInput,
                format!("the part's material is {called}, so {id} can't be removed"),
            )
            .with_parameter(MATERIAL)
            .with_suggestion("set the part's material to another, or null for none"),
        );
    }
    let or_null = match document.material {
        Some(_) => "null for the part's",
        None => "null for none",
    };
    for feature in &document.features {
        if feature.material.as_ref() == Some(id) {
            problems.push_with(|| {
                Error::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "{}'s material is {called}, so {id} can't be removed",
                        feature.id
                    ),
                )
                .with_feature(feature.id.as_str())
                .with_parameter(MATERIAL)
                .with_suggestion(format!(
                    "give {} another material, or {or_null}",
                    feature.id
                ))
            });
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    let index = document
        .materials
        .iter()
        .filter(|held| held.id < *id)
        .count();
    let mut edited = document.clone();
    edited.materials.remove(at);
    Ok((index, candidate(&edited, "feature")?))
}

/// Each body of `after`, as the outline's `bodies` line lists them, whose material in force
/// isn't the one its last feature's solid had in `before`, the document an edit began from: a
/// body whose last feature the edit added had none to change.
pub(super) fn changed_bodies(before: &Document, after: &Document) -> Vec<BodyMaterial> {
    // A document of no materials, as most are, needn't be asked: no edit of a feature adds or
    // takes one.
    if after.materials.is_empty() {
        return Vec::new();
    }
    let (was, is) = (BodyMaterials::of(before), BodyMaterials::of(after));
    super::bodies(after)
        .into_iter()
        .filter(|body| was.start(body).is_some())
        .filter_map(|body: &FeatureId| {
            let (from, to) = (was.in_force(body), is.in_force(body));
            (from != to).then(|| BodyMaterial {
                feature: body.clone(),
                from: from.cloned(),
                to: to.cloned(),
            })
        })
        .collect()
}
