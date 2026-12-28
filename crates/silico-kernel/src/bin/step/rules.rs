//! What a STEP file is refused for before any of it is transferred (docs/ports/step-import.md,
//! *The worker*), decided from the facts OCCT's reader gives of it: what it couldn't take of what
//! a solid rests on, an assembly that holds itself, one with too many ways down it, a part placed
//! by a shape that's no part's, a unit that's missing or no unit, and a solid of two. (Where its
//! solids stand, and what keeps that from being known, is [`super::places`]'s.) Entities are by
//! their index in the reader's model, and a fault's are made the file's own numbers last
//! ([`by_number`]).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use silico_protocol::{
    MAX_LENGTH, MAX_STEP_PLACES, MAX_STEP_SOLIDS, MAX_STEP_TOLERANCE, STEP_ANGLE_UNITS,
    STEP_LENGTH_UNITS, SolidFault, StepFault,
};

use crate::ffi::{StepBetween, StepLink, StepNote, StepUnits, StepWay};

/// How far apart two units may be and be one, as a part of the first: a rounding of it.
const ONE_UNIT: f64 = 1e-9;

/// What a note OCCT made as it read the file, of the file itself or of what a solid rests on,
/// refuses it for, if anything. Of the file: a reference to nothing, a number given twice, or
/// a statement passed by, since any solid may rest on it; its header states nothing Silico
/// reads. Of an entity: all but what leaves a solid whole, a name that isn't text, a whole
/// number written as another, and a unit's dimensions and what kind of curve or surface a
/// B-spline's is or its knots are, which OCCT makes nothing of; and what is looked for itself, a
/// representation's context and the units among a context's ([`Reached::units_fault`]). An
/// item OCCT doesn't know in a plain `SHAPE_REPRESENTATION` may be a drawing's, so it's let by, and
/// named if it's a solid by its kind ([`super::uses::Stated::owed`]); a solid's own kinds of
/// representation hold no such thing, and none holds nothing at all.
pub(super) fn note_fault(note: &StepNote) -> Option<StepFault> {
    let StepNote {
        entity,
        kind,
        sort,
        said,
    } = note;
    let of = |parameter: &str| said.contains(&format!("({parameter})"));
    let what = said.clone();
    if *entity == 0 {
        return [
            "Unresolved Reference",
            "Ident defined SEVERAL TIMES",
            "Undefined Parsing",
        ]
        .iter()
        .any(|damage| sort.starts_with(damage))
        .then_some(StepFault::Damaged { what });
    }
    let whole = sort.ends_with(" not a quoted String")
        || sort.ends_with(" was rounded")
        || [
            "context_of_items",
            "dimensions",
            "units",
            "unit",
            "curve_form",
            "surface_form",
            "knot_spec",
        ]
        .into_iter()
        .any(of)
        || ["b_spline_curve_form", "b_spline_surface_form", "knot_type"]
            .into_iter()
            .any(|name| said.starts_with(&format!("Enumeration {name} ")))
        || (kind == "StepShape_ShapeRepresentation"
            && of("representation_item")
            && sort.ends_with(" has illegal type"));
    (!whole).then_some(StepFault::Unread {
        entity: *entity,
        what,
    })
}

/// A placement, and the representations its frames are measured in, as a [`StepLink`] has them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Placement {
    pub(super) entity: u32,
    pub(super) from: u32,
    pub(super) to: u32,
}

impl Placement {
    pub(super) fn of(link: &StepLink) -> Self {
        Self {
            entity: link.by,
            from: link.from,
            to: link.to,
        }
    }
}

/// What OCCT reads a file's solids by, going down it from the parts nothing uses (`roots`): each
/// entity over a solid that it comes to, and each placement it goes by.
#[derive(Debug, Default)]
pub(super) struct Reached {
    pub(super) roots: BTreeSet<u32>,
    pub(super) entities: BTreeSet<u32>,
    pub(super) placements: BTreeSet<Placement>,
}

/// What holds what in a file, as OCCT goes from one to the other: parts, representations, and
/// solids.
#[derive(Debug, Default)]
pub(super) struct Assembly {
    /// Each entity that holds any, and its links to those it holds, one for each time.
    held: BTreeMap<u32, Vec<StepLink>>,
    /// Each held, and those that hold it.
    holders: BTreeMap<u32, Vec<u32>>,
    /// Those with a solid the file states somewhere below them, and the solids.
    over: BTreeSet<u32>,
    solids: BTreeSet<u32>,
}

