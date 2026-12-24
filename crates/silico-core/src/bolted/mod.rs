//! A bolted joint's strength (docs/design/bolted-joints.md, section 4): from its screw, its
//! washers, the plates it clamps, and what's said of its preload, loads, and temperatures,
//! how a load splits between the screw and the plates, what tightening leaves in them, and
//! each check of both. The formulas are docs/study/bolted-joints.md's section 2, cited here
//! by their row.
//!
//! No document is read here and no kernel asked: a joint's lengths and its plates' width
//! are its caller's, as the model has them, and so are the words for what's said. A number
//! that needs a strength, a modulus, or an expansion left out isn't guessed: it's the
//! [`Needs`] that say which, and every other number stands.
//!
//! Forces are in newtons, lengths in millimetres, stresses in megapascals, so a give is in
//! mm/N. Lengths are whole nanometres until the one division that makes each a float, sums
//! run from the head to the nut, the logarithm is the `libm` crate's, and square roots and
//! arithmetic are exact everywhere, so a joint's numbers are the same bits on every platform
//! ([`reference`]'s test). They're given unrounded: [`shown`] rounds one as a reader sees
//! it, and a check is judged on that.

mod give;
#[cfg(test)]
mod reference;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::f64::consts::PI;

use crate::document::Length;

/// A bolted joint at one screw, from the head to the nut or the tapped plate.
#[derive(Debug, Clone, PartialEq)]
pub struct Joint {
    pub screw: Screw,
    /// How far across the hole is where the head's side sits: the seat's inner edge.
    pub head_seat: Length,
    pub head_washer: Option<Washer>,
    /// The plates clamped, from the head; a tapped plate isn't one of them.
    pub plates: Vec<Plate>,
    pub end: End,
    pub preload: Option<Preload>,
    /// Each a case of its own, never summed; read only with a preload.
    pub loads: Vec<Load>,
    pub temperatures: Option<Temperatures>,
}

/// A thread's size: its nominal diameter and its pitch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Thread {
    pub diameter: Length,
    pub pitch: Length,
}

/// A screw with a cylinder head.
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
    pub thickness: Length,
    /// Its hole's wall, across; a chamfer is left out.
    pub hole: Length,
    pub elastic_modulus: Option<f64>,
    pub thermal_expansion: Option<f64>,
    pub yield_strength: Option<f64>,
}

/// What the screw turns into.
#[derive(Debug, Clone, PartialEq)]
pub enum End {
    /// A plate's own thread, of the screw's size, `engaged` as far as both have thread.
    Tapped {
        engaged: Length,
        elastic_modulus: Option<f64>,
        shear_strength: Option<f64>,
    },
    Nut {
        /// As [`Joint::head_seat`], at the nut's side.
        seat: Length,
        washer: Option<Washer>,
        bearing_diameter: Length,
        /// The load the nut is proved to, N.
        proof_load: Option<f64>,
        elastic_modulus: Option<f64>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Preload {
    /// How wide the plates are about the screw: as far as the force can spread in them.
    pub width: Length,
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
    /// Across it, N.
    pub shear: f64,
    /// How much of the plates lies between the planes the axial load comes in at, from 0 to
    /// 1, the study's n: 1 for a load that comes in under the head and the nut, and 0 for one
    /// at the faces that meet, which the screw feels only once they part.
    pub entry: f64,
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
    /// The force, as far as it has spread on its way to this part, is no wider than the
    /// part's hole, so none of the part is under it, and how much it gives has no formula.
    Reach(Part),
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
    /// None without a preload: nothing is then said of what holds the plates.
    pub clamp: Option<Clamp>,
    /// The nearest its limit first, as [`shown`]; those with no ratio last; else in
    /// [`Checked`]'s order, then the loads'.
    pub checks: Vec<Check>,
}

/// How the screw and the plates share the preload and what comes on it.
#[derive(Debug, Clone, PartialEq)]
pub struct Clamp {
    /// How much the screw stretches, mm/N; its stiffness is one over it.
    pub screw_give: Known,
    /// How much the plates and washers are squeezed, mm/N.
    pub plates_give: Known,
    /// How much of a load along the screw the screw takes, where it comes in under the head.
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
    /// The most the screw carries under each load, or the one with none, N.
    pub screw_most: Vec<Known>,
}

/// What the preload gains, or loses, below 0, at each temperature, N.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heat {
    pub least: f64,
    pub most: f64,
}

/// What's checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Checked {
    Tightening,
    ScrewProof,
    NutProof,
    Separation,
    Slip,
    HeadPressure,
    NutPressure,
    Stripping,
}

