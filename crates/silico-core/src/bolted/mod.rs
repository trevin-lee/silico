//! A bolted joint's strength (docs/design/bolted-joints.md, section 4): from its screw, its
//! washers, the plates it clamps, and what's said of its preload, loads, and temperatures,
//! how a load splits between the screw and the plates, what tightening leaves in them, and
//! each check of both. The formulas are docs/study/bolted-joints.md's section 2, cited here
//! by their row.
//!
//! No document is read here and no kernel asked: a joint's lengths and its plates' width
//! are its caller's, as [`stack`] and [`reach`] read them off the model's bodies, and so are
//! the words for what's said. A number that needs a strength, a modulus, an expansion, or a
//! preload left out isn't guessed: it's the [`Needs`] that say which, and every other number
//! stands. Settling alone is, at 5% of the preload where a modulus is missing, and each check
//! that rests on it says so ([`Assumes::SettlingGuessed`]).
//!
//! Forces are in newtons, lengths in millimetres, stresses in megapascals, so a give is in
//! mm/N. Lengths are whole nanometres until the one division that makes each a float, each
//! sum runs from the head, or, for what the nut squeezes, from the nut, the logarithm is the
//! `libm` crate's, and square roots and arithmetic are exact everywhere, so a joint's numbers
//! are the same bits on every platform (`tests/determinism/joint-reference.json`). They're
//! given unrounded: [`shown`] rounds one as a reader sees it, and a check is judged on that.

mod give;
pub mod hole;
pub mod reach;
#[cfg(test)]
mod reference;
pub mod stack;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::f64::consts::PI;

use silico_protocol::{MAX_LENGTH, round_significant};

use crate::document::Length;

/// A bolted joint at one screw, from the head to the nut or the tapped plate.
#[derive(Debug, Clone, PartialEq)]
pub struct Joint {
    pub screw: Screw,
    /// How far across the hole is where the head's side sits: the seat's inner edge.
    pub head_seat: Length,
    /// What the head's seat is sunk in, going out from it to the face the hole opens in: each
    /// part of its hole there, however wide or shallow, since which of them count as plate is
    /// worked out here, up to the first whose depth isn't the same all round, which is left out
    /// with all past it. None where the seat is that face.
    pub head_sunk: Vec<Recess>,
    pub head_washer: Option<Washer>,
    /// The plates clamped, from the head; a tapped plate isn't one of them.
    pub plates: Vec<Plate>,
    pub end: End,
    pub preload: Option<Preload>,
    /// Each a case of its own, never summed. With no preload nothing says what they do, and
    /// each check they'd have says it's wanted.
    pub loads: Vec<Load>,
    pub temperatures: Option<Temperatures>,
}

/// A thread's size: its nominal diameter and its pitch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Thread {
    pub diameter: Length,
    pub pitch: Length,
}

/// A screw with a cylinder head. Its strengths, as every strength here, are what they are at
/// 20 °C, however hot the joint is said to get.
#[derive(Debug, Clone, PartialEq)]
pub struct Screw {
    pub thread: Thread,
    /// The plain length under the head, with no thread.
    pub shank: Length,
    /// How far across the head bears.
    pub bearing_diameter: Length,
    pub proof_strength: Option<f64>,
    pub yield_strength: Option<f64>,
    pub tensile_strength: Option<f64>,
    pub shear_strength: Option<f64>,
    pub elastic_modulus: Option<f64>,
    /// Millionths per kelvin, as every expansion here.
    pub thermal_expansion: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Washer {
    pub inner_diameter: Length,
    pub outer_diameter: Length,
    pub thickness: Length,
    pub elastic_modulus: Option<f64>,
    pub thermal_expansion: Option<f64>,
}

/// A plate the screw clamps.
#[derive(Debug, Clone, PartialEq)]
pub struct Plate {
    /// What's clamped of it: under the head or the nut, only what's left below the seat.
    pub thickness: Length,
    /// Its hole's wall, across; a chamfer is left out.
    pub hole: Length,
    pub elastic_modulus: Option<f64>,
    pub thermal_expansion: Option<f64>,
    /// Read of the plate under the head and the one under a nut, and of no plate between.
    pub yield_strength: Option<f64>,
}

/// A part of a hole past the seat of a head or a nut: a counterbore, or the chamfer at its
/// mouth, as wide as it is at its widest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recess {
    pub across: Length,
    pub depth: Length,
}