impl Assembly {
    pub(super) fn new(links: Vec<StepLink>, solids: &[u32]) -> Self {
        let mut all = Self {
            over: solids.iter().copied().collect(),
            solids: solids.iter().copied().collect(),
            ..Self::default()
        };
        for link in links {
            all.held.entry(link.holder).or_default().push(link);
            all.holders.entry(link.held).or_default().push(link.holder);
        }
        let mut next = solids.to_vec();
        while let Some(at) = next.pop() {
            for &holder in all.holders.get(&at).into_iter().flatten() {
                if all.over.insert(holder) {
                    next.push(holder);
                }
            }
        }
        all
    }

    pub(super) fn is_solid(&self, entity: u32) -> bool {
        self.solids.contains(&entity)
    }

    /// Whether a solid is somewhere below `entity`, or it's one.
    pub(super) fn is_over_a_solid(&self, entity: u32) -> bool {
        self.over.contains(&entity)
    }

    /// The links the file states that lead to a solid, from any entity, in their holders' order.
    fn stated(&self) -> impl Iterator<Item = &StepLink> {
        self.held.keys().flat_map(|&at| self.down(at))
    }

    /// The same, from `at`.
    pub(super) fn down(&self, at: u32) -> impl Iterator<Item = &StepLink> {
        self.held
            .get(&at)
            .into_iter()
            .flatten()
            .filter(|link| link.way != StepWay::Unsaid && self.over.contains(&link.held))
    }

    /// Every link that leads to no solid.
    pub(super) fn bare(&self) -> impl Iterator<Item = &StepLink> {
        self.held
            .values()
            .flatten()
            .filter(|link| !self.over.contains(&link.held))
    }

    /// The entities over a solid that nothing holds, by the file's own account.
    pub(super) fn tops(&self) -> Vec<u32> {
        let held: BTreeSet<u32> = self.stated().map(|link| link.held).collect();
        self.held
            .keys()
            .copied()
            .filter(|top| !held.contains(top) && self.down(*top).next().is_some())
            .collect()
    }

    /// What OCCT comes to from `roots`, the parts nothing uses: what the file puts somewhere, and
    /// a part placed for another, whose solids are read too, wherever they belong; but not a part
    /// used and not placed, nor a view in no part of a part's shape, whose units and placements
    /// no solid is read by.
    pub(super) fn reached(&self, roots: &[u32]) -> Reached {
        let mut all = Reached {
            roots: roots.iter().copied().collect(),
            ..Reached::default()
        };
        let mut next = roots.to_vec();
        while let Some(at) = next.pop() {
            if !self.over.contains(&at) || !all.entities.insert(at) {
                continue;
            }
            let held = self.held.get(&at).into_iter().flatten();
            for link in held.filter(|link| self.over.contains(&link.held)) {
                match link.way {
                    StepWay::Within | StepWay::Own | StepWay::Unsaid => {}
                    StepWay::Placed | StepWay::Backwards => {
                        all.placements.insert(Placement::of(link));
                    }
                    _ => continue,
                }
                next.push(link.held);
            }
        }
        all
    }

    /// The shapes of the part `part` that a frame among their items would move, those with a
    /// solid in them.
    pub(super) fn shapes_of(&self, part: u32) -> impl Iterator<Item = u32> {
        self.down(part)
            .filter(|link| link.way == StepWay::Own)
            .map(|link| link.held)
    }