impl Checked {
    /// As a read writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            Checked::Tightening => "tightening",
            Checked::ScrewProof => "screw_proof",
            Checked::NutProof => "nut_proof",
            Checked::Separation => "separation",
            Checked::Slip => "slip",
            Checked::HeadPressure => "head_pressure",
            Checked::NutPressure => "nut_pressure",
            Checked::Stripping => "stripping",
        }
    }
}

/// A value against its limit: stresses in MPa, the rest in N.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub check: Checked,
    /// Which load, by its place in [`Joint::loads`]; none if the check is of no load.
    pub load: Option<usize>,
    pub value: Known,
    pub limit: Known,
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
    format!("{value:.5e}").parse().unwrap_or(value) + 0.0
}

/// Why a joint isn't one these formulas read: what its caller rules out before it asks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Unfit {
    /// A number out of its range, or not one.
    Range { what: &'static str, value: f64 },
    /// No plate between the head and the thread.
    NoPlate,
    /// What bears at the head's end or the nut's is no wider than the hole it's over.
    Seat(Part),
    /// The plain shank is longer than what it clamps, so the thread stops the screw first.
    Shank,
    /// The nut is turned, and the joint has none.
    NoNut,
}

/// The longest a length may be: a kilometre.
const LONGEST: f64 = 1e6;
/// The least a force, a torque, or a stress may be that isn't 0: as little as a document
/// holds.
const LEAST: f64 = 1e-6;
/// The most a force or a torque may be: past what a document holds.
const MOST: f64 = 1e13;
/// The most a load may be, N.
const MOST_LOAD: f64 = 1e9;
/// The most a strength and a modulus may be, MPa, and an expansion, either way.
const STRONGEST: f64 = 1e6;
const STIFFEST: f64 = 1e7;
const MOST_EXPANSION: f64 = 1000.0;
/// The coldest there is, and as hot as is asked of metal, °C.
const COLDEST: f64 = -273.15;
const HOTTEST: f64 = 1e4;

/// `value` between `least` and `most`, neither left out.
fn within(what: &'static str, value: f64, least: f64, most: f64) -> Result<(), Unfit> {
    if (least..=most).contains(&value) {
        Ok(())
    } else {
        Err(Unfit::Range { what, value })
    }
}

/// A length above 0.
fn long(what: &'static str, value: Length) -> Result<(), Unfit> {
    within(what, value.mm(), Length::from_nm(1).mm(), LONGEST)
}

/// A number that may be left out.
fn if_given(what: &'static str, value: Option<f64>, least: f64, most: f64) -> Result<(), Unfit> {
    value.map_or(Ok(()), |value| within(what, value, least, most))
}

fn strong(what: &'static str, value: Option<f64>) -> Result<(), Unfit> {
    if_given(what, value, LEAST, STRONGEST)
}

fn elastic(modulus: Option<f64>, expansion: Option<f64>) -> Result<(), Unfit> {
    if_given("elastic_modulus", modulus, LEAST, STIFFEST)?;
    if_given(
        "thermal_expansion",
        expansion,
        -MOST_EXPANSION,
        MOST_EXPANSION,
    )
}

impl Washer {
    fn check(&self) -> Result<(), Unfit> {
        long("inner_diameter", self.inner_diameter)?;
        long("outer_diameter", self.outer_diameter)?;
        long("thickness", self.thickness)?;
        elastic(self.elastic_modulus, self.thermal_expansion)
    }
}

/// What sits at one end of the screw: the head or the nut, and its washer.
struct Seated<'a> {
    /// The head's bearing diameter, or the nut's.
    bearing: Length,
    washer: Option<&'a Washer>,
    /// The plate's hole there.
    seat: Length,
}