/// What the screw turns into.
#[derive(Debug, Clone, PartialEq)]
pub enum End {
    /// A plate's own thread, of the screw's size, `engaged` as far as both have thread.
    Tapped {
        engaged: Length,
        /// How long the hole's wall is: as thick as the plate where it goes through.
        wall: Length,
        elastic_modulus: Option<f64>,
        shear_strength: Option<f64>,
    },
    Nut {
        /// As [`Joint::head_seat`], at the nut's side.
        seat: Length,
        /// As [`Joint::head_sunk`].
        sunk: Vec<Recess>,
        washer: Option<Washer>,
        bearing_diameter: Length,
        /// The load the nut is proved to, N.
        proof_load: Option<f64>,
        elastic_modulus: Option<f64>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Preload {
    /// How wide the plates are about the screw: as far as the force can spread in them, and
    /// no wider than twice the way from the axis to the nearest edge of a tapped plate's face.
    pub width: Length,
    /// The least way from the screw's axis to an edge of any part it goes through: the plates
    /// can press on each other no farther out.
    pub edge: Length,
    pub tightening: Tightening,
    /// How far the preload may be from its nominal, either way, as a proportion of it.
    pub scatter: f64,
    /// The friction between the plates.
    pub face_friction: f64,
    pub roughness: Roughness,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Tightening {
    Torque {
        /// N·mm.
        torque: f64,
        turned: Turned,
        thread_friction: f64,
        /// Under what's turned.
        head_friction: f64,
    },
    Force {
        /// N.
        force: f64,
        /// None if the screw is pulled and not turned.
        thread_friction: Option<f64>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turned {
    Head,
    Nut,
}

/// How rough the faces that meet are: Rz, µm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Roughness {
    Under10,
    From10To40,
    From40To160,
}

/// A load on one screw.
#[derive(Debug, Clone, PartialEq)]
pub struct Load {
    /// Along the screw, pulling the plates apart, N.
    pub axial: f64,
    /// Across it, N. What turns the plates about the screw, an arm held by it alone, can't be
    /// said here: only their friction holds that, and slip doesn't count it.
    pub shear: f64,
    /// How hard the load tips the joint about the faces that meet, N·mm: `axial` times how
    /// far off the screw's axis it acts, and `shear` times how far from those faces.
    ///
    /// Nothing only for a load on the axis or all round it, whose shear acts at those faces;
    /// or where something else holds the tipping, screws farther along the load or the rest
    /// of the part, and what holding it pulls on this screw is in `axial` already.
    pub moment: f64,
    /// Where along the screw the axial load comes into the plates: how much of them lies
    /// between the two planes it comes in at, from 0 to 1, the study's n. 1 is a load that
    /// comes in under the head and, at the other end, under the nut or at the tapped plate's
    /// face; 0 is one at the faces that meet, which the screw feels only once they part.
    ///
    /// The screw takes the share times this of `axial`, so an entry too low reads too little
    /// on the screw: in doubt, 1, the most that a load on plates that stay flat puts on it.
    /// Nothing else reads it. What the moment pulls is taken whole, since the plates' far side
    /// presses at the faces that meet and all of them carry it to the head; and separation and
    /// slip take all of the load off the plates.
    ///
    /// A load that pulls on the head or the nut itself puts more on the screw than 1 does,
    /// their own give then lying between the planes too, and can't be said here.
    pub entry: f64,
    /// The clamped plates it pulls on, by their place in [`Joint::plates`], in order: the two
    /// it pulls apart, or the one it pulls off the tapped plate; or, where a nut holds one
    /// plate alone, that.
    pub on: Vec<usize>,
}

/// °C.
#[derive(Debug, Clone, PartialEq)]
pub struct Temperatures {
    pub assembly: f64,
    pub least: f64,
    pub most: f64,
}

/// One of a joint's parts, from the head.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    Screw,
    HeadWasher,
    /// A clamped plate, by its place in [`Joint::plates`].
    Plate(usize),
    NutWasher,
    Nut,
    TappedPlate,
}

/// A number a part may leave out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Key {
    ProofStrength,
    ProofLoad,
    YieldStrength,
    TensileStrength,
    ShearStrength,
    ElasticModulus,
    ThermalExpansion,
}

impl Key {
    /// As a document writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            Key::ProofStrength => "proof_strength",
            Key::ProofLoad => "proof_load",
            Key::YieldStrength => "yield_strength",
            Key::TensileStrength => "tensile_strength",
            Key::ShearStrength => "shear_strength",
            Key::ElasticModulus => "elastic_modulus",
            Key::ThermalExpansion => "thermal_expansion",
        }
    }
}

/// What keeps a number from being worked out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Missing {
    /// A number its part leaves out.
    Key { part: Part, key: Key },
    /// The force, as far as it has spread on its way to `part`, is `width` across, to the
    /// nearest nanometre, and the part's hole is as wide, so none of the part is under it,
    /// and how much it gives has no formula. A part the force comes to from both ends may be
    /// here for each.
    Reach { part: Part, width: Length },
    /// The joint's preload: with none, nothing says what a load does to it.
    Preload,
}

/// Everything a number still needs: never empty.
pub type Needs = BTreeSet<Missing>;

/// A number, or what it needs.
pub type Known = Result<f64, Needs>;

/// `value`, or that `part` leaves its `key` out.
fn given(value: Option<f64>, part: Part, key: Key) -> Known {
    value.ok_or_else(|| Needs::from([Missing::Key { part, key }]))
}

/// Both numbers, or everything either needs.
fn both(a: &Known, b: &Known) -> Result<(f64, f64), Needs> {
    match (a, b) {
        (Ok(a), Ok(b)) => Ok((*a, *b)),
        _ => Err([a, b]
            .into_iter()
            .filter_map(|known| known.as_ref().err())
            .flatten()
            .copied()
            .collect()),
    }
}

/// What a joint's strength comes to.
#[derive(Debug, Clone, PartialEq)]
pub struct Strength {
    /// None without a preload: nothing is then said of what holds the plates, and each load's
    /// checks want it.
    pub clamp: Option<Clamp>,
    /// The nearest its limit first, as [`shown`]; those with no ratio last; else in
    /// [`CheckKind`]'s order, then the loads'.
    pub checks: Vec<Check>,
}

/// How the screw and the plates share the preload and what comes on it.
#[derive(Debug, Clone, PartialEq)]
pub struct Clamp {
    /// How much the screw stretches, mm/N; its stiffness is one over it.
    pub screw_give: Known,
    /// How much the plates and washers are squeezed, mm/N.
    pub plates_give: Known,
    /// How much of a load along the screw the screw takes, where it comes in under the head
    /// and the nut and the plates stay flat.
    pub share: Known,
    /// The plates are wider, against what the force starts from, than any joint these
    /// formulas have been checked against by a measurement.
    pub width_past_checked: bool,
    /// The preload, N, and the least and the most it may be by its scatter.
    pub nominal: f64,
    pub least: f64,
    pub most: f64,
    /// What the preload loses as the faces settle, N: counted face by face, or, where a
    /// give isn't known, 5% of the nominal.
    pub settling: f64,
    pub settling_counted: bool,
    /// None with no temperatures.
    pub heat: Option<Result<Heat, Needs>>,
    /// The least that holds the plates together, settled and at its worst temperature, with
    /// no load: never under 0, N.
    pub left: Known,
    /// What comes of each load, in their order; with no loads, of none.
    pub under: Vec<Under>,
}

/// What a load comes to at the screw.
#[derive(Debug, Clone, PartialEq)]
pub struct Under {
    /// By its place in [`Joint::loads`]; none for no load.
    pub load: Option<usize>,
    /// How far from the screw's axis the plates press on each other once it has tipped them
    /// open on one side, mm: no farther than their edge, nor than 1.5 of what the thinner it
    /// pulls apart is taken as, of a counterbored one what counts ([`Bends::body`]), past which
    /// they bend away. That's from plates meshed, not from a standard
    /// (docs/study/bolted-joints.md). None for no load.
    pub heel: Option<f64>,
    /// What it comes to on the screw's axis, N: the load along it, and its moment over the
    /// heel, since the screw then holds the heel's press too.
    pub pull: f64,
    /// The most the screw carries, N, where the plates stay flat. `may_pry` says where thin
    /// ones may not; thick ones bend too as a moment parts them, and then the screw has had up
    /// to 18% more than this at a pull of the preload (docs/study/bolted-joints.md, from
    /// meshes), of which [`Assumes::PlatesFlat`] is all that's said.
    pub screw_most: Known,
    /// The plates it's on that may bend under it and lever on the screw, which then carries
    /// more than `screw_most`: each taken as thinner at the hole than the screw's diameter, and
    /// pulled past its `bends_from`, as shown.
    pub may_pry: Vec<Bends>,
}