    /// What keeps OCCT from going down it, if anything: that it holds itself, comes to more
    /// than [`MAX_STEP_PLACES`] places, or uses a part by the place of a shape that's no part's,
    /// a solid in one or the other, or that isn't a part's alone, which brings the worker down
    /// whatever's in them.
    pub(super) fn fault(&self) -> Option<StepFault> {
        if let Some(entity) = self.holds_itself() {
            return Some(StepFault::HoldsItself { entity });
        }
        let places = self.places();
        if places > MAX_STEP_PLACES {
            return Some(StepFault::TooManyPlaces { places });
        }
        self.held
            .values()
            .flatten()
            .filter(|link| match link.way {
                StepWay::Lost => self.over.contains(&link.held) || self.over.contains(&link.from),
                StepWay::Untold => true,
                _ => false,
            })
            .map(|link| link.by)
            .min()
            .map(|entity| StepFault::NoPart { entity })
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
                    .map(|link| link.held);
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
            for link in self.held.get(&at).into_iter().flatten() {
                let there = ways.entry(link.held).or_default();
                *there = there.saturating_add(here);
                if let Some(left) = waiting.get_mut(&link.held) {
                    *left -= 1;
                    if *left == 0 {
                        next.push_back(link.held);
                    }
                }
            }
        }
        places
    }
}

impl Reached {
    /// The first of the file's `units` a solid would be read wrong by, if any: a length unit
    /// that's missing, or one of two, or not of metres, or no size of one, for a representation of
    /// solids or one that measures a placement one stands by; such an angle unit, where `angle_in` finds an entity of the
    /// representation that states an angle (0 for none); or, of what the solids of two are both
    /// made of (`shared`), two units of length, or of angle where one is stated in it, since OCCT
    /// keeps it as it read it first.
    pub(super) fn units_fault<E>(
        &self,
        units: &[StepUnits],
        shared: &[StepBetween],
        mut angle_in: impl FnMut(u32) -> Result<u32, E>,
    ) -> Result<Option<StepFault>, E> {
        let measures: BTreeSet<u32> = self
            .placements
            .iter()
            .flat_map(|one| [one.from, one.to])
            .collect();
        for one in units {
            let entity = one.representation;
            let reads = self.entities.contains(&entity);
            if !reads && !measures.contains(&entity) {
                continue;
            }
            if one.length == 0.0 {
                return Ok(Some(StepFault::NoLengthUnit { entity }));
            }
            if !one.length_is_clear {
                return Ok(Some(StepFault::UnclearUnit { entity }));
            }
            if !within(one.length, STEP_LENGTH_UNITS) {
                return Ok(Some(StepFault::LengthUnit {
                    entity,
                    millimetres: one.length,
                }));
            }
            if !reads || (one.angle_is_clear && within(one.angle, STEP_ANGLE_UNITS)) {
                continue;
            }
            let angle = angle_in(entity)?;
            if angle == 0 {
                continue;
            }
            return Ok(Some(if one.angle == 0.0 {
                StepFault::NoAngleUnit { entity, angle }
            } else if !one.angle_is_clear {
                StepFault::UnclearUnit { entity }
            } else {
                StepFault::AngleUnit {
                    entity,
                    radians: one.angle,
                }
            }));
        }
        let units: BTreeMap<u32, &StepUnits> =
            units.iter().map(|one| (one.representation, one)).collect();
        let of = |representation: u32| units.get(&representation);
        for both in shared {
            let (Some(one), Some(other)) = (of(both.first), of(both.second)) else {
                continue;
            };
            let differ = |a: f64, b: f64| (a - b).abs() > ONE_UNIT * a;
            if differ(one.length, other.length)
                || (differ(one.angle, other.angle) && angle_in(both.entity)? != 0)
            {
                return Ok(Some(StepFault::TwoUnits {
                    entity: both.entity,
                }));
            }
        }
        Ok(None)
    }
}

/// Whether `size` is from the least to the greatest; what isn't a number isn't.
fn within(size: f64, [least, most]: [f64; 2]) -> bool {
    (least..=most).contains(&size)
}

/// The fault of a file that comes to more solids than are read, if it does: `all` by OCCT's
/// count, `placed` of them each at a place of its own. One a drawing brings again where it stands
/// is the same solid, so they're counted placed; but past the places an assembly may have, none
/// was gone through to be.
pub(super) fn too_many(all: u64, placed: u32) -> Option<StepFault> {
    let solids = if all > MAX_STEP_PLACES {
        all
    } else {
        u64::from(placed)
    };
    (solids > u64::from(MAX_STEP_SOLIDS)).then_some(StepFault::TooManySolids { solids })
}

/// The fault of a solid whose loosest element has this `tolerance`, in mm, if it's looser than
/// healing makes one.
pub(super) fn too_loose(tolerance: f64) -> Option<SolidFault> {
    (tolerance > MAX_STEP_TOLERANCE).then_some(SolidFault::Tolerance { tolerance })
}

