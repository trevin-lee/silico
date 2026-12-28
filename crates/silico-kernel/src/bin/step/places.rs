//! Where each solid of a STEP file stands by the file's own account (docs/ports/step-import.md,
//! *The worker*): every way down to it from a part nothing uses, each placement on the way a turn
//! and a move worked out here, from its two frames or its operator, as ISO 10303-42 and -43 have
//! them. A placement that's neither, or that scales or mirrors, refuses the file before OCCT is
//! let near it, if a solid stands by it. What OCCT then placed is held to the rest: a solid
//! anywhere else refuses the file, and a place no solid came to is counted ([`Stands::left`]).

use std::collections::{BTreeMap, BTreeSet};
use std::iter::zip;

use silico_protocol::vec3::{cross, dot, norm, normalize};
use silico_protocol::{StepFault, StepPlace};

use super::rules::{Assembly, Placement, Reached};
use super::uses::{Fate, Uses};
use crate::ffi::{
    StepDirection, StepFate, StepFrame, StepOperator, StepPlacement, StepUse, StepWay,
};

/// How far a placement's scale may be from 1: a rounding of it.
const ROUNDING: f64 = 1e-14;

/// Two directions say a frame only if the sine of the angle between them is more than this. OCCT
/// takes two within 1e-12 for one, and rounding turns a frame by some 1e-16 over the sine, so
/// that nearer than this it would be past [`TURN`].
const APART: f64 = 1e-6;

/// The least a direction's ratio may be, either way, for OCCT to take none of it
/// (`Precision::IsInfinite`).
const NO_RATIO: f64 = 1e100;

/// How far apart two places may be and be one: each entry of their turns by `TURN`; and their
/// moves by `MOVE`, in mm, and by `TURN` of the lengths that went into them besides, but never
/// by more than `FARTHEST`, however far their frames are.
const TURN: f64 = 1e-9;
const MOVE: f64 = 1e-6;
const FARTHEST: f64 = 1e-3;

/// How near OCCT takes a frame for the world's own: its origin nearer than this, in mm, and each
/// of its axes no further than this, in radians (`Precision::Confusion`, `Precision::Angular`).
const WORLDS: f64 = 1e-7;
const WORLDS_AXES: f64 = 1e-12;

/// What the file says of where its solids stand, each entity by its index in the model.
pub(super) struct Facts {
    /// What OCCT comes to from the parts nothing uses.
    pub(super) reached: Reached,
    /// Each representation's unit of length, in mm.
    pub(super) units: BTreeMap<u32, f64>,
    /// What each placement reached goes by.
    pub(super) placements: BTreeMap<Placement, StepPlacement>,
    /// The frames among the items of each of [`Assembly::shapes_of`] the parts nothing uses.
    pub(super) frames: BTreeMap<u32, Vec<StepFrame>>,
    /// The uses of a shape that none of the assembly's links gives, and what became of each.
    pub(super) uses: Vec<StepUse>,
    /// Of what those are of or between, that which refers to a solid, however far
    /// ([`super::uses::Stated::over`]).
    pub(super) over: BTreeSet<u32>,
}

impl Facts {
    fn unit(&self, representation: u32) -> Result<f64, StepFault> {
        let unit = self.units.get(&representation).copied();
        unit.ok_or(StepFault::NoLengthUnit {
            entity: representation,
        })
    }
}

/// A turn and a move, and the lengths that went into the move, in mm.
#[derive(Debug, Clone, Copy)]
struct Place {
    at: StepPlace,
    lengths: f64,
}

impl Place {
    const HERE: Place = Place {
        at: StepPlace::HERE,
        lengths: 0.0,
    };

    /// To the frame of these axes at `origin`.
    fn new([x, y, z]: [[f64; 3]; 3], origin: [f64; 3]) -> Self {
        Self {
            at: StepPlace([0, 1, 2].map(|row| [x[row], y[row], z[row], origin[row]])),
            lengths: norm(origin),
        }
    }

    /// What's at `inner`, moved with what holds it.
    fn then(&self, inner: &Place) -> Place {
        let [a, b] = [&self.at.0, &inner.at.0];
        let at = a.map(|row| {
            [0, 1, 2, 3].map(|k| {
                let turned = dot([row[0], row[1], row[2]], [b[0][k], b[1][k], b[2][k]]);
                if k == 3 { turned + row[3] } else { turned }
            })
        });
        Place {
            at: StepPlace(at),
            lengths: self.lengths + inner.lengths,
        }
    }

    /// The other way round.
    fn undone(&self) -> Place {
        let rows = &self.at.0;
        let back = [rows[0][3], rows[1][3], rows[2][3]];
        let at = [0, 1, 2].map(|k| {
            let column = [rows[0][k], rows[1][k], rows[2][k]];
            [column[0], column[1], column[2], -dot(column, back)]
        });
        Place {
            at: StepPlace(at),
            lengths: self.lengths,
        }
    }

    /// Whether `there` is this place, but for rounding.
    fn is(&self, there: &StepPlace) -> bool {
        zip(self.at.0, there.0).all(|(one, other)| {
            zip([0, 1, 2, 3], zip(one, other)).all(|(k, (a, b))| {
                let within = if k == 3 {
                    (MOVE + TURN * self.lengths).min(FARTHEST)
                } else {
                    TURN
                };
                (a - b).abs() <= within
            })
        })
    }

    /// Whether OCCT takes a frame here for the world's own, and moves nothing by it.
    fn is_the_worlds(&self) -> bool {
        let rows = &self.at.0;
        let column = |k: usize| rows.map(|row| row[k]);
        let along = |k: usize, axis: [f64; 3]| {
            dot(column(k), axis) > 0.0 && norm(cross(column(k), axis)) <= WORLDS_AXES
        };
        norm(column(3)) < WORLDS && along(0, [1.0, 0.0, 0.0]) && along(2, [0.0, 0.0, 1.0])
    }
}

/// How far `place` moves the origin along each axis, in mm.
fn moves(place: &StepPlace) -> [f64; 3] {
    place.0.map(|row| row[3])
}

/// The direction `given` says, or `unsaid` if none is given; none if it's no direction: other
/// than three ratios, none but 0, or one past any.
fn direction(given: &StepDirection, unsaid: [f64; 3]) -> Option<[f64; 3]> {
    if !given.given {
        return Some(unsaid);
    }
    let ratios = <[f64; 3]>::try_from(given.ratios.as_slice()).ok()?;
    (ratios.iter().all(|ratio| ratio.abs() < NO_RATIO) && dot(ratios, ratios) > 0.0)
        .then_some(ratios)
}