impl Seated<'_> {
    /// The hole of what's turned against: the washer's, or the plate's.
    fn under(&self) -> Length {
        self.washer
            .map_or(self.seat, |washer| washer.inner_diameter)
    }

    /// How far across the plate is borne on.
    fn on_plate(&self) -> Length {
        self.washer
            .map_or(self.bearing, |washer| washer.outer_diameter)
    }

    fn check(&self, part: Part) -> Result<(), Unfit> {
        long("bearing_diameter", self.bearing)?;
        long("seat", self.seat)?;
        if let Some(washer) = self.washer {
            washer.check()?;
        }
        // A washer spreads the force from the head: it's the head the cone starts at, so
        // that's over the plate's hole too.
        if self.bearing <= self.under() || self.bearing <= self.seat || self.on_plate() <= self.seat
        {
            return Err(Unfit::Seat(part));
        }
        Ok(())
    }
}

impl Joint {
    fn head(&self) -> Seated<'_> {
        Seated {
            bearing: self.screw.bearing_diameter,
            washer: self.head_washer.as_ref(),
            seat: self.head_seat,
        }
    }

    /// The nut's end; none where the screw turns into a plate.
    fn nut(&self) -> Option<Seated<'_>> {
        match &self.end {
            End::Tapped { .. } => None,
            End::Nut {
                seat,
                washer,
                bearing_diameter,
                ..
            } => Some(Seated {
                bearing: *bearing_diameter,
                washer: washer.as_ref(),
                seat: *seat,
            }),
        }
    }

    /// Whether these formulas read the joint: each number in its range, the shank no longer
    /// than the grip, and each end wider than the hole it's over.
    fn check(&self) -> Result<(), Unfit> {
        let screw = &self.screw;
        long("diameter", screw.thread.diameter)?;
        long("pitch", screw.thread.pitch)?;
        // A pitch so coarse that no root is left.
        if Form::of(screw.thread).root <= 0.0 {
            let value = screw.thread.pitch.mm();
            return Err(Unfit::Range {
                what: "pitch",
                value,
            });
        }
        within("shank", screw.shank.mm(), 0.0, LONGEST)?;
        strong("proof_strength", screw.proof_strength)?;
        strong("yield_strength", screw.yield_strength)?;
        strong("tensile_strength", screw.tensile_strength)?;
        strong("shear_strength", screw.shear_strength)?;
        elastic(screw.elastic_modulus, screw.thermal_expansion)?;
        self.head().check(Part::Screw)?;
        if self.plates.is_empty() {
            return Err(Unfit::NoPlate);
        }
        for plate in &self.plates {
            long("thickness", plate.thickness)?;
            long("hole", plate.hole)?;
            strong("yield_strength", plate.yield_strength)?;
            elastic(plate.elastic_modulus, plate.thermal_expansion)?;
        }
        match &self.end {
            End::Tapped {
                engaged,
                elastic_modulus,
                shear_strength,
            } => {
                within("engaged", engaged.mm(), 0.0, LONGEST)?;
                strong("shear_strength", *shear_strength)?;
                elastic(*elastic_modulus, None)?;
            }
            End::Nut {
                proof_load,
                elastic_modulus,
                ..
            } => {
                if_given("proof_load", *proof_load, LEAST, MOST)?;
                elastic(*elastic_modulus, None)?;
            }
        }
        if let Some(nut) = self.nut() {
            nut.check(Part::Nut)?;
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
        for load in &self.loads {
            for (what, force) in [("axial", load.axial), ("shear", load.shear)] {
                if force != 0.0 {
                    within(what, force, LEAST, MOST_LOAD)?;
                }
            }
            within("entry", load.entry, 0.0, 1.0)?;
        }
        if let Some(at) = &self.temperatures {
            within("assembly", at.assembly, COLDEST, HOTTEST)?;
            within("least", at.least, COLDEST, HOTTEST)?;
            within("most", at.most, at.least, HOTTEST)?;
        }
        Ok(())
    }
}