/// How far out a solid reaches, if it's past a kilometre: by `itself`, asked only where its
/// shape's box, which reaches `boxed` there, is past one, since the box may reach further.
pub(super) fn too_far<E>(
    boxed: f64,
    itself: impl FnOnce() -> Result<Option<f64>, E>,
) -> Result<Option<f64>, E> {
    let is_past = |&reach: &f64| reach > MAX_LENGTH;
    if !is_past(&boxed) {
        return Ok(None);
    }
    Ok(itself()?.filter(is_past))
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
        | StepFault::UnclearUnit { entity }
        | StepFault::LengthUnit { entity, .. }
        | StepFault::AngleUnit { entity, .. }
        | StepFault::Scales { entity, .. }
        | StepFault::Mirrors { entity }
        | StepFault::AxesUnsaid { entity }
        | StepFault::NoFrames { entity }
        | StepFault::NoPart { entity }
        | StepFault::TwoUnits { entity }
        | StepFault::Misplaced { entity, .. }
        | StepFault::Repeated { entity } => *entity = number(*entity)?,
        // The last by the file's own number already: it may be none of the model's.
        StepFault::NotStep
        | StepFault::Damaged { .. }
        | StepFault::Unaccounted { .. }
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

    /// One that holds another where it was drawn.
    fn link(holder: u32, held: u32) -> StepLink {
        StepLink {
            holder,
            held,
            way: StepWay::Within,
            by: 0,
            from: 0,
            to: 0,
            used: 0,
        }
    }

    /// One that places another by `by`, from the frame of `from` to that of `to`.
    fn places(holder: u32, held: u32, [by, from, to]: [u32; 3]) -> StepLink {
        StepLink {
            way: StepWay::Placed,
            by,
            from,
            to,
            ..link(holder, held)
        }
    }

    /// An assembly that holds so, whose solids are 90 to 999.
    fn linked(links: Vec<StepLink>) -> Assembly {
        let solids: BTreeSet<u32> = links
            .iter()
            .map(|link| link.held)
            .filter(|&held| (90..1000).contains(&held))
            .collect();
        Assembly::new(links, &solids.into_iter().collect::<Vec<_>>())
    }

    fn assembly(holds: &[(u32, u32)]) -> Assembly {
        linked(holds.iter().map(|&(a, b)| link(a, b)).collect())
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

    /// A part (1) with the shape 11 that uses another (2), whose shape 12 holds the solid 90, by
    /// the placement 50 and by the shape of a part that's none of them; and one (3) of the shape
    /// 13 that uses 4, of no solid, by 51.
    fn a_part_that_uses_another() -> Vec<StepLink> {
        let own = |part, shape| StepLink {
            way: StepWay::Own,
            ..link(part, shape)
        };
        vec![
            own(1, 11),
            places(1, 2, [50, 12, 11]),
            StepLink {
                way: StepWay::Unsaid,
                ..link(1, 6)
            },
            own(2, 12),
            link(12, 90),
            own(3, 13),
            places(3, 4, [51, 14, 13]),
            own(4, 14),
            own(6, 16),
            link(16, 91),
        ]
    }

    #[test]
    fn whats_over_a_solid_is_gone_down_by_what_the_file_says() {
        let all = linked(a_part_that_uses_another());
        let down = |at: u32| -> Vec<u32> { all.down(at).map(|link| link.held).collect() };
        // To the solid, but not to the part OCCT places instead, nor to the shape that holds
        // none.
        assert_eq!(down(1), [2]);
        assert_eq!(down(2), [12]);
        assert_eq!(down(12), [90]);
        assert!(down(3).is_empty() && down(77).is_empty());
        // Nothing the file says holds 1 or 6; 3 has no solid.
        assert_eq!(all.tops(), [1, 6]);
        assert_eq!((all.is_solid(90), all.is_solid(12)), (true, false));
        // A part's own shapes with a solid in them, and the placements one stands by.
        assert_eq!(all.shapes_of(2).collect::<Vec<_>>(), [12]);
        assert_eq!(all.shapes_of(1).count(), 0);
    }

    #[test]
    fn what_occt_comes_to_is_what_the_file_places_below_a_part_nothing_uses() {
        // Besides: 12 seen by 53 in a shape of no part; 2 used by 7, a root, and not placed; 4,
        // of no solid, used by 1 as well; and 8, that nothing says is a root.
        let mut links = a_part_that_uses_another();
        links.extend([
            places(30, 12, [53, 12, 30]),
            StepLink {
                way: StepWay::Nowhere,
                ..link(7, 2)
            },
            places(1, 4, [54, 14, 11]),
            link(8, 12),
        ]);
        let all = linked(links);
        let reached = all.reached(&[1, 3, 7]);
        assert_eq!(reached.roots, BTreeSet::from([1, 3, 7]));
        // Not 11 nor 3, over no solid; but 6, that OCCT places for 2, and what's in it.
        assert_eq!(
            reached.entities,
            BTreeSet::from([1, 2, 6, 7, 12, 16, 90, 91])
        );
        let used = Placement {
            entity: 50,
            from: 12,
            to: 11,
        };
        assert_eq!(reached.placements, BTreeSet::from([used]));
        assert_eq!(all.reached(&[]).entities, BTreeSet::new());
        assert!(all.is_over_a_solid(90) && all.is_over_a_solid(30) && !all.is_over_a_solid(3));
    }

    #[test]
    fn a_use_by_a_shape_thats_no_parts_is_refused_where_a_solid_is_in_either() {
        // The use 70 of the part 2, by the shape 21.
        let lost = |used: u32, shape: u32| {
            let lost = StepLink {
                way: StepWay::Lost,
                by: 70,
                from: shape,
                ..link(1, used)
            };
            linked(vec![
                lost,
                link(2, 12),
                link(12, 90),
                link(3, 13),
                link(21, 91),
            ])
            .fault()
        };
        let refused = Some(StepFault::NoPart { entity: 70 });
        assert_eq!(lost(2, 22), refused);
        assert_eq!(lost(3, 21), refused);
        assert_eq!(lost(3, 22), None);
        // The first of two.
        let two = [80, 70].map(|by| StepLink {
            way: StepWay::Lost,
            by,
            ..link(by, 12)
        });
        let two = two.into_iter().chain([link(12, 90)]).collect();
        assert_eq!(linked(two).fault(), refused);
        // One OCCT would crash on, with no solid anywhere.
        let untold = StepLink {
            way: StepWay::Untold,
            by: 70,
            from: 22,
            ..link(1, 3)
        };
        assert_eq!(linked(vec![untold]).fault(), refused);
    }

    const MM: StepUnits = StepUnits {
        representation: 0,
        length: 1.0,
        angle: 1.0,
        length_is_clear: true,
        angle_is_clear: true,
    };

    /// The fault of `units`, of an assembly linked so whose every top is a part nothing uses,
    /// each entity in `angles` stating one at the entity beside it.
    fn units(links: &[StepLink], units: &[StepUnits], angles: &[(u32, u32)]) -> Option<StepFault> {
        units_of(links, units, &[], angles)
    }

    /// The same, `shared` between its representations' solids.
    fn units_of(
        links: &[StepLink],
        units: &[StepUnits],
        shared: &[StepBetween],
        angles: &[(u32, u32)],
    ) -> Option<StepFault> {
        let found = |entity: u32| {
            let at = angles.iter().find(|angle| angle.0 == entity);
            Ok::<u32, Infallible>(at.map_or(0, |angle| angle.1))
        };
        let all = linked(links.to_vec());
        match all.reached(&all.tops()).units_fault(units, shared, found) {
            Ok(fault) => fault,
            Err(never) => match never {},
        }
    }

    #[test]
    fn a_solid_of_two_units_is_refused_and_of_one_in_two_contexts_isnt() {
        // 90 is in 10 and in 20, which it's reached from second.
        let holds = [link(10, 90), link(20, 90)];
        let shared = StepBetween {
            entity: 90,
            first: 10,
            second: 20,
        };
        let both = |first: [f64; 2], second: [f64; 2], stated: &[(u32, u32)]| {
            let two =
                [(10, first), (20, second)].map(|(representation, [length, angle])| StepUnits {
                    representation,
                    length,
                    angle,
                    ..MM
                });
            units_of(&holds, &two, &[shared], stated)
        };
        let of = |second: [f64; 2], stated: &[(u32, u32)]| both([25.4, 1.0], second, stated);
        let refused = Some(StepFault::TwoUnits { entity: 90 });
        assert_eq!(of([25.4, 1.0], &[(90, 33)]), None);
        // An inch by another rounding, and one a millionth longer.
        assert_eq!(of([25.4 * (1.0 + 0.9e-9), 1.0], &[]), None);
        assert_eq!(of([25.4 * (1.0 + 1e-6), 1.0], &[]), refused);
        // As far apart as one unit may be, 1e-9 of the first, which is 4,503,600 of its last
        // digits (2⁻⁵²) exactly; and one more.
        let [first, second] = [1.000_000_082_740_371, 1.000_000_081_740_371];
        assert_eq!(first - second, 4_503_600.0 * f64::EPSILON);
        assert_eq!(first - second, ONE_UNIT * first);
        assert_eq!(both([first, 1.0], [second, 1.0], &[]), None);
        let further = second.next_down();
        assert_eq!(both([first, 1.0], [further, 1.0], &[]), refused);
        assert_eq!(of([1.0, 1.0], &[]), refused);
        // In degrees, where what they share states an angle, and not where only the first or the
        // second does, of its own.
        assert_eq!(of([25.4, 0.0175], &[(90, 33)]), refused);
        assert_eq!(of([25.4, 0.0175], &[(10, 33), (20, 33)]), None);
    }

    #[test]
    fn what_comes_is_too_many_too_loose_or_too_far_only_past_its_limit() {
        // 1,000 solids at places of their own, however many times over a drawing brings them, up
        // to the 100,000 that are gone through; past those, none has a place to be counted by.
        for (all, placed, solids) in [
            (1000, 1000, None),
            (1001, 1001, Some(1001)),
            (100_000, 1000, None),
            (100_000, 1001, Some(1001)),
            (100_001, 0, Some(100_001)),
        ] {
            let fault = solids.map(|solids| StepFault::TooManySolids { solids });
            assert_eq!(too_many(all, placed), fault, "{all} {placed}");
        }
        // Healing loosens one as far as 1 mm, and may leave it there.
        assert_eq!(too_loose(1.0), None);
        let tolerance = 1.0_f64.next_up();
        assert_eq!(
            too_loose(tolerance),
            Some(SolidFault::Tolerance { tolerance })
        );
        // Within a kilometre by its box, it isn't measured, whatever that would say; and past
        // one by its box alone, it's within.
        let past = 1e6_f64.next_up();
        for (boxed, itself, far) in [
            (1e6, Some(past), None),
            (past, Some(1e6), None),
            (past, Some(past), Some(past)),
            (past, None, None),
        ] {
            let found = too_far(boxed, || Ok::<_, Infallible>(itself));
            assert_eq!(found, Ok(far), "{boxed} {itself:?}");
        }
        assert_eq!(too_far(past, || Err("unread")), Err("unread"));
    }

    #[test]
    fn a_view_in_no_part_of_a_parts_shape_needs_no_unit() {
        // 2 is a part of the shape 12, which 30, no part's, maps by 53.
        let all = linked(vec![
            StepLink {
                way: StepWay::Own,
                ..link(2, 12)
            },
            link(12, 90),
            places(30, 12, [53, 12, 30]),
        ]);
        let bare = |representation: u32| StepUnits {
            representation,
            length: 0.0,
            ..MM
        };
        let of = |representation: u32| {
            let found = |_| Ok::<u32, Infallible>(0);
            let reached = all.reached(&[2]);
            match reached.units_fault(&[bare(representation)], &[], found) {
                Ok(fault) => fault,
                Err(never) => match never {},
            }
        };
        assert_eq!(of(30), None);
        assert_eq!(of(12), Some(StepFault::NoLengthUnit { entity: 12 }));
    }

    #[test]
    fn a_representation_of_solids_needs_a_length_unit_of_a_size_one_has() {
        // 10 holds the solid 90; 20 holds nothing.
        let holds = [link(10, 90)];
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
    fn a_unit_that_isnt_clear_is_refused_where_something_is_measured_in_it() {
        // 10 holds the solid 90 and 20 holds 91; 30 holds nothing; and 10 states an angle.
        let holds = [link(10, 90), link(20, 91)];
        let of = |unclear: StepUnits| units(&holds, &[unclear], &[(10, 33)]);
        let refused = |entity: u32| Some(StepFault::UnclearUnit { entity });
        for (representation, length, angle) in [
            (10, refused(10), refused(10)),
            (20, refused(20), None),
            (30, None, None),
        ] {
            let one = StepUnits {
                representation,
                ..MM
            };
            let of_length = StepUnits {
                length_is_clear: false,
                ..one
            };
            let of_angle = StepUnits {
                angle_is_clear: false,
                ..one
            };
            assert_eq!((of(of_length), of(of_angle)), (length, angle));
        }
        // It's said of one that's missing that it is, whatever else was given.
        let none = StepUnits {
            representation: 10,
            length: 0.0,
            angle: 0.0,
            length_is_clear: false,
            angle_is_clear: false,
        };
        assert_eq!(of(none), Some(StepFault::NoLengthUnit { entity: 10 }));
        assert_eq!(
            of(StepUnits {
                length: 1.0,
                length_is_clear: true,
                ..none
            }),
            Some(StepFault::NoAngleUnit {
                entity: 10,
                angle: 33
            })
        );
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
            units(&[link(10, 20), link(20, 90)], &[bare], &[]),
            Some(StepFault::NoLengthUnit { entity: 10 })
        );
    }

    #[test]
    fn a_representation_that_places_a_part_needs_a_length_unit_if_a_solid_is_below() {
        let links = a_part_that_uses_another();
        let of = |representation: u32| {
            let bare = StepUnits {
                representation,
                length: 0.0,
                angle: 0.0,
                ..MM
            };
            // It takes no angle, whatever it holds.
            units(&links, &[bare], &[(11, 5), (13, 5)])
        };
        // The two that measure 2's place in 1; not those of the use of 4, which has no solid,
        // nor one in nothing.
        assert_eq!(of(11), Some(StepFault::NoLengthUnit { entity: 11 }));
        assert_eq!(of(12), Some(StepFault::NoLengthUnit { entity: 12 }));
        for other in [13, 14, 50] {
            assert_eq!(of(other), None, "{other}");
        }
        // With its length unit the one that only places needs no angle's.
        let lengths = StepUnits {
            representation: 11,
            angle: 0.0,
            ..MM
        };
        assert_eq!(units(&links, &[lengths], &[(11, 5)]), None);
    }

    #[test]
    fn an_angle_unit_is_needed_only_where_an_angle_is_stated() {
        let holds = [link(10, 90), link(20, 91)];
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
        let holds = [link(10, 90), link(20, 91)];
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
        let reached = linked(holds.to_vec()).reached(&[10, 20]);
        assert_eq!(
            reached.units_fault(&[turned], &[], |_| Err("OCCT threw")),
            Err("OCCT threw")
        );
    }

    fn note(entity: u32, kind: &str, sort: &str, said: &str) -> StepNote {
        StepNote {
            entity,
            kind: kind.to_owned(),
            sort: sort.to_owned(),
            said: said.to_owned(),
        }
    }

    #[test]
    fn a_file_that_doesnt_hold_together_is_refused_and_one_whose_header_is_odd_isnt() {
        // Each as OCCT 7.9.3 writes it (StepData_StepReaderData.cxx), and what NIST's and
        // FreeCAD's files have in their headers.
        for (sort, said) in [
            (
                "Unresolved Reference",
                "Unresolved Reference, Ent.Id.#18 Param.n0 2 (Id.#21)",
            ),
            (
                "Ident defined SEVERAL TIMES : #%d",
                "Ident defined SEVERAL TIMES : #18",
            ),
            (
                "Undefined Parsing",
                "Undefined Parsing: Line 31: Incorrect syntax",
            ),
        ] {
            let what = said.to_owned();
            assert_eq!(
                note_fault(&note(0, "", sort, said)),
                Some(StepFault::Damaged { what })
            );
        }
        let header = note(
            0,
            "",
            "Parameter n0.%d (%s) not a quoted String",
            "Parameter n0.7 (authorisation) not a quoted String",
        );
        assert_eq!(note_fault(&header), None);
    }

    #[test]
    fn what_a_solid_rests_on_is_refused_unread_but_for_what_leaves_it_whole() {
        let of = |kind: &str, sort: &str, said: &str| note_fault(&note(214, kind, sort, said));
        let missing = "Parameter n0.%d (%s) not an Entity";
        let other = "Parameter n0.%d (%s) : Entity has illegal type";
        for (kind, sort, said) in [
            (
                "StepGeom_Vector",
                "Parameter n0.%d (%s) not a Real",
                "Parameter n0.3 (magnitude) not a Real",
            ),
            (
                "StepRepr_ProductDefinitionShape",
                missing,
                "Parameter n0.3 (property_definition.definition) not an Entity",
            ),
            // A prefix misspelt, which OCCT reads as a metre.
            (
                "StepBasic_SiUnitAndLengthUnit",
                "Enumeration si_prefix has not an allowed value",
                "Enumeration si_prefix has not an allowed value",
            ),
            (
                "StepShape_AdvancedBrepShapeRepresentation",
                other,
                "Parameter n0.2 (representation_item) : Entity has illegal type",
            ),
            // Nothing where an item was: a solid's own reference, lost.
            (
                "StepShape_ShapeRepresentation",
                missing,
                "Parameter n0.4 (representation_item) not an Entity",
            ),
            // Another of a B-spline's than what kind it is.
            (
                "StepGeom_BSplineCurveWithKnots",
                "Parameter #%d (%s) is not an enumeration",
                "Parameter #4 (closed_curve) is not an enumeration",
            ),
        ] {
            let what = said.to_owned();
            assert_eq!(
                of(kind, sort, said),
                Some(StepFault::Unread { entity: 214, what })
            );
        }
        for (kind, sort, said) in [
            (
                "StepShape_AdvancedFace",
                "Parameter n0.%d (%s) not a quoted String",
                "Parameter n0.1 (name) not a quoted String",
            ),
            (
                "StepGeom_BSplineCurveWithKnots",
                "Parameter n0.%d (%s) was rounded",
                "Parameter n0.2 (degree) was rounded",
            ),
            (
                "StepBasic_ConversionBasedUnitAndLengthUnit",
                missing,
                "Parameter n0.1 (dimensions) not an Entity",
            ),
            (
                "StepShape_AdvancedBrepShapeRepresentation",
                missing,
                "Parameter n0.3 (context_of_items) not an Entity",
            ),
            (
                "StepRepr_GlobalUnitAssignedContext",
                other,
                "Parameter n0.2 (unit) : Entity has illegal type",
            ),
            (
                "StepShape_ShapeRepresentation",
                other,
                "Parameter n0.4 (representation_item) : Entity has illegal type",
            ),
            (
                "StepGeom_BSplineCurveWithKnots",
                "Enumeration b_spline_curve_form has not an allowed value",
                "Enumeration b_spline_curve_form has not an allowed value",
            ),
            (
                "StepGeom_BSplineSurfaceWithKnots",
                "Enumeration b_spline_surface_form has not an allowed value",
                "Enumeration b_spline_surface_form has not an allowed value",
            ),
            (
                "StepGeom_BSplineCurveWithKnots",
                "Parameter #%d (%s) is not an enumeration",
                "Parameter #9 (knot_spec) is not an enumeration",
            ),
            (
                "StepGeom_BSplineCurveWithKnots",
                "Parameter #%d (%s) is not an enumeration",
                "Parameter #4 (curve_form) is not an enumeration",
            ),
            (
                "StepGeom_BSplineSurfaceWithKnots",
                "Parameter #%d (%s) is not an enumeration",
                "Parameter #5 (surface_form) is not an enumeration",
            ),
        ] {
            assert_eq!(of(kind, sort, said), None, "{kind}: {said}");
        }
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
                StepFault::UnclearUnit { entity },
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
                StepFault::NoPart { entity },
                StepFault::TwoUnits { entity },
                StepFault::Misplaced {
                    entity,
                    came: [1.0, 2.0, 3.0],
                    put: None,
                },
                StepFault::Repeated { entity },
                StepFault::Unread {
                    entity,
                    what: "OCCT's words".to_owned(),
                },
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
            StepFault::Damaged {
                what: "Ident defined SEVERAL TIMES : #18".to_owned(),
            },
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
