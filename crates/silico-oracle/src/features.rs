//! Sketch-feature cases (M3.6, docs/design/m3.6-sketch-features.md, S9): pads, pockets,
//! revolves, and grooves, each a feature of one Silico document whose note ends with its
//! analytic expected values. FreeCAD 1.1.3 builds each case's features as its PartDesign
//! features (Pad, Pocket, Revolution, Groove, each with `Refine = False`, design S8) from
//! the same sketches, at the coordinates the document stores, and its measures are checked
//! against the expected values ([`against_expected`]): the cases are checked independently
//! of Silico. Silico rebuilds the document through the core's commands ([`silico`]), and its
//! measures are compared with FreeCAD's ([`compare`]) and with the expected values
//! ([`run`], which `silico-oracle run` reports).
//!
//! Pattern cases (M6.4, docs/design/m6.0-patterns.md, section 11) are a second document,
//! [`PATTERNS`], read the same way: each linear pattern, polar pattern, and mirror is a case
//! too, built by FreeCAD as PartDesign's `LinearPattern`, `PolarPattern`, and `Mirrored`
//! (`Refine = False`). A direction, axis, or plane that's an element's name is found in
//! FreeCAD's build by its geometry, as Silico's rebuild describes it ([`describe`]), as a
//! measure case's elements are.
//!
//! Shell cases (M6.10, docs/ports/shell.md, §5) are a third document, [`SHELLS`]: each shell
//! is a case, built by FreeCAD as PartDesign's `Thickness` (Skin, `Intersection` off,
//! `Refine = False`), its faces found in FreeCAD's build of its base by their geometry, as
//! Silico's rebuild describes them.
//!
//! Hole cases (M6.12, docs/ports/hole.md, section 7.10) are a fourth document, [`HOLES`]:
//! each hole is a case, built by FreeCAD as PartDesign's `Hole` (`Refine = False`,
//! `BaseProfileType` 7, threads off, the head cut's values custom), and each pattern or
//! mirror of a hole is a case as a pattern of a pocket is. A hole's sketch must give the
//! same holes by FreeCAD's set (the centres of circles and arcs that aren't construction,
//! and lone points) as by Silico's rule (every point that isn't construction), or the case
//! is refused, Silico's set taken from the core's own rule
//! ([`silico_core::hole::hole_points`]).
//!
//! Plane cases (docs/ports/construction-planes.md, section 7.8) are a fifth document,
//! [`PLANES`]: pads of sketches on construction planes, and mirrors about them, each a case
//! as a pad or a mirror is. FreeCAD builds each plane as a `PartDesign::Plane` by its mode
//! (`FlatFace` on `from` for an offset or angled plane, `ThreePointsPlane`, or
//! `NormalToEdge` with its `MapPathParameter`), and attaches each sketch on a plane
//! `FlatFace` to its datum. How each is attached past its mode, its `AttachmentOffset` and
//! `MapReversed`, is written by hand in its note ([`Attachment`]), from section 7.3's frame
//! worked by hand, never read from Silico's model; a sketch's offset may move it only within
//! its datum's plane, which the harness checks here and again in FreeCAD's build.
//!
//! Draft cases (M6.16, docs/ports/draft.md, section 7.7) are a sixth document, [`DRAFTS`]:
//! each draft is a case, built by FreeCAD as PartDesign's `Draft` (`Refine = False`, no
//! `PullDirection`, so the pull is the neutral plane's normal), its faces, and a neutral
//! face, found in FreeCAD's build of its base by their geometry, and `Reversed` turned round
//! where a neutral face's surface axis points into the solid, against Silico's outward
//! normal (decision 1).
//! Loft cases (M6.L3, docs/ports/loft.md, section 5) are a seventh document, [`LOFTS`]: each
//! loft and loft cut is a case, built by FreeCAD as PartDesign's `AdditiveLoft` or
//! `SubtractiveLoft` (`Refine = False`), its first section the `Profile` and the rest its
//! `Sections`, with `Ruled` and `Closed` as the document has them. Every FreeCAD section is
//! drawn from the case file alone, as any sketch is, each loop's curves together and its
//! outer loop's first, and a point section's point as a point ([`section_geometry`]), never
//! from Silico's matching, which would make the oracle's input depend on the code under
//! test: FreeCAD walks each section from how its first one is drawn, so a case's sketches are
//! drawn as FreeCAD's own test draws them, and its expected values, worked by hand, say what
//! the untwisted loft measures.
//! Sweep cases (M6.S4, docs/ports/sweep.md, section 5) are an eighth document, [`SWEEPS`]:
//! each sweep and sweep cut is a case, built by FreeCAD as PartDesign's `AdditivePipe` or
//! `SubtractivePipe` (`Refine = False`), its `Profile` the sweep's sketch and its `Spine` the
//! path sketch's edges (its curves that aren't construction, as Silico's path is, never its
//! lone points, which FreeCAD's pipe refuses in a spine), `Mode` `Standard` for `follow` and
//! `Fixed` for `fixed`, and `Transition` and `Transformation` FreeCAD's defaults,
//! `Transformed` and `Constant`, which a smooth path never reaches. FreeCAD sweeps a profile
//! where it lies along the whole spine, both ways from the point of it nearest the profile
//! (OCCT's placement), and Silico from the path's end on the profile's plane (decision 3),
//! so each case's open path meets that plane only at its start, and each closed one crosses
//! it inside the profile at the point nearest it, where both build the same solid; an open
//! path that comes back across the plane nearer the profile is a recorded divergence
//! (section 2's S7d).
//!
//! A fillet is a case too (M7.7), built by FreeCAD as PartDesign's `Fillet` (`Refine = False`),
//! its edges found as a shell's faces are: the parametric cases
//! ([`parametric`](crate::parametric)) have them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;
use silico_core::Error;
use silico_core::command::rebuild;
use silico_core::document::{
    Axis, Checked, Copies, DepthTo, DrillPoint, ElementId, Feature, FeatureId, HelixExtent,
    HelixHand, HoleExtent, HoleHead, LinearDistribution, Operation, OriginAxis, OriginOrName,
    OriginPlane, PadExtent, Plane, PlaneMethod, PlaneReference, PocketExtent, PolarDistribution,
    Position, ShellDirection, ShellJoin, Sketch, SweepOrientation, TurnExtent, read,
    skipped_in_range,
};
use silico_core::kernel::KernelWorker;
use silico_core::pool::KernelPool;
use silico_core::recompute::{FeatureOutcome, Model, Recompute};
use silico_protocol::arc_from_points;

use crate::compare::{Measured, Outcome, Tolerance, boxes_close, close, differences, size};
use crate::freecad;
use crate::measures::{self, Element};

/// The file of sketch-feature cases in an oracle directory: a Silico document.
pub const FILE: &str = "sketch-features.silico";

/// The file of pattern cases in an oracle directory (M6.4): a Silico document, whose linear
/// patterns, polar patterns, and mirrors are cases as its pads, pockets, revolves, and
/// grooves are.
pub const PATTERNS: &str = "patterns.silico";

/// The file of shell cases in an oracle directory (M6.10): a Silico document, whose shells
/// are cases as its pads are.
pub const SHELLS: &str = "shells.silico";

/// The file of hole cases in an oracle directory (M6.12): a Silico document, whose holes,
/// and patterns and mirrors of them, are cases as its pads are.
pub const HOLES: &str = "holes.silico";

/// The file of helix cases in an oracle directory (Helix 4): a Silico document, whose
/// helices and helix cuts are cases as its pads are.
pub const HELICES: &str = "helices.silico";
/// The file of loft cases in an oracle directory (M6.L3): a Silico document, whose lofts and
/// loft cuts are cases as its pads are.
pub const LOFTS: &str = "lofts.silico";
/// The file of sweep cases in an oracle directory (M6.S4): a Silico document, whose sweeps
/// and sweep cuts are cases as its pads are.
pub const SWEEPS: &str = "sweeps.silico";

/// The file of plane cases in an oracle directory: a Silico document whose pads of sketches
/// on construction planes, and mirrors about them, are cases as any pad or mirror is, each
/// plane and each sketch on one saying in its note how FreeCAD attaches it ([`Attachment`]).
pub const PLANES: &str = "planes.silico";

/// What a note says of how FreeCAD attaches its datum plane or its sketch on one, past the
/// mode the harness gives it, after `FreeCAD: `: `offset X Y Z` (the `AttachmentOffset`'s
/// translation), `axis X Y Z` and `angle A` (its rotation, in degrees), and `reversed`
/// `true` or `false` (`MapReversed`), separated by `; `, ending with a full stop.
pub const ATTACHED: &str = "FreeCAD: ";

/// How FreeCAD attaches a datum plane, or a sketch on one, past its mode, written by hand in
/// its note ([`ATTACHED`]) from the frame section 7.3 works by hand: its `AttachmentOffset`,
/// a turn of `angle` degrees about `axis` and then a move by `offset`, in the frame the mode
/// gives, and `MapReversed`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Attachment {
    pub offset: [f64; 3],
    pub axis: [f64; 3],
    pub angle: f64,
    pub reversed: bool,
}

impl Attachment {
    /// The attachment `note` says, after [`ATTACHED`]; none if it says none.
    pub fn parse(note: &str) -> Result<Option<Attachment>, String> {
        let Some((_, values)) = note.split_once(ATTACHED) else {
            return Ok(None);
        };
        let Some(values) = values.strip_suffix('.') else {
            return Err("its FreeCAD attachment doesn't end its note with a full stop".to_owned());
        };
        let mut found: BTreeMap<&str, &str> = BTreeMap::new();
        for item in values.split("; ") {
            let (key, value) = item.split_once(' ').unwrap_or((item, ""));
            if !matches!(key, "offset" | "axis" | "angle" | "reversed") {
                return Err(format!("{key:?} isn't part of a FreeCAD attachment"));
            }
            if found.insert(key, value).is_some() {
                return Err(format!("its FreeCAD attachment gives {key} twice"));
            }
        }
        let numbers = |key: &str, want: usize| -> Result<Vec<f64>, String> {
            let value = found
                .get(key)
                .ok_or_else(|| format!("its FreeCAD attachment doesn't give its {key}"))?;
            let numbers = value
                .split(' ')
                .map(|w| {
                    w.parse::<f64>()
                        .ok()
                        .filter(|x| x.is_finite())
                        .ok_or_else(|| format!("{key}'s value {w:?} isn't a finite number"))
                })
                .collect::<Result<Vec<f64>, String>>()?;
            if numbers.len() == want {
                Ok(numbers)
            } else {
                let noun = if want == 1 { "number" } else { "numbers" };
                Err(format!("{key} takes {want} {noun}, not {}", numbers.len()))
            }
        };
        let triple = |key: &str| numbers(key, 3).map(|n| [n[0], n[1], n[2]]);
        let axis = triple("axis")?;
        // FreeCAD makes the axis a unit by its length, sqrt(x² + y² + z²), and keeps +z
        // without a word for one whose square underflows or overflows (`Rotation::setValue`).
        let square: f64 = axis.iter().map(|c| c * c).sum();
        if !square.is_normal() {
            return Err(format!(
                "its FreeCAD attachment's axis is no direction FreeCAD can make: {axis:?}, its length squared {square:e}"
            ));
        }
        let reversed = match found.get("reversed") {
            Some(&"true") => true,
            Some(&"false") => false,
            Some(other) => return Err(format!("reversed {other:?} isn't true or false")),
            None => return Err("its FreeCAD attachment doesn't say if it's reversed".to_owned()),
        };
        Ok(Some(Attachment {
            offset: triple("offset")?,
            axis,
            angle: numbers("angle", 1)?[0],
            reversed,
        }))
    }

