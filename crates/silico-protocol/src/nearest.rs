//! The nearest face of a body to each of a list of lines ([`crate::Op::NearestFaces`]): how
//! far the plates of a bolted joint reach about their screws, a line being a hole's axis
//! between its plate's two ends, and the faces it leaves out those that are no edge of the
//! plate for it (docs/design/bolted-joints.md, sections 4.3 and 5). A plate of a hundred
//! holes is one request, where [`crate::Op::Distance`] would be one for each hole and face.
//!
//! Which face is nearest is decided here, for the worker and the fake kernel alike.

use serde::{Deserialize, Serialize};

use crate::classify::point_beyond;
use crate::vec3::{dot, sub};
use crate::{ElementRef, LENGTH_TOLERANCE, MAX_INSTANCES, MAX_POINT_COORDINATE, Refusal};

/// The most lines one request asks of: a pattern's every hole.
pub const MAX_LINES: usize = MAX_INSTANCES;

/// A line from one point to another, and the faces it isn't measured to, each by its number
/// (from 1, in `TopExp::MapShapes` order).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AxisLine {
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub except: Vec<u32>,
}

/// The nearest face to a line: its number, how far it is, and the nearest place found on it.
/// The distance is never more than it is, since a joint is checked by it: beside a plane, a
/// cylinder, or a sphere it's OCCT's, and beside any other face up to [`NEAREST_WITHIN`] less,
/// so `at` may be that much farther from the line than `distance`. Of faces as near, it's the
/// first by number ([`nearest_of`]); two that aren't alike, and nearer to each other than that,
/// are told apart by what's settled of each, the same on every machine.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Nearest {
    pub face: u32,
    pub distance: f64,
    pub at: [f64; 3],
}

/// How much less than it is a [`Nearest::distance`] may be, in millimetres.
pub const NEAREST_WITHIN: f64 = 1e-3;

/// What [`nearest_of`] tells two distances apart by, in millimetres.
pub const NANOMETRE: f64 = 1e-6;

/// Why `lines` can't be asked of a body, if they can't: there are none or more than
/// [`MAX_LINES`]; a line's end isn't finite or is past [`MAX_POINT_COORDINATE`] of the origin
/// along an axis; its two ends are one point to OCCT ([`LENGTH_TOLERANCE`]); or a face it
/// leaves out is numbered 0, or past `faces`, how many the body has, where that's known. The
/// first line at fault, named as `lines.N`, from 0. The core's request, the worker, and the
/// fake kernel each refuse by it.
pub fn check_lines(lines: &[AxisLine], faces: Option<u32>) -> Result<(), Refusal> {
    let refused =
        |parameter: String, message: String| Err(Refusal::InvalidParameter { parameter, message });
    if lines.is_empty() || lines.len() > MAX_LINES {
        let message = format!("lines must be 1 to {MAX_LINES}, not {}", lines.len());
        return refused("lines".to_owned(), message);
    }
    for (n, line) in lines.iter().enumerate() {
        for (end, point) in [("from", line.from), ("to", line.to)] {
            let parameter = format!("lines.{n}.{end}");
            if let Some(message) = point_beyond(&parameter, point, MAX_POINT_COORDINATE) {
                return refused(parameter, message);
            }
        }
        let along = sub(line.to, line.from);
        if dot(along, along).sqrt() <= LENGTH_TOLERANCE {
            let message =
                format!("lines.{n}.to must be more than {LENGTH_TOLERANCE} mm from lines.{n}.from");
            return refused(format!("lines.{n}.to"), message);
        }
        let parameter = || format!("lines.{n}.except");
        if line.except.contains(&0) {
            let message = format!(
                "elements are numbered from 1, so {} can't hold 0",
                parameter()
            );
            return refused(parameter(), message);
        }
        if let Some(count) = faces
            && let Some(&missing) = line.except.iter().find(|&&face| face > count)
        {
            return Err(Refusal::ElementMissing {
                parameter: parameter(),
                element: ElementRef::face(missing),
                count,
            });
        }
    }
    Ok(())
}