/// A plate that may bend under a load.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bends {
    /// By its place in [`Joint::plates`].
    pub plate: usize,
    /// How thick it's taken to be, which is under the screw's diameter: what's clamped of it,
    /// and as much as counts of what the head or the nut is sunk in there.
    pub body: Length,
    /// The pull from which it's taken to bend, N.
    pub bends_from: f64,
}

/// What the preload gains, or loses, below 0, N: at the least temperature, and at the most.
/// Which is the greater turns on which grows more as it warms, the plates or the screw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heat {
    pub cold: f64,
    pub hot: f64,
}

/// What's checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CheckKind {
    Tightening,
    ScrewProof,
    NutProof,
    Separation,
    Slip,
    HeadPressure,
    NutPressure,
    Stripping,
}

impl CheckKind {
    /// As a read writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            CheckKind::Tightening => "tightening",
            CheckKind::ScrewProof => "screw_proof",
            CheckKind::NutProof => "nut_proof",
            CheckKind::Separation => "separation",
            CheckKind::Slip => "slip",
            CheckKind::HeadPressure => "head_pressure",
            CheckKind::NutPressure => "nut_pressure",
            CheckKind::Stripping => "stripping",
        }
    }
}

/// A value against its limit: stresses in MPa, the rest in N.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub kind: CheckKind,
    /// Which load, by its place in [`Joint::loads`]; none if the check is of no load.
    pub load: Option<usize>,
    pub value: Known,
    pub limit: Known,
    /// What it's right only by, sorted.
    pub assumes: Vec<Assumes>,
}

/// What a check takes for granted: where it isn't so, one that passes may not hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Assumes {
    /// Nothing tips the joint, or what holding that pulls on the screw is in the load's
    /// `axial`.
    NoMoment,
    /// Nothing turns the plates about the screw, or other screws hold that, and what holding
    /// it puts across this one is in the load's `shear`.
    NoTwist,
    /// The plates don't bend.
    PlatesFlat,
    /// A plate it's on is as stiff as if a counterbore in it weren't there.
    CounterboreWhole,
    /// The preload loses 5% as its faces settle, a give not being known to count it by; and
    /// each joint worked by hand loses more.
    SettlingGuessed,
}

impl Assumes {
    /// As a read writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            Assumes::NoMoment => "no_moment",
            Assumes::NoTwist => "no_twist",
            Assumes::PlatesFlat => "plates_flat",
            Assumes::CounterboreWhole => "counterbore_whole",
            Assumes::SettlingGuessed => "settling_guessed",
        }
    }
}

impl Check {
    /// How many times the value its limit is. None where either isn't known, or the value
    /// is nothing.
    pub fn ratio(&self) -> Option<f64> {
        match (&self.value, &self.limit) {
            (Ok(value), Ok(limit)) if *value > 0.0 => Some(limit / value),
            _ => None,
        }
    }

    /// Whether the value is past its limit, judged on the ratio as [`shown`], so a ratio
    /// that reads 1 never is.
    pub fn past_limit(&self) -> bool {
        self.ratio().is_some_and(|ratio| shown(ratio) < 1.0)
    }
}

/// `value` as a reader sees it: to 6 significant digits, from its exact decimal, a tie to
/// even; and no negative zero.
pub fn shown(value: f64) -> f64 {
    round_significant(value) + 0.0
}

/// Why a joint isn't one these formulas read: what its caller rules out before it asks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Unfit {
    /// A number out of its range, or not one.
    Range {
        whose: Whose,
        what: &'static str,
        value: f64,
    },
    /// No plate between the head and the thread.
    NoPlate,
    /// The head, the nut, or a washer is no wider than a hole it bears over, or, a washer,
    /// than its own.
    Seat(Part),
    /// The plain shank is longer than what it clamps, so the thread stops the screw first.
    Shank,
    /// The nut is turned, and the joint has none.
    NoNut,
    /// The load of that place in [`Joint::loads`] isn't on two plates it could pull apart:
    /// two clamped ones, in order, or, at a tapped end, one. Where a nut holds one plate
    /// alone, it's on that.
    On(usize),
}

/// Whose a number is. A seat is the head's or the nut's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    Part(Part),
    Preload,
    /// By its place in [`Joint::loads`].
    Load(usize),
    Temperatures,
}

/// The least a force, a torque, or a stress may be that isn't 0: as little as a document
/// holds.
const LEAST: f64 = 1e-6;
/// The most a force may be, N, and a torque, N·mm: each past what a document holds, 2⁶³
/// millionths of a newton or of a newton metre.
const MOST_FORCE: f64 = 1e13;
const MOST_TORQUE: f64 = 1e16;
/// The most a load may be, N.
const MOST_LOAD: f64 = 1e9;
/// The most a strength and a modulus may be, MPa, and an expansion, either way.
const STRONGEST: f64 = 1e6;
const STIFFEST: f64 = 1e7;
const MOST_EXPANSION: f64 = 1000.0;
/// The coldest there is, and as hot as is asked of metal, °C.
const COLDEST: f64 = -273.15;
const HOTTEST: f64 = 1e4;

impl Whose {
    /// `value` between `least` and `most`, neither left out.
    fn within(self, what: &'static str, value: f64, least: f64, most: f64) -> Result<(), Unfit> {
        if (least..=most).contains(&value) {
            Ok(())
        } else {
            let whose = self;
            Err(Unfit::Range { whose, what, value })
        }
    }

    /// A length above 0.
    fn long(self, what: &'static str, value: Length) -> Result<(), Unfit> {
        self.within(what, value.mm(), Length::from_nm(1).mm(), MAX_LENGTH)
    }

    /// A length that may be nothing.
    fn long_or_none(self, what: &'static str, value: Length) -> Result<(), Unfit> {
        self.within(what, value.mm(), 0.0, MAX_LENGTH)
    }