    /// Whether it moves what it attaches only within the plane its mode gives: no move along
    /// z, and a turn about z, or none, so a sketch on a datum stays on the datum's plane. A
    /// whole number of turns about another axis isn't none: FreeCAD turns degrees into
    /// radians and reduces them by its own 2π, which leaves a large one a tilt.
    pub fn in_plane(&self) -> bool {
        let [x, y, _] = self.axis;
        self.offset[2] == 0.0 && (self.angle == 0.0 || (x == 0.0 && y == 0.0))
    }
}

/// The file of draft cases in an oracle directory (M6.16): a Silico document, whose drafts
/// are cases as its pads are.
pub const DRAFTS: &str = "drafts.silico";

/// What a case's note says its feature's solid measures, after `Expected: `: `volume V`,
/// and as the source gives them `area A`, `faces F`, `edges E`, `vertices N`, `box X0 Y0 Z0
/// X1 Y1 Z1` (the tight box's corners), and `center X Y Z` (of mass), separated by `; `,
/// ending with a full stop.
pub const EXPECTED: &str = "Expected: ";

/// What a case's solid should measure, from an independent source: a formula, or FreeCAD's
/// own test of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Expected {
    pub volume: f64,
    pub area: Option<f64>,
    pub faces: Option<u32>,
    pub edges: Option<u32>,
    pub vertices: Option<u32>,
    pub bounds: Option<[[f64; 3]; 2]>,
    pub center: Option<[f64; 3]>,
}

impl Expected {
    /// The values `note` ends with, after [`EXPECTED`].
    pub fn parse(note: &str) -> Result<Expected, String> {
        let Some((_, values)) = note.split_once(EXPECTED) else {
            return Err(format!(
                "its note doesn't say what it's expected to measure (\"{EXPECTED}...\")"
            ));
        };
        let Some(values) = values.strip_suffix('.') else {
            return Err("its expected values don't end with a full stop".to_owned());
        };
        let mut found: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
        for item in values.split("; ") {
            let mut words = item.split(' ');
            let key = words.next().unwrap_or_default();
            let numbers = words
                .map(|w| {
                    w.parse::<f64>()
                        .ok()
                        .filter(|x| x.is_finite())
                        .ok_or_else(|| format!("{key}'s value {w:?} isn't a finite number"))
                })
                .collect::<Result<Vec<f64>, String>>()?;
            let want = match key {
                "volume" | "area" | "faces" | "edges" | "vertices" => 1,
                "box" => 6,
                "center" => 3,
                _ => return Err(format!("{key:?} isn't something a case expects")),
            };
            if numbers.len() != want {
                return Err(format!("{key} takes {want} numbers, not {}", numbers.len()));
            }
            if found.insert(key, numbers).is_some() {
                return Err(format!("{key} is expected twice"));
            }
        }
        let count = |key: &str| -> Result<Option<u32>, String> {
            found
                .get(key)
                .map(|n| {
                    let n = n[0];
                    // A count: a whole number that fits.
                    if n.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&n) {
                        Ok(n as u32)
                    } else {
                        Err(format!("{key} {n} isn't a count"))
                    }
                })
                .transpose()
        };
        let volume = found
            .get("volume")
            .map(|v| v[0])
            .ok_or_else(|| "its expected values don't give its volume".to_owned())?;
        Ok(Expected {
            volume,
            area: found.get("area").map(|a| a[0]),
            faces: count("faces")?,
            edges: count("edges")?,
            vertices: count("vertices")?,
            bounds: found
                .get("box")
                .map(|b| [[b[0], b[1], b[2]], [b[3], b[4], b[5]]]),
            center: found.get("center").map(|c| [c[0], c[1], c[2]]),
        })
    }
}

/// One case: a pad, pocket, revolve, or groove of the document.
#[derive(Debug, Clone)]
pub struct FeatureCase {
    /// The feature's name.
    pub name: String,
    pub note: String,
    pub feature: FeatureId,
    pub expected: Expected,
    /// The features FreeCAD builds it from, in timeline order, in its terms.
    pub model: Vec<PartDesignFeature>,
    /// How far the two sides' measures may be apart, and FreeCAD's from the expected
    /// values: by what the case's solid is made of, as [`Tolerance::of`] says for a shape.
    pub tolerance: Tolerance,
}

/// The document of cases, through the gate, and its cases in timeline order.
#[derive(Debug, Clone)]
pub struct Cases {
    pub document: Checked,
    pub cases: Vec<FeatureCase>,
}

/// The cases in `dir`'s [`PLANES`], as [`load`] reads [`FILE`]'s; none if it has none.
pub fn load_planes(dir: &Path) -> Result<Option<Cases>, String> {
    load_file(dir, PLANES)
}

/// The cases in `dir`'s [`FILE`]; none if it has none. Every pad, pocket, revolve, and
/// groove is a case and says what it's expected to measure; every solid is one of them or
/// is used by a later feature, so no solid goes unchecked.
pub fn load(dir: &Path) -> Result<Option<Cases>, String> {
    load_file(dir, FILE)
}

/// The cases in `dir`'s [`PATTERNS`], as [`load`] reads [`FILE`]'s, each linear pattern,
/// polar pattern, and mirror a case too; none if it has none.
pub fn load_patterns(dir: &Path) -> Result<Option<Cases>, String> {
    load_file(dir, PATTERNS)
}

/// The cases in `dir`'s [`SHELLS`], as [`load`] reads [`FILE`]'s, each shell a case too;
/// none if it has none.
pub fn load_shells(dir: &Path) -> Result<Option<Cases>, String> {
    load_file(dir, SHELLS)
}

/// The cases in `dir`'s [`HOLES`], as [`load`] reads [`FILE`]'s, each hole a case too;
/// none if it has none.
pub fn load_holes(dir: &Path) -> Result<Option<Cases>, String> {
    load_file(dir, HOLES)
}

/// The helix cases in `dir`, as [`load`] the sketch-feature cases.
pub fn load_helices(dir: &Path) -> Result<Option<Cases>, String> {
    load_file(dir, HELICES)
}

/// The cases in `dir`'s [`DRAFTS`], as [`load`] reads [`FILE`]'s, each draft a case too;
/// none if it has none.
pub fn load_drafts(dir: &Path) -> Result<Option<Cases>, String> {
    load_file(dir, DRAFTS)
}

/// The cases in `dir`'s [`LOFTS`], as [`load`] reads [`FILE`]'s, each loft and loft cut a
/// case too; none if it has none.
pub fn load_lofts(dir: &Path) -> Result<Option<Cases>, String> {
    load_file(dir, LOFTS)
}

/// The cases in `dir`'s [`SWEEPS`], as [`load`] reads [`FILE`]'s, each sweep and sweep cut
/// a case too; none if it has none.
pub fn load_sweeps(dir: &Path) -> Result<Option<Cases>, String> {
    load_file(dir, SWEEPS)
}

/// The cases in `dir`'s `file`; none if it has none.
pub(crate) fn load_file(dir: &Path, file: &str) -> Result<Option<Cases>, String> {
    let path = dir.join(file);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("can't read {}: {e}", path.display())),
    };
    let at = |e: String| format!("{}: {e}", path.display());
    let document = read(&bytes).map_err(|e| at(e.to_string()))?;
    let checked = Checked::new(document).map_err(|invalid| {
        let errors: Vec<String> = invalid.errors().iter().map(ToString::to_string).collect();
        at(errors.join("; "))
    })?;
    let cases = cases(checked.document().features.as_slice()).map_err(at)?;
    Ok(Some(Cases {
        document: checked,
        cases,
    }))
}

/// Each case of `features`, a gated document's.
fn cases(features: &[Feature]) -> Result<Vec<FeatureCase>, String> {
    let index: BTreeMap<&FeatureId, usize> = features
        .iter()
        .enumerate()
        .map(|(i, f)| (&f.id, i))
        .collect();
    let used: BTreeSet<&FeatureId> = features
        .iter()
        .flat_map(|f| f.operation.inputs().into_iter().map(|(_, id)| id))
        .collect();
    let mut names = BTreeSet::new();
    let mut found = Vec::new();
    for feature in features {
        let id = &feature.id;
        let note = feature.note.clone().unwrap_or_default();
        if !is_case(&feature.operation) {
            if note.contains(EXPECTED) {
                return Err(format!(
                    "{id} isn't a pad, pocket, revolve, or groove, nor a hole, helix, helix cut, sweep, sweep cut, pattern, mirror, shell, draft, fillet, loft, or loft cut, so it isn't a case, but its note says what it's expected to measure"
                ));
            }
            if feature.operation.makes_solid() && !used.contains(id) {
                return Err(format!(
                    "{id} makes a solid that isn't a case and that no case uses"
                ));
            }
            continue;
        }
        let name = feature.name.as_str().to_owned();
        if !names.insert(name.clone()) {
            return Err(format!("two cases are named {name}"));
        }
        let expected = Expected::parse(&note).map_err(|e| format!("{id} ({name}): {e}"))?;
        let chain = chain(features, &index, id).map_err(|e| format!("{id} ({name}): {e}"))?;
        let model = chain
            .iter()
            .map(|f| part_design(f, features, &index))
            .collect::<Result<Vec<_>, String>>()
            .map_err(|e| format!("{id} ({name}): {e}"))?;
        // A case on a construction plane is about where its frame lands, which a frame turned
        // or flipped keeps the volume, area, and counts of: only its centre of mass tells.
        let on_plane = model.iter().any(|f| {
            matches!(
                f,
                PartDesignFeature::Datum(_) | PartDesignFeature::SketchOnDatum { .. }
            )
        });
        if on_plane && expected.center.is_none() {
            return Err(format!(
                "{id} ({name}) is built on a construction plane, but its note doesn't give its center, which alone pins where the plane's frame lands"
            ));
        }
        found.push(FeatureCase {
            name,
            note,
            feature: id.clone(),
            expected,
            tolerance: tolerance(&chain, features, &index),
            model,
        });
    }
    Ok(found)
}

/// A pad, pocket, revolve, groove, hole, helix, helix cut, sweep, or sweep cut (each a
/// feature of a sketch), a linear pattern, polar pattern, or mirror, a shell, a draft, a
/// fillet, or a loft or loft cut: what a case is.
fn is_case(operation: &Operation) -> bool {
    operation.sketch().is_some()
        || matches!(
            operation,
            Operation::LinearPattern { .. }
                | Operation::PolarPattern { .. }
                | Operation::Mirror { .. }
                | Operation::Shell { .. }
                | Operation::Draft { .. }
                | Operation::Fillet { .. }
                | Operation::Loft { .. }
                | Operation::LoftCut { .. }
        )
}

/// The PartDesign body FreeCAD builds the pad, pocket, revolve, groove, helix, or pattern `id` of
/// `features` (a gated document's) as, as a case's model is: its chain, in FreeCAD's terms,
/// its references by name not yet described ([`describe_model`]).
pub(crate) fn part_design_model(
    features: &[Feature],
    id: &FeatureId,
) -> Result<Vec<PartDesignFeature>, String> {
    let index: BTreeMap<&FeatureId, usize> = features
        .iter()
        .enumerate()
        .map(|(i, f)| (&f.id, i))
        .collect();
    chain(features, &index, id)?
        .iter()
        .map(|f| part_design(f, features, &index))
        .collect()
}

