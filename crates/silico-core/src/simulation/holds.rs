//! What a study's fixtures hold (docs/design/simulation.md, sections 2.3 and 2.4): the
//! directions each node of the mesh is held along, and the ways the body is left free to move.

use std::collections::BTreeMap;

use silico_protocol::FaceDescription;
use silico_protocol::vec3::{cross, dot, norm, normalize, sub};

use super::loads::normal;
use super::skin::{Skin, once};
use super::{FixtureKind, Held, Mesh, ShownFixture};
use crate::Error;
use crate::document::OriginAxis;
use crate::pattern::unit;

/// How far a normal has to be from what's held already to hold one direction more, as the
/// sine of the angle. Two that are nearer are one, their difference a rounding.
pub(super) const HOLDING: f64 = 1e-6;

/// How far a direction may be from an axis, or from a plane it's in, and still be told as
/// there. It says how a motion reads, and never what's held.
const TOLD: f64 = 1e-6;

/// A fixture as its study says it, on faces of the body, each by its number.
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
    /// Which of `groups` each of those nodes is in.
    pub(super) group: BTreeMap<u32, usize>,
    /// What the nodes on the same faces are on, in the study's order: a face's own, an edge's
    /// two faces', a corner's. There are few beside the nodes, however many fixtures there are.
    pub(super) groups: Vec<Vec<On>>,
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
    pub fn new(
        skin: &Skin<'_>,
        body: &[FaceDescription],
        fixtures: &[Fixture],
    ) -> Result<Self, Error> {
        let _span = tracing::debug_span!("hold_nodes", fixtures = fixtures.len()).entered();
        // Each time a face is listed, by its place in the study's order.
        let mut listed: BTreeMap<u32, Vec<(usize, On)>> = BTreeMap::new();
        let mut count = 0;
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
                let on = On { fixture, along };
                listed.entry(face).or_default().push((count, on));
                count += 1;
            }
            shown.push(ShownFixture {
                kind,
                nodes: skin.nodes(faces)?,
            });
        }
        let mut faces: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for &face in listed.keys() {
            for &node in skin.parts(face)?.keys() {
                faces.entry(node).or_default().push(face);
            }
        }
        let mut known: BTreeMap<Vec<u32>, usize> = BTreeMap::new();
        let mut groups = Vec::new();
        let mut group = BTreeMap::new();
        for (node, faces) in faces {
            let its = *known.entry(faces).or_insert_with_key(|faces| {
                let mut on: Vec<_> = faces.iter().flat_map(|face| &listed[face]).collect();
                on.sort_by_key(|(count, _)| *count);
                groups.push(on.into_iter().map(|(_, on)| *on).collect::<Vec<_>>());
                groups.len() - 1
            });
            group.insert(node, its);
        }
        let by_group: Vec<_> = groups.iter().map(|on| held(on)).collect();
        let held = group
            .iter()
            .filter_map(|(&node, &its)| Some((node, by_group[its]?)));
        Ok(Self {
            held: held.collect(),
            shown,
            group,
            groups,
        })
    }

    /// Whether every node of `mesh`, which they hold, is held every way.
    pub fn every_way(&self, mesh: &Mesh) -> bool {
        let whole = self.held.values().filter(|held| **held == Held::All);
        whole.count() == mesh.nodes().len()
    }
}

/// What a node is held along by all that it's `on`.
pub(super) fn held(on: &[On]) -> Option<Held> {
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
    let part = square_part(held, normal);
    // What a short part has left of the others is small beside the normal and not beside the
    // part, so it's taken out again.
    (norm(part) > HOLDING).then(|| normalize(square_part(held, normalize(part))))
}

/// The part of `normal` that's square to every direction of `held`, which are square to each
/// other.
fn square_part(held: &[[f64; 3]], normal: [f64; 3]) -> [f64; 3] {
    held.iter().fold(normal, |part, along| {
        let by = dot(part, *along);
        sub(part, along.map(|c| by * c))
    })
}