    /// A number that may be left out.
    fn if_given(self, key: Key, value: Option<f64>, least: f64, most: f64) -> Result<(), Unfit> {
        value.map_or(Ok(()), |value| {
            self.within(key.as_str(), value, least, most)
        })
    }

    fn strong(self, key: Key, value: Option<f64>) -> Result<(), Unfit> {
        self.if_given(key, value, LEAST, STRONGEST)
    }

    fn elastic(self, modulus: Option<f64>) -> Result<(), Unfit> {
        self.if_given(Key::ElasticModulus, modulus, LEAST, STIFFEST)
    }

    fn expands(self, expansion: Option<f64>) -> Result<(), Unfit> {
        self.if_given(
            Key::ThermalExpansion,
            expansion,
            -MOST_EXPANSION,
            MOST_EXPANSION,
        )
    }
}

impl Washer {
    fn check(&self, part: Part) -> Result<(), Unfit> {
        let its = Whose::Part(part);
        its.long("inner_diameter", self.inner_diameter)?;
        its.long("outer_diameter", self.outer_diameter)?;
        its.long("thickness", self.thickness)?;
        its.elastic(self.elastic_modulus)?;
        its.expands(self.thermal_expansion)?;
        if self.outer_diameter <= self.inner_diameter {
            return Err(Unfit::Seat(part));
        }
        Ok(())
    }
}

/// What sits at one end of the screw: the head or the nut, and its washer.
struct Seated<'a> {
    /// The head, as the screw, or the nut.
    part: Part,
    /// How far across it bears.
    bearing: Length,
    /// Its washer, and which of the joint's parts that is.
    washer: Option<(Part, &'a Washer)>,
    /// The plate's hole there.
    seat: Length,
    /// What that's sunk in, going out.
    sunk: &'a [Recess],
}

impl Seated<'_> {
    /// How much of what it's sunk in counts as its plate's thickness, in whole nanometres,
    /// `left` of the plate being under it and the screw `diameter` across: each recess going
    /// out, up to the first too wide ([`COUNTS_TO_TWICE`]), and none with too little left
    /// ([`COUNTS_OVER_FIFTHS`]).
    fn counted(&self, left: Length, diameter: Length) -> i128 {
        let [left, diameter, bearing] =
            [left, diameter, self.bearing].map(|length| i128::from(length.nm()));
        if 5 * left < COUNTS_OVER_FIFTHS * diameter {
            return 0;
        }
        let is_narrow =
            |recess: &&Recess| 2 * i128::from(recess.across.nm()) <= COUNTS_TO_TWICE * bearing;
        let counted = self.sunk.iter().take_while(is_narrow);
        counted.map(|recess| i128::from(recess.depth.nm())).sum()
    }

    /// The hole of what's turned against: the washer's, or the plate's.
    fn under(&self) -> Length {
        self.washer
            .map_or(self.seat, |(_, washer)| washer.inner_diameter)
    }

    /// How far across the plate is borne on.
    fn on_plate(&self) -> Length {
        self.washer
            .map_or(self.bearing, |(_, washer)| washer.outer_diameter)
    }

    fn check(&self) -> Result<(), Unfit> {
        let its = Whose::Part(self.part);
        its.long("bearing_diameter", self.bearing)?;
        its.long("seat", self.seat)?;
        for recess in self.sunk {
            its.long("across", recess.across)?;
            its.long("depth", recess.depth)?;
        }
        if let Some((part, washer)) = self.washer {
            washer.check(part)?;
            if washer.outer_diameter <= self.seat {
                return Err(Unfit::Seat(part));
            }
        }
        // A washer spreads the force from the head: it's the head the cone starts at, so
        // that's over the plate's hole too.
        if self.bearing <= self.under() || self.bearing <= self.seat {
            return Err(Unfit::Seat(self.part));
        }
        Ok(())
    }
}