/// The features `id` is built from, and it, in timeline order: its bases, back to a
/// primitive or a sweep or loft with none, the sketches each sweep or loft uses (a sweep
/// along a path its path's too), and the
/// construction planes its sketches lie on and its mirrors mirror about, with the planes
/// those are built on. A case's bases are one line, as a PartDesign body's features are; a
/// plane on a solid off that line is refused, since FreeCAD would fuse that solid into the
/// body.
fn chain<'a>(
    features: &'a [Feature],
    index: &BTreeMap<&FeatureId, usize>,
    id: &FeatureId,
) -> Result<Vec<&'a Feature>, String> {
    let place = |id: &FeatureId| {
        index
            .get(id)
            .copied()
            .ok_or_else(|| format!("{id} isn't a feature"))
    };
    let mut wanted = BTreeSet::new();
    let mut at = Some(place(id)?);
    while let Some(i) = at {
        wanted.insert(i);
        let feature = &features[i];
        for (_, sketch) in feature.operation.sketches() {
            wanted.insert(place(sketch)?);
        }
        at = match &feature.operation {
            Operation::Pad { base, .. }
            | Operation::Revolve { base, .. }
            | Operation::Helix { base, .. }
            | Operation::Loft { base, .. }
            | Operation::Sweep { base, .. } => base.as_ref().map(place).transpose()?,
            // A pattern's originals are in its base's chain (the gate's rule), so reached.
            Operation::Pocket { base, .. }
            | Operation::Groove { base, .. }
            | Operation::HelixCut { base, .. }
            | Operation::LinearPattern { base, .. }
            | Operation::PolarPattern { base, .. }
            | Operation::Mirror { base, .. }
            | Operation::Shell { base, .. }
            | Operation::Draft { base, .. }
            | Operation::Fillet { base, .. }
            | Operation::Hole { base, .. }
            | Operation::LoftCut { base, .. }
            | Operation::SweepCut { base, .. } => Some(place(base)?),
            Operation::Box { .. }
            | Operation::Cylinder { .. }
            | Operation::Sphere { .. }
            | Operation::Cone { .. }
            | Operation::Torus { .. } => None,
            other => {
                return Err(format!(
                    "{} is a {}, which a feature case doesn't build",
                    feature.id,
                    other.type_name()
                ));
            }
        };
    }
    // The construction planes its sketches lie on, its mirrors mirror about, and its drafts
    // draft about, and those they're built from, each built before what uses it: FreeCAD's
    // datums, in the body.
    let mut planes: Vec<FeatureId> = wanted
        .iter()
        .filter_map(|&i| match &features[i].operation {
            Operation::Sketch(sketch) => match &sketch.plane {
                Plane::Feature(on) => Some(on.feature.clone()),
                Plane::Origin(_) | Plane::Face(_) => None,
            },
            Operation::Mirror {
                plane: PlaneReference::Feature(plane),
                ..
            }
            | Operation::Draft {
                neutral: PlaneReference::Feature(plane),
                ..
            } => Some(plane.clone()),
            _ => None,
        })
        .collect();
    // A support's feature, as the datum the harness builds holds it: a [`FeatureId`] written
    // as text, so always one.
    let id_of = |of: &str| FeatureId::new(of).ok_or_else(|| format!("{of} isn't a feature's ID"));
    let mut solids = BTreeSet::new();
    while let Some(plane) = planes.pop() {
        let i = place(&plane)?;
        if !wanted.insert(i) {
            continue;
        }
        let Operation::Plane { method, .. } = &features[i].operation else {
            return Err(format!("{plane} isn't a plane"));
        };
        // Each support by the feature it's of: a plane's datum, or the solid an element is of.
        for support in DatumAttacher::of(method)?.support {
            match support {
                Reference::Datum { of } => planes.push(id_of(&of)?),
                Reference::Element { of, .. } => {
                    let of = id_of(&of)?;
                    solids.insert((plane.clone(), place(&of)?, of));
                }
                Reference::Origin { .. } => {}
            }
        }
    }
    // A plane's datum is attached to an element of a solid FreeCAD has built in the body,
    // which the case's solid is built on: a solid off its chain would be fused into it.
    for (plane, i, of) in solids {
        if !wanted.contains(&i) {
            return Err(format!(
                "{plane} is on {of}'s solid, which isn't in {id}'s chain: a plane case's planes are on the solids its feature is built on"
            ));
        }
    }
    Ok(wanted.into_iter().map(|i| &features[i]).collect())
}

/// The case's tolerance: a sweep of a sketch with an arc or circle, a revolve, a groove, a
/// hole, or a primitive other than a box is curved, as [`Tolerance::of`] has a shape; a
/// boolean (a sweep onto a base) with a curved operand makes it a curved boolean, but for a
/// hole's cut, or a pattern's or mirror's of holes alone. A hole's walls are revolutions
/// about its axis, drilled square into its sketch's plane, so where they meet its base's
/// planar faces they meet them in exact circles, as the two sides of a curved shape's
/// surfaces are the same analytic ones, and a curved boolean's tolerance would let a hole a
/// fraction of a millimetre off pass on its centre (docs/ports/hole.md, section 7.10, has
/// the agreement measured). A hole cut on a base that's a curved boolean already stays one;
/// a hole whose wall met a curved face would be held too tight, and fail loudly rather than
/// pass. A chain holding a helix or helix cut is held to [`Tolerance::HELIX`], whatever else
/// it holds: its sides are B-spline sweeps (docs/ports/helix.md, section 7.8), and `HELIX`
/// is no tighter than any other tolerance this gives.
fn tolerance(
    chain: &[&Feature],
    features: &[Feature],
    index: &BTreeMap<&FeatureId, usize>,
) -> Tolerance {
    let curved_sketch = |id: &FeatureId| {
        index.get(id).is_some_and(|&i| {
            matches!(&features[i].operation, Operation::Sketch(s) if !s.circles.is_empty() || !s.arcs.is_empty())
        })
    };
    let hole = |id: &FeatureId| {
        index
            .get(id)
            .is_some_and(|&i| matches!(features[i].operation, Operation::Hole { .. }))
    };
    let (mut curved, mut curved_boolean, mut helix) = (false, false, false);
    for feature in chain {
        let exact_cut = match &feature.operation {
            Operation::Hole { .. } => true,
            Operation::LinearPattern { copies, .. }
            | Operation::PolarPattern { copies, .. }
            | Operation::Mirror { copies, .. } => match copies {
                Copies::Features { features } => features.iter().all(hole),
                Copies::Solid => false,
            },
            _ => false,
        };
        let own = match &feature.operation {
            Operation::Sketch(_) | Operation::Plane { .. } => continue,
            Operation::Box { .. } => false,
            Operation::Revolve { .. } | Operation::Groove { .. } => true,
            Operation::Pad { sketch, .. } | Operation::Pocket { sketch, .. } => {
                curved_sketch(sketch)
            }
            // A pattern's copies are of what's in its chain, already counted; the boolean
            // they're fused or cut in is, as any based feature's.
            Operation::LinearPattern { .. }
            | Operation::PolarPattern { .. }
            | Operation::Mirror { .. } => false,
            // The arc join rounds where offset faces part with tubes and balls; the
            // intersection join extends planes into planes.
            Operation::Shell { join, .. } => *join == ShellJoin::Arc,
            // A draft turns planes into planes, and cylinders and cones into cones: what it
            // drafts is as curved as its base, already counted.
            Operation::Draft { .. } => false,
            // A hole's walls are revolutions: cylinders and cones.
            Operation::Hole { .. } => true,
            // A loft's walls are ruled or smoothed surfaces between its sections.
            Operation::Loft { .. } | Operation::LoftCut { .. } => true,
            // A helix's sides are swept surfaces, approximated.
            Operation::Helix { .. } | Operation::HelixCut { .. } => {
                helix = true;
                true
            }
            // A sweep's walls are swept surfaces: along an arc, tori and other revolutions.
            Operation::Sweep { .. } | Operation::SweepCut { .. } => true,
            // A primitive other than a box, a fillet, a chamfer, a boolean: every type says,
            // so a new one has to.
            Operation::Cylinder { .. }
            | Operation::Sphere { .. }
            | Operation::Cone { .. }
            | Operation::Torus { .. }
            | Operation::Fillet { .. }
            | Operation::Chamfer { .. }
            | Operation::Fuse { .. }
            | Operation::Cut { .. }
            | Operation::Common { .. } => true,
        };
        let based = !feature.operation.inputs().is_empty();
        if based && (curved || own) && !exact_cut {
            curved_boolean = true;
        }
        curved |= own;
    }
    if helix {
        Tolerance::HELIX
    } else if curved_boolean {
        Tolerance::CURVED_BOOLEAN
    } else if curved {
        Tolerance::CURVED
    } else {
        Tolerance::PLANAR
    }
}

/// A feature of a case in FreeCAD's terms, for `oracle.py`'s `part_design`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PartDesignFeature {
    /// A primitive, made by Part's `make<Kind>` at `position`, the body's base feature.
    Primitive {
        id: String,
        shape: &'static str,
        position: [f64; 3],
        values: Vec<f64>,
    },
    /// A sketch attached to the body's origin plane (`XY_Plane`, `XZ_Plane`, `YZ_Plane`),
    /// its geometry at the coordinates the document stores and no constraints.
    Sketch {
        id: String,
        plane: &'static str,
        geometry: Vec<SketchGeometry>,
    },
    /// A Pad or Pocket: `side_type` and `method` are FreeCAD's `SideType` and `Type`.
    Pad(Extrusion),
    Pocket(Extrusion),
    /// A Revolution or Groove of `angle` degrees about `axis`, as FreeCAD 1.1.3 has them
    /// (`Type` Angle, `Midplane`, `Reversed`).
    Revolution(Revolution),
    Groove(Revolution),
    /// A LinearPattern, PolarPattern, or Mirrored (PartDesign's `Transformed`), unrefined.
    LinearPattern(LinearPattern),
    PolarPattern(PolarPattern),
    Mirrored(Mirrored),
    /// A Thickness (M6.10): Skin mode, `Intersection` off, unrefined.
    Thickness(Thickness),
    /// A Hole (M6.12): `BaseProfileType` 7, threads off, untapered, unrefined.
    Hole(Hole),
    /// An AdditiveHelix or SubtractiveHelix (Helix 4): at angle 0, unrefined.
    AdditiveHelix(Helix),
    SubtractiveHelix(Helix),
    /// A construction plane, as a `PartDesign::Plane` (docs/ports/construction-planes.md,
    /// section 7.8).
    Datum(Datum),
    /// A sketch on a construction plane, attached `FlatFace` to its datum `datum`, moved
    /// within the datum's plane as its note says ([`Attachment`]), its geometry as a
    /// sketch's on an origin plane.
    SketchOnDatum {
        id: String,
        datum: String,
        attachment: Attachment,
        geometry: Vec<SketchGeometry>,
    },
    /// A Draft (M6.16): no `PullDirection`, unrefined.
    Draft(Draft),
    /// An AdditiveLoft or SubtractiveLoft (M6.L3), unrefined.
    Loft(Loft),
    /// An AdditivePipe or SubtractivePipe (M6.S4), unrefined.
    Pipe(Pipe),
    /// A Fillet of one radius (M7.7), unrefined.
    Fillet(Fillet),
}

/// A Fillet, in FreeCAD's terms: the edges it rounds (each an element of its base, the body's
/// feature before it), and `Radius`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fillet {
    pub id: String,
    pub edges: Vec<Reference>,
    pub radius: f64,
}

/// An AdditiveHelix or SubtractiveHelix, in FreeCAD's terms (docs/ports/helix.md, section
/// 7.8): its sketch; `ReferenceAxis` a construction line of it (`axis`, by its ID), which
/// starts at the profile's height so FreeCAD's start offset is 0, as Silico's is; `Mode`
/// (`pitch-height-angle`, `pitch-turns-angle`, or `height-turns-angle`, the extent's form)
/// with the two values it takes, the third `None` for FreeCAD to derive; `Angle` and
/// `Growth` 0; `LeftHanded`; and `Reversed`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Helix {
    pub id: String,
    pub sketch: String,
    pub axis: String,
    pub mode: &'static str,
    pub pitch: Option<f64>,
    pub height: Option<f64>,
    pub turns: Option<f64>,
    pub left_handed: bool,
    pub reversed: bool,
}

