//! Where each solid of a STEP file stands by the file's own account (docs/ports/step-import.md,
//! *The worker*): every way down to it from a part nothing uses, each placement on the way a turn
//! and a move worked out here, from its two frames or its operator, as ISO 10303-42 and -43 have
//! them. A placement that's neither, or that scales or mirrors, refuses the file before OCCT is
//! let near it. What OCCT then placed is held to the rest: a solid anywhere else refuses the file,
//! and a place no solid came to is counted ([`Stands::left`]).

use std::collections::{BTreeMap, BTreeSet};
use std::iter::zip;

use silico_protocol::vec3::{cross, dot, norm, normalize};
use silico_protocol::{StepFault, StepPlace};

use super::rules::{Assembly, By};
use crate::ffi::{StepDirection, StepFrame, StepOperator, StepPlacement, StepWay};

/// How far a placement's scale may be from 1: a rounding of it.
const ROUNDING: f64 = 1e-14;

/// The least sine of the angle between two directions that say a frame. OCCT takes two within
/// 1e-12 for one, and rounding turns a frame by some 1e-16 over the sine, so that nearer than
/// this it would be past [`TURN`].
const APART: f64 = 1e-6;

/// The least a direction's ratio may be, either way, for OCCT to take none of it
/// (`Precision::IsInfinite`).
const NO_RATIO: f64 = 1e100;

/// How far apart two places may be and be one: each entry of their turns; and their moves, in
/// mm, by as much of the lengths that went into them besides.
const TURN: f64 = 1e-9;
const MOVE: f64 = 1e-6;

/// What the file says of where its solids stand, each entity by its index in the model.
pub(super) struct Facts {
    /// The parts nothing uses.
    pub(super) roots: BTreeSet<u32>,
    /// Each representation's unit of length, in mm.
    pub(super) units: BTreeMap<u32, f64>,
    /// What each of [`Assembly::placements`] goes by.
    pub(super) placements: BTreeMap<By, StepPlacement>,
    /// The frames among the items of each of [`Assembly::shapes_of`] the roots.
    pub(super) frames: BTreeMap<u32, Vec<StepFrame>>,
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
                    MOVE + TURN * self.lengths
                } else {
                    TURN
                };
                (a - b).abs() <= within
            })
        })
    }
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

/// Where the placement `one` puts what it places, in what holds it.
fn placed(one: By, by: &StepPlacement, facts: &Facts) -> Result<Place, StepFault> {
    let unit = |representation: u32| facts.units.get(&representation).copied().unwrap_or(1.0);
    match (by.frames.as_slice(), by.operators.as_slice()) {
        ([from, to], _) => {
            Ok(frame(to, unit(one.to))?.then(&frame(from, unit(one.from))?.undone()))
        }
        (_, [with]) => operator(one.by, with, unit(one.to)),
        _ => Err(StepFault::NoFrames { entity: one.by }),
    }
}

/// Where a way down has come to.
#[derive(Debug, Clone, Copy)]
enum Stand {
    /// In no part: what stands here isn't said to stand anywhere, but what's placed here is.
    Outside,
    Nowhere,
    At(Place),
}

/// Each solid the file states, and each place it gives it, or none for one it says it's in and
/// not where.
#[derive(Debug)]
pub(super) struct Stands(BTreeMap<u32, Vec<Option<Place>>>);

/// Where the solids of `assembly` stand by `facts`; or the first placement one stands by that
/// doesn't say, or that OCCT wouldn't make.
pub(super) fn stands(assembly: &Assembly, facts: &Facts) -> Result<Stands, StepFault> {
    let placements = facts
        .placements
        .iter()
        .map(|(&one, by)| Ok((one, placed(one, by, facts)?)))
        .collect::<Result<BTreeMap<By, Place>, StepFault>>()?;
    let mut all: BTreeMap<u32, Vec<Option<Place>>> = BTreeMap::new();
    for top in assembly.tops() {
        let start = if facts.roots.contains(&top) {
            Stand::At(moved(top, assembly, facts)?)
        } else {
            Stand::Outside
        };
        let mut next = vec![(top, start)];
        while let Some((at, stand)) = next.pop() {
            for link in assembly.down(at) {
                let by = placements.get(&By::of(link));
                let there = match (link.way, stand) {
                    (StepWay::Within | StepWay::Own, stand) => stand,
                    (StepWay::Placed, Stand::At(place)) => {
                        by.map_or(Stand::Nowhere, |by| Stand::At(place.then(by)))
                    }
                    (StepWay::Backwards, Stand::At(place)) => {
                        by.map_or(Stand::Nowhere, |by| Stand::At(place.then(&by.undone())))
                    }
                    _ => Stand::Nowhere,
                };
                if assembly.is_solid(link.held) {
                    match there {
                        Stand::Outside => {}
                        Stand::Nowhere => all.entry(link.held).or_default().push(None),
                        Stand::At(place) => all.entry(link.held).or_default().push(Some(place)),
                    }
                } else {
                    next.push((link.held, there));
                }
            }
        }
    }
    Ok(Stands(all))
}

