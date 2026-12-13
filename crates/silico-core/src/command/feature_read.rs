//! What the reads of one feature (`pattern`, M6.5; `draft`, M6.16) share beyond the feature
//! they read ([`of_kind`](super::of_kind)): the problems they gather, and their points,
//! rounded to the nanometre.

use super::Problems;
use super::elements::built;
use crate::document::{FeatureId, Length, PROBLEMS_LISTED};
use crate::recompute::Model;
use crate::worker::SILICO_BUG;
use crate::{Error, ErrorCode};

/// A point in global coordinates, each coordinate rounded to the nanometre.
pub type Point = [Length; 3];

/// The problems a read gathers: the feature's own, as `check` gives them, then any the read
/// meets that they don't hold already; the first [`PROBLEMS_LISTED`] listed, every one
/// counted.
pub(super) struct Gathered {
    pub(super) errors: Vec<Error>,
    pub(super) total: u64,
}

impl Gathered {
    /// Feature `id`'s own problems, as a read of its solid gives them: none when it built.
    pub(super) fn of(model: &Model, id: &FeatureId) -> Gathered {
        match built(model, id, false) {
            Ok(_) => Gathered {
                errors: Vec::new(),
                total: 0,
            },
            Err(refused) => Gathered {
                errors: refused.errors().to_vec(),
                total: refused.total(),
            },
        }
    }

    pub(super) fn add(&mut self, error: Error) {
        if self.errors.contains(&error) {
            return;
        }
        if self.errors.len() < PROBLEMS_LISTED {
            self.errors.push(error);
        }
        self.total += 1;
    }
}

/// `point`, each coordinate rounded to the nanometre, once, by `read` (its name, for a bug's
/// words).
pub(super) fn rounded(point: [f64; 3], read: &str) -> Result<Point, Problems> {
    Ok([
        length(point[0], read)?,
        length(point[1], read)?,
        length(point[2], read)?,
    ])
}

/// `mm` rounded to the nanometre, by `read`; a bug where it isn't a length.
pub(super) fn length(mm: f64, read: &str) -> Result<Length, Problems> {
    Length::rounded(mm).ok_or_else(|| {
        Error::new(
            ErrorCode::Internal,
            format!("a {read}'s read worked out a length of {mm} mm, which isn't one"),
        )
        .with_suggestion(SILICO_BUG)
        .into()
    })
}

/// A bug's refusal, naming `feature`.
pub(super) fn bug(feature: &FeatureId, what: &str) -> Error {
    Error::new(ErrorCode::Internal, format!("{feature}: {what}"))
        .with_feature(feature.as_str())
        .with_suggestion(SILICO_BUG)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_problems_a_read_gathers_are_each_listed_once_the_first_hundred_and_all_counted() {
        let error = |n: usize| Error::new(ErrorCode::InvalidInput, format!("problem {n}"));
        let mut gathered = Gathered {
            errors: vec![error(0)],
            total: 1,
        };
        // One already listed isn't listed again, nor counted.
        gathered.add(error(0));
        assert_eq!((gathered.errors.len(), gathered.total), (1, 1));
        for n in 1..=PROBLEMS_LISTED {
            gathered.add(error(n));
        }
        assert_eq!(gathered.errors.len(), PROBLEMS_LISTED);
        assert_eq!(gathered.total, PROBLEMS_LISTED as u64 + 1);
        assert_eq!(gathered.errors.last(), Some(&error(PROBLEMS_LISTED - 1)));
    }

    #[test]
    fn a_length_that_isnt_one_is_a_bug_naming_its_read_never_a_panic() {
        for value in [f64::NAN, f64::INFINITY, 1e30] {
            let problems = length(value, "draft").unwrap_err();
            let error = &problems.errors()[0];
            assert_eq!(error.code(), ErrorCode::Internal, "{value}");
            assert_eq!(
                error.message(),
                format!("a draft's read worked out a length of {value} mm, which isn't one")
            );
        }
        assert_eq!(length(-0.0, "pattern").unwrap(), Length::from_nm(0));
        assert_eq!(
            rounded([1.0, -2.5, 0.0], "pattern").unwrap(),
            [
                Length::from_nm(1_000_000),
                Length::from_nm(-2_500_000),
                Length::from_nm(0)
            ]
        );
    }
}