/// A way a body is free to move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    pub kind: MotionKind,
    /// What it slides along or turns about, a unit. Its first component over
    /// 10⁻⁶ in size is positive.
    pub direction: [f64; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionKind {
    Slide,
    /// About a line through the body's centre of mass.
    Turn,
}

impl Motion {
    /// The axis its direction is, within 10⁻⁶.
    pub fn axis(&self) -> Option<OriginAxis> {
        OriginAxis::ALL
            .into_iter()
            .find(|&axis| norm(square_part(&[unit(axis)], self.direction)) <= TOLD)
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
    /// The faces that hold what's held: one, which it's all but parallel to; or two, and it's
    /// all but parallel to the line they leave free.
    pub to: Vec<RollersFace>,
    /// How far from parallel it is.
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
        // The faces that hold them, one each, and then the rest.
        let (mut holding, mut idle) = (Vec::new(), Vec::new());
        for (fixture, says) in fixtures.iter().enumerate() {
            match says {
                Fixture::Fixed(_) => return Ok(Self::default()),
                Fixture::Roller(faces) => {
                    for &face in faces {
                        let normal = normal(body, face)?;
                        let face = RollersFace { fixture, face };
                        match adds(&held, normal) {
                            Some(along) => {
                                holding.push(face);
                                held.push(along);
                            }
                            None => idle.push((face, normal)),
                        }
                    }
                }
            }
        }
        let axes = OriginAxis::ALL.map(unit).to_vec();
        let (slides, turns) = match held[..] {
            [] => (axes.clone(), axes),
            [one] => (across(one).to_vec(), vec![one]),
            [one, other] => (vec![normalize(cross(one, other))], Vec::new()),
            _ => return Ok(Self::default()),
        };
        let motion = |kind| {
            move |along| Motion {
                kind,
                direction: positive(along),
            }
        };
        let slides = slides.into_iter().map(motion(MotionKind::Slide));
        let turns = turns.into_iter().map(motion(MotionKind::Turn));
        Ok(Self {
            motions: slides.chain(turns).collect(),
            nearly: nearly(&held, holding, &idle),
        })
    }
}

/// Two directions square to `along` and to each other, that say themselves simply: the first
/// of the axes that's in their plane, or else the first that isn't `along`, less its part
/// along it; and the one square to both. ([`free`](super::free) has any two, for the balance:
/// these are to be read.)
fn across(along: [f64; 3]) -> [[f64; 3]; 2] {
    let axes = OriginAxis::ALL.map(unit);
    let flat = axes.iter().find(|axis| dot(**axis, along).abs() <= TOLD);
    let mut from = flat.into_iter().chain(&axes);
    // Two axes of three are never both along it.
    let first = from.find_map(|&axis| adds(&[along], axis));
    let first = first.unwrap_or(axes[0]);
    [first, normalize(cross(along, first))]
}

/// Which of the faces that are `idle` came nearest to holding a direction more than `held`,
/// which the faces `holding` do. None where the angle left would be shown as nothing.
fn nearly(
    held: &[[f64; 3]],
    holding: Vec<RollersFace>,
    idle: &[(RollersFace, [f64; 3])],
) -> Option<Nearly> {
    let mut nearest = None;
    let mut most = 0.0;
    for &(face, normal) in idle {
        let part = norm(square_part(held, normal));
        if part > most {
            most = part;
            nearest = Some(face);
        }
    }
    let face = nearest?;
    // An angle this small is its own sine.
    let degrees = most.to_degrees();
    (degrees > SHOWN).then_some(Nearly {
        face,
        to: holding,
        degrees,
    })
}

/// `direction`, or the same line the other way, so that the first of its components that's
/// more than a rounding is positive.
fn positive(direction: [f64; 3]) -> [f64; 3] {
    let first = direction.iter().find(|part| part.abs() > TOLD);
    match first {
        Some(first) if first.is_sign_negative() => direction.map(|part| 0.0 - part),
        _ => direction.map(|part| part + 0.0),
    }
}
