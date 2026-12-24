//! What a STEP file is refused for (docs/ports/step-import.md, *Hostile files*), decided from
//! the facts OCCT's reader gives of it: an assembly that holds itself, one with too many ways
//! down it, a unit that's missing or no unit, and a placement OCCT wouldn't make as it's
//! stated. Entities are by their index in the reader's model, and a fault's are made the
//! file's own numbers last ([`by_number`]).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use silico_protocol::vec3::{cross, dot};
use silico_protocol::{MAX_STEP_PLACES, STEP_ANGLE_UNITS, STEP_LENGTH_UNITS, StepFault};

use crate::ffi::{StepHold, StepOperator, StepUnits};

/// How far a placement's scale may be from 1: a rounding of it.
const ROUNDING: f64 = 1e-14;

/// What holds what in a file, as OCCT goes from one to the other: products, representations,
/// and solids.
#[derive(Debug, Default)]
pub(super) struct Assembly {
    /// Each entity that holds any, and those it holds, one for each time.
    held: BTreeMap<u32, Vec<u32>>,
    /// Each held, and those that hold it.
    holders: BTreeMap<u32, Vec<u32>>,
}

impl Assembly {
    pub(super) fn new(holds: &[StepHold]) -> Self {
        let mut all = Self::default();
        for hold in holds {
            all.held.entry(hold.holder).or_default().push(hold.held);
            all.holders.entry(hold.held).or_default().push(hold.holder);
        }
        all
    }

    /// What keeps OCCT from going down it, if anything: that it holds itself, or comes to more
    /// than [`MAX_STEP_PLACES`] places.
    pub(super) fn fault(&self) -> Option<StepFault> {
        if let Some(entity) = self.holds_itself() {
            return Some(StepFault::HoldsItself { entity });
        }
        let places = self.places();
        (places > MAX_STEP_PLACES).then_some(StepFault::TooManyPlaces { places })
    }

    /// An entity that holds itself, or none: the first one come back to, going into each entity
    /// in order, and into what it holds in the order given.
    fn holds_itself(&self) -> Option<u32> {
        // The way gone into, each entity with how many of those it holds have been looked at,
        // and the entities on it; and those come out of, with no way back found.
        let mut way: Vec<(u32, usize)> = Vec::new();
        let mut on_the_way = BTreeSet::new();
        let mut done = BTreeSet::new();
        for &start in self.held.keys() {
            if done.contains(&start) {
                continue;
            }
            way.push((start, 0));
            on_the_way.insert(start);
            while let Some((at, looked_at)) = way.last_mut() {
                let at = *at;
                let next = self
                    .held
                    .get(&at)
                    .and_then(|held| held.get(*looked_at))
                    .copied();
                *looked_at += 1;
                match next {
                    Some(next) if on_the_way.contains(&next) => return Some(next),
                    Some(next) if done.contains(&next) => {}
                    Some(next) => {
                        way.push((next, 0));
                        on_the_way.insert(next);
                    }
                    None => {
                        way.pop();
                        on_the_way.remove(&at);
                        done.insert(at);
                    }
                }
            }
        }
        None
    }

    /// How many places it comes to: each entity, once for each way down to it from one that
    /// nothing holds; `u64::MAX` for that many or more. For an assembly that doesn't hold
    /// itself: what's in a ring is never come to.
    fn places(&self) -> u64 {
        // Each entity is taken once every holder of it has been, its ways then all counted.
        let mut ways: BTreeMap<u32, u64> = BTreeMap::new();
        let mut waiting: BTreeMap<u32, usize> = self
            .holders
            .iter()
            .map(|(&held, holders)| (held, holders.len()))
            .collect();
        let mut next: VecDeque<u32> = self
            .held
            .keys()
            .copied()
            .filter(|top| !self.holders.contains_key(top))
            .collect();
        ways.extend(next.iter().map(|&top| (top, 1)));
        let mut places = 0u64;
        while let Some(at) = next.pop_front() {
            let here = ways.get(&at).copied().unwrap_or_default();
            places = places.saturating_add(here);
            for &held in self.held.get(&at).into_iter().flatten() {
                let there = ways.entry(held).or_default();
                *there = there.saturating_add(here);
                if let Some(left) = waiting.get_mut(&held) {
                    *left -= 1;
                    if *left == 0 {
                        next.push_back(held);
                    }
                }
            }
        }
        places
    }