impl Preload {
    fn check(&self) -> Result<(), Unfit> {
        long("width", self.width)?;
        let friction = |what, value: f64| within(what, value, f64::MIN_POSITIVE, 1.0);
        match self.tightening {
            Tightening::Torque {
                torque,
                thread_friction,
                head_friction,
                ..
            } => {
                within("torque", torque, LEAST, MOST)?;
                friction("thread_friction", thread_friction)?;
                friction("head_friction", head_friction)?;
            }
            Tightening::Force {
                force,
                thread_friction,
            } => {
                within("force", force, LEAST, MOST)?;
                if let Some(thread_friction) = thread_friction {
                    friction("thread_friction", thread_friction)?;
                }
            }
        }
        friction("face_friction", self.face_friction)?;
        // Up to 1, and not 1, which would leave nothing of the least.
        within("scatter", self.scatter, 0.0, 1.0_f64.next_down())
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
    nominal: f64,
    pitch: f64,
    /// The screw's pitch diameter, d2, and the tapped thread's, D2.
    flank: f64,
    /// The screw's root, d3.
    root: f64,
    /// The tapped thread's least diameter, D1.
    bore: f64,
    /// The stress area's diameter.
    stress: f64,
}

impl Form {
    fn of(thread: Thread) -> Self {
        let (nominal, pitch) = (thread.diameter.mm(), thread.pitch.mm());
        let flank = nominal - 0.649519 * pitch;
        let root = nominal - 1.226869 * pitch;
        Form {
            nominal,
            pitch,
            flank,
            root,
            bore: nominal - 1.082532 * pitch,
            stress: (flank + root) / 2.0,
        }
    }

    /// As, the area a screw's stress is taken over.
    fn stress_area(&self) -> f64 {
        disc(self.stress)
    }

    /// What turns the thread, in mm: its torque over the preload it makes (row 9).
    fn arm(&self, friction: f64) -> f64 {
        let (cos, _) = half_angle();
        self.flank / 2.0 * (self.pitch / (PI * self.flank) + friction / cos)
    }

    /// The load that strips the thread of a screw and a plate, their shear strengths
    /// `screw` and `plate`, over `turns` of it: the lesser of the plate's and the screw's
    /// (row 16, in a tapped hole).
    fn strips_at(&self, turns: f64, screw: f64, plate: f64) -> f64 {
        let (screw, plate) = (screw * self.screw_turn(), plate * self.plate_turn());
        let ratio = plate / screw;
        (plate * turns * plate_bends(ratio)).min(screw * turns * screw_bends(ratio))
    }

    /// The area one turn shears through in the plate, as the screw's crests strip it.
    fn plate_turn(&self) -> f64 {
        let (_, tan) = half_angle();
        PI * self.nominal * (self.pitch / 2.0 + (self.nominal - self.flank) * tan)
    }

    /// The area one turn shears through in the screw.
    fn screw_turn(&self) -> f64 {
        let (_, tan) = half_angle();
        PI * self.bore * (self.pitch / 2.0 + (self.flank - self.bore) * tan)
    }
}

/// How a thread that bends under its load takes more or less than its area says, the
/// plate's and the screw's, by the plate's strength over the screw's: row 16's c3 and c2.
fn plate_bends(ratio: f64) -> f64 {
    if ratio >= 1.0 {
        return 0.897;
    }
    let r = ratio.max(0.4);
    0.728 + 1.769 * r - 2.896 * r * r + 1.296 * r * r * r
}

fn screw_bends(ratio: f64) -> f64 {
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

/// The strength of `joint`, or why these formulas don't read it.
pub fn strength(joint: &Joint) -> Result<Strength, Unfit> {
    joint.check()?;
    let form = Form::of(joint.screw.thread);
    let clamp = joint
        .preload
        .as_ref()
        .map(|preload| clamp(joint, preload, &form));
    let mut checks = Vec::new();
    if let (Some(preload), Some(clamp)) = (&joint.preload, &clamp) {
        clamp_checks(joint, preload, clamp, &form, &mut checks);
    }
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
            check: Checked::Stripping,
            load: None,
            value: given(screw.tensile_strength, Part::Screw, Key::TensileStrength)
                .map(|tensile| tensile * form.stress_area()),
            limit: shear.map(|(screw, plate)| form.strips_at(turns, screw, plate)),
        });
    }
    // Stable, so equal ratios keep the order they're worked in.
    let place = |check: &Check| check.ratio().map_or(f64::INFINITY, shown);
    checks.sort_by(|a, b| place(a).total_cmp(&place(b)));
    Ok(Strength { clamp, checks })
}