/// A loft in FreeCAD's terms: an `AdditiveLoft`, or a `SubtractiveLoft` where `subtractive`,
/// its `Profile` the first of `sections` and its `Sections` the rest, in order, each a sketch
/// by its ID; `Ruled` and `Closed` as the document has them.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Loft {
    pub id: String,
    pub sections: Vec<String>,
    pub ruled: bool,
    pub closed: bool,
    pub subtractive: bool,
}

/// A sweep in FreeCAD's terms: an `AdditivePipe`, or a `SubtractivePipe` where
/// `subtractive`, its `Profile` the sketch `profile` and its `Spine` the edges of the sketch
/// `spine`, each by its ID; `Mode` `Standard` (Silico's `follow`: OCCT's corrected Frenet
/// trihedron) or `Fixed` (`fixed`: every section parallel to the profile).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pipe {
    pub id: String,
    pub profile: String,
    pub spine: String,
    pub mode: &'static str,
    pub subtractive: bool,
}

/// A construction plane in FreeCAD's terms: a `PartDesign::Plane` attached by `mode`
/// (`FlatFace`, `ThreePointsPlane`, or `NormalToEdge`) to `support`, at `at` along its edge
/// (`MapPathParameter`) for `NormalToEdge`, and as its note says past that ([`Attachment`]).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Datum {
    pub id: String,
    pub mode: &'static str,
    pub support: Vec<Reference>,
    pub at: Option<f64>,
    pub attachment: Attachment,
}

/// A Draft, in FreeCAD's terms: the faces it drafts (each an element of its base, the
/// body's feature before it), `Angle` in degrees, `NeutralPlane` (an origin plane, a planar
/// face of its base, or a construction plane's datum, whose normal FreeCAD takes as its
/// `MapReversed` leaves it, FeatureDraft.cpp:235), and `Reversed`, as Silico stores it: the
/// harness turns it round where FreeCAD's neutral face's axis points against Silico's outward
/// normal (`neutral`'s `corrected`), never for a datum's.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Draft {
    pub id: String,
    pub faces: Vec<Reference>,
    pub angle: f64,
    pub neutral: Reference,
    pub reversed: bool,
}

/// A Hole, in FreeCAD's terms (docs/ports/hole.md, section 1): its sketch, `Diameter`,
/// `HoleCutType` (`None`, `Counterbore`, or `Countersink`) with `HoleCutDiameter`, and
/// `HoleCutDepth` for a counterbore or `HoleCutCountersinkAngle` for a countersink;
/// `DepthType` (`Dimension` or `ThroughAll`) with `Depth` for a dimension; `DrillPoint`
/// (`Angled` or `Flat`, flat through all) with `DrillPointAngle` and `DrillForDepth` (the
/// depth to the tip, not the shoulder) for an angled one; and `Reversed`. What a form
/// doesn't use is `None`, and stays FreeCAD's default.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hole {
    pub id: String,
    pub sketch: String,
    pub diameter: f64,
    pub hole_cut_type: &'static str,
    pub hole_cut_diameter: Option<f64>,
    pub hole_cut_depth: Option<f64>,
    pub hole_cut_countersink_angle: Option<f64>,
    pub depth_type: &'static str,
    pub depth: Option<f64>,
    pub drill_point: &'static str,
    pub drill_point_angle: Option<f64>,
    pub drill_for_depth: bool,
    pub reversed: bool,
}

/// A Thickness, in FreeCAD's terms: the faces it removes (each an element of its base, the
/// body's feature before it), `Value`, `Reversed` (true inward, as FreeCAD's default), and
/// `Join` (`Arc` or `Intersection`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Thickness {
    pub id: String,
    pub faces: Vec<Reference>,
    pub value: f64,
    pub reversed: bool,
    pub join: &'static str,
}

/// A LinearPattern: its originals, and `Direction`'s properties, then `Direction2`'s where
/// there's a second direction.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LinearPattern {
    pub id: String,
    pub originals: Originals,
    pub directions: Vec<PatternDirection>,
}

/// What a pattern copies: its originals' tools, by ID in timeline order (the order FreeCAD
/// fuses and cuts them in, and Silico's steps run in), or `TransformMode` "Whole shape",
/// the base's whole solid.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Originals {
    Features(Vec<String>),
    WholeShape,
}

/// One direction of a LinearPattern, in FreeCAD's terms.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PatternDirection {
    pub reference: Reference,
    pub reversed: bool,
    /// `Mode`: `Extent` or `Spacing`.
    pub mode: &'static str,
    /// `Length` in Extent mode, from the first instance to the last, or `Offset` in Spacing
    /// mode, between neighbours, in mm.
    pub length: f64,
    pub occurrences: u32,
}

/// A PolarPattern, in FreeCAD's terms.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PolarPattern {
    pub id: String,
    pub originals: Originals,
    pub axis: Reference,
    pub reversed: bool,
    /// `Mode`: `Extent` or `Spacing`.
    pub mode: &'static str,
    /// `Angle` in Extent mode, or `Offset` in Spacing mode, in degrees.
    pub angle: f64,
    pub occurrences: u32,
}

/// A Mirrored, in FreeCAD's terms.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Mirrored {
    pub id: String,
    pub originals: Originals,
    pub plane: Reference,
}

/// What a pattern's direction, axis, or plane refers to, in FreeCAD's terms.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Reference {
    /// One of the body's origin features, by its role (`X_Axis`, `XY_Plane`).
    Origin { role: &'static str },
    /// An element of the solid of the feature `of` (the pattern's base), by its name in the
    /// document. FreeCAD finds it in its own build of `of` by its geometry, as Silico's
    /// rebuild describes it (`element`, which [`describe`] gives), never by its number,
    /// which the two builds needn't share.
    ///
    /// Where the two programs give it opposite senses, the harness turns FreeCAD's
    /// `Reversed` round (`corrected`), as a FreeCAD import corrects each once
    /// (docs/ports/patterns.md, decision 3): a face's direction is its outward normal in
    /// Silico and its surface's axis in FreeCAD; an edge's is `sense`, as Silico's
    /// `describe` gives it (a line from its start to its end, a circle's axis, which follow
    /// the way the profile walks its loop, M3.5), and its curve's own in FreeCAD (as the
    /// sketch drew it). Only a test that shows the difference turns `corrected` off.
    Element {
        of: String,
        name: String,
        element: Option<Element>,
        sense: Option<[f64; 3]>,
        corrected: bool,
    },
    /// A construction plane's datum, by the plane's ID, the whole datum its sub-element.
    Datum { of: String },
}

/// A sketch's curve in FreeCAD's terms, by its ID in the document, or a point of it no
/// curve holds (a lone point, FreeCAD's `Part.Point`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "curve", rename_all = "snake_case")]
pub enum SketchGeometry {
    Point {
        id: String,
        at: [f64; 2],
        construction: bool,
    },
    Line {
        id: String,
        start: [f64; 2],
        end: [f64; 2],
        construction: bool,
    },
    Circle {
        id: String,
        center: [f64; 2],
        radius: f64,
        construction: bool,
    },
    /// Counter-clockwise from `from` to `to` (radians), as Silico's arc is.
    Arc {
        id: String,
        center: [f64; 2],
        radius: f64,
        from: f64,
        to: f64,
        construction: bool,
    },
}