/// The axes of a frame whose z is along `z` and whose x is toward `x`, square to it; none if
/// they're one way.
fn axes(z: [f64; 3], x: [f64; 3]) -> Option<[[f64; 3]; 3]> {
    let z = normalize(z);
    let across = cross(z, normalize(x));
    (norm(across) > APART).then(|| {
        let y = normalize(across);
        [cross(y, z), y, z]
    })
}

/// The origin of `entity`, a frame or an operator, in millimetres of `unit` each. OCCT crashes
/// on one that's a point of two coordinates.
fn origin(entity: u32, coordinates: &[f64], unit: f64) -> Result<[f64; 3], StepFault> {
    let at = <[f64; 3]>::try_from(coordinates).map_err(|_| StepFault::Unread {
        entity,
        what: "its origin hasn't three coordinates".to_owned(),
    })?;
    Ok(at.map(|x| x * unit))
}

/// The place of a frame measured in `unit`. Refused if its axis or its reference direction is no
/// direction, if the two are one way, or if it gives an axis other than z and no reference: OCCT
/// then takes a direction of its own where the standard (ISO 10303-42) takes x, square to the
/// axis; along z they agree.
fn frame(frame: &StepFrame, unit: f64) -> Result<Place, StepFault> {
    let at = origin(frame.entity, &frame.origin, unit)?;
    let said = direction(&frame.axis, [0.0, 0.0, 1.0]).and_then(|z| {
        let along_z = z[0] == 0.0 && z[1] == 0.0 && z[2] > 0.0;
        let x = direction(&frame.reference, [1.0, 0.0, 0.0])?;
        axes(z, x).filter(|_| frame.reference.given || along_z)
    });
    said.map(|axes| Place::new(axes, at))
        .ok_or(StepFault::AxesUnsaid {
            entity: frame.entity,
        })
}

/// The place an operator (the placement `entity`) puts things in, measured in `unit`. OCCT takes
/// its origin and its first and third axes, or makes the third of the first two: so refused if
/// it scales or mirrors, which OCCT wouldn't, or gives only some of its axes, or not three ways.
fn operator(entity: u32, by: &StepOperator, unit: f64) -> Result<Place, StepFault> {
    let at = origin(by.entity, &by.origin, unit)?;
    let unsaid = StepFault::AxesUnsaid { entity };
    let given = by.axes.iter().filter(|axis| axis.given).count();
    // As the standard has it: an axis along each of the file's.
    let turn = if given == 0 {
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
    } else {
        let [Some(x), Some(y), Some(z)] = [0, 1, 2].map(|k| {
            let axis = by.axes.get(k).filter(|axis| axis.given)?;
            direction(axis, [0.0; 3]).map(normalize)
        }) else {
            return Err(unsaid);
        };
        let hand = dot(cross(x, y), z);
        if hand < -APART {
            return Err(StepFault::Mirrors { entity });
        }
        match axes(z, x) {
            Some(turn) if hand > APART => turn,
            _ => return Err(unsaid),
        }
    };
    let off = (by.scale - 1.0).abs();
    if off > ROUNDING || off.is_nan() {
        return Err(StepFault::Scales {
            entity,
            scale: by.scale,
        });
    }
    Ok(Place::new(turn, at))
}

/// Where the placement `one`, by `goes_by`, puts what it places, in what holds it. Refused if
/// it's by neither two frames nor an operator; or by an operator, of what a map says is moved
/// from a frame that isn't its shape's own origin, since OCCT makes nothing of that and others
/// take it first.
fn placed(one: Placement, goes_by: &StepPlacement, facts: &Facts) -> Result<Place, StepFault> {
    let [from, to] = [facts.unit(one.from)?, facts.unit(one.to)?];
    match (goes_by.frames.as_slice(), goes_by.operators.as_slice()) {
        ([first, second], []) => Ok(frame(second, to)?.then(&frame(first, from)?.undone())),
        ([], [with]) => operator(one.entity, with, to),
        ([origin], [with]) if Place::HERE.is(&frame(origin, from)?.at) => {
            operator(one.entity, with, to)
        }
        _ => Err(StepFault::NoFrames { entity: one.entity }),
    }
}

/// Where a way down has come to.
#[derive(Debug, Clone, Copy)]
enum Stand {
    /// In no part that OCCT comes to by this way. A solid held here is given no place by it, and
    /// is counted once if it has no other; one that's placed here is a copy that never comes
    /// (`Nowhere`), and is counted, unless it's in a shape OCCT comes to some other way, which
    /// is where the copy is judged.
    Outside,
    Nowhere,
    At(Place),
}

/// Where the file puts its solids.
#[derive(Debug)]
pub(super) struct Stands {
    /// Each it states, and each place it gives it, or none for one it says it's in and not where.
    places: BTreeMap<u32, Vec<Option<Place>>>,
    /// What became of each use of a shape.
    uses: Uses,
}

/// Where the solids of `assembly` stand by `facts`; or the first placement one stands by that
/// doesn't say, or that OCCT wouldn't make.
pub(super) fn stands(assembly: &Assembly, facts: &Facts) -> Result<Stands, StepFault> {
    let placements = facts
        .placements
        .iter()
        .map(|(&one, goes_by)| Ok((one, placed(one, goes_by, facts)?)))
        .collect::<Result<BTreeMap<Placement, Place>, StepFault>>()?;
    let frames = facts.frames.iter();
    let moved = frames
        .map(|(&shape, frames)| Ok((shape, by_frames(shape, frames, facts)?)))
        .collect::<Result<BTreeMap<u32, Place>, StepFault>>()?;
    let mut all: BTreeMap<u32, Vec<Option<Place>>> = BTreeMap::new();
    let mut uses = Uses::default();
    for top in assembly.tops() {
        let start = if facts.reached.roots.contains(&top) {
            // It moves each of its shapes by that one's, and nothing else of the part, so all of
            // it is said to go with the first that has a solid: what doesn't then stands
            // elsewhere.
            let first = assembly.shapes_of(top).next();
            let by = first.and_then(|shape| moved.get(&shape));
            Stand::At(by.copied().unwrap_or(Place::HERE))
        } else {
            Stand::Outside
        };
        let mut next = vec![(top, start)];
        while let Some((at, stand)) = next.pop() {
            for link in assembly.down(at) {
                let put = placements.get(&Placement::of(link));
                let there = match (link.way, stand, put) {
                    (StepWay::Within | StepWay::Own, stand, _) => stand,
                    (StepWay::Placed, Stand::At(place), Some(put)) => Stand::At(place.then(put)),
                    (StepWay::Backwards, Stand::At(place), Some(put)) => {
                        Stand::At(place.then(&put.undone()))
                    }
                    _ => Stand::Nowhere,
                };
                // Lost here, or further up; or placed, and what's under it held to where that is.
                let fate = match (stand, there) {
                    (_, Stand::At(_)) => Fate::Placed,
                    (Stand::Nowhere, _) => Fate::Under,
                    _ => Fate::Left,
                };
                uses.say(link.used, fate);
                uses.say(link.by, fate);
                if assembly.is_solid(link.held) {
                    match there {
                        Stand::Outside => {}
                        Stand::Nowhere => all.entry(link.held).or_default().push(None),
                        Stand::At(place) => all.entry(link.held).or_default().push(Some(place)),
                    }
                } else if !matches!(there, Stand::Outside)
                    || !facts.reached.entities.contains(&link.held)
                {
                    next.push((link.held, there));
                }
            }
        }
    }
    for link in assembly.bare() {
        uses.say(link.used, Fate::Bare);
        uses.say(link.by, Fate::Bare);
    }
    say_the_rest(facts, assembly, &mut uses);
    Ok(Stands { places: all, uses })
}