impl Joint {
    fn head(&self) -> Seated<'_> {
        let washer = self.head_washer.as_ref();
        Seated {
            part: Part::Screw,
            bearing: self.screw.bearing_diameter,
            washer: washer.map(|washer| (Part::HeadWasher, washer)),
            seat: self.head_seat,
            sunk: &self.head_sunk,
        }
    }

    /// The nut's end; none where the screw turns into a plate.
    fn nut(&self) -> Option<Seated<'_>> {
        match &self.end {
            End::Tapped { .. } => None,
            End::Nut {
                seat,
                sunk,
                washer,
                bearing_diameter,
                ..
            } => Some(Seated {
                part: Part::Nut,
                bearing: *bearing_diameter,
                washer: washer.as_ref().map(|washer| (Part::NutWasher, washer)),
                seat: *seat,
                sunk,
            }),
        }
    }

    /// How thick a clamped plate is taken to be at the hole, in whole nanometres: what's
    /// clamped of it, and what counts of what the head or the nut is sunk in there
    /// ([`Seated::counted`]).
    fn body(&self, place: usize) -> i128 {
        let Some(clamped) = self.plates.get(place).map(|plate| plate.thickness) else {
            return 0;
        };
        let head = (place == 0).then(|| self.head());
        let nut = self.nut().filter(|_| place + 1 == self.plates.len());
        let ends = [head, nut].into_iter().flatten();
        let diameter = self.screw.thread.diameter;
        let counted = ends.map(|end| end.counted(clamped, diameter));
        i128::from(clamped.nm()) + counted.sum::<i128>()
    }

    /// Whether any of what the head or the nut is sunk in counts as a plate `load` is on.
    fn counts_a_recess(&self, load: &Load) -> bool {
        load.on.iter().any(|&place| {
            let plate = self.plates.get(place);
            plate.is_some_and(|plate| self.body(place) > i128::from(plate.thickness.nm()))
        })
    }

    /// Twice how far from the axis the plates press once `load` has tipped them open on one
    /// side, in whole nanometres: as far as `edge`, or as [`HEEL_TWICE`] has it of the thinner
    /// of the two it pulls apart.
    fn twice_heel(&self, load: &Load, edge: Length) -> i128 {
        let twice_edge = 2 * i128::from(edge.nm());
        let clamped = load.on.iter().map(|&place| self.body(place));
        let tapped = match self.end {
            End::Tapped { wall, .. } if load.on.len() == 1 => Some(i128::from(wall.nm())),
            _ => None,
        };
        let thicknesses = clamped.chain(tapped);
        thicknesses.fold(twice_edge, |least, thick| least.min(HEEL_TWICE * thick))
    }

    /// Whether these formulas read the joint: each number in its range, the shank no longer
    /// than the grip, each end wider than the hole it's over, a nut there if one is turned, and
    /// each load on plates it could pull apart.
    fn check(&self) -> Result<(), Unfit> {
        let screw = &self.screw;
        let its = Whose::Part(Part::Screw);
        its.long("diameter", screw.thread.diameter)?;
        its.long("pitch", screw.thread.pitch)?;
        // A pitch so coarse that no root is left.
        if Form::of(screw.thread).root_diameter <= 0.0 {
            return Err(Unfit::Range {
                whose: its,
                what: "pitch",
                value: screw.thread.pitch.mm(),
            });
        }
        its.long_or_none("shank", screw.shank)?;
        its.strong(Key::ProofStrength, screw.proof_strength)?;
        its.strong(Key::YieldStrength, screw.yield_strength)?;
        its.strong(Key::TensileStrength, screw.tensile_strength)?;
        its.strong(Key::ShearStrength, screw.shear_strength)?;
        its.elastic(screw.elastic_modulus)?;
        its.expands(screw.thermal_expansion)?;
        self.head().check()?;
        if self.plates.is_empty() {
            return Err(Unfit::NoPlate);
        }
        for (place, plate) in self.plates.iter().enumerate() {
            let its = Whose::Part(Part::Plate(place));
            its.long("thickness", plate.thickness)?;
            its.long("hole", plate.hole)?;
            its.strong(Key::YieldStrength, plate.yield_strength)?;
            its.elastic(plate.elastic_modulus)?;
            its.expands(plate.thermal_expansion)?;
        }
        match &self.end {
            End::Tapped {
                engaged,
                wall,
                elastic_modulus,
                shear_strength,
            } => {
                let its = Whose::Part(Part::TappedPlate);
                its.long("wall", *wall)?;
                its.long_or_none("engaged", *engaged)?;
                its.strong(Key::ShearStrength, *shear_strength)?;
                its.elastic(*elastic_modulus)?;
            }
            End::Nut {
                proof_load,
                elastic_modulus,
                ..
            } => {
                let its = Whose::Part(Part::Nut);
                its.if_given(Key::ProofLoad, *proof_load, LEAST, MOST_FORCE)?;
                its.elastic(*elastic_modulus)?;
            }
        }
        if let Some(nut) = self.nut() {
            nut.check()?;
        }
        if i128::from(screw.shank.nm()) > give::grip(&give::layers(self)) {
            return Err(Unfit::Shank);
        }
        if let Some(preload) = &self.preload {
            preload.check()?;
            let nut_turned = matches!(
                preload.tightening,
                Tightening::Torque {
                    turned: Turned::Nut,
                    ..
                }
            );
            if nut_turned && self.nut().is_none() {
                return Err(Unfit::NoNut);
            }
        }
        for (place, load) in self.loads.iter().enumerate() {
            let its = Whose::Load(place);
            for (what, force) in [("axial", load.axial), ("shear", load.shear)] {
                if force != 0.0 {
                    its.within(what, force, LEAST, MOST_LOAD)?;
                }
            }
            if load.moment != 0.0 {
                its.within("moment", load.moment, LEAST, MOST_TORQUE)?;
            }
            its.within("entry", load.entry, 0.0, 1.0)?;
            let plates = self.plates.len();
            let on = match load.on[..] {
                [plate] => plate < plates && (self.nut().is_none() || plates == 1),
                [first, second] => first < second && second < plates,
                _ => false,
            };
            if !on {
                return Err(Unfit::On(place));
            }
        }
        if let Some(at) = &self.temperatures {
            let its = Whose::Temperatures;
            its.within("assembly", at.assembly, COLDEST, HOTTEST)?;
            its.within("least", at.least, COLDEST, HOTTEST)?;
            its.within("most", at.most, at.least, HOTTEST)?;
        }
        Ok(())
    }
}

impl Preload {
    fn check(&self) -> Result<(), Unfit> {
        let its = Whose::Preload;
        its.long("width", self.width)?;
        its.long("edge", self.edge)?;
        let friction = |what, value: f64| its.within(what, value, f64::MIN_POSITIVE, 1.0);
        match self.tightening {
            Tightening::Torque {
                torque,
                thread_friction,
                head_friction,
                ..
            } => {
                its.within("torque", torque, LEAST, MOST_TORQUE)?;
                friction("thread_friction", thread_friction)?;
                friction("head_friction", head_friction)?;
            }
            Tightening::Force {
                force,
                thread_friction,
            } => {
                its.within("force", force, LEAST, MOST_FORCE)?;
                if let Some(thread_friction) = thread_friction {
                    friction("thread_friction", thread_friction)?;
                }
            }
        }
        friction("face_friction", self.face_friction)?;
        // Up to 1, and not 1, which would leave nothing of the least.
        its.within("scatter", self.scatter, 0.0, 1.0_f64.next_down())
    }
}

/// Half a thread's angle, 30°: its cosine and tangent, from one root.
fn half_angle() -> (f64, f64) {
    let root = 3.0_f64.sqrt();
    (root / 2.0, 1.0 / root)
}

/// The area of a disc `diameter` across.
fn disc(diameter: f64) -> f64 {
    PI / 4.0 * diameter * diameter
}

/// The area between two circles, the difference and the sum of their diameters each worked
/// in whole nanometres.
fn ring(outer: Length, inner: Length) -> f64 {
    let (outer, inner) = (i128::from(outer.nm()), i128::from(inner.nm()));
    PI / 4.0 * mm(outer - inner) * mm(outer + inner)
}

/// `nm` nanometres in millimetres, by one division.
fn mm(nm: i128) -> f64 {
    nm as f64 / 1e6
}

/// A thread's basic form (row 1), mm, with no tolerance.
struct Form {
    pitch: f64,
    nominal_diameter: f64,
    /// The screw's pitch diameter, d2, and the tapped thread's, D2.
    pitch_diameter: f64,
    /// The screw's, d3.
    root_diameter: f64,
    /// The tapped thread's least, D1.
    bore_diameter: f64,
    /// The stress area's.
    stress_diameter: f64,
}