/// The loads a joint is judged under, each with its place, or the one with none.
fn cases(joint: &Joint) -> Vec<(Option<usize>, Load)> {
    if joint.loads.is_empty() {
        let none = Load {
            axial: 0.0,
            shear: 0.0,
            entry: 0.0,
        };
        return vec![(None, none)];
    }
    let loads = joint.loads.iter().cloned().enumerate();
    loads.map(|(i, load)| (Some(i), load)).collect()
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
                least: gains * (at.least - at.assembly) + 0.0,
                most: gains * (at.most - at.assembly) + 0.0,
            }
        })
    });
    let (loses, gains) = match &heat {
        None => (Ok(0.0), Ok(0.0)),
        Some(Ok(heat)) => (
            Ok(heat.least.min(heat.most).min(0.0)),
            Ok(heat.least.max(heat.most).max(0.0)),
        ),
        Some(Err(needs)) => (Err(needs.clone()), Err(needs.clone())),
    };
    let left = loses.map(|loses| (least - settling + loses).max(0.0));
    let unloaded: Known = gains.map(|gains| most + gains);
    let screw_most = cases(joint)
        .iter()
        .map(|(_, load)| {
            let entering = load.entry * load.axial;
            // The share matters only to a load with some of the plates between where it
            // comes in.
            let carried = if entering > 0.0 {
                both(&unloaded, &share).map(|(unloaded, share)| unloaded + share * entering)
            } else {
                unloaded.clone()
            };
            // Past parting, the screw carries all of the load and nothing else.
            carried.map(|carried| carried.max(load.axial))
        })
        .collect();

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
        screw_most,
    }
}

/// Every check a preload lets be made, rows 13 to 15 and 17, in [`Checked`]'s order.
fn clamp_checks(
    joint: &Joint,
    preload: &Preload,
    clamp: &Clamp,
    form: &Form,
    checks: &mut Vec<Check>,
) {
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
        let section = PI * form.stress * form.stress * form.stress / 16.0;
        clamp.most * form.arm(friction) / section
    });
    checks.push(Check {
        check: Checked::Tightening,
        load: None,
        value: Ok((pulled * pulled + 3.0 * twisted * twisted).sqrt()),
        limit: given(screw.yield_strength, Part::Screw, Key::YieldStrength),
    });

    let cases = cases(joint);
    let mut screw_against = |check, limit: Known, over: f64| {
        for ((load, _), most) in cases.iter().zip(&clamp.screw_most) {
            checks.push(Check {
                check,
                load: *load,
                value: most.clone().map(|most| most / over),
                limit: limit.clone(),
            });
        }
    };
    let proof = given(screw.proof_strength, Part::Screw, Key::ProofStrength);
    let area = form.stress_area();
    screw_against(Checked::ScrewProof, proof.map(|proof| proof * area), 1.0);
    if let End::Nut { proof_load, .. } = joint.end {
        let limit = given(proof_load, Part::Nut, Key::ProofLoad);
        screw_against(Checked::NutProof, limit, 1.0);
    }
    let pressed = |at: usize, plate: Option<&Plate>| {
        let strength = plate.and_then(|plate| plate.yield_strength);
        given(strength, Part::Plate(at), Key::YieldStrength)
    };
    let head = joint.head();
    let limit = pressed(0, joint.plates.first());
    screw_against(
        Checked::HeadPressure,
        limit,
        ring(head.on_plate(), head.seat),
    );
    if let Some(nut) = joint.nut() {
        let limit = pressed(joint.plates.len() - 1, joint.plates.last());
        screw_against(Checked::NutPressure, limit, ring(nut.on_plate(), nut.seat));
    }

    // All of the load is taken off the plates (rows 8 and 13).
    for (place, load) in joint.loads.iter().enumerate() {
        checks.push(Check {
            check: Checked::Separation,
            load: Some(place),
            value: Ok(load.axial),
            limit: clamp.left.clone(),
        });
        let gripped = clamp.left.clone().map(|left| (left - load.axial).max(0.0));
        checks.push(Check {
            check: Checked::Slip,
            load: Some(place),
            value: Ok(load.shear),
            limit: gripped.map(|gripped| preload.face_friction * gripped),
        });
    }
}