/// What became of each of the uses that no link gives, added to `uses`, what the links say. One
/// whose item says nothing is left with no account.
fn say_the_rest(facts: &Facts, assembly: &Assembly, uses: &mut Uses) {
    for one in &facts.uses {
        let ends = [one.first, one.second];
        let over = ends.iter().any(|&end| assembly.is_over_a_solid(end));
        // No link goes into what isn't a shape.
        let refers = ends.iter().any(|end| facts.over.contains(end));
        let fate = match one.fate {
            StepFate::Shown => Some(Fate::Shown),
            StepFate::Left => Some(Fate::Left),
            StepFate::Tied if over => Some(Fate::Placed),
            StepFate::Passed if over || refers || ends.contains(&0) => Some(Fate::Left),
            StepFate::Tied | StepFate::Passed => Some(Fate::Bare),
            StepFate::By => uses.of(one.first),
            _ => None,
        };
        if let Some(fate) = fate {
            uses.say(one.entity, fate);
        }
    }
}

/// Where OCCT puts a part nothing uses that `shape` is the shape of: at the last of the `frames`
/// among its items that isn't the world's own, as FreeCAD has it too. One that a mapped item goes
/// by counts, and one of an `ITEM_DEFINED_TRANSFORMATION` doesn't, and isn't among them.
fn by_frames(shape: u32, frames: &[StepFrame], facts: &Facts) -> Result<Place, StepFault> {
    let mut last = Place::HERE;
    for one in frames {
        let place = frame(one, facts.unit(shape)?)?;
        if !place.is_the_worlds() {
            last = place;
        }
    }
    Ok(last)
}

impl Stands {
    /// How many solids the file puts somewhere, each as often as it's put in another place. Two
    /// ways to one place that come to it by the same numbers are one, which OCCT may make of
    /// two; past those, this is what it makes at the least.
    pub(super) fn solids(&self) -> u64 {
        let apart = |places: &Vec<Option<Place>>| {
            let bits = places.iter().flatten();
            let bits = bits.map(|place| place.at.0.map(|row| row.map(f64::to_bits)));
            bits.collect::<BTreeSet<_>>().len() as u64
        };
        self.places.values().map(apart).sum()
    }

    /// What became of each use of a shape.
    pub(super) fn uses(&self) -> &Uses {
        &self.uses
    }

