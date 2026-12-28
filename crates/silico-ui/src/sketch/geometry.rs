//! A sketch's geometry as its read solved it, in its own millimetres: each point and curve by
//! ID, which sketch mode draws, hits, and edits, and which a fit takes the box of
//! ([`super::bounds`]); and the plane vectors it's worked out in.

use std::collections::BTreeMap;
use std::f64::consts::TAU;

use silico_core::command::sketch::SketchRead;
use silico_core::document::{ElementId, ElementKind, Reference};
use silico_core::profile;

/// A curve of the read, in the sketch's millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Curve {
    Line {
        from: [f64; 2],
        to: [f64; 2],
    },
    /// A circle, or an arc counter-clockwise from `start` (radians) through `sweep`, its
    /// radius the centre's distance to its start point (as the core takes an arc's).
    Round {
        centre: [f64; 2],
        radius: f64,
        start: f64,
        sweep: f64,
    },
}

/// The read's geometry, found by ID: each point's solved place, and each curve, with its
/// kind and, for a line or an arc, its end points' IDs.
pub struct Geometry<'a> {
    points: BTreeMap<&'a ElementId, [f64; 2]>,
    curves: BTreeMap<&'a ElementId, (Curve, ElementKind)>,
    ends: BTreeMap<&'a ElementId, (&'a ElementId, &'a ElementId)>,
    /// The middle of the points' bounds: what a dimension stands away from.
    pub middle: [f64; 2],
}

impl<'a> Geometry<'a> {
    /// `read`'s geometry, a curve whose points it hasn't left out.
    pub fn of(read: &'a SketchRead) -> Self {
        let sketch = &read.members;
        let points: BTreeMap<&ElementId, [f64; 2]> = sketch
            .points
            .iter()
            .map(|p| (&p.id, [p.x.mm(), p.y.mm()]))
            .collect();
        let mut curves = BTreeMap::new();
        let mut ends = BTreeMap::new();
        for line in &sketch.lines {
            if let (Some(&from), Some(&to)) = (points.get(&line.from), points.get(&line.to)) {
                curves.insert(&line.id, (Curve::Line { from, to }, ElementKind::Line));
                ends.insert(&line.id, (&line.from, &line.to));
            }
        }
        for circle in &sketch.circles {
            if let Some(&centre) = points.get(&circle.center) {
                let round = Curve::Round {
                    centre,
                    radius: circle.radius.mm(),
                    start: 0.0,
                    sweep: TAU,
                };
                curves.insert(&circle.id, (round, ElementKind::Circle));
            }
        }
        for arc in &sketch.arcs {
            if let (Some(&centre), Some(&start), Some(&end)) = (
                points.get(&arc.center),
                points.get(&arc.start),
                points.get(&arc.end),
            ) {
                let from = angle(sub(start, centre));
                let to = angle(sub(end, centre));
                let round = Curve::Round {
                    centre,
                    radius: length(sub(start, centre)),
                    start: from,
                    sweep: (to - from).rem_euclid(TAU),
                };
                curves.insert(&arc.id, (round, ElementKind::Arc));
                ends.insert(&arc.id, (&arc.start, &arc.end));
            }
        }
        let middle = bounds(points.values().copied()).map_or([0.0, 0.0], |(lo, hi)| {
            [mid(lo[0], hi[0]), mid(lo[1], hi[1])]
        });
        Geometry {
            points,
            curves,
            ends,
            middle,
        }
    }

    /// Where `reference` is, if it's a point: one of the sketch's, or the origin.
    pub fn point(&self, reference: &Reference) -> Option<[f64; 2]> {
        match reference {
            Reference::Origin => Some([0.0, 0.0]),
            Reference::Element(id) => self.points.get(id).copied(),
            Reference::XAxis | Reference::YAxis => None,
        }
    }