impl Form {
    fn of(thread: Thread) -> Self {
        // The nominal less so many millionths of the pitch, in whole millionths of a
        // nanometre, so a root of nothing is 0, and one of anything more is above it.
        let less = |millionths: i128| {
            let (diameter, pitch) = (thread.diameter.nm(), thread.pitch.nm());
            (1_000_000 * i128::from(diameter) - millionths * i128::from(pitch)) as f64 / 1e12
        };
        let (pitch_diameter, root_diameter) = (less(649_519), less(1_226_869));
        Form {
            pitch: thread.pitch.mm(),
            nominal_diameter: thread.diameter.mm(),
            pitch_diameter,
            root_diameter,
            bore_diameter: less(1_082_532),
            stress_diameter: (pitch_diameter + root_diameter) / 2.0,
        }
    }

    /// As, the area a screw's stress is taken over.
    fn stress_area(&self) -> f64 {
        disc(self.stress_diameter)
    }

    /// What turns the thread, in mm: its torque over the preload it makes (row 9).
    fn arm(&self, friction: f64) -> f64 {
        let (cos, _) = half_angle();
        self.pitch_diameter / 2.0 * (self.pitch / (PI * self.pitch_diameter) + friction / cos)
    }

    /// The load that strips the thread of a screw and a plate, their shear strengths
    /// `screw` and `plate`, over `turns` of it: the lesser of the plate's and the screw's
    /// (row 16, in a tapped hole).
    fn strips_at(&self, turns: f64, screw: f64, plate: f64) -> f64 {
        let (screw, plate) = (screw * self.screw_turn(), plate * self.plate_turn());
        let ratio = plate / screw;
        (plate * turns * plate_thread_factor(ratio)).min(screw * turns * screw_thread_factor(ratio))
    }

    /// The area one turn shears through in the plate, as the screw's crests strip it.
    fn plate_turn(&self) -> f64 {
        let (_, tan) = half_angle();
        let deep = self.nominal_diameter - self.pitch_diameter;
        PI * self.nominal_diameter * (self.pitch / 2.0 + deep * tan)
    }

    /// The area one turn shears through in the screw.
    fn screw_turn(&self) -> f64 {
        let (_, tan) = half_angle();
        let deep = self.pitch_diameter - self.bore_diameter;
        PI * self.bore_diameter * (self.pitch / 2.0 + deep * tan)
    }
}

/// How a thread that bends under its load takes more or less than its area says, the
/// plate's and the screw's, by the plate's strength over the screw's: row 16's c3 and c2.
fn plate_thread_factor(ratio: f64) -> f64 {
    if ratio >= 1.0 {
        return 0.897;
    }
    let r = ratio.max(0.4);
    0.728 + 1.769 * r - 2.896 * r * r + 1.296 * r * r * r
}

fn screw_thread_factor(ratio: f64) -> f64 {
    if ratio <= 1.0 {
        return 0.897;
    }
    if ratio >= 2.2 {
        return 1.187;
    }
    let r = ratio;
    5.594 - 13.682 * r + 14.107 * r * r - 6.057 * r * r * r + 0.9353 * r * r * r * r
}

impl Roughness {
    /// How far the faces flatten, µm, under the head or the nut and where two plates or
    /// washers meet, a load along the screw or across it (row 11, [ecss] Table 6-3).
    fn flattens(self, across: bool) -> (f64, f64) {
        match (self, across) {
            (Roughness::Under10, false) => (2.5, 1.5),
            (Roughness::Under10, true) => (3.0, 2.0),
            (Roughness::From10To40, false) => (3.0, 2.0),
            (Roughness::From10To40, true) => (4.5, 2.5),
            (Roughness::From40To160, false) => (4.0, 3.0),
            (Roughness::From40To160, true) => (6.5, 3.5),
        }
    }
}

/// How far the thread's flanks flatten, µm, whatever their roughness.
const THREAD_FLATTENS: f64 = 3.0;
/// What a preload loses in settling where its give isn't known, of the nominal.
const SETTLING_UNCOUNTED: f64 = 0.05;
/// How far from the axis the plates press once a load off it has parted them on its side, over
/// how thick the thinner is taken to be, where their edge isn't nearer, twice: 1.5. Past that
/// they bend away. Drawn from plates meshed (docs/study/bolted-joints.md), 2 to 20 mm thick
/// under an M10 and pulled at one side, which pressed 1.4 to 2.7 times as far out as they're
/// thick, one of the fourteen under this; and 1.3 to 1.5 times, in plates of 5 and 10 mm, under
/// a moment alone of twice what parts them. It's not a derivation, and not a standard's.
const HEEL_TWICE: i128 = 3;
/// A plate thinner than its screw's diameter is taken to bend under a pull of more than the
/// most preload over this, times its thickness over the diameter: a fifth of the most preload
/// for a plate just under the diameter, a fiftieth for one a tenth of it. A line drawn under
/// every load at which a screw first carried more than an `entry` of 1 or of a half gives, in
/// the round joints meshed, and no more a standard's.
const PRY_FROM: f64 = 5.0;
/// A recess past a head's or a nut's seat counts as its plate up to this many times as wide as
/// the head or the nut itself bears, washer or none, twice: 1.5; and only while at least so
/// much of the plate is left under the seat, over the screw's diameter, in fifths: 0.4. Drawn
/// from counterbores meshed in steel plates of 10 and 15 mm, under an M10's head and a load all
/// round (docs/study/simulation-bolted-joint.md), and no more a standard's: at both limits at
/// once, in plates of 10, the screw stayed 1% under its most here; with 2.5 left in plates of
/// 15, it was 5.7% over.
const COUNTS_TO_TWICE: i128 = 3;
const COUNTS_OVER_FIFTHS: i128 = 2;

