//! What the gate says of a document's materials (docs/design/quantities-and-materials.md,
//! section 5; QM.1): how many there are, each one's ID its own, each number in its range,
//! and each text as long as it may be; and of each `material`, the part's and a body's: that
//! a material has its ID, and that a body starts where it's set.

use std::collections::BTreeMap;

use super::json::shown;
use super::material::{Held, MAX_MATERIALS, Material, MaterialId, MaterialKeys};
use super::quantity::write_decimal;
use super::validate::Problems;
use crate::references::CANDIDATES;
use crate::{Error, ErrorCode};

/// The document's materials by ID, each ID's first (the only one, in a document the gate
/// takes), for whatever names one.
pub(super) struct Known<'a> {
    by_id: BTreeMap<&'a str, (usize, &'a Material)>,
}

impl Known<'_> {
    /// The first material whose ID is `id`, as a refusal of another holder of it names it:
    /// by its place and its name, `materials.0 ("S355J2")`; none if no material has it.
    pub(super) fn holder(&self, id: &str) -> Option<String> {
        self.by_id
            .get(id)
            .map(|(index, material)| described(*index, material))
    }

    /// Whether a material has the ID `id`.
    pub(super) fn holds(&self, id: &MaterialId) -> bool {
        self.by_id.contains_key(id.as_str())
    }

    /// The material `id` as a message names it ([`Material::named`]), or its ID alone where no
    /// material has it: found by the index, as the gate asks it of every misplaced `material`.
    pub(super) fn named(&self, id: &MaterialId) -> String {
        self.by_id
            .get(id.as_str())
            .map_or_else(|| id.to_string(), |(_, material)| material.named())
    }

    /// The refusal of `material`, `id`, where no material [`holds`](Self::holds) it:
    /// `reference_broken`, its candidates the first of their IDs, in ID order, which the
    /// suggestion names.
    pub(super) fn broken(&self, id: &MaterialId) -> Error {
        let first: Vec<String> = self
            .by_id
            .values()
            .take(CANDIDATES)
            .map(|(_, material)| material.named())
            .collect();
        let suggestion = match (first.as_slice(), self.by_id.len()) {
            // SEAM (QM.4): `add_material` adds one, and this names it.
            ([], _) => {
                "the document has no materials: add one to its materials (replace_text), or take material out"
                    .to_owned()
            },
            ([only], _) => format!("the document has one material, {only}"),
            (_, count) if count > first.len() => format!(
                "the document's first {} materials of {count}, by ID, are {}",
                first.len(),
                crate::error::listed(&first)
            ),
            _ => format!(
                "the document's materials are {}",
                crate::error::listed(&first)
            ),
        };
        Error::new(
            ErrorCode::ReferenceBroken,
            format!("material {id} isn't the ID of any material"),
        )
        .with_parameter("material")
        .with_candidates(self.by_id.keys().take(CANDIDATES).copied())
        .with_suggestion(suggestion)
    }
}

/// A material as a refusal names it beside another holder of its ID: its place, and its name
/// as messages show text.
fn described(index: usize, material: &Material) -> String {
    format!("materials.{index} ({})", shown(&material.name))
}

/// Each problem with `materials`, added to `problems` in list order (a material's ID's, then
/// its name's and the rest's, in the order the document writes them), after the document's
/// count of them; then `part`'s, the document's own `material`, that names none of them. And
/// the materials by ID.
pub(super) fn check<'a>(
    materials: &'a [Material],
    part: Option<&MaterialId>,
    problems: &mut Problems,
) -> Known<'a> {
    let _span = tracing::debug_span!("materials_validate", materials = materials.len()).entered();
    let mut by_id = BTreeMap::new();
    for (index, material) in materials.iter().enumerate() {
        by_id
            .entry(material.id.as_str())
            .or_insert((index, material));
    }
    let known = Known { by_id };
    let count = materials.len();
    if count > MAX_MATERIALS {
        // The rest go unchecked, as past the most parameters: what names one of them is still
        // looked up.
        problems.add(|| {
            refusal(
                "materials",
                format!(
                    "the document has {count} materials, more than the {MAX_MATERIALS} it may have"
                ),
                format!("remove materials until there are at most {MAX_MATERIALS}"),
            )
        });
    } else {
        let mut keys = MaterialKeys::default();
        for (index, material) in materials.iter().enumerate() {
            let key = keys.key(index, &material.id);
            if let Some((first, holder)) = known.by_id.get(material.id.as_str())
                && *first != index
            {
                problems.add(|| {
                    refusal(
                        &format!("materials.{key}.id"),
                        format!(
                            "id {} is already the ID of {}",
                            material.id,
                            described(*first, holder)
                        ),
                        "give this material an ID of its own",
                    )
                });
            }
            for held in material.held() {
                let path = || format!("materials.{key}.{}", held.key());
                match held {
                    Held::Number(rule, units) => {
                        if !(rule.least..=rule.greatest).contains(&units) {
                            problems.add(|| {
                                let path = path();
                                let got = write_decimal(i128::from(units), rule.decimals);
                                let (message, suggestion) = rule.out_of_range(&path, &got);
                                refusal(&path, message, suggestion)
                            });
                        }
                    }
                    Held::Text(rule, "") => problems.add(|| {
                        let path = path();
                        refusal(&path, format!("{path} is empty"), rule.empty)
                    }),
                    Held::Text(rule, text) => {
                        if text.len() > rule.most {
                            problems.add(|| {
                                let path = path();
                                refusal(
                                    &path,
                                    format!(
                                        "{path} is {} bytes, more than the {} a material's {} may be",
                                        text.len(),
                                        rule.most,
                                        rule.key
                                    ),
                                    format!("shorten it to at most {} bytes", rule.most),
                                )
                            });
                        }
                    }
                }
            }
        }
    }
    if let Some(part) = part
        && !known.holds(part)
    {
        problems.add(|| known.broken(part));
    }
    known
}

/// A refusal of the document's own, at `path`.
fn refusal(path: &str, message: String, suggestion: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidInput, message)
        .with_parameter(path)
        .with_suggestion(suggestion)
}