    /// The curve `reference` names: one of the sketch's, or an axis, as a line from the
    /// origin along it.
    pub fn curve(&self, reference: &Reference) -> Option<Curve> {
        match reference {
            Reference::XAxis => Some(Curve::Line {
                from: [0.0, 0.0],
                to: [1.0, 0.0],
            }),
            Reference::YAxis => Some(Curve::Line {
                from: [0.0, 0.0],
                to: [0.0, 1.0],
            }),
            Reference::Element(id) => self.curve_of(id),
            Reference::Origin => None,
        }
    }

    /// The curve `id` as the core's profile takes it ([`silico_core::profile::Drawn`]), from
    /// the read's stored points, each zero +0 (`unsigned`): a line by its ends; an arc by its
    /// centre and ends; a circle by its centre and radius. None for a curve the read hasn't.
    pub fn profile_curve(&self, id: &ElementId) -> Option<profile::Drawn> {
        use profile::unsigned;
        let &(curve, kind) = self.curves.get(id)?;
        let ends = || {
            let (from, to) = self.ends.get(id)?;
            Some((
                unsigned(*self.points.get(*from)?),
                unsigned(*self.points.get(*to)?),
            ))
        };
        match (kind, curve) {
            (ElementKind::Line, Curve::Line { .. }) => {
                let (from, to) = ends()?;
                Some(profile::Drawn::Line { from, to })
            }
            (ElementKind::Arc, Curve::Round { centre, .. }) => {
                let (start, end) = ends()?;
                Some(profile::Drawn::Arc {
                    center: unsigned(centre),
                    start,
                    end,
                })
            }
            (ElementKind::Circle, Curve::Round { centre, radius, .. }) => {
                Some(profile::Drawn::Circle {
                    center: unsigned(centre),
                    radius,
                })
            }
            // Each kind is put in with its own curve ([`Geometry::of`]): a line's a line, an
            // arc's and a circle's a round; and no point or constraint is a curve.
            (ElementKind::Line, Curve::Round { .. })
            | (ElementKind::Arc | ElementKind::Circle, Curve::Line { .. })
            | (ElementKind::Point | ElementKind::Constraint, _) => None,
        }
    }

    /// The curve `id` of the sketch, if the read has it.
    pub fn curve_of(&self, id: &ElementId) -> Option<Curve> {
        self.curves.get(id).map(|(curve, _)| *curve)
    }

    /// The start and end points of the line or arc `id`: none for a circle, or a curve the read
    /// hasn't.
    pub fn ends(&self, id: &ElementId) -> Option<(&'a ElementId, &'a ElementId)> {
        self.ends.get(id).copied()
    }

    /// Each point, by ID.
    pub fn points(&self) -> impl Iterator<Item = (&'a ElementId, [f64; 2])> + '_ {
        self.points.iter().map(|(id, at)| (*id, *at))
    }

    /// Each curve, by ID, with its kind.
    pub fn curves(&self) -> impl Iterator<Item = (&'a ElementId, Curve, ElementKind)> + '_ {
        self.curves
            .iter()
            .map(|(id, (curve, kind))| (*id, *curve, *kind))
    }
}

/// The smallest box holding `points`: none for none.
pub fn bounds(points: impl Iterator<Item = [f64; 2]>) -> Option<([f64; 2], [f64; 2])> {
    points.fold(None, |found, p| {
        Some(match found {
            None => (p, p),
            Some((lo, hi)) => (
                [lo[0].min(p[0]), lo[1].min(p[1])],
                [hi[0].max(p[0]), hi[1].max(p[1])],
            ),
        })
    })
}

pub fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

pub fn add(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] + b[0], a[1] + b[1]]
}

pub fn mul(a: [f64; 2], k: f64) -> [f64; 2] {
    [a[0] * k, a[1] * k]
}

pub fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

pub fn length(a: [f64; 2]) -> f64 {
    libm::hypot(a[0], a[1])
}

/// Halfway from `a` to `b`.
pub fn mid(a: f64, b: f64) -> f64 {
    a + (b - a) / 2.0
}

pub fn angle(a: [f64; 2]) -> f64 {
    libm::atan2(a[1], a[0])
}

pub fn direction(angle: f64) -> [f64; 2] {
    [libm::cos(angle), libm::sin(angle)]
}