/// The strength of `joint`, or why these formulas don't read it.
pub fn strength(joint: &Joint) -> Result<Strength, Unfit> {
    joint.check()?;
    let form = Form::of(joint.screw.thread);
    let clamp = joint
        .preload
        .as_ref()
        .map(|preload| clamp(joint, preload, &form));
    let mut checks = match (&joint.preload, &clamp) {
        (Some(preload), Some(clamp)) => clamp_checks(joint, preload, clamp, &form),
        _ => checks_wanting_a_preload(joint),
    };
    if let End::Tapped {
        engaged,
        shear_strength,
        ..
    } = joint.end
    {
        // The first and the last turn carry nothing to speak of.
        let pitch = joint.screw.thread.pitch.nm();
        let counted = (engaged.nm() - 2 * pitch).max(0);
        let turns = counted as f64 / pitch as f64;
        let screw = &joint.screw;
        let shear = both(
            &given(screw.shear_strength, Part::Screw, Key::ShearStrength),
            &given(shear_strength, Part::TappedPlate, Key::ShearStrength),
        );
        checks.push(Check {
            kind: CheckKind::Stripping,
            load: None,
            value: given(screw.tensile_strength, Part::Screw, Key::TensileStrength)
                .map(|tensile| tensile * form.stress_area()),
            limit: shear.map(|(screw, plate)| form.strips_at(turns, screw, plate)),
            assumes: Vec::new(),
        });
    }
    // No ratio is below 0, so their bits are in their order.
    checks.sort_by_cached_key(|check| {
        let ratio = check.ratio().map_or(f64::INFINITY, shown);
        (ratio.to_bits(), check.kind, check.load)
    });
    Ok(Strength { clamp, checks })
}

/// What a load is judged against, once the screw is tightened.
struct Tightened<'a> {
    joint: &'a Joint,
    edge: Length,
    /// The preload's most.
    most: f64,
    /// The screw's most with no load: that, and what heat adds.
    unloaded: Known,
    share: Known,
}

impl Tightened<'_> {
    /// With no load.
    fn alone(&self) -> Under {
        Under {
            load: None,
            heel: None,
            pull: 0.0,
            screw_most: self.unloaded.clone(),
            may_pry: Vec::new(),
        }
    }

    /// Under the load of that place in [`Joint::loads`].
    fn under(&self, place: usize, load: &Load) -> Under {
        let twice_heel = self.joint.twice_heel(load, self.edge);
        // The heel is twice itself, in nanometres. Added last, so a load that tips nothing is
        // its own pull to the bit.
        let lever = load.moment * 2e6 / twice_heel as f64;
        let pull = load.axial + lever;
        // The plates between where the load comes in carry it to the faces that meet; the
        // lever's part is at those faces, and all of the plates carry it.
        let entering = load.entry * load.axial + lever;
        // The share matters only to a load with some of the plates between where it comes in,
        // or that levers on them.
        let carried = if entering > 0.0 {
            both(&self.unloaded, &self.share).map(|(unloaded, share)| unloaded + share * entering)
        } else {
            self.unloaded.clone()
        };
        let diameter = self.joint.screw.thread.diameter.nm();
        let bends = |&plate: &usize| {
            // One past a length isn't thin.
            let body = i64::try_from(self.joint.body(plate)).ok()?;
            let bends_from = self.most * body as f64 / (PRY_FROM * diameter as f64);
            let past = pull > 0.0 && shown(bends_from / pull) < 1.0;
            (body < diameter && past).then_some(Bends {
                plate,
                body: Length::from_nm(body),
                bends_from,
            })
        };
        Under {
            load: Some(place),
            heel: Some(mm(twice_heel) / 2.0),
            pull,
            // Past parting, the screw carries all of the pull (row 8). Plates that bend put
            // more on it than that, which `may_pry` says.
            screw_most: carried.map(|carried| carried.max(pull)),
            may_pry: load.on.iter().filter_map(bends).collect(),
        }
    }
}

/// Rows 2 to 12.
fn clamp(joint: &Joint, preload: &Preload, form: &Form) -> Clamp {
    let layers = give::layers(joint);
    let nut = joint.nut();
    // The force starts from the narrower of the head and the nut, at both ends.
    let head = joint.screw.bearing_diameter;
    let start = nut.as_ref().map_or(head, |nut| nut.bearing.min(head));
    let screw_give = give::screw(joint, form, give::grip(&layers));
    let plates_give = give::plates(&layers, start, preload.width, nut.is_some());
    let gives = both(&screw_give, &plates_give);
    let share = gives
        .clone()
        .map(|(screw, plates)| plates / (screw + plates));

    let nominal = match preload.tightening {
        Tightening::Force { force, .. } => force,
        Tightening::Torque {
            torque,
            turned,
            thread_friction,
            head_friction,
        } => {
            let turned = match turned {
                Turned::Nut => nut.as_ref(),
                Turned::Head => None,
            };
            let head = joint.head();
            let seated = turned.unwrap_or(&head);
            // The friction ring's mean diameter, halfway between its edges.
            let edges = i128::from(seated.bearing.nm()) + i128::from(seated.under().nm());
            torque / (form.arm(thread_friction) + head_friction * (mm(edges) / 2.0) / 2.0)
        }
    };
    let least = nominal * (1.0 - preload.scatter);
    let most = nominal * (1.0 + preload.scatter);

    // A joint with no load yet is taken as one that will be sheared, which settles more.
    let across = joint.loads.is_empty() || joint.loads.iter().any(|load| load.shear > 0.0);
    let (under_head, between) = preload.roughness.flattens(across);
    let (ends, last) = if nut.is_some() { (2.0, 0) } else { (1.0, 1) };
    let meetings = (layers.len() - 1 + last) as f64;
    let flattened = THREAD_FLATTENS + ends * under_head + meetings * between;
    let settling = match &gives {
        Ok((screw, plates)) => flattened / 1000.0 / (screw + plates),
        Err(_) => SETTLING_UNCOUNTED * nominal,
    };

    let heat = joint.temperatures.as_ref().map(|at| {
        let growth = give::growth(&layers, &joint.screw);
        both(
            &growth,
            &gives.clone().map(|(screw, plates)| screw + plates),
        )
        .map(|(growth, give)| {
            let gains = growth / give;
            // Added to 0, a loss of nothing is 0 and not −0, which `min` and `max` below
            // may put either side of it.
            Heat {
                cold: gains * (at.least - at.assembly) + 0.0,
                hot: gains * (at.most - at.assembly) + 0.0,
            }
        })
    });
    let (loses, gains) = match &heat {
        None => (Ok(0.0), Ok(0.0)),
        Some(Ok(heat)) => (
            Ok(heat.cold.min(heat.hot).min(0.0)),
            Ok(heat.cold.max(heat.hot).max(0.0)),
        ),
        Some(Err(needs)) => (Err(needs.clone()), Err(needs.clone())),
    };
    let left = loses.map(|loses| (least - settling + loses).max(0.0));
    let tightened = Tightened {
        joint,
        edge: preload.edge,
        most,
        unloaded: gains.map(|gains| most + gains),
        share: share.clone(),
    };
    let under = if joint.loads.is_empty() {
        vec![tightened.alone()]
    } else {
        let loads = joint.loads.iter().enumerate();
        loads
            .map(|(place, load)| tightened.under(place, load))
            .collect()
    };

    Clamp {
        screw_give,
        plates_give,
        share,
        width_past_checked: 3 * i128::from(preload.width.nm()) > 8 * i128::from(start.nm()),
        nominal,
        least,
        most,
        settling,
        settling_counted: gives.is_ok(),
        heat,
        left,
        under,
    }
}

