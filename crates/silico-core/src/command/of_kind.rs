//! A feature of one kind, by the ID a request names it by: the one lookup the reads of a
//! feature of a kind share (`sketch`, `pattern`, `plane`, `draft`), and the sketch edits, so
//! each refuses alike. A feature the document doesn't have, or one of another kind, is
//! `invalid_input` naming the request's field, the document's first [`CANDIDATES`] features
//! of the kind, in timeline order, the candidates (as a chain's edit offers its bases); a
//! suppressed one, which its rebuild never made, is refused by a read naming the field and
//! the feature, and taken by an edit, which changes the document, not the model.

use super::Problems;
use crate::document::{Document, Feature, FeatureId};
use crate::recompute::Model;
use crate::references::CANDIDATES;
use crate::{Error, ErrorCode};

/// A kind of feature a request takes, and its words.
pub(super) struct Kind {
    /// The request's field naming the feature (`sketch`), which also names the kind in a
    /// suppressed one's suggestion (`name a sketch that isn't suppressed`).
    pub(super) field: &'static str,
    /// The kind, after "is a pad, not ": `a sketch`.
    pub(super) noun: &'static str,
    /// What to do when the document has none of the kind.
    pub(super) none: &'static str,
    /// What to do when it has some.
    pub(super) some: &'static str,
}

/// The feature `id` of `document`, its place in the timeline, and what `pick` takes of it as
/// one of `kind` (none for a feature of another), suppressed or not; or why there's none (the
/// module's refusals, but a suppressed one's).
pub(super) fn feature_in<'d, T>(
    document: &'d Document,
    id: &FeatureId,
    kind: &Kind,
    pick: impl Fn(&'d Feature) -> Option<T>,
) -> Result<(usize, &'d Feature, T), Problems> {
    let refused = |message: String| {
        let candidates: Vec<String> = document
            .features
            .iter()
            .filter(|f| pick(f).is_some())
            .take(CANDIDATES)
            .map(|f| f.id.as_str().to_owned())
            .collect();
        let suggestion = if candidates.is_empty() {
            kind.none
        } else {
            kind.some
        };
        Problems::from(
            Error::new(ErrorCode::InvalidInput, message)
                .with_parameter(kind.field)
                .with_suggestion(suggestion)
                .with_candidates(candidates),
        )
    };
    let Some((index, feature)) = document
        .features
        .iter()
        .enumerate()
        .find(|(_, f)| &f.id == id)
    else {
        return Err(refused(format!("the document has no feature {id}")));
    };
    let Some(picked) = pick(feature) else {
        return Err(refused(format!(
            "{id} is {}, not {}",
            crate::error::article(feature.operation.type_name()),
            kind.noun
        )));
    };
    Ok((index, feature, picked))
}

/// The feature `id` of `model`'s document, as `pick` takes one of `kind` (none for a
/// feature of another), or why there's none (the module's refusals): a suppressed one is
/// refused, saying it `suppressed` (after "is suppressed, so it ": `isn't solved`).
pub(super) fn feature_of<'m, T>(
    model: &'m Model,
    id: &FeatureId,
    kind: &Kind,
    suppressed: &str,
    pick: impl Fn(&'m Feature) -> Option<T>,
) -> Result<T, Problems> {
    let (_, feature, picked) = feature_in(model.document(), id, kind, pick)?;
    if feature.suppressed {
        return Err(Problems::from(suppressed_read(id, kind, suppressed)));
    }
    Ok(picked)
}

/// The refusal of a read of the suppressed feature `id` of `kind`, which it `suppressed`
/// (the words of [`suppressed_sketch`](crate::sketch::suppressed_sketch), a drag's, for a
/// sketch).
fn suppressed_read(id: &FeatureId, kind: &Kind, suppressed: &str) -> Error {
    Error::new(
        ErrorCode::InvalidInput,
        format!("{id} is suppressed, so it {suppressed}"),
    )
    .with_feature(id.as_str())
    .with_parameter(kind.field)
    .with_suggestion(format!(
        "unsuppress {id} first (suppress_feature with suppressed false), or name a {} that isn't suppressed",
        kind.field
    ))
}