impl SketchGeometry {
    /// Its ID in the document.
    pub fn id(&self) -> &str {
        match self {
            SketchGeometry::Point { id, .. }
            | SketchGeometry::Line { id, .. }
            | SketchGeometry::Circle { id, .. }
            | SketchGeometry::Arc { id, .. } => id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Extrusion {
    pub id: String,
    pub sketch: String,
    pub side_type: &'static str,
    pub method: &'static str,
    pub length: f64,
    pub length2: f64,
    pub reversed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Revolution {
    pub id: String,
    pub sketch: String,
    pub axis: RevolutionAxis,
    pub angle: f64,
    pub midplane: bool,
    pub reversed: bool,
}

/// What a Revolution or Groove turns about: the sketch's own axis (`H_Axis`, `V_Axis`), or a
/// line of it, by its ID (a construction line is its `AxisN`, any other its edge).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RevolutionAxis {
    Sketch(&'static str),
    Line(String),
}

/// `feature` in FreeCAD's terms.
fn part_design(
    feature: &Feature,
    features: &[Feature],
    index: &BTreeMap<&FeatureId, usize>,
) -> Result<PartDesignFeature, String> {
    let id = feature.id.as_str().to_owned();
    let place = |p: &Position| [p[0].mm(), p[1].mm(), p[2].mm()];
    let sketch_of = |s: &FeatureId| -> Result<&Sketch, String> {
        match index.get(s).map(|&i| &features[i].operation) {
            Some(Operation::Sketch(sketch)) => Ok(sketch),
            _ => Err(format!("{s} isn't a sketch")),
        }
    };
    let primitive = |shape: &'static str, position, values: Vec<f64>| {
        Ok(PartDesignFeature::Primitive {
            id: id.clone(),
            shape,
            position: place(position),
            values,
        })
    };
    match &feature.operation {
        Operation::Box {
            position,
            length,
            width,
            height,
        } => primitive("box", position, vec![length.mm(), width.mm(), height.mm()]),
        Operation::Cylinder {
            position,
            radius,
            height,
        } => primitive("cylinder", position, vec![radius.mm(), height.mm()]),
        Operation::Sphere { position, radius } => primitive("sphere", position, vec![radius.mm()]),
        Operation::Cone {
            position,
            radius1,
            radius2,
            height,
        } => primitive(
            "cone",
            position,
            vec![radius1.mm(), radius2.mm(), height.mm()],
        ),
        Operation::Torus {
            position,
            radius1,
            radius2,
        } => primitive("torus", position, vec![radius1.mm(), radius2.mm()]),
        Operation::Sketch(sketch) => {
            // A loft's section gives FreeCAD its lone point as a point of its own even where
            // only construction curves hold it, as Silico's point section reads it.
            let section = features
                .iter()
                .any(|f| f.operation.sections().contains(&feature.id));
            let curves = |sketch| {
                if section {
                    section_geometry(sketch)
                } else {
                    geometry(sketch)
                }
            };
            match &sketch.plane {
                Plane::Origin(plane) => Ok(PartDesignFeature::Sketch {
                    id,
                    plane: origin_plane(*plane),
                    geometry: curves(sketch)?,
                }),
                // FreeCAD's FlatFace attachment, with the AttachmentOffset that turns its x onto
                // the token's (docs/ports/attacher.md, *Tests to port*), isn't in the harness yet.
                Plane::Face(_) => Err(format!(
                    "{} is a sketch on a face, which the oracle harness doesn't build in FreeCAD yet",
                    feature.id
                )),
                Plane::Feature(on) => {
                    let attachment = attachment(feature)?;
                    if !attachment.in_plane() {
                        return Err(format!(
                            "{}'s FreeCAD attachment moves it off its datum's plane: a sketch on a plane is moved only within it, by an offset with no z and a turn about z",
                            feature.id
                        ));
                    }
                    Ok(PartDesignFeature::SketchOnDatum {
                        id,
                        datum: on.feature.as_str().to_owned(),
                        attachment,
                        geometry: curves(sketch)?,
                    })
                }
            }
        }
        Operation::Pad { sketch, extent, .. } => {
            sketch_of(sketch)?;
            let (side_type, length, length2, reversed) = match *extent {
                PadExtent::OneSide { length, reversed } => ("One side", length, None, reversed),
                PadExtent::Symmetric { length } => ("Symmetric", length, None, false),
                PadExtent::TwoSides { length, length2 } => {
                    ("Two sides", length, Some(length2), false)
                }
            };
            Ok(PartDesignFeature::Pad(Extrusion {
                id,
                sketch: sketch.as_str().to_owned(),
                side_type,
                method: "Length",
                length: length.mm(),
                length2: length2.map_or(0.0, |l| l.mm()),
                reversed,
            }))
        }
        Operation::Pocket { sketch, extent, .. } => {
            sketch_of(sketch)?;
            let (side_type, method, length, length2, reversed) = match *extent {
                PocketExtent::OneSide { length, reversed } => {
                    ("One side", "Length", length.mm(), 0.0, reversed)
                }
                PocketExtent::Symmetric { length } => {
                    ("Symmetric", "Length", length.mm(), 0.0, false)
                }
                PocketExtent::TwoSides { length, length2 } => {
                    ("Two sides", "Length", length.mm(), length2.mm(), false)
                }
                PocketExtent::ThroughAll { reversed } => {
                    ("One side", "ThroughAll", 0.0, 0.0, reversed)
                }
            };
            Ok(PartDesignFeature::Pocket(Extrusion {
                id,
                sketch: sketch.as_str().to_owned(),
                side_type,
                method,
                length,
                length2,
                reversed,
            }))
        }
        Operation::Revolve {
            sketch,
            axis,
            extent,
            ..
        }
        | Operation::Groove {
            sketch,
            axis,
            extent,
            ..
        } => {
            let s = sketch_of(sketch)?;
            let axis = match axis {
                Axis::XAxis => RevolutionAxis::Sketch("H_Axis"),
                Axis::YAxis => RevolutionAxis::Sketch("V_Axis"),
                Axis::Line(line) => {
                    if !s.lines.iter().any(|l| &l.id == line) {
                        return Err(format!("{line} isn't a line of {sketch}"));
                    }
                    RevolutionAxis::Line(line.as_str().to_owned())
                }
            };
            let (angle, midplane, reversed) = match *extent {
                TurnExtent::OneSide { angle, reversed } => (angle, false, reversed),
                TurnExtent::Symmetric { angle } => (angle, true, false),
            };
            let revolution = Revolution {
                id,
                sketch: sketch.as_str().to_owned(),
                axis,
                angle: angle.degrees(),
                midplane,
                reversed,
            };
            Ok(match feature.operation {
                Operation::Revolve { .. } => PartDesignFeature::Revolution(revolution),
                _ => PartDesignFeature::Groove(revolution),
            })
        }
        Operation::LinearPattern {
            base,
            copies,
            directions,
            skip,
        } => {
            let counts: Vec<u32> = directions.iter().map(|d| d.count).collect();
            unskipped(feature, skip, &counts)?;
            let directions = directions
                .iter()
                .map(|d| {
                    let (mode, length) = match d.distribution {
                        LinearDistribution::Extent { length } => ("Extent", length),
                        LinearDistribution::Spacing { length } => ("Spacing", length),
                    };
                    PatternDirection {
                        reference: match &d.along {
                            OriginOrName::Origin(axis) => origin_axis(*axis),
                            OriginOrName::Name(name) => element(base, name.as_str()),
                        },
                        reversed: d.reversed,
                        mode,
                        length: length.mm(),
                        occurrences: d.count,
                    }
                })
                .collect();
            Ok(PartDesignFeature::LinearPattern(LinearPattern {
                id,
                originals: originals(copies, index)?,
                directions,
            }))
        }
        Operation::PolarPattern {
            base,
            copies,
            axis,
            reversed,
            distribution,
            count,
            skip,
        } => {
            unskipped(feature, skip, &[*count])?;
            let (mode, angle) = match *distribution {
                PolarDistribution::Extent { angle } => {
                    let degrees = angle.degrees();
                    // PolarPattern takes an extent within Precision::Confusion() of 360 as a
                    // whole turn (PP:270-280); Silico takes exactly 360 alone (decision 5).
                    if degrees != 360.0 && (degrees - 360.0).abs() < 1e-7 {
                        return Err(format!(
                            "{} turns {degrees} degrees, which FreeCAD 1.1.3 takes as a whole turn and Silico doesn't (docs/ports/patterns.md, decision 5)",
                            feature.id
                        ));
                    }
                    ("Extent", degrees)
                }
                PolarDistribution::Spacing { angle } => ("Spacing", angle.degrees()),
            };
            Ok(PartDesignFeature::PolarPattern(PolarPattern {
                id,
                originals: originals(copies, index)?,
                axis: match axis {
                    OriginOrName::Origin(axis) => origin_axis(*axis),
                    OriginOrName::Name(name) => element(base, name.as_str()),
                },
                reversed: *reversed,
                mode,
                angle,
                occurrences: *count,
            }))
        }
        Operation::Mirror {
            base,
            copies,
            plane,
        } => Ok(PartDesignFeature::Mirrored(Mirrored {
            id,
            originals: originals(copies, index)?,
            plane: plane_of(base, plane),
        })),
        Operation::Shell {
            base,
            faces,
            thickness,
            direction,
            join,
        } => Ok(PartDesignFeature::Thickness(Thickness {
            id,
            faces: faces
                .iter()
                .map(|face| element(base, face.as_str()))
                .collect(),
            value: thickness.mm(),
            reversed: *direction == ShellDirection::Inside,
            join: match join {
                ShellJoin::Arc => "Arc",
                ShellJoin::Intersection => "Intersection",
            },
        })),
        Operation::Draft {
            base,
            faces,
            angle,
            neutral,
            reversed,
        } => Ok(PartDesignFeature::Draft(Draft {
            id,
            faces: faces
                .iter()
                .map(|face| element(base, face.as_str()))
                .collect(),
            angle: angle.degrees(),
            neutral: plane_of(base, neutral),
            reversed: *reversed,
        })),
        Operation::Fillet {
            base,
            edges,
            radius,
        } => Ok(PartDesignFeature::Fillet(Fillet {
            id,
            edges: edges
                .iter()
                .map(|edge| element(base, edge.as_str()))
                .collect(),
            radius: radius.mm(),
        })),
        Operation::Hole {
            sketch,
            diameter,
            head,
            extent,
            ..
        } => {
            check_hole_sets_agree(&feature.id, sketch, sketch_of(sketch)?)?;
            let (hole_cut_type, hole_cut_diameter, hole_cut_depth, hole_cut_countersink_angle) =
                match *head {
                    HoleHead::None => ("None", None, None, None),
                    HoleHead::Counterbore { diameter, depth } => {
                        ("Counterbore", Some(diameter.mm()), Some(depth.mm()), None)
                    }
                    HoleHead::Countersink { diameter, angle } => (
                        "Countersink",
                        Some(diameter.mm()),
                        None,
                        Some(angle.degrees()),
                    ),
                };
            let (depth_type, depth, drill_point, drill_point_angle, drill_for_depth, reversed) =
                match *extent {
                    HoleExtent::Blind {
                        depth,
                        drill_point: DrillPoint::Angle { angle, depth_to },
                        reversed,
                    } => (
                        "Dimension",
                        Some(depth.mm()),
                        "Angled",
                        Some(angle.degrees()),
                        depth_to == DepthTo::Tip,
                        reversed,
                    ),
                    HoleExtent::Blind {
                        depth,
                        drill_point: DrillPoint::Flat,
                        reversed,
                    } => ("Dimension", Some(depth.mm()), "Flat", None, false, reversed),
                    // Through all is flat in Silico (SolidWorks'); FreeCAD draws an angled
                    // point past the base, where it cuts nothing, so it's asked for flat.
                    HoleExtent::ThroughAll { reversed } => {
                        ("ThroughAll", None, "Flat", None, false, reversed)
                    }
                };
            Ok(PartDesignFeature::Hole(Hole {
                id,
                sketch: sketch.as_str().to_owned(),
                diameter: diameter.mm(),
                hole_cut_type,
                hole_cut_diameter,
                hole_cut_depth,
                hole_cut_countersink_angle,
                depth_type,
                depth,
                drill_point,
                drill_point_angle,
                drill_for_depth,
                reversed,
            }))
        }
        Operation::Helix {
            sketch,
            axis,
            extent,
            hand,
            ..
        }
        | Operation::HelixCut {
            sketch,
            axis,
            extent,
            hand,
            ..
        } => {
            let s = sketch_of(sketch)?;
            // FreeCAD's start offset is 0 only about an axis that starts at the profile's
            // height (oracle.py checks it); the sketch's own axes start at its origin.
            let axis = match axis {
                Axis::Line(line) if s.lines.iter().any(|l| &l.id == line && l.construction) => {
                    line.as_str().to_owned()
                }
                _ => {
                    return Err(format!(
                        "{}'s axis isn't a construction line of {sketch}: a helix case turns about one, starting at its profile's height (docs/ports/helix.md, section 7.8)",
                        feature.id
                    ));
                }
            };
            let (mode, pitch, height, turns, reversed) = match *extent {
                HelixExtent::PitchHeight {
                    pitch,
                    height,
                    reversed,
                } => (
                    "pitch-height-angle",
                    Some(pitch.mm()),
                    Some(height.mm()),
                    None,
                    reversed,
                ),
                HelixExtent::PitchTurns {
                    pitch,
                    turns: t,
                    reversed,
                } => (
                    "pitch-turns-angle",
                    Some(pitch.mm()),
                    None,
                    Some(t.fraction()),
                    reversed,
                ),
                HelixExtent::HeightTurns {
                    height,
                    turns: t,
                    reversed,
                } => (
                    "height-turns-angle",
                    None,
                    Some(height.mm()),
                    Some(t.fraction()),
                    reversed,
                ),
            };
            let helix = Helix {
                id,
                sketch: sketch.as_str().to_owned(),
                axis,
                mode,
                pitch,
                height,
                turns,
                left_handed: *hand == HelixHand::Left,
                reversed,
            };
            Ok(match feature.operation {
                Operation::Helix { .. } => PartDesignFeature::AdditiveHelix(helix),
                _ => PartDesignFeature::SubtractiveHelix(helix),
            })
        }
        Operation::Plane { method, .. } => {
            let DatumAttacher { mode, support, at } = DatumAttacher::of(method)?;
            Ok(PartDesignFeature::Datum(Datum {
                id,
                mode,
                support,
                at,
                attachment: attachment(feature)?,
            }))
        }
        Operation::Loft {
            sections,
            ruled,
            closed,
            ..
        }
        | Operation::LoftCut {
            sections,
            ruled,
            closed,
            ..
        } => {
            for section in sections {
                sketch_of(section)?;
            }
            Ok(PartDesignFeature::Loft(Loft {
                id,
                sections: sections.iter().map(|s| s.as_str().to_owned()).collect(),
                ruled: *ruled,
                closed: *closed,
                subtractive: matches!(feature.operation, Operation::LoftCut { .. }),
            }))
        }
        Operation::Sweep {
            sketch,
            path,
            orientation,
            ..
        }
        | Operation::SweepCut {
            sketch,
            path,
            orientation,
            ..
        } => {
            sketch_of(sketch)?;
            sketch_of(path)?;
            Ok(PartDesignFeature::Pipe(Pipe {
                id,
                profile: sketch.as_str().to_owned(),
                spine: path.as_str().to_owned(),
                mode: match orientation {
                    SweepOrientation::Follow => "Standard",
                    SweepOrientation::Fixed => "Fixed",
                },
                subtractive: matches!(feature.operation, Operation::SweepCut { .. }),
            }))
        }
        other => Err(format!(
            "{} is a {}, which a feature case doesn't build",
            feature.id,
            other.type_name()
        )),
    }
}

/// The points of `sketch` some curve holds, as an end or a centre: every point but its lone
/// ones, which FreeCAD's sketch has as points of their own.
fn held(sketch: &Sketch) -> BTreeSet<&ElementId> {
    sketch
        .lines
        .iter()
        .flat_map(|l| [&l.from, &l.to])
        .chain(sketch.circles.iter().map(|c| &c.center))
        .chain(
            sketch
                .arcs
                .iter()
                .flat_map(|a| [&a.center, &a.start, &a.end]),
        )
        .collect()
}

/// Refuses a hole whose sketch `id` gives other holes by FreeCAD 1.1.3's set than by
/// Silico's rule (docs/ports/hole.md, section 7.2): FreeCAD drills the centre of each circle
/// and arc that isn't construction, and each point no curve holds that isn't construction
/// (`findHoles`, `BaseProfileType` 7); Silico drills every point that isn't construction, as
/// its rebuild takes them ([`silico_core::hole::hole_points`]). Two of FreeCAD's at one
/// point (a shared centre) are one place, as FreeCAD 1.1.3 builds them (section 2); the
/// harness compares where the holes are, not how many tools cut them.
fn check_hole_sets_agree(hole: &FeatureId, id: &FeatureId, sketch: &Sketch) -> Result<(), String> {
    let silico: BTreeSet<&ElementId> = silico_core::hole::hole_points(sketch).into_iter().collect();
    let held = held(sketch);
    let freecad: BTreeSet<&ElementId> = sketch
        .circles
        .iter()
        .filter(|c| !c.construction)
        .map(|c| &c.center)
        .chain(
            sketch
                .arcs
                .iter()
                .filter(|a| !a.construction)
                .map(|a| &a.center),
        )
        .chain(
            sketch
                .points
                .iter()
                .filter(|p| !p.construction && !held.contains(&p.id))
                .map(|p| &p.id),
        )
        .collect();
    if silico == freecad {
        return Ok(());
    }
    let list = |set: &BTreeSet<&ElementId>| {
        if set.is_empty() {
            "none".to_owned()
        } else {
            set.iter()
                .map(|p| p.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        }
    };
    Err(format!(
        "{hole}'s sketch {id} has holes at {} by Silico's rule (every point that isn't construction) and at {} by FreeCAD 1.1.3's (the centres of circles and arcs that aren't construction, and lone points that aren't): a hole case's sketch is written so the two agree (docs/ports/hole.md, section 7.2)",
        list(&silico),
        list(&freecad)
    ))
}

/// The body's origin feature for `axis`.
fn origin_axis(axis: OriginAxis) -> Reference {
    Reference::Origin {
        role: match axis {
            OriginAxis::X => "X_Axis",
            OriginAxis::Y => "Y_Axis",
            OriginAxis::Z => "Z_Axis",
        },
    }
}

/// The body's origin feature for `plane`, as a sketch is attached to it.
fn origin_plane(plane: OriginPlane) -> &'static str {
    match plane {
        OriginPlane::Xy => "XY_Plane",
        OriginPlane::Xz => "XZ_Plane",
        OriginPlane::Yz => "YZ_Plane",
    }
}

/// How FreeCAD attaches the plane or sketch `feature`, as its note says: a plane's, and a
/// sketch's on a plane, must say.
fn attachment(feature: &Feature) -> Result<Attachment, String> {
    Attachment::parse(feature.note.as_deref().unwrap_or_default())
        .map_err(|e| format!("{}: {e}", feature.id))?
        .ok_or_else(|| {
            format!(
                "{}'s note doesn't say how FreeCAD attaches it (\"{ATTACHED}offset X Y Z; axis X Y Z; angle A; reversed false.\"), worked by hand",
                feature.id
            )
        })
}

/// A mirror's plane or a draft's neutral plane in FreeCAD's terms: an origin plane, a
/// plane's datum, or a face of `base`'s solid.
fn plane_of(base: &FeatureId, plane: &PlaneReference) -> Reference {
    match plane {
        PlaneReference::Origin(plane) => Reference::Origin {
            role: origin_plane(*plane),
        },
        PlaneReference::Face(name) => element(base, name.as_str()),
        PlaneReference::Feature(plane) => Reference::Datum {
            of: plane.as_str().to_owned(),
        },
    }
}

/// A plane's `from` in FreeCAD's terms: an origin plane, a plane's datum, or a face.
fn plane_reference(from: &PlaneReference) -> Result<Reference, String> {
    match from {
        PlaneReference::Origin(plane) => Ok(Reference::Origin {
            role: origin_plane(*plane),
        }),
        PlaneReference::Feature(plane) => Ok(Reference::Datum {
            of: plane.as_str().to_owned(),
        }),
        PlaneReference::Face(name) => named(name.as_str()),
    }
}

/// The element `name` of the solid of the feature its name begins with, as a plane names
/// it, not yet described.
fn named(name: &str) -> Result<Reference, String> {
    let of = name
        .split_once('.')
        .and_then(|(id, _)| FeatureId::new(id))
        .ok_or_else(|| format!("{name} doesn't begin with a feature's ID"))?;
    Ok(element(&of, name))
}

/// How FreeCAD attaches a construction plane's datum: its map mode, what it's attached to,
/// and, square to an edge, where along it. The one place a plane's supports are read, by
/// the datum [`part_design`] builds and by [`chain`], which checks each is built in the
/// case's body. An angled plane's `hinge` is no support: FreeCAD's datum is `FlatFace` on
/// `from`, and the turn about the hinge is the case's hand-written `AttachmentOffset`.
struct DatumAttacher {
    mode: &'static str,
    support: Vec<Reference>,
    at: Option<f64>,
}

impl DatumAttacher {
    fn of(method: &PlaneMethod) -> Result<Self, String> {
        Ok(match method {
            PlaneMethod::Offset { from, .. } | PlaneMethod::Angle { from, .. } => Self {
                mode: "FlatFace",
                support: vec![plane_reference(from)?],
                at: None,
            },
            PlaneMethod::ThreePoints { points } => Self {
                mode: "ThreePointsPlane",
                support: points
                    .iter()
                    .map(|p| named(p.as_str()))
                    .collect::<Result<_, _>>()?,
                at: None,
            },
            PlaneMethod::NormalToEdge { edge, at } => Self {
                mode: "NormalToEdge",
                support: vec![named(edge.as_str())?],
                at: Some(at.fraction()),
            },
        })
    }
}

/// The element `name` of `base`'s solid, not yet described.
fn element(base: &FeatureId, name: &str) -> Reference {
    Reference::Element {
        of: base.as_str().to_owned(),
        name: name.to_owned(),
        element: None,
        sense: None,
        corrected: true,
    }
}

/// What `copies` copies, in FreeCAD's terms: its features in timeline order.
fn originals(copies: &Copies, index: &BTreeMap<&FeatureId, usize>) -> Result<Originals, String> {
    match copies {
        Copies::Solid => Ok(Originals::WholeShape),
        Copies::Features { features } => {
            let mut placed = features
                .iter()
                .map(|id| {
                    index
                        .get(id)
                        .map(|&i| (i, id.as_str().to_owned()))
                        .ok_or_else(|| format!("{id} isn't a feature"))
                })
                .collect::<Result<Vec<_>, String>>()?;
            placed.sort();
            Ok(Originals::Features(
                placed.into_iter().map(|(_, id)| id).collect(),
            ))
        }
    }
}

/// Refuses a pattern that skips an instance it has: FreeCAD 1.1.3 has no instances to skip
/// (main's `SuppressedIndices` came after it). A skip past a count takes nothing out.
fn unskipped(
    feature: &Feature,
    skip: &[silico_core::document::Skipped],
    counts: &[u32],
) -> Result<(), String> {
    match skipped_in_range(skip, counts).first() {
        None => Ok(()),
        Some(instance) => Err(format!(
            "{} skips instance {instance}, which FreeCAD 1.1.3's patterns can't",
            feature.id
        )),
    }
}

/// Each of `cases` with its references by name described as Silico's rebuild `model` found
/// them, so FreeCAD can find each in its own build by its geometry ([`measures::resolve`],
/// as a measure case's elements are); or why a case's can't be, in its words.
pub fn describe(cases: &[FeatureCase], model: &Model) -> Vec<Result<FeatureCase, String>> {
    cases
        .iter()
        .map(|case| {
            let mut case = case.clone();
            describe_model(&mut case.model, model).map_err(|e| format!("{}: {e}", case.name))?;
            Ok(case)
        })
        .collect()
}

/// The references by name of a body's `features`, each described as [`describe`] does a
/// case's.
pub(crate) fn describe_model(
    features: &mut [PartDesignFeature],
    model: &Model,
) -> Result<(), String> {
    for feature in features {
        for reference in feature.references_mut() {
            if let Reference::Element {
                of,
                name,
                element,
                sense,
                ..
            } = reference
            {
                let of = FeatureId::new(of.as_str())
                    .ok_or_else(|| format!("{of} isn't a feature's ID"))?;
                *element = Some(measures::resolve(model, std::slice::from_ref(&of), name)?.element);
                *sense = measures::sense(model, &of, name)?;
            }
        }
    }
    Ok(())
}

impl PartDesignFeature {
    /// Its feature's ID in the document.
    pub fn id(&self) -> &str {
        match self {
            PartDesignFeature::Primitive { id, .. }
            | PartDesignFeature::Sketch { id, .. }
            | PartDesignFeature::SketchOnDatum { id, .. } => id,
            PartDesignFeature::Pad(e) | PartDesignFeature::Pocket(e) => &e.id,
            PartDesignFeature::Revolution(r) | PartDesignFeature::Groove(r) => &r.id,
            PartDesignFeature::LinearPattern(p) => &p.id,
            PartDesignFeature::PolarPattern(p) => &p.id,
            PartDesignFeature::Mirrored(m) => &m.id,
            PartDesignFeature::Thickness(t) => &t.id,
            PartDesignFeature::Hole(h) => &h.id,
            PartDesignFeature::AdditiveHelix(h) | PartDesignFeature::SubtractiveHelix(h) => &h.id,
            PartDesignFeature::Datum(d) => &d.id,
            PartDesignFeature::Draft(d) => &d.id,
            PartDesignFeature::Loft(l) => &l.id,
            PartDesignFeature::Pipe(p) => &p.id,
            PartDesignFeature::Fillet(f) => &f.id,
        }
    }

    /// A pattern's direction, axis, or plane references, a thickness's faces removed, or a
    /// datum's support, or a draft's faces and its neutral plane, or a fillet's edges; none
    /// for any other feature.
    pub fn references(&self) -> Vec<&Reference> {
        match self {
            PartDesignFeature::LinearPattern(p) => {
                p.directions.iter().map(|d| &d.reference).collect()
            }
            PartDesignFeature::PolarPattern(p) => vec![&p.axis],
            PartDesignFeature::Mirrored(m) => vec![&m.plane],
            PartDesignFeature::Thickness(t) => t.faces.iter().collect(),
            PartDesignFeature::Datum(d) => d.support.iter().collect(),
            PartDesignFeature::Draft(d) => d.faces.iter().chain([&d.neutral]).collect(),
            PartDesignFeature::Fillet(f) => f.edges.iter().collect(),
            _ => Vec::new(),
        }
    }

    fn references_mut(&mut self) -> Vec<&mut Reference> {
        match self {
            PartDesignFeature::LinearPattern(p) => {
                p.directions.iter_mut().map(|d| &mut d.reference).collect()
            }
            PartDesignFeature::PolarPattern(p) => vec![&mut p.axis],
            PartDesignFeature::Mirrored(m) => vec![&mut m.plane],
            PartDesignFeature::Thickness(t) => t.faces.iter_mut().collect(),
            PartDesignFeature::Datum(d) => d.support.iter_mut().collect(),
            PartDesignFeature::Draft(d) => d.faces.iter_mut().chain([&mut d.neutral]).collect(),
            PartDesignFeature::Fillet(f) => f.edges.iter_mut().collect(),
            _ => Vec::new(),
        }
    }
}

/// `cases` with their references by name described ([`describe`]) by Silico's rebuild of
/// their document, ready for [`freecad`]; the first that can't be, why.
pub fn described(cases: &Cases) -> Result<Vec<FeatureCase>, String> {
    let model = rebuilt(cases)?;
    describe(&cases.cases, &model).into_iter().collect()
}

/// `sketch`'s curves in FreeCAD's terms, at the coordinates it stores, then each point no
/// curve holds, as a point of its own.
fn geometry(sketch: &Sketch) -> Result<Vec<SketchGeometry>, String> {
    let at: BTreeMap<_, [f64; 2]> = sketch
        .points
        .iter()
        .map(|p| (&p.id, [p.x.mm(), p.y.mm()]))
        .collect();
    let place = |id| {
        at.get(id)
            .copied()
            .ok_or_else(|| format!("a curve names point {id}, which the sketch doesn't have"))
    };
    let mut geometry = Vec::new();
    for l in &sketch.lines {
        geometry.push(SketchGeometry::Line {
            id: l.id.as_str().to_owned(),
            start: place(&l.from)?,
            end: place(&l.to)?,
            construction: l.construction,
        });
    }
    for c in &sketch.circles {
        geometry.push(SketchGeometry::Circle {
            id: c.id.as_str().to_owned(),
            center: place(&c.center)?,
            radius: c.radius.mm(),
            construction: c.construction,
        });
    }
    for a in &sketch.arcs {
        let [radius, from, to] =
            arc_from_points(place(&a.center)?, place(&a.start)?, place(&a.end)?)
                .ok_or_else(|| format!("arc {} sweeps nothing", a.id))?;
        geometry.push(SketchGeometry::Arc {
            id: a.id.as_str().to_owned(),
            center: place(&a.center)?,
            radius,
            from,
            to,
            construction: a.construction,
        });
    }
    let held = held(sketch);
    for p in sketch.points.iter().filter(|p| !held.contains(&p.id)) {
        geometry.push(SketchGeometry::Point {
            id: p.id.as_str().to_owned(),
            at: [p.x.mm(), p.y.mm()],
            construction: p.construction,
        });
    }
    Ok(geometry)
}

/// A loft section's curves in FreeCAD's terms, as [`geometry`] gives a sketch's, each loop's
/// curves together and its outer loop's first; and a point section's point, where only
/// construction curves hold it, as a point of its own.
///
/// FreeCAD 1.1.3 pairs a loft's loops by their order in each section's shape (`Loft::execute`
/// takes `getSectionShape`'s wires as they come; FreeCAD sorts them by nesting only after
/// 1.1.3, `fceab772d2`), and its sketch's shape gives its wires in the order their curves
/// come, so a section whose hole is drawn before its outer loop would be lofted crosswise,
/// where Silico pairs outer with outer (docs/ports/loft.md, decision 4). The loops are found
/// from the sketch alone, by the points their curves share, never from Silico's matching.
///
/// FreeCAD's sketch leaves construction out of its shape, so a point section (decision 5, as
/// the core reads it: [`silico_core::loft_sections::point_section`]) whose point a
/// construction curve holds would reach its loft as nothing, where Silico lofts to the point.
fn section_geometry(sketch: &Sketch) -> Result<Vec<SketchGeometry>, String> {
    let mut found = geometry(sketch)?;
    let rank = loop_ranks(sketch);
    // A stable sort: each loop's curves keep the order `geometry` gives them, and lone points
    // and construction stay after every loop.
    found.sort_by_key(|g| match g {
        SketchGeometry::Line { id, .. }
        | SketchGeometry::Circle { id, .. }
        | SketchGeometry::Arc { id, .. } => rank.get(id.as_str()).copied().unwrap_or(usize::MAX),
        SketchGeometry::Point { .. } => usize::MAX,
    });
    if let Some(point) = silico_core::loft_sections::point_section(sketch)
        && held(sketch).contains(point)
        && let Some(p) = sketch.points.iter().find(|p| &p.id == point)
    {
        found.push(SketchGeometry::Point {
            id: p.id.as_str().to_owned(),
            at: [p.x.mm(), p.y.mm()],
            construction: false,
        });
    }
    Ok(found)
}

/// The root of `p`'s loop in [`loop_ranks`]'s union of a sketch's points.
fn loop_root<'a>(
    parent: &BTreeMap<&'a ElementId, &'a ElementId>,
    mut p: &'a ElementId,
) -> &'a ElementId {
    while let Some(&up) = parent.get(p) {
        p = up;
    }
    p
}

/// The box round the arc about `c` counter-clockwise from `s` to `e`, as Silico's arc runs:
/// its ends, and each of the four points where its circle (of the radius to `s`) turns along
/// an axis that its sweep passes.
fn arc_box(c: [f64; 2], s: [f64; 2], e: [f64; 2]) -> [f64; 4] {
    let (u, v) = ([s[0] - c[0], s[1] - c[1]], [e[0] - c[0], e[1] - c[1]]);
    let r = (u[0] * u[0] + u[1] * u[1]).sqrt();
    let cross = |a: [f64; 2], b: [f64; 2]| a[0] * b[1] - a[1] * b[0];
    // `d` is on the sweep from `u` to `v`: within it where the sweep is half a turn or less,
    // or else outside the sweep from `v` back to `u`.
    let passes = |d: [f64; 2]| {
        if cross(u, v) >= 0.0 {
            cross(u, d) >= 0.0 && cross(d, v) >= 0.0
        } else {
            !(cross(v, d) > 0.0 && cross(d, u) > 0.0)
        }
    };
    let mut b = [
        s[0].min(e[0]),
        s[1].min(e[1]),
        s[0].max(e[0]),
        s[1].max(e[1]),
    ];
    if passes([1.0, 0.0]) {
        b[2] = b[2].max(c[0] + r);
    }
    if passes([0.0, 1.0]) {
        b[3] = b[3].max(c[1] + r);
    }
    if passes([-1.0, 0.0]) {
        b[0] = b[0].min(c[0] - r);
    }
    if passes([0.0, -1.0]) {
        b[1] = b[1].min(c[1] - r);
    }
    b
}

/// Each curve of `sketch` that isn't construction, by its ID, and the place of its loop
/// among the sketch's loops, the loop that reaches widest first: a loop is the curves joined
/// through their ends (a circle alone), and a loop holding another reaches wider than it, by
/// the area of the box round it: its lines' ends, its circles, and each arc's ends and the
/// points where it turns along an axis, those its counter-clockwise sweep passes
/// ([`arc_box`]), so a hole's box lies inside its outer loop's. Loops reaching as wide are
/// taken by their least curve's ID.
fn loop_ranks(sketch: &Sketch) -> BTreeMap<String, usize> {
    let at: BTreeMap<&ElementId, [f64; 2]> = sketch
        .points
        .iter()
        .map(|p| (&p.id, [p.x.mm(), p.y.mm()]))
        .collect();
    // Each point's loop, by union over the ends each line and arc joins, the lesser ID the
    // root, so the loops come out the same however they're joined.
    let mut parent: BTreeMap<&ElementId, &ElementId> = BTreeMap::new();
    let joined = sketch
        .lines
        .iter()
        .filter(|l| !l.construction)
        .map(|l| (&l.from, &l.to))
        .chain(
            sketch
                .arcs
                .iter()
                .filter(|a| !a.construction)
                .map(|a| (&a.start, &a.end)),
        );
    for (a, b) in joined {
        let (ra, rb) = (loop_root(&parent, a), loop_root(&parent, b));
        if ra != rb {
            parent.insert(ra.max(rb), ra.min(rb));
        }
    }
    // Each curve: its loop's key (its ends' root, or a circle's own ID), and its box.
    let mut curves: Vec<(String, &ElementId, [f64; 4])> = Vec::new();
    let around = |[x, y]: [f64; 2], r: f64| [x - r, y - r, x + r, y + r];
    for l in sketch.lines.iter().filter(|l| !l.construction) {
        if let (Some(&a), Some(&b)) = (at.get(&l.from), at.get(&l.to)) {
            let [a, b] = [around(a, 0.0), around(b, 0.0)];
            let key = loop_root(&parent, &l.from).as_str().to_owned();
            curves.push((
                key,
                &l.id,
                [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ],
            ));
        }
    }
    for a in sketch.arcs.iter().filter(|a| !a.construction) {
        if let (Some(&c), Some(&s), Some(&e)) =
            (at.get(&a.center), at.get(&a.start), at.get(&a.end))
        {
            let key = loop_root(&parent, &a.start).as_str().to_owned();
            curves.push((key, &a.id, arc_box(c, s, e)));
        }
    }
    for c in sketch.circles.iter().filter(|c| !c.construction) {
        if let Some(&centre) = at.get(&c.center) {
            curves.push((
                c.id.as_str().to_owned(),
                &c.id,
                around(centre, c.radius.mm()),
            ));
        }
    }
    let mut loops: BTreeMap<String, ([f64; 4], Vec<&ElementId>)> = BTreeMap::new();
    for (key, id, b) in curves {
        let (into, ids) = loops.entry(key).or_insert((
            [
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ],
            Vec::new(),
        ));
        *into = [
            into[0].min(b[0]),
            into[1].min(b[1]),
            into[2].max(b[2]),
            into[3].max(b[3]),
        ];
        ids.push(id);
    }
    let mut order: Vec<(f64, Vec<&ElementId>)> = loops
        .into_values()
        .map(|(b, mut ids)| {
            ids.sort();
            ((b[2] - b[0]) * (b[3] - b[1]), ids)
        })
        .collect();
    order.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    order
        .into_iter()
        .enumerate()
        .flat_map(|(place, (_, ids))| {
            ids.into_iter()
                .map(move |id| (id.as_str().to_owned(), place))
        })
        .collect()
}

/// A case as `oracle.py` takes it.
#[derive(Serialize)]
struct FreecadCase<'a> {
    name: &'a str,
    shape: FreecadShape<'a>,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum FreecadShape<'a> {
    PartDesign { features: &'a [PartDesignFeature] },
}

/// What FreeCAD builds and measures for each of `cases`, in order.
pub fn freecad(cases: &[FeatureCase]) -> Result<Vec<Outcome>, String> {
    let _span = tracing::info_span!("freecad_feature_cases", cases = cases.len()).entered();
    for case in cases {
        let undescribed = case.model.iter().find_map(|f| {
            f.references().into_iter().find_map(|r| match r {
                Reference::Element {
                    name,
                    element: None,
                    ..
                } => Some(name.clone()),
                _ => None,
            })
        });
        if let Some(name) = undescribed {
            return Err(format!(
                "{}'s reference {name} isn't described: FreeCAD finds it by its geometry as Silico's rebuild describes it (`describe`)",
                case.name
            ));
        }
    }
    let models: Vec<FreecadCase> = cases
        .iter()
        .map(|c| FreecadCase {
            name: &c.name,
            shape: FreecadShape::PartDesign { features: &c.model },
        })
        .collect();
    freecad::run(&models)
}

/// What became of a case in Silico's rebuild.
#[derive(Debug, Clone)]
pub enum Ours {
    /// Built, and measured as FreeCAD measures.
    Built(Measured),
    /// Refused: why.
    Failed(Error),
    /// Not built, since it uses this feature, which failed.
    Blocked(FeatureId),
}

impl Ours {
    /// As the oracle compares outcomes: a refusal or a block that's the kernel's own
    /// trouble is [`Outcome::Lost`].
    pub fn outcome(&self) -> Outcome {
        match self {
            Ours::Built(measured) => Outcome::Built(measured.clone()),
            Ours::Failed(e) if e.code().is_kernel_fault() => Outcome::Lost(e.to_string()),
            Ours::Failed(e) => Outcome::Failed(e.to_string()),
            Ours::Blocked(on) => Outcome::Failed(format!("blocked on {on}, which failed")),
        }
    }
}

/// The cases' document rebuilt through the core's commands, on a pool of kernel workers,
/// its sketches on the sketch worker.
pub fn rebuilt(cases: &Cases) -> Result<std::sync::Arc<Model>, String> {
    let engine = Recompute::new(KernelPool::start());
    rebuild(&engine, cases.document.clone())
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "the rebuild was superseded, though nothing else ran".to_owned())
}

/// Silico's outcome for each case: its solid in `model`, the cases' document rebuilt
/// ([`rebuilt`]), measured on a kernel worker as FreeCAD measures.
pub fn silico(cases: &Cases, model: &Model) -> Result<Vec<Ours>, String> {
    let _span = tracing::info_span!("silico_feature_cases", cases = cases.cases.len()).entered();
    let mut kernel = KernelWorker::start().map_err(|e| e.to_string())?;
    let mut found = Vec::with_capacity(cases.cases.len());
    for case in &cases.cases {
        let ours = match model.outcome(&case.feature) {
            Some(FeatureOutcome::Built { built, .. }) => {
                let measured = kernel.summarize(&built.shape).and_then(|summary| {
                    Ok(Measured::new(
                        &summary,
                        kernel.measure_as_freecad(&built.shape)?,
                    ))
                });
                match measured {
                    Ok(measured) => Ours::Built(measured),
                    Err(e) => {
                        if e.code().is_kernel_fault() {
                            kernel = KernelWorker::start().map_err(|e| e.to_string())?;
                        }
                        Ours::Failed(e)
                    }
                }
            }
            Some(FeatureOutcome::Failed(e)) => Ours::Failed(e.clone()),
            Some(FeatureOutcome::Broken { errors, .. }) => match errors.first() {
                Some(e) => Ours::Failed(e.clone()),
                None => return Err(format!("{} is broken, naming nothing", case.feature)),
            },
            Some(FeatureOutcome::Blocked { on }) => Ours::Blocked(on.clone()),
            Some(
                FeatureOutcome::Sketch(_) | FeatureOutcome::Plane(_) | FeatureOutcome::Suppressed,
            )
            | None => {
                return Err(format!("the rebuild has no solid for {}", case.feature));
            }
        };
        found.push(ours);
    }
    Ok(found)
}

/// Every way FreeCAD's (or Silico's) `outcome` of `case` differs from its expected values,
/// to its tolerance; none if it agrees. Volume is relative; the box's corners and the
/// center are relative to the larger box's largest side (at least 1 mm), as the oracle
/// compares two sides; counts exactly; and the shape must be valid.
pub fn against_expected(case: &FeatureCase, outcome: &Outcome) -> Vec<String> {
    let measured = match outcome {
        Outcome::Built(measured) => measured,
        Outcome::Failed(why) => return vec![format!("failed: {why}")],
        Outcome::Lost(why) => return vec![format!("lost: {why}")],
    };
    let (want, tolerance) = (&case.expected, case.tolerance);
    let mut found = Vec::new();
    if !close(measured.volume, want.volume, tolerance.relative) {
        found.push(format!(
            "volume {} against the expected {}",
            measured.volume, want.volume
        ));
    }
    if let Some(area) = want.area
        && !close(measured.area, area, tolerance.relative)
    {
        found.push(format!(
            "area {} against the expected {area}",
            measured.area
        ));
    }
    for (what, got, expected) in [
        ("faces", measured.faces, want.faces),
        ("edges", measured.edges, want.edges),
        ("vertices", measured.vertices, want.vertices),
    ] {
        if let Some(expected) = expected
            && got != expected
        {
            found.push(format!("{what} {got} against the expected {expected}"));
        }
    }
    if !measured.valid {
        found.push("not valid".to_owned());
    }
    if let Some(expected) = want.bounds {
        match measured.bounds {
            Some(got) if boxes_close(got, expected, tolerance.bounds) => {}
            got => found.push(format!("box {got:?} against the expected {expected:?}")),
        }
    }
    if let Some(expected) = want.center {
        let scale = measured
            .bounds
            .map_or(1.0, size)
            .max(want.bounds.map_or(1.0, size));
        match measured.center {
            Some(got)
                if (0..3).all(|k| (got[k] - expected[k]).abs() <= tolerance.center * scale) => {}
            got => found.push(format!("center {got:?} against the expected {expected:?}")),
        }
    }
    found
}

/// How Silico's outcome of `case` differs from FreeCAD's, to the case's tolerance.
pub fn compare(case: &FeatureCase, ours: &Outcome, theirs: &Outcome) -> Vec<String> {
    differences(ours, theirs, case.tolerance)
}

/// FreeCAD's `answered` outcomes put back in `described`'s order, one for each case it was
/// asked (each described), and each case that couldn't be described lost, naming why;
/// refused unless Silico gave an outcome for every case (`ours`) and FreeCAD one for each
/// it was asked, so no case is compared with another's answer.
pub(crate) fn placed<T, O>(
    described: Vec<Result<T, String>>,
    ours: usize,
    answered: Vec<O>,
    lost: fn(String) -> O,
) -> Result<Vec<O>, String> {
    let asked = described.iter().filter(|d| d.is_ok()).count();
    if ours != described.len() || answered.len() != asked {
        return Err(format!(
            "{} feature cases gave {ours} outcomes from Silico, and FreeCAD {} for the {asked} it was asked",
            described.len(),
            answered.len(),
        ));
    }
    let mut answered = answered.into_iter();
    Ok(described
        .into_iter()
        .map(|d| match d {
            Ok(_) => answered
                .next()
                .unwrap_or_else(|| lost("unanswered".to_owned())),
            Err(why) => lost(format!(
                "not built: its reference isn't in Silico's rebuild, so FreeCAD can't be shown it: {why}"
            )),
        })
        .collect())
}

/// Every case of `cases` that differs: Silico's rebuild of the document (M3.6, step iv;
/// M6.4) compared with FreeCAD's build of each case, and with the case's expected values
/// (each such difference said as Silico's), for `silico-oracle run` and the test alike.
pub fn run(cases: &Cases) -> Result<Vec<crate::Difference>, String> {
    let model = rebuilt(cases)?;
    let ours = silico(cases, &model)?;
    // A case whose reference by name Silico's rebuild can't give (its base refused, or the
    // name finding nothing) isn't asked of FreeCAD: it's lost, a difference, and the rest
    // are still compared.
    let described = describe(&cases.cases, &model);
    let asked: Vec<FeatureCase> = described.iter().filter_map(|d| d.clone().ok()).collect();
    let answered = freecad(&asked)?;
    let theirs = placed(described, ours.len(), answered, Outcome::Lost)?;
    let mut found = Vec::new();
    for ((case, ours), theirs) in cases.cases.iter().zip(&ours).zip(theirs) {
        let ours = ours.outcome();
        let mut how = compare(case, &ours, &theirs);
        how.extend(
            against_expected(case, &ours)
                .into_iter()
                .map(|h| format!("Silico's {h}")),
        );
        if !how.is_empty() {
            found.push(crate::Difference {
                case: case.name.clone(),
                ours,
                theirs,
                how,
            });
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A case named `name`, of no feature: only its place in the list matters here.
    fn case(name: &str) -> FeatureCase {
        FeatureCase {
            name: name.to_owned(),
            note: String::new(),
            feature: FeatureId::new("p0000001").unwrap(),
            expected: Expected::parse("Expected: volume 1.").unwrap(),
            model: Vec::new(),
            tolerance: Tolerance::PLANAR,
        }
    }

    fn answer(why: &str) -> Outcome {
        Outcome::Failed(why.to_owned())
    }

    #[test]
    fn each_answer_goes_back_to_its_own_case_and_the_undescribed_are_lost() {
        // Three cases, the middle one undescribed: FreeCAD answered the other two, in turn.
        let described = vec![
            Ok(case("first")),
            Err("no such face".to_owned()),
            Ok(case("third")),
        ];
        let placed = placed(described, 3, vec![answer("a"), answer("c")], Outcome::Lost).unwrap();
        assert_eq!(placed.len(), 3);
        assert_eq!(placed[0], answer("a"));
        assert!(
            matches!(&placed[1], Outcome::Lost(why) if why.ends_with(": no such face")),
            "{:?}",
            placed[1]
        );
        assert_eq!(placed[2], answer("c"));
    }

    #[test]
    fn a_count_off_on_either_side_is_refused_naming_both() {
        // FreeCAD one answer short, Silico's count right; then Silico's count off, FreeCAD's
        // right: either alone is refused, so no case takes another's answer.
        let described = || vec![Ok(case("first")), Ok(case("second"))];
        let short = placed(described(), 2, vec![answer("a")], Outcome::Lost).unwrap_err();
        assert_eq!(
            short,
            "2 feature cases gave 2 outcomes from Silico, and FreeCAD 1 for the 2 it was asked"
        );
        let silico = placed(
            described(),
            1,
            vec![answer("a"), answer("b")],
            Outcome::Lost,
        )
        .unwrap_err();
        assert_eq!(
            silico,
            "2 feature cases gave 1 outcomes from Silico, and FreeCAD 2 for the 2 it was asked"
        );
        assert!(
            placed(
                described(),
                2,
                vec![answer("a"), answer("b")],
                Outcome::Lost
            )
            .is_ok()
        );
    }

    #[test]
    fn an_arcs_box_is_the_box_round_its_sweep_traced_point_by_point() {
        // Arcs from each of nine starts through each of twelve sweeps, short of half a turn,
        // half a turn, past it, and nearly whole, about two centres at two radii: each box
        // agrees with the box round 20,000 points traced along the arc counter-clockwise from
        // its start, which falls short of the true one by at most r (1 - cos(dt / 2)), under
        // 1e-7 here.
        let starts = [0.0, 7.0, 45.0, 90.0, 100.0, 180.0, 200.0, 270.0, 330.0];
        let sweeps = [
            10.0, 60.0, 90.0, 120.0, 179.0, 180.0, 181.0, 270.0, 300.0, 348.5, 355.0, 359.0,
        ];
        for c in [[0.0, 0.0], [3.0, -2.0]] {
            for r in [1.0, 6.5] {
                for a in starts {
                    for sweep in sweeps {
                        let (a, sweep): (f64, f64) = (a, sweep);
                        let at = |t: f64| [c[0] + r * libm::cos(t), c[1] + r * libm::sin(t)];
                        let (from, turn) = (a.to_radians(), sweep.to_radians());
                        let mut traced = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
                        for k in 0..=20_000 {
                            let p = at(from + turn * f64::from(k) / 20_000.0);
                            traced = [
                                traced[0].min(p[0]),
                                traced[1].min(p[1]),
                                traced[2].max(p[0]),
                                traced[3].max(p[1]),
                            ];
                        }
                        let boxed = arc_box(c, at(from), at(from + turn));
                        for side in 0..4 {
                            assert!(
                                (boxed[side] - traced[side]).abs() < 1e-6,
                                "about {c:?} r {r} from {a} through {sweep}: {boxed:?}, \
                                 traced {traced:?}"
                            );
                        }
                    }
                }
            }
        }
    }
}
