//! What a study's fixtures hold (docs/design/simulation.md, sections 2.3 and 2.4): the
//! directions each node of the mesh is held along, and the ways the body is left free to move.

use std::collections::BTreeMap;

use silico_protocol::describe::FaceDescription;
use silico_protocol::vec3::{cross, dot, norm, normalize, sub};

use super::loads::normal;
use super::skin::{Skin, once};
use super::{FixtureKind, Held, ShownFixture};
use crate::Error;
use crate::document::OriginAxis;

/// How far a normal has to be from what's held already to hold one direction more, as the
/// sine of the angle. Two that are nearer are one, their difference a rounding.
pub(super) const HOLDING: f64 = 1e-6;

/// A fixture as its study says it, on faces of the body, counted from 0 as the body's
/// description lists them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fixture {
    /// Holds its faces every way.
    Fixed(Vec<u32>),
    /// Holds each of its faces along that face's own normal. Each has to be flat.
    Roller(Vec<u32>),
}

/// What a study's fixtures hold of its mesh.
#[derive(Debug, Clone, PartialEq)]
pub struct Holds {
    /// The directions each held node is held along.
    pub held: BTreeMap<u32, Held>,
    /// The fixtures as the deck shows them.
    pub shown: Vec<ShownFixture>,
    /// What each of those nodes is on, in the study's order.
    pub(super) on: BTreeMap<u32, Vec<On>>,
}

/// One face of a fixture's that a node is on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct On {
    /// Counted from 0.
    pub fixture: usize,
    /// The face's normal, for a roller. A fixed face holds every way.
    pub along: Option<[f64; 3]>,
}

impl Holds {
    /// What `fixtures` hold of a mesh whose skin is `skin`, of a body whose faces are `body`.
    pub fn new(skin: &Skin, body: &[FaceDescription], fixtures: &[Fixture]) -> Result<Self, Error> {
        let _span = tracing::debug_span!("hold_nodes", fixtures = fixtures.len()).entered();
        let mut on: BTreeMap<u32, Vec<On>> = BTreeMap::new();
        let mut shown = Vec::with_capacity(fixtures.len());
        for (fixture, says) in fixtures.iter().enumerate() {
            let (kind, faces) = match says {
                Fixture::Fixed(faces) => (FixtureKind::Fixed, faces),
                Fixture::Roller(faces) => (FixtureKind::Roller, faces),
            };
            for face in once(faces) {
                let along = match kind {
                    FixtureKind::Fixed => None,
                    FixtureKind::Roller => Some(normal(body, face)?),
                };
                for &node in skin.parts(face)?.keys() {
                    on.entry(node).or_default().push(On { fixture, along });
                }
            }
            shown.push(ShownFixture {
                kind,
                nodes: skin.nodes(faces)?,
            });
        }
        let held = on.iter().filter_map(|(&node, on)| Some((node, held(on)?)));
        Ok(Self {
            held: held.collect(),
            shown,
            on,
        })
    }
}

/// What a node is held along by all that it's `on`.
fn held(on: &[On]) -> Option<Held> {
    let mut held: Vec<[f64; 3]> = Vec::new();
    for on in on {
        match on.along {
            // Whatever else holds it.
            None => return Some(Held::All),
            Some(normal) => held.extend(adds(&held, normal)),
        }
    }
    match held[..] {
        [] => None,
        [one] => Some(Held::One(one)),
        [one, other] => Some(Held::Two([one, other])),
        _ => Some(Held::All),
    }
}

/// The direction that `normal` holds beside the ones `held` already, if it adds one.
pub(super) fn adds(held: &[[f64; 3]], normal: [f64; 3]) -> Option<[f64; 3]> {
    let part = square(held, normal);
    // What a short part has left of the others is small beside the normal and not beside the
    // part, so it's taken out again.
    (norm(part) > HOLDING).then(|| normalize(square(held, normalize(part))))
}

/// The part of `normal` that's square to every direction of `held`, which are square to each
/// other.
fn square(held: &[[f64; 3]], normal: [f64; 3]) -> [f64; 3] {
    held.iter().fold(normal, |part, along| {
        let by = dot(part, *along);
        sub(part, along.map(|c| by * c))
    })
}

/// A way a body is free to move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    pub kind: MotionKind,
    /// What it slides along or turns about, a unit. Its first component that isn't 0 by
    /// [`HOLDING`] is positive.
    pub direction: [f64; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionKind {
    Slide,
    /// About a line through the body's centre of mass.
    Turn,
}

impl Motion {
    /// The axis its direction is, within [`HOLDING`].
    pub fn axis(&self) -> Option<OriginAxis> {
        AXES.into_iter()
            .find(|&(_, axis)| norm(square(&[axis], self.direction)) <= HOLDING)
            .map(|(name, _)| name)
    }
}

/// The ways a body is left free, slides before turns; and why, where a roller's face all but
/// holds one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Freedom {
    pub motions: Vec<Motion>,
    pub nearly: Option<Nearly>,
}