/// Which of `faces`, each by its number and how far it is, is the nearest: the least far in
/// whole nanometres, and of those as near the first by number, so that a hole midway between
/// two sides names the same one whatever the last bits of its two distances. None for none.
pub fn nearest_of(faces: impl IntoIterator<Item = (u32, f64)>) -> Option<(u32, f64)> {
    let nanometres = |far: f64| (far / NANOMETRE).round();
    faces.into_iter().min_by(|(a, near), (b, far)| {
        nanometres(*near)
            .total_cmp(&nanometres(*far))
            .then_with(|| a.cmp(b))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(from: [f64; 3], to: [f64; 3], except: Vec<u32>) -> AxisLine {
        AxisLine { from, to, except }
    }

    fn unit() -> AxisLine {
        line([0.0; 3], [0.0, 0.0, 1.0], vec![1, 6])
    }

    /// The parameter `lines` are refused for, on a body of six faces.
    fn at_fault(lines: &[AxisLine]) -> Option<String> {
        match check_lines(lines, Some(6)) {
            Ok(()) => None,
            Err(refusal) => Some(refusal.parameter().unwrap().to_owned()),
        }
    }

    #[test]
    fn lines_are_one_to_a_thousand() {
        assert_eq!(at_fault(&[]).as_deref(), Some("lines"));
        assert_eq!(at_fault(&vec![unit(); 1000]), None);
        assert_eq!(at_fault(&vec![unit(); 1001]).as_deref(), Some("lines"));
        let told = Refusal::InvalidParameter {
            parameter: "lines".to_owned(),
            message: "lines must be 1 to 1000, not 1001".to_owned(),
        };
        assert_eq!(check_lines(&vec![unit(); 1001], None), Err(told));
    }

    #[test]
    fn a_lines_ends_are_finite_within_reach_and_apart() {
        let on = |from, to| at_fault(&[unit(), line(from, to, vec![])]);
        let far = 1e12;
        assert_eq!(on([far, -far, far], [0.0; 3]), None);
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1.000_001e12] {
            assert_eq!(
                on([0.0, bad, 0.0], [1.0; 3]).as_deref(),
                Some("lines.1.from")
            );
            assert_eq!(on([1.0; 3], [0.0, 0.0, bad]).as_deref(), Some("lines.1.to"));
        }
        // OCCT makes no edge of two points within 1e-7 mm; a plate a nanometre thick is ten
        // times that.
        assert_eq!(on([5.0; 3], [5.0; 3]).as_deref(), Some("lines.1.to"));
        assert_eq!(
            on([0.0; 3], [0.0, 0.0, 1e-7]).as_deref(),
            Some("lines.1.to")
        );
        assert_eq!(on([0.0; 3], [0.0, 0.0, 1e-6]), None);
    }

    #[test]
    fn a_face_left_out_is_one_the_body_has() {
        let without = |except: Vec<u32>| vec![line([0.0; 3], [1.0; 3], except)];
        assert_eq!(at_fault(&without(vec![])), None);
        assert_eq!(at_fault(&without(vec![6, 1, 6])), None);
        assert_eq!(
            at_fault(&without(vec![3, 0])).as_deref(),
            Some("lines.0.except")
        );
        let missing = check_lines(&without(vec![2, 7, 9]), Some(6));
        let expected = Refusal::ElementMissing {
            parameter: "lines.0.except".to_owned(),
            element: ElementRef::face(7),
            count: 6,
        };
        assert_eq!(missing, Err(expected));
        // The core doesn't know how many there are, so the worker says.
        assert_eq!(check_lines(&without(vec![7]), None), Ok(()));
    }

    #[test]
    fn the_nearest_is_the_first_to_the_nanometre() {
        assert_eq!(nearest_of([]), None);
        assert_eq!(
            nearest_of([(4, 30.0), (2, 20.0), (3, 25.0)]),
            Some((2, 20.0))
        );
        // As far to the nanometre: the first by number, whichever has the lesser bits.
        let less = 20.0f64.next_down();
        assert_eq!(nearest_of([(5, less), (3, 20.0)]), Some((3, 20.0)));
        assert_eq!(nearest_of([(3, 20.0), (5, less)]), Some((3, 20.0)));
        // A nanometre nearer is nearer.
        assert_eq!(
            nearest_of([(3, 20.0), (5, 19.999_999)]),
            Some((5, 19.999_999))
        );
    }
}
