//! Whether what a case found is what it is by hand (docs/design/simulation.md, section 16).

use crate::file::{Case, Expected, Kind};
use crate::found::Read;

/// How far the worst of `found` is from `by_hand`, as a share of `of`: of its parts, the one
/// that misses by the most.
fn worst<'a>(found: &'a [Read], by_hand: &[f64], of: f64) -> (f64, &'a Read) {
    let mut worst: Option<(f64, &Read)> = None;
    for read in found {
        assert_eq!(read.1.len(), by_hand.len(), "{read:?}");
        for (found, by_hand) in read.1.iter().zip(by_hand) {
            let missed = (found - by_hand).abs() / of;
            // One that's no number is the worst there is.
            if worst.is_none_or(|(most, _)| missed > most || missed.is_nan()) {
                worst = Some((missed, read));
            }
        }
    }
    worst.expect("a value is read somewhere")
}

/// Whether `missed` is a number, and at most `most`.
pub fn within(missed: f64, most: f64) -> bool {
    missed <= most
}

/// The size a bound is a share of: the value's own largest part, or the one the file states.
fn size(row: &Expected) -> f64 {
    match &row.of {
        Some((of, _)) => *of,
        None => row
            .value
            .parts()
            .iter()
            .fold(0.0, |most, part| part.abs().max(most)),
    }
}

/// What's wrong with `row`, if anything is, given what each of its meshes found: the one at the
/// case's size, and, for a case that has a smooth value, one at half of it. And a line of how
/// far off the worst of what was found is.
pub fn judged(case: &Case, row: &Expected, meshes: &[Vec<Read>]) -> (String, Option<String>) {
    let by_hand = row.value.parts();
    let of = size(row);
    let missed: Vec<_> = meshes
        .iter()
        .map(|found| worst(found, by_hand, of))
        .collect();
    let kind = row.kind.unwrap_or(case.kind);
    let (last, read) = missed[missed.len() - 1];
    let wrong = match (kind, &missed[..]) {
        (Kind::Smooth, &[(coarser, _), (finer, _)]) => {
            let floor = row.floor.expect("a smooth value has a floor");
            if !within(finer, row.bound) {
                Some("it's past its bound".to_string())
            } else if !within(finer, coarser / 2.0) && !within(coarser, 10.0 * floor) {
                Some(format!(
                    "halving the size took {coarser:.2e} to {finer:.2e} alone"
                ))
            } else {
                None
            }
        }
        (Kind::Smooth, _) => panic!("a smooth value takes two meshes"),
        _ => {
            let past = missed.iter().any(|(missed, _)| !within(*missed, row.bound));
            past.then(|| "it's past its bound".to_string())
        }
    };
    let sizes: Vec<_> = missed
        .iter()
        .map(|(missed, _)| format!("{missed:.2e}"))
        .collect();
    let line = format!(
        "  {:?} at {:?}: {:?}, off by {}, of {:.1e} allowed",
        row.what,
        row.at,
        read.1,
        sizes.join(" then "),
        row.bound
    );
    let wrong = wrong.map(|why| {
        let (case, row_of) = (&case.name, &case.row);
        let Expected { what, unit, formula, source, .. } = row;
        let (at, found) = read;
        format!(
            "{case} ({row_of}): {what:?} at {at} is {found:?} {unit}, and by hand {by_hand:?}, {formula} ({source}): {last:.3e} of {of} off. {why}"
        )
    });
    (line, wrong)
}