    /// Those of the file's `solids` that came to not every place it gives them, `came` being each
    /// that came and where, or that it gives none and that came nowhere. One it doesn't say the
    /// place of isn't among them: the use that doesn't say is left out ([`Self::uses`]). Refused
    /// if one came where the file doesn't put it, or more often than it does, or if one came of
    /// something the file doesn't call a solid, which nothing says the place of.
    pub(super) fn left(
        &self,
        solids: &[u32],
        came: &[(u32, StepPlace)],
    ) -> Result<BTreeSet<u32>, StepFault> {
        let mut there: BTreeMap<u32, Vec<&StepPlace>> = BTreeMap::new();
        for (solid, place) in came {
            there.entry(*solid).or_default().push(place);
        }
        let known: BTreeSet<u32> = solids.iter().copied().collect();
        if there.keys().any(|came| !known.contains(came)) {
            return Err(StepFault::Unnumbered);
        }
        let mut left = BTreeSet::new();
        for &entity in solids {
            let stands = self.places.get(&entity).map_or(&[][..], Vec::as_slice);
            let came = there.get(&entity).map_or(&[][..], Vec::as_slice);
            let is = |stand: &Option<Place>, there: &StepPlace| {
                stand.is_some_and(|place| place.is(there))
            };
            let mut open: Vec<&Option<Place>> = stands.iter().collect();
            for there in came {
                if let Some(at) = open.iter().position(|stand| is(stand, there)) {
                    open.swap_remove(at);
                } else if stands.iter().any(|stand| is(stand, there)) {
                    return Err(StepFault::Repeated { entity });
                } else {
                    // Rather one that nothing came to.
                    let said = || stands.iter().flatten();
                    let put = said().find(|place| !came.iter().any(|there| place.is(there)));
                    return Err(StepFault::Misplaced {
                        entity,
                        came: moves(there),
                        put: put.or_else(|| said().next()).map(|place| moves(&place.at)),
                    });
                }
            }
            // One the file puts twice in one place, by two uses or two ties, is one solid
            // there where OCCT makes it one.
            open.retain(|stand| stand.is_some() && !came.iter().any(|there| is(stand, there)));
            if !open.is_empty() || (stands.is_empty() && came.is_empty()) {
                left.insert(entity);
            }
        }
        Ok(left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffi::StepLink;

    const X: [f64; 3] = [1.0, 0.0, 0.0];
    const Y: [f64; 3] = [0.0, 1.0, 0.0];
    const Z: [f64; 3] = [0.0, 0.0, 1.0];

    /// As far across an axis as one along it is 1, where the sine between them is [`APART`]
    /// itself: 1e-6·√(1 + 1e-12) = 1.0000000000005e-6.
    const AT_APART: f64 = 1.000_000_000_000_5e-6;

    #[test]
    fn two_directions_at_apart_are_apart_by_it_to_the_last_bit() {
        assert_eq!(norm(cross(Z, normalize([AT_APART, 0.0, 1.0]))), APART);
        assert_eq!(dot(cross(X, normalize([1.0, AT_APART, 0.0])), Z), APART);
    }

    fn given(ratios: &[f64]) -> StepDirection {
        StepDirection {
            given: true,
            ratios: ratios.to_vec(),
        }
    }

    fn if_given(ratios: Option<&[f64]>) -> StepDirection {
        ratios.map_or(
            StepDirection {
                given: false,
                ratios: Vec::new(),
            },
            given,
        )
    }

    /// The frame 31 of these at `origin`.
    fn turned(origin: [f64; 3], axis: Option<&[f64]>, reference: Option<&[f64]>) -> StepFrame {
        StepFrame {
            entity: 31,
            origin: origin.to_vec(),
            axis: if_given(axis),
            reference: if_given(reference),
        }
    }

    fn at(origin: [f64; 3]) -> StepFrame {
        turned(origin, Some(&Z), Some(&X))
    }

    #[track_caller]
    fn stands_at(place: &Place, rows: [[f64; 4]; 3]) {
        assert!(place.is(&StepPlace(rows)), "{:?}, not {rows:?}", place.at);
    }

    #[test]
    fn a_frame_is_placed_as_the_standard_has_it() {
        // z as given, x the reference's part square to it, y = z × x (ISO 10303-42, 4.4.14).
        for (axis, reference, [x, y, z]) in [
            (Some(&Z[..]), Some(&X[..]), [X, Y, Z]),
            (None, Some(&X), [X, Y, Z]),
            (Some(&Z), None, [X, Y, Z]),
            (Some(&[0.0, 0.0, 0.5]), None, [X, Y, Z]),
            (None, None, [X, Y, Z]),
            // Down, x still x: y turns over.
            (
                Some(&[0.0, 0.0, -2.0]),
                Some(&X),
                [X, [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]],
            ),
            // A reference that isn't square to its axis, and any lengths.
            (Some(&Z), Some(&[3.0, 0.0, 7.0]), [X, Y, Z]),
            (Some(&[0.0, 0.0, 1e90]), Some(&[1e-90, 0.0, 0.0]), [X, Y, Z]),
            (
                Some(&[0.0, 3.0, 4.0]),
                Some(&Y),
                [[0.0, 0.8, -0.6], [-1.0, 0.0, 0.0], [0.0, 0.6, 0.8]],
            ),
            (
                None,
                Some(&[3.0, 4.0, 0.0]),
                [[0.6, 0.8, 0.0], [-0.8, 0.6, 0.0], Z],
            ),
        ] {
            let there = frame(&turned([1.0, 2.0, 3.0], axis, reference), 25.4).unwrap();
            // Its origin, in inches.
            stands_at(
                &there,
                [
                    [x[0], y[0], z[0], 25.4],
                    [x[1], y[1], z[1], 50.8],
                    [x[2], y[2], z[2], 76.2],
                ],
            );
        }
    }

    #[test]
    fn a_frame_that_doesnt_say_its_axes_or_its_origin_is_refused() {
        const NAN: f64 = f64::NAN;
        // No reference and an axis that isn't z, where OCCT's x is −x for one down z; the two
        // one way, either sense, or within what rounding would turn, or just at it; a reference
        // along the z an axis left out is; and one that's no direction: none, two ratios, all 0,
        // or past any.
        for (axis, reference) in [
            (Some(&[0.0, 0.0, -1.0][..]), None),
            (Some(&[1e-9, 0.0, 1.0]), None),
            (Some(&[0.0, 1e-9, 1.0]), None),
            (Some(&X), None),
            (Some(&Z), Some(&Z[..])),
            (Some(&Z), Some(&[0.0, 0.0, -2.0])),
            (Some(&Z), Some(&[0.99e-6, 0.0, 1.0])),
            (Some(&Z), Some(&[AT_APART, 0.0, 1.0])),
            (None, Some(&Z)),
            (Some(&Z), Some(&[])),
            (Some(&Z), Some(&[1.0, 0.0])),
            (Some(&Z), Some(&[0.0, 0.0, 0.0])),
            (Some(&Z), Some(&[1e100, 0.0, 0.0])),
            (Some(&Z), Some(&[NAN, 0.0, 0.0])),
            (Some(&[]), Some(&X)),
            (Some(&[0.0, 0.0, 0.0]), Some(&X)),
            (Some(&[0.0, 0.0, -1e100]), Some(&X)),
        ] {
            assert_eq!(
                frame(&turned([0.0; 3], axis, reference), 1.0).unwrap_err(),
                StepFault::AxesUnsaid { entity: 31 },
                "{axis:?} {reference:?}"
            );
        }
        let near = turned([0.0; 3], Some(&Z), Some(&[1.01e-6, 0.0, 1.0]));
        assert!(frame(&near, 1.0).is_ok());
        let flat = StepFrame {
            origin: Vec::new(),
            ..at([0.0; 3])
        };
        assert_eq!(
            frame(&flat, 1.0).unwrap_err(),
            StepFault::Unread {
                entity: 31,
                what: "its origin hasn't three coordinates".to_owned()
            }
        );
    }

    /// An operator at 5, 6, 7, unscaled, of these axes.
    fn by(axes: [Option<&[f64]>; 3]) -> StepOperator {
        StepOperator {
            entity: 32,
            origin: vec![5.0, 6.0, 7.0],
            scale: 1.0,
            axes: axes.map(if_given).to_vec(),
        }
    }

    #[test]
    fn an_operator_is_placed_by_its_axes() {
        for (axes, [x, y, z]) in [
            ([Some(&X[..]), Some(&Y[..]), Some(&Z[..])], [X, Y, Z]),
            ([None, None, None], [X, Y, Z]),
            // Turned half round about x, z down with it: no mirror.
            (
                [Some(&X), Some(&[0.0, -1.0, 0.0]), Some(&[0.0, 0.0, -1.0])],
                [X, [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]],
            ),
            // A quarter about z; and axes of other lengths, y not quite square to x.
            (
                [Some(&Y), Some(&[-1.0, 0.0, 0.0]), Some(&Z)],
                [Y, [-1.0, 0.0, 0.0], Z],
            ),
            (
                [
                    Some(&[3.0, 0.0, 0.0]),
                    Some(&[0.1, 0.5, 0.0]),
                    Some(&[0.0, 0.0, 1e-3]),
                ],
                [X, Y, Z],
            ),
        ] {
            stands_at(
                &operator(88, &by(axes), 10.0).unwrap(),
                [
                    [x[0], y[0], z[0], 50.0],
                    [x[1], y[1], z[1], 60.0],
                    [x[2], y[2], z[2], 70.0],
                ],
            );
        }
        for scale in [1.0 + 4e-15, 1.0 - 4e-15] {
            let rounded = StepOperator {
                scale,
                ..by([Some(&X), Some(&Y), Some(&Z)])
            };
            assert!(operator(88, &rounded, 1.0).is_ok());
        }
    }

    #[test]
    fn an_operator_that_scales_or_mirrors_or_doesnt_say_its_axes_is_refused() {
        const ALL: [Option<&[f64]>; 3] = [Some(&X), Some(&Y), Some(&Z)];
        for scale in [2.0, 0.0, -1.0, 1.0 + 1e-12, f64::INFINITY] {
            assert_eq!(
                operator(88, &StepOperator { scale, ..by(ALL) }, 1.0).unwrap_err(),
                StepFault::Scales { entity: 88, scale }
            );
        }
        let nan = StepOperator {
            scale: f64::NAN,
            ..by(ALL)
        };
        assert!(matches!(
            operator(88, &nan, 1.0),
            Err(StepFault::Scales { entity: 88, .. })
        ));
        // Mirrored in each axis's plane, and scaled too.
        for axes in [
            [Some(&[-1.0, 0.0, 0.0][..]), Some(&Y[..]), Some(&Z[..])],
            [Some(&X), Some(&[0.0, -1.0, 0.0]), Some(&Z)],
            [Some(&X), Some(&Y), Some(&[0.0, 0.0, -1.0])],
        ] {
            let mirrored = StepOperator {
                scale: 2.0,
                ..by(axes)
            };
            assert_eq!(
                operator(88, &mirrored, 1.0).unwrap_err(),
                StepFault::Mirrors { entity: 88 }
            );
        }
        // Each axis left out, and each two; two along one line, or nearly, or just as near as
        // is too near, by either hand; and one that's no direction, or that has no length to
        // OCCT either, whose square is 0: a mirror, were it one.
        for axes in [
            [None, Some(&Y[..]), Some(&Z[..])],
            [Some(&X), None, Some(&Z)],
            [Some(&X), Some(&Y), None],
            [Some(&X), None, None],
            [None, Some(&Y), None],
            [None, None, Some(&Z)],
            [Some(&X), Some(&X), Some(&Z)],
            [Some(&X), Some(&[1.0, 0.9e-6, 0.0]), Some(&Z)],
            [Some(&X), Some(&[1.0, -0.9e-6, 0.0]), Some(&Z)],
            [Some(&X), Some(&[1.0, AT_APART, 0.0]), Some(&Z)],
            [Some(&X), Some(&[1.0, -AT_APART, 0.0]), Some(&Z)],
            [Some(&X), Some(&Y), Some(&[0.0, 0.0, 0.0])],
            [
                Some(&[1.0, -1.0, 0.0]),
                Some(&[1.0, 1.0, -2.0]),
                Some(&[-1e-170, -1e-170, -1e-170]),
            ],
            [Some(&[f64::NAN, 0.0, 0.0]), Some(&Y), Some(&Z)],
        ] {
            assert_eq!(
                operator(88, &by(axes), 1.0).unwrap_err(),
                StepFault::AxesUnsaid { entity: 88 },
                "{axes:?}"
            );
        }
        let flat = StepOperator {
            origin: Vec::new(),
            ..by(ALL)
        };
        assert!(matches!(
            operator(88, &flat, 1.0),
            Err(StepFault::Unread { entity: 32, .. })
        ));
    }

    /// The part 1, a root, of the shape 11 in inches, uses 2, of the shape 12 in millimetres,
    /// by the placement 50, and 12 holds the solid 90; and what ties another shape, 13, of the
    /// solid 91, to 12, is that it's in 2 too.
    #[derive(Clone)]
    struct Used {
        links: Vec<StepLink>,
        roots: Vec<u32>,
        units: [(u32, f64); 3],
        placements: BTreeMap<Placement, StepPlacement>,
        frames: BTreeMap<u32, Vec<StepFrame>>,
        uses: Vec<StepUse>,
    }

    const BY: Placement = Placement {
        entity: 50,
        from: 12,
        to: 11,
    };

    /// The use of the part 2 in 1 that's placed by [`BY`], or nowhere.
    const USE: u32 = 60;

    fn link(way: StepWay, holder: u32, held: u32) -> StepLink {
        let by = matches!(way, StepWay::Placed | StepWay::Backwards);
        let is_a_use = by || way == StepWay::Nowhere;
        StepLink {
            holder,
            held,
            way,
            by: if by { BY.entity } else { 0 },
            from: if by { BY.from } else { 0 },
            to: if by { BY.to } else { 0 },
            used: if is_a_use { USE } else { 0 },
        }
    }

    impl Used {
        fn new(way: StepWay, placement: StepPlacement) -> Self {
            Self {
                links: vec![
                    link(StepWay::Own, 1, 11),
                    link(way, 1, 2),
                    link(StepWay::Own, 2, 12),
                    link(StepWay::Within, 12, 90),
                    link(StepWay::Own, 2, 13),
                    link(StepWay::Within, 13, 91),
                ],
                roots: vec![1],
                units: [(11, 25.4), (12, 1.0), (13, 1.0)],
                placements: BTreeMap::from([(BY, placement)]),
                frames: BTreeMap::new(),
                uses: Vec::new(),
            }
        }

        /// Asked, as the reader is, only of the placements that are reached.
        fn stands(&self) -> Result<Stands, StepFault> {
            let assembly = Assembly::new(self.links.clone(), &[90, 91]);
            let reached = assembly.reached(&self.roots);
            let mut placements = self.placements.clone();
            placements.retain(|one, _| reached.placements.contains(one));
            let facts = Facts {
                reached,
                units: BTreeMap::from(self.units),
                placements,
                frames: self.frames.clone(),
                uses: self.uses.clone(),
                over: BTreeSet::from([78]),
            };
            stands(&assembly, &facts)
        }
    }

    /// What's said of a solid that came at `came`, where the file puts it at `put`.
    fn misplaced(entity: u32, came: StepPlace, put: Option<StepPlace>) -> StepFault {
        StepFault::Misplaced {
            entity,
            came: moves(&came),
            put: put.map(|put| moves(&put)),
        }
    }

    /// Whether `fault` is `want`, its moves to a millionth of a millimetre.
    #[track_caller]
    fn is_fault(fault: Result<BTreeSet<u32>, StepFault>, want: &StepFault) {
        let round = |by: [f64; 3]| by.map(|x| (x * 1e6).round() / 1e6 + 0.0);
        let rounded = |fault: StepFault| match fault {
            StepFault::Misplaced { entity, came, put } => StepFault::Misplaced {
                entity,
                came: round(came),
                put: put.map(round),
            },
            fault => fault,
        };
        assert_eq!(rounded(fault.unwrap_err()), rounded(want.clone()));
    }

    /// These solids left out.
    fn named(solids: &[u32]) -> Result<BTreeSet<u32>, StepFault> {
        Ok(solids.iter().copied().collect())
    }

    fn frames(from: StepFrame, to: StepFrame) -> StepPlacement {
        StepPlacement {
            frames: vec![from, to],
            operators: Vec::new(),
        }
    }

    /// Moved so, unturned.
    fn move_by([x, y, z]: [f64; 3]) -> StepPlace {
        StepPlace([[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, y], [0.0, 0.0, 1.0, z]])
    }

    /// From a frame 10 mm along x to one 1 in along it, turned a quarter about z. What's at x in
    /// the part's shape is at x − 10 along the frame's x, which is y in what holds it.
    fn quarter() -> StepPlacement {
        frames(
            at([10.0, 0.0, 0.0]),
            turned([1.0, 0.0, 0.0], Some(&Z), Some(&Y)),
        )
    }
    const QUARTER: StepPlace = StepPlace([
        [0.0, -1.0, 0.0, 25.4],
        [1.0, 0.0, 0.0, -10.0],
        [0.0, 0.0, 1.0, 0.0],
    ]);

    #[test]
    fn a_solid_stands_where_the_placements_on_the_way_to_it_put_it() {
        let all = Used::new(StepWay::Placed, quarter()).stands().unwrap();
        let left = |came: &[(u32, StepPlace)]| all.left(&[90, 91], came);
        assert_eq!(left(&[(90, QUARTER), (91, QUARTER)]), named(&[]));
        assert_eq!(left(&[(90, QUARTER)]), named(&[91]));
        assert_eq!(left(&[]), named(&[90, 91]));
        assert_eq!(all.uses().of(USE), Some(Fate::Placed));
        assert_eq!(all.uses().of(BY.entity), Some(Fate::Placed));
        // One left where it was drawn, one moved and not turned, and one that comes twice.
        for there in [StepPlace::HERE, move_by([25.4, -10.0, 0.0])] {
            is_fault(
                left(&[(90, QUARTER), (91, there)]),
                &misplaced(91, there, Some(QUARTER)),
            );
        }
        assert_eq!(
            left(&[(91, QUARTER), (90, QUARTER), (91, QUARTER)]),
            Err(StepFault::Repeated { entity: 91 })
        );
    }

    #[test]
    fn a_solid_misplaced_is_said_to_belong_where_none_came() {
        // Its first place is come to, and its second isn't.
        let mut apart = Used::new(StepWay::Placed, quarter());
        apart.links.insert(0, link(StepWay::Within, 1, 2));
        let all = apart.stands().unwrap();
        let elsewhere = move_by([1.0, 2.0, 3.0]);
        for (came, put) in [
            (vec![(90, StepPlace::HERE), (90, elsewhere)], QUARTER),
            (vec![(90, elsewhere), (90, QUARTER)], StepPlace::HERE),
        ] {
            is_fault(all.left(&[90], &came), &misplaced(90, elsewhere, Some(put)));
        }
        // Each come to, and one more.
        let came = [(90, StepPlace::HERE), (90, QUARTER), (90, elsewhere)];
        assert!(matches!(
            all.left(&[90], &came),
            Err(StepFault::Misplaced {
                entity: 90,
                put: Some(_),
                ..
            })
        ));
    }

    #[test]
    fn the_solids_a_file_places_are_counted_one_for_each_place() {
        // 90 and 91 each once; each at two places; and each twice at one.
        let mut used = Used::new(StepWay::Placed, quarter());
        assert_eq!(used.stands().unwrap().solids(), 2);
        used.links.push(link(StepWay::Within, 1, 2));
        assert_eq!(used.stands().unwrap().solids(), 4);
        used.links.push(link(StepWay::Placed, 1, 2));
        assert_eq!(used.stands().unwrap().solids(), 4);
        // Not one used and not placed.
        let nowhere = Used::new(StepWay::Nowhere, quarter());
        assert_eq!(nowhere.stands().unwrap().solids(), 0);
    }

    #[test]
    fn what_became_of_a_use_no_link_gives_is_by_the_solids_at_either_end() {
        use StepFate as As;
        // The part 2 and the shape 13 each have a solid; the shape 11 and 77 have none, and 0
        // isn't there; and 78, which is no shape, refers to one. 60 is placed, and 61 has no
        // account.
        for (fate, ends, became) in [
            (As::Shown, [2, 13], Some(Fate::Shown)),
            (As::Left, [77, 77], Some(Fate::Left)),
            (As::Tied, [2, 77], Some(Fate::Placed)),
            (As::Tied, [77, 13], Some(Fate::Placed)),
            (As::Tied, [11, 77], Some(Fate::Bare)),
            (As::Tied, [11, 78], Some(Fate::Bare)),
            (As::Passed, [2, 77], Some(Fate::Left)),
            (As::Passed, [77, 13], Some(Fate::Left)),
            (As::Passed, [77, 0], Some(Fate::Left)),
            (As::Passed, [11, 77], Some(Fate::Bare)),
            (As::Passed, [11, 78], Some(Fate::Left)),
            (As::Passed, [78, 78], Some(Fate::Left)),
            (As::By, [USE, 0], Some(Fate::Placed)),
            (As::By, [61, 0], None),
        ] {
            let mut used = Used::new(StepWay::Placed, quarter());
            used.uses = vec![StepUse {
                entity: 62,
                fate,
                first: ends[0],
                second: ends[1],
            }];
            let all = used.stands().unwrap();
            assert_eq!(all.uses().of(62), became, "{fate:?} {ends:?}");
        }
    }

    #[test]
    fn a_use_is_placed_or_left_out_or_under_one_that_is_or_bare() {
        // 1 uses 2 by 60; 2's shape 12 maps 13 by 61; and 1 uses 3, whose shape 14 is empty, by
        // 62.
        let mut used = Used::new(StepWay::Placed, quarter());
        let by = |used: u32, by: u32, holder: u32, held: u32| StepLink {
            used,
            by,
            ..link(StepWay::Placed, holder, held)
        };
        used.links = vec![
            link(StepWay::Placed, 1, 2),
            link(StepWay::Own, 2, 12),
            by(61, 51, 12, 13),
            link(StepWay::Within, 13, 91),
            by(62, 52, 1, 3),
            link(StepWay::Own, 3, 14),
        ];
        let inner = Placement { entity: 51, ..BY };
        used.placements.insert(inner, quarter());
        let of = |used: &Used| {
            let all = used.stands().unwrap();
            [USE, 50, 61, 51, 62, 52].map(|one| all.uses().of(one))
        };
        let [placed, under, left, bare] =
            [Fate::Placed, Fate::Under, Fate::Left, Fate::Bare].map(Some);
        assert_eq!(of(&used), [placed, placed, placed, placed, bare, bare]);
        // Not placed, it's left out, and with it what's under it alone.
        used.links[0] = link(StepWay::Nowhere, 1, 2);
        assert_eq!(of(&used), [left, None, under, under, bare, bare]);
        // Which a second use brings.
        used.links.push(by(63, 53, 1, 2));
        used.placements
            .insert(Placement { entity: 53, ..BY }, quarter());
        assert_eq!(of(&used), [left, None, placed, placed, bare, bare]);
        // In a part nothing comes to, neither is.
        used.roots = vec![9];
        assert_eq!(of(&used), [left, None, under, under, bare, bare]);
    }

    #[test]
    fn the_other_way_round_a_placement_is_undone() {
        let all = Used::new(StepWay::Backwards, quarter()).stands().unwrap();
        // x and y are 10 past what 1 in back along x and a quarter back about z make of them.
        let back = StepPlace([
            [0.0, 1.0, 0.0, 10.0],
            [-1.0, 0.0, 0.0, 25.4],
            [0.0, 0.0, 1.0, 0.0],
        ]);
        assert_eq!(all.left(&[90, 91], &[(90, back), (91, back)]), named(&[]));
        // A place undone twice is itself.
        let there = Place::new([Y, Z, X], [3.0, 4.0, 5.0]);
        assert!(there.undone().undone().is(&there.at));
        assert!(there.then(&there.undone()).is(&StepPlace::HERE));
    }

    #[test]
    fn places_differ_past_rounding_and_no_sooner() {
        let one = |x: f64| Place::new([X, Y, Z], [x, 0.0, 0.0]);
        assert!(one(5.0).is(&move_by([5.0 + 0.9e-6, 0.0, 0.0])));
        assert!(!one(5.0).is(&move_by([5.0 + 1.1e-6, 0.0, 0.0])));
        assert!(!one(5.0).is(&move_by([5.0, 0.0, 1.1e-6])));
        // And by 1e-9 of the lengths that made it: 1e-4 mm at a hundred metres.
        assert!(one(1e5).is(&move_by([1e5 + 1.005e-4, 0.0, 0.0])));
        assert!(!one(1e5).is(&move_by([1e5 + 1.015e-4, 0.0, 0.0])));
        let long = one(1e5).then(&one(-1e5));
        assert!(
            long.is(&move_by([2.005e-4, 0.0, 0.0])) && !long.is(&move_by([2.015e-4, 0.0, 0.0]))
        );
        // But by no more than 1e-3 mm, however far.
        let far = one(1e9).then(&one(-1e9));
        assert!(far.is(&move_by([0.99e-3, 0.0, 0.0])) && !far.is(&move_by([1.01e-3, 0.0, 0.0])));
        let mut turned = StepPlace::HERE;
        turned.0[1][0] = 0.9e-9;
        assert!(Place::HERE.is(&turned));
        turned.0[1][0] = 1.1e-9;
        assert!(!Place::HERE.is(&turned));
        turned.0[1][0] = f64::NAN;
        assert!(!Place::HERE.is(&turned));
    }

    #[test]
    fn a_solid_the_file_doesnt_place_may_stand_nowhere_and_nowhere_else() {
        // A part used and not placed; and a shape in no part.
        let used = Used::new(StepWay::Nowhere, quarter()).stands().unwrap();
        // The use is what's named, and not each solid of it.
        assert_eq!(used.left(&[90, 91], &[]), named(&[]));
        assert_eq!(used.uses().of(USE), Some(Fate::Left));
        let mut outside = Used::new(StepWay::Placed, quarter());
        outside.links = vec![link(StepWay::Within, 12, 90)];
        let outside = outside.stands().unwrap();
        assert_eq!(outside.left(&[90], &[]), named(&[90]));
        // The last is in nothing at all.
        for all in [used, outside] {
            let came = [(90, StepPlace::HERE)];
            let fault = misplaced(90, StepPlace::HERE, None);
            assert_eq!(all.left(&[90, 92], &came), Err(fault));
            assert_eq!(all.left(&[92], &[]), named(&[92]));
            // One that came of no solid the file states, wherever, of an entity or of none.
            for of in [0, 90] {
                let came = [(of, StepPlace::HERE)];
                assert_eq!(all.left(&[92], &came), Err(StepFault::Unnumbered));
            }
        }
    }

    #[test]
    fn a_copy_placed_in_no_part_never_comes_and_is_left_out_and_its_placement_never_judged() {
        // 12 is the root 2's; and 30, in no part, maps it by a scale.
        let twice = StepPlacement {
            frames: vec![at([0.0; 3])],
            operators: vec![StepOperator {
                scale: 2.0,
                ..by([None; 3])
            }],
        };
        let mut used = Used::new(StepWay::Placed, twice);
        used.links = vec![
            link(StepWay::Own, 2, 12),
            link(StepWay::Within, 12, 90),
            link(StepWay::Placed, 30, 12),
        ];
        used.roots = vec![2];
        let all = used.stands().unwrap();
        assert_eq!(all.left(&[90], &[(90, StepPlace::HERE)]), named(&[]));
        assert_eq!(all.uses().of(BY.entity), Some(Fate::Left));
        // So too below a part used and not placed; and where one is a root's, it's refused.
        used.links = vec![
            link(StepWay::Nowhere, 1, 30),
            link(StepWay::Placed, 30, 12),
            link(StepWay::Within, 12, 90),
        ];
        used.roots = vec![1];
        let all = used.stands().unwrap();
        assert_eq!(all.left(&[90], &[]), named(&[]));
        assert_eq!(all.uses().of(BY.entity), Some(Fate::Under));
        used.roots = vec![30];
        used.links.remove(0);
        assert_eq!(
            used.stands().unwrap_err(),
            StepFault::Scales {
                entity: 50,
                scale: 2.0
            }
        );
    }

    #[test]
    fn a_copy_in_a_shape_thats_come_to_another_way_is_judged_there() {
        // The root 1's shape 11 maps 12, which maps 13; and 12 is the shape of 2 too, which
        // OCCT doesn't start from.
        let mut used = Used::new(StepWay::Placed, quarter());
        used.links = vec![
            link(StepWay::Own, 1, 11),
            link(StepWay::Placed, 11, 12),
            link(StepWay::Own, 2, 12),
            link(StepWay::Placed, 12, 13),
            link(StepWay::Within, 13, 91),
        ];
        // A quarter twice is a half: (x, y) to (−y + 25.4, x − 10), and that so again.
        let there = StepPlace([
            [-1.0, 0.0, 0.0, 35.4],
            [0.0, -1.0, 0.0, 15.4],
            [0.0, 0.0, 1.0, 0.0],
        ]);
        let all = used.stands().unwrap();
        assert_eq!(all.left(&[91], &[(91, there)]), named(&[]));
        assert_eq!(all.left(&[91], &[]), named(&[91]));
        assert_eq!(all.uses().of(BY.entity), Some(Fate::Placed));
        // In nothing that's come to, it's a copy that never comes, whatever comes by a part of
        // its own.
        used.links.remove(1);
        used.links.push(link(StepWay::Own, 3, 13));
        used.roots = vec![3];
        let came = [(91, StepPlace::HERE)];
        let all = used.stands().unwrap();
        assert_eq!(all.left(&[91], &came), named(&[]));
        assert_eq!(all.uses().of(BY.entity), Some(Fate::Left));
    }

    #[test]
    fn a_unit_that_isnt_known_is_never_taken_for_a_millimetre() {
        for (k, missing) in [(0, 11), (1, 12)] {
            let mut used = Used::new(StepWay::Placed, quarter());
            used.units[k].0 = 99;
            assert_eq!(
                used.stands().unwrap_err(),
                StepFault::NoLengthUnit { entity: missing }
            );
        }
    }

    #[test]
    fn a_solid_placed_twice_stands_in_each_place_and_twice_in_one_is_once() {
        let mut twice = Used::new(StepWay::Placed, quarter());
        twice.links.push(link(StepWay::Placed, 1, 2));
        let twice = twice.stands().unwrap();
        // The two are one place: once there is all it asks for.
        assert_eq!(twice.left(&[90], &[(90, QUARTER)]), named(&[]));
        assert_eq!(twice.left(&[90], &[]), named(&[90]));
        let mut apart = Used::new(StepWay::Placed, quarter());
        apart.links.push(link(StepWay::Within, 1, 2));
        let apart = apart.stands().unwrap();
        for (came, left) in [
            (&[(90, QUARTER), (90, StepPlace::HERE)][..], &[][..]),
            (&[(90, StepPlace::HERE), (90, QUARTER)], &[]),
            (&[(90, StepPlace::HERE)], &[90]),
        ] {
            assert_eq!(apart.left(&[90], came), named(left));
        }
    }

    #[test]
    fn a_part_nothing_uses_goes_with_the_last_frame_in_its_shape_that_isnt_the_worlds() {
        let mut used = Used::new(StepWay::Placed, frames(at([0.0; 3]), at([0.0; 3])));
        // 12 is the root's now, in millimetres, and 13 as much its shape.
        used.roots = vec![2];
        used.links = used.links.split_off(2);
        let stand = |used: &Used, place: StepPlace| {
            used.stands()
                .unwrap()
                .left(&[90, 91], &[(90, place), (91, place)])
        };
        assert_eq!(stand(&used, StepPlace::HERE), named(&[]));
        for (of_it, place) in [
            (vec![at([0.0; 3])], StepPlace::HERE),
            (vec![at([1.0, 2.0, 3.0])], move_by([1.0, 2.0, 3.0])),
            (
                vec![at([1.0, 2.0, 3.0]), at([4.0, 0.0, 0.0]), at([0.0; 3])],
                move_by([4.0, 0.0, 0.0]),
            ),
            // The world's own to OCCT nearer than 1e-7 mm, not at it, and within 1e-12 of a turn.
            (
                vec![at([4.0, 0.0, 0.0]), at([0.9e-7, 0.0, 0.0])],
                move_by([4.0, 0.0, 0.0]),
            ),
            (
                vec![at([4.0, 0.0, 0.0]), at([0.0, 1.1e-7, 0.0])],
                StepPlace::HERE,
            ),
            (
                vec![at([4.0, 0.0, 0.0]), at([1e-7, 0.0, 0.0])],
                StepPlace::HERE,
            ),
            (
                vec![
                    at([4.0, 0.0, 0.0]),
                    turned([0.0; 3], Some(&[0.0, 1e-10, 1.0]), Some(&X)),
                ],
                StepPlace::HERE,
            ),
            (
                vec![
                    at([4.0, 0.0, 0.0]),
                    turned([0.0; 3], Some(&Z), Some(&[1.0, 1e-10, 0.0])),
                ],
                StepPlace::HERE,
            ),
            (
                vec![
                    at([4.0, 0.0, 0.0]),
                    turned([0.0; 3], Some(&Z), Some(&[1.0, 1e-13, 0.0])),
                ],
                move_by([4.0, 0.0, 0.0]),
            ),
            // Its axes one after the other turned half round: each is the other way.
            (
                vec![turned([0.0; 3], Some(&[0.0, 0.0, -1.0]), Some(&X))],
                StepPlace([
                    [1.0, 0.0, 0.0, 0.0],
                    [0.0, -1.0, 0.0, 0.0],
                    [0.0, 0.0, -1.0, 0.0],
                ]),
            ),
            (
                vec![turned([0.0; 3], Some(&Z), Some(&[-1.0, 0.0, 0.0]))],
                StepPlace([
                    [-1.0, 0.0, 0.0, 0.0],
                    [0.0, -1.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0, 0.0],
                ]),
            ),
        ] {
            used.frames = BTreeMap::from([(12, of_it)]);
            assert_eq!(stand(&used, place), named(&[]));
            // It's all the part that goes: 13, which has no such frame, with it.
            let elsewhere = move_by([9.0; 3]);
            let shape_alone = used
                .stands()
                .unwrap()
                .left(&[90, 91], &[(90, place), (91, elsewhere)]);
            is_fault(shape_alone, &misplaced(91, elsewhere, Some(place)));
        }
        // In inches.
        used.frames = BTreeMap::from([(12, vec![at([2.0, 0.0, 0.0])])]);
        used.units[1].1 = 25.4;
        assert_eq!(stand(&used, move_by([50.8, 0.0, 0.0])), named(&[]));
        // One of them that doesn't say its axes.
        used.frames = BTreeMap::from([(12, vec![turned([0.0; 3], Some(&X), None)])]);
        assert_eq!(
            used.stands().unwrap_err(),
            StepFault::AxesUnsaid { entity: 31 }
        );
        // A part something uses isn't moved so.
        let mut used = Used::new(StepWay::Placed, quarter());
        used.frames = BTreeMap::from([(12, vec![at([4.0, 0.0, 0.0])])]);
        assert_eq!(stand(&used, QUARTER), named(&[]));
    }

    #[test]
    fn a_placement_by_an_operator_is_taken_and_one_by_nothing_known_refused() {
        // A relationship's; and a map's, from its shape's own origin.
        for frames in [Vec::new(), vec![at([0.0; 3])]] {
            let with = StepPlacement {
                frames,
                operators: vec![by([None; 3])],
            };
            let all = Used::new(StepWay::Placed, with).stands().unwrap();
            // 5, 6, 7 in, the unit of what it's placed in.
            let there = move_by([127.0, 152.4, 177.8]);
            assert_eq!(all.left(&[90, 91], &[(90, there), (91, there)]), named(&[]));
        }
        // A map's from another frame, moved or turned; one frame alone; and nothing.
        let elsewhere = [at([1.0, 0.0, 0.0]), turned([0.0; 3], Some(&Z), Some(&Y))];
        let moved_from = elsewhere.map(|frame| (vec![frame], vec![by([None; 3])]));
        for (frames, operators) in moved_from
            .into_iter()
            .chain([(vec![at([0.0; 3])], Vec::new()), (Vec::new(), Vec::new())])
        {
            let none = StepPlacement { frames, operators };
            assert_eq!(
                Used::new(StepWay::Placed, none).stands().unwrap_err(),
                StepFault::NoFrames { entity: 50 }
            );
        }
    }
}