/// What a check of `kind` under one of `joint`'s loads, which comes to `pull`, takes for granted.
fn assumes(
    joint: &Joint,
    kind: CheckKind,
    load: &Load,
    pull: f64,
    settling_guessed: bool,
) -> Vec<Assumes> {
    let slip = kind == CheckKind::Slip;
    let untipped = load.moment == 0.0 && (load.axial > 0.0 || load.shear > 0.0);
    // The value that's judged against what settling leaves, if there is one.
    let judged = match kind {
        CheckKind::Separation => pull,
        CheckKind::Slip => load.shear,
        _ => 0.0,
    };
    let all = [
        (Assumes::NoMoment, untipped && !slip),
        (Assumes::NoTwist, load.shear > 0.0 && slip),
        (Assumes::PlatesFlat, pull > 0.0),
        (
            Assumes::CounterboreWhole,
            pull > 0.0 && joint.counts_a_recess(load),
        ),
        (Assumes::SettlingGuessed, settling_guessed && judged > 0.0),
    ];
    let taken = all.into_iter().filter(|(_, taken)| *taken);
    taken.map(|(assumes, _)| assumes).collect()
}

/// Each load's checks with no preload to work them from.
fn checks_wanting_a_preload(joint: &Joint) -> Vec<Check> {
    let mut kinds = vec![
        CheckKind::ScrewProof,
        CheckKind::Separation,
        CheckKind::Slip,
        CheckKind::HeadPressure,
    ];
    if joint.nut().is_some() {
        kinds.extend([CheckKind::NutProof, CheckKind::NutPressure]);
    }
    let wanting = || Err(Needs::from([Missing::Preload]));
    let of_load = |load| {
        kinds.iter().map(move |&kind| Check {
            kind,
            load: Some(load),
            value: wanting(),
            limit: wanting(),
            assumes: Vec::new(),
        })
    };
    (0..joint.loads.len()).flat_map(of_load).collect()
}

/// Every check a preload lets be made, rows 13 to 15 and 17.
fn clamp_checks(joint: &Joint, preload: &Preload, clamp: &Clamp, form: &Form) -> Vec<Check> {
    let mut checks = Vec::new();
    let screw = &joint.screw;
    let thread_friction = match preload.tightening {
        Tightening::Torque {
            thread_friction, ..
        } => Some(thread_friction),
        Tightening::Force {
            thread_friction, ..
        } => thread_friction,
    };
    // Pulled and twisted at once, both grown with the preload to its most, the twist over
    // the stress area's section (row 14); a screw that isn't turned has no twist.
    let pulled = clamp.most / form.stress_area();
    let twisted = thread_friction.map_or(0.0, |friction| {
        let across = form.stress_diameter;
        let section = PI * across * across * across / 16.0;
        clamp.most * form.arm(friction) / section
    });
    checks.push(Check {
        kind: CheckKind::Tightening,
        load: None,
        value: Ok((pulled * pulled + 3.0 * twisted * twisted).sqrt()),
        limit: given(screw.yield_strength, Part::Screw, Key::YieldStrength),
        assumes: Vec::new(),
    });

    let settling_guessed = !clamp.settling_counted && clamp.left.is_ok();
    let assumes_under = |kind, under: &Under| {
        let load = under.load.and_then(|place| joint.loads.get(place));
        load.map_or_else(Vec::new, |load| {
            assumes(joint, kind, load, under.pull, settling_guessed)
        })
    };
    let mut screw_against = |kind, limit: Known, over: f64| {
        for under in &clamp.under {
            checks.push(Check {
                kind,
                load: under.load,
                value: under.screw_most.clone().map(|most| most / over),
                limit: limit.clone(),
                assumes: assumes_under(kind, under),
            });
        }
    };
    let proof = given(screw.proof_strength, Part::Screw, Key::ProofStrength);
    let area = form.stress_area();
    screw_against(CheckKind::ScrewProof, proof.map(|proof| proof * area), 1.0);
    if let End::Nut { proof_load, .. } = joint.end {
        let limit = given(proof_load, Part::Nut, Key::ProofLoad);
        screw_against(CheckKind::NutProof, limit, 1.0);
    }
    let pressed = |at: usize, plate: Option<&Plate>| {
        let strength = plate.and_then(|plate| plate.yield_strength);
        given(strength, Part::Plate(at), Key::YieldStrength)
    };
    let head = joint.head();
    let limit = pressed(0, joint.plates.first());
    screw_against(
        CheckKind::HeadPressure,
        limit,
        ring(head.on_plate(), head.seat),
    );
    if let Some(nut) = joint.nut() {
        let limit = pressed(joint.plates.len() - 1, joint.plates.last());
        screw_against(
            CheckKind::NutPressure,
            limit,
            ring(nut.on_plate(), nut.seat),
        );
    }

    // All of the pull is taken off the plates (rows 8 and 13); but where they slip, the load
    // alone, since what its moment adds to the screw presses on their heel.
    for (load, under) in joint.loads.iter().zip(&clamp.under) {
        checks.push(Check {
            kind: CheckKind::Separation,
            load: under.load,
            value: Ok(under.pull),
            limit: clamp.left.clone(),
            assumes: assumes_under(CheckKind::Separation, under),
        });
        let gripped = clamp.left.clone().map(|left| (left - load.axial).max(0.0));
        checks.push(Check {
            kind: CheckKind::Slip,
            load: under.load,
            value: Ok(load.shear),
            limit: gripped.map(|gripped| preload.face_friction * gripped),
            assumes: assumes_under(CheckKind::Slip, under),
        });
    }
    checks
}