    /// The entities with one of `solids` somewhere below them, and the solids.
    fn above(&self, solids: &[u32]) -> BTreeSet<u32> {
        let mut above: BTreeSet<u32> = solids.iter().copied().collect();
        let mut next: Vec<u32> = solids.to_vec();
        while let Some(at) = next.pop() {
            for &holder in self.holders.get(&at).into_iter().flatten() {
                if above.insert(holder) {
                    next.push(holder);
                }
            }
        }
        above
    }

    /// The first of the file's `units` a solid would be read wrong by, if any, `solids` being
    /// those the file states: a length unit that's missing or no size of one, for a
    /// representation of solids or one that says where they go; or such an angle unit, where
    /// `angle_in` finds an entity of the representation that states an angle (0 for none).
    pub(super) fn units_fault<E>(
        &self,
        units: &[StepUnits],
        solids: &[u32],
        mut angle_in: impl FnMut(u32) -> Result<u32, E>,
    ) -> Result<Option<StepFault>, E> {
        let above = self.above(solids);
        for one in units {
            let entity = one.representation;
            let reads = above.contains(&entity);
            // One that places a part is of the product it goes in, or of none.
            let places = one.places
                && self
                    .holders
                    .get(&entity)
                    .is_none_or(|of| of.iter().any(|product| above.contains(product)));
            if !reads && !places {
                continue;
            }
            if one.length == 0.0 {
                return Ok(Some(StepFault::NoLengthUnit { entity }));
            }
            if !within(one.length, STEP_LENGTH_UNITS) {
                return Ok(Some(StepFault::LengthUnit {
                    entity,
                    millimetres: one.length,
                }));
            }
            if !reads || within(one.angle, STEP_ANGLE_UNITS) {
                continue;
            }
            let angle = angle_in(entity)?;
            if angle == 0 {
                continue;
            }
            return Ok(Some(if one.angle == 0.0 {
                StepFault::NoAngleUnit { entity, angle }
            } else {
                StepFault::AngleUnit {
                    entity,
                    radians: one.angle,
                }
            }));
        }
        Ok(None)
    }
}

/// Whether `size` is from the least to the greatest; what isn't a number isn't.
fn within(size: f64, [least, most]: [f64; 2]) -> bool {
    (least..=most).contains(&size)
}

/// What OCCT wouldn't do of a placement `by` an operator that places any solid: scale it,
/// mirror it, or take the axes left out as the standard does. It takes the operator's origin
/// and its first and third axes, or makes the third of the first two. Of one by nothing it
/// knows it does nothing.
pub(super) fn operator_fault(by: &StepOperator) -> Option<StepFault> {
    if by.solids == 0 {
        return None;
    }
    let entity = by.entity;
    if by.unmade {
        return Some(StepFault::NoFrames { entity });
    }
    let [x, y, z] = [0, 1, 2].map(|k| [0, 1, 2].map(|i| by.axes[3 * k + i]));
    match by.given {
        // As the standard has it: an axis along each of the file's.
        [false, false, false] => {}
        [true, true, true] => {
            let hand = dot(cross(x, y), z);
            if hand < 0.0 {
                return Some(StepFault::Mirrors { entity });
            }
            // Two along one line, or an axis of no length.
            if hand == 0.0 || hand.is_nan() {
                return Some(StepFault::AxesUnsaid { entity });
            }
        }
        _ => return Some(StepFault::AxesUnsaid { entity }),
    }
    let off = (by.scale - 1.0).abs();
    (off > ROUNDING || off.is_nan()).then_some(StepFault::Scales {
        entity,
        scale: by.scale,
    })
}