/// A roller's face that's too close to what's held already to hold a direction more.
#[derive(Debug, Clone, PartialEq)]
pub struct Nearly {
    pub face: RollersFace,
    /// The face whose normal its own is so close to; or the two, where it's close to neither
    /// and yet to the plane both are in.
    pub to: Vec<RollersFace>,
    /// The angle between them.
    pub degrees: f64,
}

/// A face as one roller lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RollersFace {
    /// The roller, counted from 0 among the study's fixtures.
    pub fixture: usize,
    pub face: u32,
}

/// The most an angle can be and still read as none, in degrees to six decimals.
const SHOWN: f64 = 0.5e-6;

impl Freedom {
    /// What `fixtures` leave free of a body whose faces are `body`. It takes no mesh. A flat
    /// face that's held along its normal can't turn out of its plane, because it has an area,
    /// so the directions held settle the turns too.
    pub fn new(body: &[FaceDescription], fixtures: &[Fixture]) -> Result<Self, Error> {
        let mut held: Vec<[f64; 3]> = Vec::new();
        // The faces that hold them, and then the rest.
        let (mut holding, mut idle) = (Vec::new(), Vec::new());
        for (fixture, says) in fixtures.iter().enumerate() {
            match says {
                Fixture::Fixed(_) => return Ok(Self::default()),
                Fixture::Roller(faces) => {
                    for &face in faces {
                        let normal = normal(body, face)?;
                        let added = adds(&held, normal);
                        let list = if added.is_some() {
                            &mut holding
                        } else {
                            &mut idle
                        };
                        list.push((RollersFace { fixture, face }, normal));
                        held.extend(added);
                    }
                }
            }
        }
        let motions = |kind, along: &[[f64; 3]]| {
            let motion = |&direction: &[f64; 3]| Motion {
                kind,
                direction: positive(direction),
            };
            along.iter().map(motion).collect::<Vec<_>>()
        };
        let motions = match held[..] {
            [] => {
                let axes = AXES.map(|(_, axis)| axis);
                [
                    motions(MotionKind::Slide, &axes),
                    motions(MotionKind::Turn, &axes),
                ]
                .concat()
            }
            [one] => {
                let mut motions = motions(MotionKind::Slide, &across(one));
                motions.push(Motion {
                    kind: MotionKind::Turn,
                    direction: positive(one),
                });
                motions
            }
            [one, other] => motions(MotionKind::Slide, &[normalize(cross(one, other))]),
            _ => return Ok(Self::default()),
        };
        Ok(Self {
            motions,
            nearly: nearly(&held, &holding, &idle),
        })
    }
}

/// Two directions square to `along` and to each other, that say themselves simply: the first
/// of the axes that's in their plane, or else the first that isn't `along`, less its part
/// along it; and the one square to both.
fn across(along: [f64; 3]) -> [[f64; 3]; 2] {
    let axes = AXES.map(|(_, axis)| axis);
    let flat = axes.iter().find(|axis| dot(**axis, along).abs() <= HOLDING);
    let mut from = flat.into_iter().chain(&axes);
    // Two axes of three are never both along it.
    let first = from.find_map(|&axis| adds(&[along], axis));
    let first = first.unwrap_or(axes[0]);
    [first, normalize(cross(along, first))]
}

/// Which of the faces that are `idle` came nearest to holding a direction more than `held`,
/// which the faces `holding` do. None where what they leave to hold would be shown as nothing.
fn nearly(
    held: &[[f64; 3]],
    holding: &[(RollersFace, [f64; 3])],
    idle: &[(RollersFace, [f64; 3])],
) -> Option<Nearly> {
    let mut nearest = None;
    let mut most = 0.0;
    for &(face, normal) in idle {
        let part = norm(square(held, normal));
        if part > most {
            most = part;
            nearest = Some((face, normal));
        }
    }
    let (face, normal) = nearest?;
    let apart = |other: [f64; 3]| norm(cross(normal, other));
    let beside = holding.iter().find(|(_, other)| apart(*other) <= HOLDING);
    let (to, sine) = match beside {
        Some(&(other, along)) => (vec![other], apart(along)),
        None => (holding.iter().map(|(other, _)| *other).collect(), most),
    };
    // An angle this small is its own sine.
    let degrees = sine.to_degrees();
    (degrees > SHOWN).then_some(Nearly { face, to, degrees })
}

const AXES: [(OriginAxis, [f64; 3]); 3] = [
    (OriginAxis::X, [1.0, 0.0, 0.0]),
    (OriginAxis::Y, [0.0, 1.0, 0.0]),
    (OriginAxis::Z, [0.0, 0.0, 1.0]),
];

/// `direction`, or the same line the other way, so that the first of its components that's
/// more than a rounding is positive.
fn positive(direction: [f64; 3]) -> [f64; 3] {
    let first = direction.iter().find(|part| part.abs() > HOLDING);
    match first {
        Some(first) if *first < 0.0 => direction.map(|part| 0.0 - part),
        _ => direction.map(|part| part + 0.0),
    }
}