/// Where OCCT puts a part nothing uses: at the last of the frames among its shape's items that
/// isn't the world's own. It moves each of its shapes by that one's, and nothing else of the
/// part, so all of it is said to go with the first that has a solid: what doesn't then stands
/// elsewhere.
fn moved(root: u32, assembly: &Assembly, facts: &Facts) -> Result<Place, StepFault> {
    let mut to = None;
    for shape in assembly.shapes_of(root) {
        let mut last = Place::HERE;
        for one in facts.frames.get(&shape).into_iter().flatten() {
            let place = frame(one, facts.units.get(&shape).copied().unwrap_or(1.0))?;
            if !Place::HERE.is(&place.at) {
                last = place;
            }
        }
        to = to.or(Some(last));
    }
    Ok(to.unwrap_or(Place::HERE))
}

impl Stands {
    /// How many of the places the file gives its `solids` none came to, `came` being each that
    /// did and where; one that it gives none and that came nowhere counted once. Refused if one
    /// came where the file doesn't put it, or more often than it does.
    pub(super) fn left(&self, solids: &[u32], came: &[(u32, StepPlace)]) -> Result<u64, StepFault> {
        let mut there: BTreeMap<u32, Vec<&StepPlace>> = BTreeMap::new();
        for (solid, place) in came {
            there.entry(*solid).or_default().push(place);
        }
        let mut left = 0;
        for &entity in solids {
            let stands = self.0.get(&entity).map_or(&[][..], Vec::as_slice);
            let came = there.get(&entity).map_or(&[][..], Vec::as_slice);
            let is = |stand: &Option<Place>, there: &StepPlace| {
                stand.is_some_and(|place| place.is(there))
            };
            let mut open: Vec<&Option<Place>> = stands.iter().collect();
            for there in came {
                let Some(at) = open.iter().position(|stand| is(stand, there)) else {
                    return Err(StepFault::Misplaced { entity });
                };
                open.swap_remove(at);
            }
            // One the file puts twice in one place, by two uses or two ties, is one solid
            // there where OCCT makes it one.
            open.retain(|stand| !came.iter().any(|there| is(stand, there)));
            left += open.len() as u64 + u64::from(stands.is_empty() && came.is_empty());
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
        // one way, either sense, or within what rounding would turn; a reference along the z
        // an axis left out is; and one that's no direction: none, two ratios, all 0, or past
        // any.
        for (axis, reference) in [
            (Some(&[0.0, 0.0, -1.0][..]), None),
            (Some(&[1e-9, 0.0, 1.0]), None),
            (Some(&X), None),
            (Some(&Z), Some(&Z[..])),
            (Some(&Z), Some(&[0.0, 0.0, -2.0])),
            (Some(&Z), Some(&[0.99e-6, 0.0, 1.0])),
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
        // Each axis left out, and each two; two along one line, or nearly; and one that's no
        // direction.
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
            [Some(&X), Some(&Y), Some(&[0.0, 0.0, 0.0])],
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
    struct Used {
        links: Vec<StepLink>,
        facts: Facts,
    }

    const BY: By = By {
        by: 50,
        from: 12,
        to: 11,
    };

    fn link(way: StepWay, holder: u32, held: u32) -> StepLink {
        let by = matches!(way, StepWay::Placed | StepWay::Backwards);
        StepLink {
            holder,
            held,
            way,
            by: if by { BY.by } else { 0 },
            from: if by { BY.from } else { 0 },
            to: if by { BY.to } else { 0 },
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
                facts: Facts {
                    roots: BTreeSet::from([1]),
                    units: BTreeMap::from([(11, 25.4), (12, 1.0), (13, 1.0)]),
                    placements: BTreeMap::from([(BY, placement)]),
                    frames: BTreeMap::new(),
                },
            }
        }

        fn stands(&self) -> Result<Stands, StepFault> {
            stands(&Assembly::new(self.links.clone(), &[90, 91]), &self.facts)
        }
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
        assert_eq!(left(&[(90, QUARTER), (91, QUARTER)]), Ok(0));
        assert_eq!(left(&[(90, QUARTER)]), Ok(1));
        assert_eq!(left(&[]), Ok(2));
        // One left where it was drawn, one moved the other way, and one that comes twice.
        for came in [
            &[(90, QUARTER), (91, StepPlace::HERE)][..],
            &[(90, QUARTER), (91, move_by([25.4, -10.0, 0.0]))],
            &[(91, QUARTER), (90, QUARTER), (91, QUARTER)],
        ] {
            assert_eq!(left(came), Err(StepFault::Misplaced { entity: 91 }));
        }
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
        assert_eq!(all.left(&[90, 91], &[(90, back), (91, back)]), Ok(0));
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
        // By as much of the lengths that made it: 1e-3 mm at a kilometre.
        assert!(one(1e6).is(&move_by([1e6 + 0.9e-3, 0.0, 0.0])));
        assert!(!one(1e6).is(&move_by([1e6 + 1.1e-3, 0.0, 0.0])));
        let long = one(1e6).then(&one(-1e6));
        assert!(long.is(&move_by([1.9e-3, 0.0, 0.0])) && !long.is(&move_by([2.1e-3, 0.0, 0.0])));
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
        assert_eq!(used.left(&[90, 91], &[]), Ok(2));
        let mut outside = Used::new(StepWay::Placed, quarter());
        outside.links = vec![link(StepWay::Within, 12, 90)];
        let outside = outside.stands().unwrap();
        assert_eq!(outside.left(&[90], &[]), Ok(1));
        // The last is in nothing at all.
        for all in [used, outside] {
            let came = [(90, StepPlace::HERE)];
            let fault = StepFault::Misplaced { entity: 90 };
            assert_eq!(all.left(&[90, 92], &came), Err(fault));
            assert_eq!(all.left(&[92], &[]), Ok(1));
        }
    }

    #[test]
    fn a_solid_placed_twice_stands_in_each_place_and_twice_in_one_is_once() {
        let mut twice = Used::new(StepWay::Placed, quarter());
        twice.links.push(link(StepWay::Placed, 1, 2));
        let twice = twice.stands().unwrap();
        // The two are one place: once there is all it asks for.
        assert_eq!(twice.left(&[90], &[(90, QUARTER)]), Ok(0));
        assert_eq!(twice.left(&[90], &[]), Ok(2));
        let mut apart = Used::new(StepWay::Placed, quarter());
        apart.links.push(link(StepWay::Within, 1, 2));
        let apart = apart.stands().unwrap();
        for (came, left) in [
            (&[(90, QUARTER), (90, StepPlace::HERE)][..], 0),
            (&[(90, StepPlace::HERE), (90, QUARTER)], 0),
            (&[(90, StepPlace::HERE)], 1),
        ] {
            assert_eq!(apart.left(&[90], came), Ok(left));
        }
    }

    #[test]
    fn a_part_nothing_uses_goes_with_the_last_frame_in_its_shape_that_isnt_the_worlds() {
        let mut used = Used::new(StepWay::Placed, frames(at([0.0; 3]), at([0.0; 3])));
        // 12 is the root's now, in millimetres, and 13 as much its shape.
        used.facts.roots = BTreeSet::from([2]);
        used.links = used.links.split_off(2);
        let stand = |used: &Used, place: StepPlace| {
            used.stands()
                .unwrap()
                .left(&[90, 91], &[(90, place), (91, place)])
        };
        assert_eq!(stand(&used, StepPlace::HERE), Ok(0));
        for (of_it, place) in [
            (vec![at([0.0; 3])], StepPlace::HERE),
            (vec![at([1.0, 2.0, 3.0])], move_by([1.0, 2.0, 3.0])),
            (
                vec![at([1.0, 2.0, 3.0]), at([4.0, 0.0, 0.0]), at([0.0; 3])],
                move_by([4.0, 0.0, 0.0]),
            ),
        ] {
            used.facts.frames = BTreeMap::from([(12, of_it)]);
            assert_eq!(stand(&used, place), Ok(0));
            // It's all the part that goes: 13, which has no such frame, with it.
            let shape_alone = used
                .stands()
                .unwrap()
                .left(&[90, 91], &[(90, place), (91, move_by([9.0; 3]))]);
            assert_eq!(shape_alone, Err(StepFault::Misplaced { entity: 91 }));
        }
        // One of them that doesn't say its axes.
        used.facts.frames = BTreeMap::from([(12, vec![turned([0.0; 3], Some(&X), None)])]);
        assert_eq!(
            used.stands().unwrap_err(),
            StepFault::AxesUnsaid { entity: 31 }
        );
        // A part something uses isn't moved so.
        let mut used = Used::new(StepWay::Placed, quarter());
        used.facts.frames = BTreeMap::from([(12, vec![at([4.0, 0.0, 0.0])])]);
        assert_eq!(stand(&used, QUARTER), Ok(0));
    }

    #[test]
    fn a_placement_by_an_operator_is_taken_and_one_by_nothing_known_refused() {
        let operators = vec![by([None; 3])];
        let with = StepPlacement {
            frames: Vec::new(),
            operators,
        };
        let all = Used::new(StepWay::Placed, with).stands().unwrap();
        // 5, 6, 7 in, the unit of what it's placed in.
        let there = move_by([127.0, 152.4, 177.8]);
        assert_eq!(all.left(&[90, 91], &[(90, there), (91, there)]), Ok(0));
        let nothing = StepPlacement {
            frames: Vec::new(),
            operators: Vec::new(),
        };
        assert_eq!(
            Used::new(StepWay::Placed, nothing).stands().unwrap_err(),
            StepFault::NoFrames { entity: 50 }
        );
    }
}