/// `fault` with each entity by the number the file knows it by, which `number` gives of its
/// index in the model.
pub(super) fn by_number<E>(
    mut fault: StepFault,
    number: impl Fn(u32) -> Result<u32, E>,
) -> Result<StepFault, E> {
    match &mut fault {
        StepFault::NoAngleUnit { entity, angle } => {
            *entity = number(*entity)?;
            *angle = number(*angle)?;
        }
        StepFault::Unread { entity, .. }
        | StepFault::FarPoint { entity, .. }
        | StepFault::HoldsItself { entity }
        | StepFault::NoLengthUnit { entity }
        | StepFault::LengthUnit { entity, .. }
        | StepFault::AngleUnit { entity, .. }
        | StepFault::Scales { entity, .. }
        | StepFault::Mirrors { entity }
        | StepFault::AxesUnsaid { entity }
        | StepFault::NoFrames { entity } => *entity = number(*entity)?,
        StepFault::NotStep
        | StepFault::TooManyPlaces { .. }
        | StepFault::TooManySolids { .. }
        | StepFault::Unnumbered => {}
    }
    Ok(fault)
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use super::*;

    fn assembly(holds: &[(u32, u32)]) -> Assembly {
        let holds: Vec<StepHold> = holds
            .iter()
            .map(|&(holder, held)| StepHold { holder, held })
            .collect();
        Assembly::new(&holds)
    }

    #[test]
    fn a_ring_is_found_wherever_it_is_and_nothing_else_is_one() {
        let ring = |holds: &[(u32, u32)]| assembly(holds).holds_itself();
        // Nothing, a chain, and a diamond (1 holds 4 by two ways) hold no ring.
        assert_eq!(ring(&[]), None);
        assert_eq!(ring(&[(1, 2), (2, 3), (3, 4)]), None);
        assert_eq!(ring(&[(1, 2), (1, 3), (2, 4), (3, 4)]), None);
        // The same pair twice: an assembly that uses a part twice.
        assert_eq!(ring(&[(1, 2), (1, 2)]), None);
        // One that holds itself; two that hold each other; a ring below a root, come back to
        // at 2, and one no lower entity leads to.
        assert_eq!(ring(&[(7, 7)]), Some(7));
        assert_eq!(ring(&[(1, 2), (2, 1)]), Some(1));
        assert_eq!(ring(&[(1, 2), (2, 3), (3, 4), (4, 2)]), Some(2));
        assert_eq!(ring(&[(1, 2), (5, 9), (9, 5)]), Some(5));
        // One past a branch already gone through.
        assert_eq!(ring(&[(1, 2), (2, 3), (1, 4), (4, 3), (4, 1)]), Some(1));
    }

    /// `n` pairs, each held twice by the next: 2ⁿ ways down.
    fn doubling(n: u32) -> Vec<(u32, u32)> {
        (0..n).flat_map(|n| [(n, n + 1), (n, n + 1)]).collect()
    }

    #[test]
    fn a_deep_assembly_and_a_wide_one_are_gone_through_once() {
        // 200,000 deep: no recursion. 2⁶⁰ ways down through 60 pairs: each entity once.
        let mut deep: Vec<(u32, u32)> = (0..200_000).map(|n| (n, n + 1)).collect();
        assert_eq!(assembly(&deep).holds_itself(), None);
        assert_eq!(assembly(&deep).places(), 200_001);
        assert_eq!(assembly(&doubling(60)).holds_itself(), None);
        deep.push((200_000, 100_000));
        assert_eq!(assembly(&deep).holds_itself(), Some(100_000));
    }

    #[test]
    fn places_are_counted_one_for_each_way_down() {
        assert_eq!(assembly(&[]).places(), 0);
        // One that holds one; the same twice; a diamond, whose foot is come to by two ways;
        // and two tops that share a part.
        assert_eq!(assembly(&[(1, 2)]).places(), 2);
        assert_eq!(assembly(&[(1, 2), (1, 2)]).places(), 3);
        assert_eq!(assembly(&[(1, 2), (1, 3), (2, 4), (3, 4)]).places(), 5);
        assert_eq!(assembly(&[(1, 3), (2, 3)]).places(), 4);
        // Whatever the entities' order: a part that comes before what holds it.
        assert_eq!(assembly(&[(9, 5), (9, 5), (5, 1), (5, 1)]).places(), 7);
        // Doubled n times over, 2ⁿ⁺¹ − 1; and past 64 bits, the most they hold.
        for n in [1, 10, 40, 62] {
            assert_eq!(assembly(&doubling(n)).places(), (1 << (n + 1)) - 1);
        }
        assert_eq!(assembly(&doubling(64)).places(), u64::MAX);
        assert_eq!(assembly(&doubling(500)).places(), u64::MAX);
    }

    #[test]
    fn an_assembly_of_a_hundred_thousand_places_is_read_and_one_more_isnt() {
        assert_eq!(MAX_STEP_PLACES, 100_000);
        // One that holds so many parts.
        let of = |parts: u32| -> Vec<(u32, u32)> { (1..=parts).map(|n| (0, n)).collect() };
        assert_eq!(assembly(&of(99_999)).fault(), None);
        assert_eq!(
            assembly(&of(100_000)).fault(),
            Some(StepFault::TooManyPlaces { places: 100_001 })
        );
        // One that holds itself is that, whatever it comes to.
        let mut ring = of(100_000);
        ring.push((7, 0));
        assert_eq!(
            assembly(&ring).fault(),
            Some(StepFault::HoldsItself { entity: 0 })
        );
    }

    const MM: StepUnits = StepUnits {
        representation: 0,
        length: 1.0,
        angle: 1.0,
        places: false,
    };

    /// The fault of `units`, of an assembly that `holds` so, whose solids are 90 and past, each
    /// representation in `angles` stating one at the entity beside it.
    fn units(
        holds: &[(u32, u32)],
        units: &[StepUnits],
        angles: &[(u32, u32)],
    ) -> Option<StepFault> {
        let mut solids: Vec<u32> = holds
            .iter()
            .map(|hold| hold.1)
            .filter(|&n| n >= 90)
            .collect();
        solids.dedup();
        let found = |representation: u32| {
            let at = angles.iter().find(|angle| angle.0 == representation);
            Ok::<u32, Infallible>(at.map_or(0, |angle| angle.1))
        };
        match assembly(holds).units_fault(units, &solids, found) {
            Ok(fault) => fault,
            Err(never) => match never {},
        }
    }

    #[test]
    fn a_representation_of_solids_needs_a_length_unit_of_a_size_one_has() {
        // 10 holds the solid 90; 20 holds nothing.
        let holds = [(10, 90)];
        let of = |representation: u32, length: f64| {
            units(
                &holds,
                &[StepUnits {
                    representation,
                    length,
                    ..MM
                }],
                &[],
            )
        };
        for length in [1.0, 25.4, 1000.0, 1e-7, 1e7] {
            assert_eq!(of(10, length), None);
        }
        assert_eq!(of(10, 0.0), Some(StepFault::NoLengthUnit { entity: 10 }));
        assert_eq!(of(20, 0.0), None);
        for millimetres in [-1.0, 0.99e-7, 1.01e7, 1e300, f64::INFINITY] {
            assert_eq!(
                of(10, millimetres),
                Some(StepFault::LengthUnit {
                    entity: 10,
                    millimetres
                })
            );
            assert_eq!(of(20, millimetres), None);
        }
        assert!(matches!(
            of(10, f64::NAN),
            Some(StepFault::LengthUnit { entity: 10, millimetres }) if millimetres.is_nan()
        ));
    }

    #[test]
    fn a_representation_a_mapped_item_reaches_a_solid_through_needs_its_unit_too() {
        // 10 maps 20, which holds the solid.
        let bare = StepUnits {
            representation: 10,
            length: 0.0,
            ..MM
        };
        assert_eq!(
            units(&[(10, 20), (20, 90)], &[bare], &[]),
            Some(StepFault::NoLengthUnit { entity: 10 })
        );
    }

    #[test]
    fn a_representation_that_places_a_part_needs_a_length_unit_if_a_solid_is_below() {
        // The product 1 has the representation 11 and uses 2, whose own, 12, holds a solid; the
        // product 3 has 13 and uses 4, whose own, 14, holds none.
        let holds = [(1, 11), (1, 2), (2, 12), (12, 90), (3, 13), (3, 4), (4, 14)];
        let of = |representation: u32, places: bool| {
            let bare = StepUnits {
                representation,
                length: 0.0,
                angle: 0.0,
                places,
            };
            // It takes no angle, whatever it holds.
            units(&holds, &[bare], &[(11, 5), (13, 5)])
        };
        assert_eq!(of(11, true), Some(StepFault::NoLengthUnit { entity: 11 }));
        assert_eq!(of(11, false), None);
        assert_eq!(of(13, true), None);
        // One that's in no product.
        assert_eq!(of(50, true), Some(StepFault::NoLengthUnit { entity: 50 }));
        assert_eq!(of(50, false), None);
        // With its length unit it needs no angle's.
        let lengths = StepUnits {
            representation: 11,
            angle: 0.0,
            places: true,
            ..MM
        };
        assert_eq!(units(&holds, &[lengths], &[(11, 5)]), None);
    }

    #[test]
    fn an_angle_unit_is_needed_only_where_an_angle_is_stated() {
        let holds = [(10, 90), (20, 91)];
        let of = |representation: u32, angle: f64| {
            units(
                &holds,
                &[StepUnits {
                    representation,
                    angle,
                    ..MM
                }],
                &[(10, 33)],
            )
        };
        // Radians, degrees, a whole turn, and the ends of what's taken.
        for angle in [
            1.0,
            0.017_453_292_519_943_295,
            std::f64::consts::TAU,
            1e-7,
            7.0,
        ] {
            assert_eq!(of(10, angle), None);
        }
        assert_eq!(
            of(10, 0.0),
            Some(StepFault::NoAngleUnit {
                entity: 10,
                angle: 33
            })
        );
        for radians in [-1.0, 0.99e-7, 7.01, f64::INFINITY] {
            assert_eq!(
                of(10, radians),
                Some(StepFault::AngleUnit {
                    entity: 10,
                    radians
                })
            );
        }
        // 20 states none.
        assert_eq!(of(20, 0.0), None);
        assert_eq!(of(20, 1e300), None);
    }

    #[test]
    fn the_first_of_the_units_at_fault_is_said_and_a_failed_search_is_an_error() {
        let holds = [(10, 90), (20, 91)];
        let bare = |representation: u32| StepUnits {
            representation,
            length: 0.0,
            ..MM
        };
        assert_eq!(
            units(&holds, &[MM, bare(20), bare(10)], &[]),
            Some(StepFault::NoLengthUnit { entity: 20 })
        );
        let turned = StepUnits {
            representation: 10,
            angle: 0.0,
            ..MM
        };
        assert_eq!(
            assembly(&holds).units_fault(&[turned], &[90, 91], |_| Err("OCCT threw")),
            Err("OCCT threw")
        );
    }

    /// An operator that places two solids, right-handed and unscaled.
    fn operator() -> StepOperator {
        StepOperator {
            entity: 88,
            unmade: false,
            scale: 1.0,
            given: [true; 3],
            axes: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            solids: 2,
        }
    }

    #[test]
    fn a_placement_occt_makes_as_its_stated_is_taken() {
        assert_eq!(operator_fault(&operator()), None);
        for change in [
            // Turned half round about x, z down with it: no mirror.
            StepOperator {
                axes: [1.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, -1.0],
                ..operator()
            },
            // Axes of other lengths, and not quite square, say a hand all the same.
            StepOperator {
                axes: [3.0, 0.0, 0.0, 0.1, 0.5, 0.0, 0.0, 0.0, 1e-3],
                ..operator()
            },
            // None given, whatever the rest holds.
            StepOperator {
                given: [false; 3],
                axes: [0.0; 9],
                ..operator()
            },
            StepOperator {
                scale: 1.0 + 4e-15,
                ..operator()
            },
        ] {
            assert_eq!(operator_fault(&change), None);
        }
    }

    #[test]
    fn a_placement_occt_wouldnt_make_as_its_stated_is_refused_if_it_places_a_solid() {
        let refused = |change: StepOperator, fault: StepFault| {
            assert_eq!(operator_fault(&change), Some(fault));
            let nothing = StepOperator {
                solids: 0,
                ..change
            };
            assert_eq!(operator_fault(&nothing), None);
        };
        for scale in [2.0, 0.0, -1.0, 1.0 + 1e-12, f64::INFINITY] {
            refused(
                StepOperator {
                    scale,
                    ..operator()
                },
                StepFault::Scales { entity: 88, scale },
            );
        }
        let nan = StepOperator {
            scale: f64::NAN,
            ..operator()
        };
        assert!(matches!(
            operator_fault(&nan),
            Some(StepFault::Scales { entity: 88, .. })
        ));
        // Mirrored in each axis's plane, and scaled too.
        for k in 0..3 {
            let mut mirrored = operator();
            mirrored.axes[4 * k] = -1.0;
            mirrored.scale = 2.0;
            refused(mirrored, StepFault::Mirrors { entity: 88 });
        }
        // Each axis left out, and each two; two along one line; and one of no length.
        for given in [
            [false, true, true],
            [true, false, true],
            [true, true, false],
            [true, false, false],
            [false, true, false],
            [false, false, true],
        ] {
            refused(
                StepOperator {
                    given,
                    ..operator()
                },
                StepFault::AxesUnsaid { entity: 88 },
            );
        }
        for axes in [
            [1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            [f64::NAN, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        ] {
            refused(
                StepOperator { axes, ..operator() },
                StepFault::AxesUnsaid { entity: 88 },
            );
        }
        // By nothing OCCT knows, whatever the rest holds.
        refused(
            StepOperator {
                unmade: true,
                ..operator()
            },
            StepFault::NoFrames { entity: 88 },
        );
    }

    #[test]
    fn every_entity_a_fault_names_is_made_the_files_own_number() {
        // The file's numbers are 1000 past the model's.
        let numbered = |fault: StepFault| {
            by_number(fault, |index| Ok::<u32, Infallible>(1000 + index))
                .unwrap_or_else(|never| match never {})
        };
        let of = |entity: u32| {
            [
                StepFault::FarPoint { entity, value: 2e9 },
                StepFault::HoldsItself { entity },
                StepFault::NoLengthUnit { entity },
                StepFault::LengthUnit {
                    entity,
                    millimetres: 1e9,
                },
                StepFault::AngleUnit {
                    entity,
                    radians: 9.0,
                },
                StepFault::Scales { entity, scale: 2.0 },
                StepFault::Mirrors { entity },
                StepFault::AxesUnsaid { entity },
                StepFault::NoFrames { entity },
                StepFault::NoAngleUnit {
                    entity,
                    angle: entity + 1,
                },
            ]
        };
        for (fault, want) in of(5).into_iter().zip(of(1005)) {
            assert_eq!(numbered(fault), want);
        }
        for fault in [
            StepFault::NotStep,
            StepFault::TooManyPlaces { places: 5 },
            StepFault::TooManySolids { solids: 5 },
            StepFault::Unnumbered,
        ] {
            assert_eq!(numbered(fault.clone()), fault);
        }
        assert_eq!(
            by_number(StepFault::HoldsItself { entity: 5 }, |_| Err("OCCT threw")),
            Err("OCCT threw")
        );
    }
}
