//! Recompute: a checked document's features rebuilt on a [`Kernel`] (docs/ports/recompute.md).
//!
//! Each feature is one or more kernel steps (a primitive made at the origin, then moved to
//! its position; a boolean of two earlier features' solids; a pad's, pocket's, revolve's, or
//! groove's faces of its sketch's profile, their sweep, and its fuse or cut with its base:
//! docs/design/m3.6-sketch-features.md, S3), and each step has a [`Key`]: a hash of exactly
//! what it computes and of its inputs' keys, never of a feature's ID, name, note, or place
//! in the timeline. The keys are all known before anything runs, so a recompute runs only
//! the steps whose keys it has no result for: an unchanged document runs nothing, a rename
//! runs nothing, and a value edit runs that feature's steps and those below it. Identical
//! steps run once.
//!
//! A sweep's steps depend on its sketch's profile, so every sketch a feature sweeps is
//! solved, and its profile made, before the plan (both kept by the sketch's key, so an
//! unchanged sketch costs nothing); a sketch that doesn't solve blocks what sweeps it, and
//! one that makes no profile fails it with one error, the sketch's elements at fault and
//! every refusal of its profile in it. Its checks before
//! any kernel step (several regions, a revolve's axis) and of its result (one solid, a
//! change of volume, measured as its fuse or cut is made: `sweep`) fail it as a step's
//! refusal does.
//!
//! Steps run as soon as their inputs are built, several at once, so independent branches
//! overlap on the kernel; nothing depends on the order they finish in. A step the kernel
//! refuses fails its feature, and each feature using a failed (or blocked) one is blocked
//! on the failure at the root, as in SolidWorks; every other feature builds. A refusal that
//! follows from the step's values (`invalid_input`, `kernel_failed`, `invalid_result`) is
//! kept with its key, so it isn't asked again until something changes; anything else (a
//! crash, a timeout, a shortage) is tried again by the next recompute.
//!
//! Every recompute is a new generation of the kernel's ([`Kernel::advance`]), which
//! supersedes the one before: its steps waiting are dropped and those running stopped. A
//! recompute builds its [`Model`] aside and publishes it whole, only if no newer one has
//! started, so a superseded recompute leaves the published model as it was.
//!
//! A recompute may read nothing kept ([`Recompute::start_fresh`], what `check`'s `fresh`
//! starts): every step built, every sketch solved, and every element map named anew, none
//! taken from the engine or the cache, though what it builds is kept in both as any
//! recompute's is, so the next recompute hits it. A failure the engine kept for a step's
//! values is asked again then, and a kernel fault (never kept) too.
//!
//! Every sketch is solved too, from the coordinates its document stores
//! (docs/design/m3.4-stored-coordinates.md), on the engine's [`SketchSolver`] (the sketch
//! worker, started at the first sketch, unless [`Recompute::with_sketches`] or
//! [`Recompute::with_solvers`] gave another),
//! one at a time: those a feature sweeps before the plan, the rest beside the kernel's
//! steps. A solve is keyed by its feature's ID and the
//! sketch's canonical text, and kept as steps' results are, so an unchanged sketch isn't
//! solved again; a superseded recompute's solve is stopped.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::cache::Cache;
use crate::document::PatternFeature;
use crate::document::{
    Checked, Document, ElementId, ElementName, Feature, FeatureId, FeatureIndex, Fingerprint,
    HoleExtent, HoleHead, Length, Made, Operation, PlaneReference, ShellJoin, SketchFeature,
};
use crate::elements::Entry;
use crate::face_plane::{Defaulted, Live, Placed};
use crate::kernel::{
    BooleanOp, BuiltData, DESCRIBE_BATCH, DescribedBatch, ElementKind, ElementRef, FaceRegions,
    Generation, History, Kernel, KernelRequest, Primitive, ShapeData, ShapeSummary, SweepKind,
};
use crate::naming::{Copied, ElementMap, Instance, Maker, NAMING_SCHEME, Name, OpCode, Role};
use crate::pattern::StepVerdict;
use crate::pool::{Outcome, Pending};
use crate::profile::Profile;
use crate::references::ListedNames;
use crate::sketch::{
    Answer, Diagnosed, SketchSolution, SketchSolver, SketchWorker, SolveStopper, Translation,
};
use crate::sketch_feature::{Changes, plus_zero};
use crate::worker::lock;
use crate::{Error, ErrorCode};
use silico_protocol::{CopiesOp, Description, Placement};

/// The most steps one recompute waits on at once: enough to keep a pool of workers busy
/// (the kernel queues what it can't run yet), few enough that a document of thousands of
/// independent features doesn't start thousands of threads.
pub const MOST_AT_ONCE: usize = 64;

/// A kernel step's key: SHA-256 of what the step computes, exactly (every number by its
/// bits), and of its inputs' keys.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Key([u8; 32]);

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&crate::hex(&self.0))
    }
}

impl Key {
    /// The key `text` writes, as [`Display`](fmt::Display) writes one: exactly 64 lowercase
    /// hex digits (a `meshes` request's `held` gives one back). None for any other text.
    pub fn parse(text: &str) -> Option<Key> {
        let digits = text.as_bytes();
        if digits.len() != 64 {
            return None;
        }
        let digit = |d: u8| match d {
            b'0'..=b'9' => Some(d - b'0'),
            b'a'..=b'f' => Some(d - b'a' + 10),
            _ => None,
        };
        let mut key = [0u8; 32];
        for (byte, [high, low]) in key.iter_mut().zip(digits.as_chunks::<2>().0) {
            *byte = (digit(*high)? << 4) | digit(*low)?;
        }
        Some(Key(key))
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Key({self})")
    }
}

/// What a kernel step made: its shape, for an operation on other shapes what it did to
/// them, and, if it was measured, the shape's summary (from which a feature's fingerprint
/// comes), or why the kernel refused to measure it, if that follows from its values (so it
/// would refuse again); and, once it's summarized, what became of the description of each
/// of its faces, edges, and vertices (which element reads give:
/// docs/design/m4.1-command-api.md, *Where the entries come from*). A step that's a
/// feature's solid is measured after it's made, by a job of its own, which puts a measured
/// copy in its place. Never changed once made: models share it.
#[derive(Debug, Clone, PartialEq)]
pub struct Built {
    pub shape: ShapeData,
    pub history: Option<History>,
    summary: Option<ShapeSummary>,
    refused: Option<Error>,
    described: Option<Described>,
    /// A draft's step's drafted faces: the faces of its input OCCT gave a new surface, its
    /// listed faces and the faces their tangent chains reached, numbered from 1 in the
    /// input's face order, in increasing order (docs/ports/draft.md, decision 4); none for any
    /// other step. Kept with the result, on disk too, so the `draft` read can say which faces
    /// a draft drafted asking no worker.
    drafted: Option<Arc<[u32]>>,
}

/// What became of a summarized shape's description. A description that couldn't be had
/// leaves the summary as it is: a sweep's checks and its fingerprint read the summary
/// alone, so only element reads report it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Described {
    /// Described whole: each of its faces, edges, and vertices, in the kernel's numbering.
    Whole(Description),
    /// Refused for the shape's values ([`kept`]), or hung ([`hung`]): it would be again, so
    /// it isn't asked again in the session, nor, if it lasts (`cache::lasting`: a refusal
    /// for invalid input or an invalid result, never a hang), from the cache.
    Refused(Error),
    /// Any other failure of a worker (a crash, a reply no shape has): asked again by the
    /// next recompute.
    Failed(Error),
}

impl Built {
    pub(crate) fn new(
        shape: ShapeData,
        history: Option<History>,
        summary: Option<ShapeSummary>,
    ) -> Self {
        Built {
            shape,
            history,
            summary,
            refused: None,
            described: None,
            drafted: None,
        }
    }

    /// A result the kernel refused to measure, for its values, as `refused` says.
    pub(crate) fn refused_measure(
        shape: ShapeData,
        history: Option<History>,
        refused: Error,
    ) -> Self {
        Built {
            shape,
            history,
            summary: None,
            refused: Some(refused),
            described: None,
            drafted: None,
        }
    }

    /// This result, a draft step's, with the faces of its input the draft drafted
    /// ([`drafted`](Self::drafted)).
    pub(crate) fn with_drafted(self, drafted: impl Into<Arc<[u32]>>) -> Self {
        Built {
            drafted: Some(drafted.into()),
            ..self
        }
    }

    /// A draft step's drafted faces: the faces of its input OCCT gave a new surface, listed
    /// or reached by tangency, numbered from 1 in the input's face order, in increasing
    /// order; none for any other step.
    pub fn drafted(&self) -> Option<&[u32]> {
        self.drafted.as_deref()
    }

    /// The shape's summary, if it was measured.
    pub fn summary(&self) -> Option<&ShapeSummary> {
        self.summary.as_ref()
    }

    /// Each of the shape's faces, edges, and vertices described, in the kernel's numbering
    /// (`TopExp::MapShapes` order), if it was.
    pub fn description(&self) -> Option<&Description> {
        match &self.described {
            Some(Described::Whole(description)) => Some(description),
            Some(Described::Refused(_) | Described::Failed(_)) | None => None,
        }
    }

    /// Why the shape's elements couldn't be described, if they couldn't: refused for its
    /// values, or a worker's failure.
    pub fn why_undescribed(&self) -> Option<&Error> {
        match &self.described {
            Some(Described::Refused(error) | Described::Failed(error)) => Some(error),
            Some(Described::Whole(_)) | None => None,
        }
    }

    /// What became of its description, if it was asked for.
    pub(crate) fn described(&self) -> Option<&Described> {
        self.described.as_ref()
    }

    /// Why the kernel refused to measure the shape, if it did for its values.
    pub fn measure_refused(&self) -> Option<&Error> {
        self.refused.as_ref()
    }

    /// Whether a measure job has something to do for it: a summary not refused, or, once
    /// summarized, a description not yet had or refused (one a worker failed is asked
    /// again).
    fn needs_measure(&self) -> bool {
        match (&self.summary, &self.described) {
            (None, _) => self.refused.is_none(),
            (Some(_), None | Some(Described::Failed(_))) => true,
            (Some(_), Some(Described::Whole(_) | Described::Refused(_))) => false,
        }
    }

    /// This result, summarized.
    fn summarized(&self, summary: ShapeSummary) -> Self {
        Built {
            summary: Some(summary),
            ..self.clone()
        }
    }

    /// This result, with what became of its description.
    pub(crate) fn with_described(&self, described: Described) -> Self {
        Built {
            described: Some(described),
            ..self.clone()
        }
    }

    /// This result, the kernel having refused to measure it for its values.
    fn with_refused_measure(&self, error: Error) -> Self {
        Built {
            refused: Some(error),
            ..self.clone()
        }
    }
}

/// The most batches of one solid's description in flight at once: each carries the solid's
/// B-rep, so it bounds the copies held, while the pool's workers describe in parallel. Only
/// a solid of more than one batch of a kind is described so: a smaller one's batches are
/// quick, and asking them at once would start a worker for each (a small document's check
/// starting three where it needs one).
const DESCRIBE_AT_ONCE: usize = 4;

/// What became of a feature in a recompute.
#[derive(Debug, Clone, PartialEq)]
pub enum FeatureOutcome {
    /// Built: its last step's key and result.
    Built { key: Key, built: Arc<Built> },
    /// The kernel refused one of its steps, or the rebuild refused it before any: why,
    /// naming the feature. A pad, pocket, revolve, or groove whose sketch solved but makes
    /// no profile fails with one error, its elements the sketch's at fault, the profile's
    /// refusals its cause ([`crate::sketch_feature::unprofiled`];
    /// docs/design/m3.6-sketch-features.md, S3).
    Failed(Error),
    /// References it holds (a fillet's or chamfer's edges, by name) name nothing it can
    /// use: each broken one's `reference_broken` error, in the order the feature holds them
    /// (N6: every one, at once), the first [`PROBLEMS_LISTED`](crate::document::PROBLEMS_LISTED)
    /// of them, and how many there are, listed or not. Its step isn't run.
    Broken { errors: Vec<Error>, total: u64 },
    /// Not built, since it uses a feature that failed: the feature whose failure is at the
    /// root of the first that failed or was blocked along its base, then its tool (or a
    /// pattern's originals), then the sketch it sweeps, then a sweep's path, then the
    /// construction planes it names (the plane a sketch is on, a plane is from, or a mirror
    /// is about); for a sketch on a face, or a construction plane, of the first solid its
    /// face or references were looked for in that failed or was blocked (each such solid's
    /// feature [`Model::blocked_through`]). One root only: what it uses may come to others.
    Blocked { on: FeatureId },
    /// A sketch, solved: it makes no solid. One that didn't solve is `Failed`, with why.
    Sketch(Arc<SketchSolution>),
    /// A construction plane, placed: its normal and offset (docs/ports/construction-planes.md,
    /// section 7.3). It makes no solid. One whose references are broken is `Broken`, one that
    /// can't be placed `Failed`, with why.
    Plane(crate::plane::PlaneAt),
    /// Suppressed (the M5.0 design's `suppress_feature`): not built, nor a sketch solved. A
    /// feature that consumes it builds on what stands for it, the nearest unsuppressed
    /// feature up its chain.
    Suppressed,
}

impl FeatureOutcome {
    /// Why it failed, each error naming the feature: its failure, or its broken references
    /// (the first hundred); none if it built, is blocked on another, is a sketch or a plane,
    /// or is suppressed.
    pub fn errors(&self) -> &[Error] {
        match self {
            FeatureOutcome::Failed(error) => std::slice::from_ref(error),
            FeatureOutcome::Broken { errors, .. } => errors,
            FeatureOutcome::Built { .. }
            | FeatureOutcome::Blocked { .. }
            | FeatureOutcome::Sketch(_)
            | FeatureOutcome::Plane(_)
            | FeatureOutcome::Suppressed => &[],
        }
    }
}

/// A document as rebuilt: what became of each feature, in timeline order, and its bodies.
#[derive(Debug, Clone)]
pub struct Model {
    /// The document it was built from.
    source: Arc<Checked>,
    generation: Generation,
    /// What became of each feature: its document's features, in its order, one for one.
    /// So a feature's place in the document is its place here, found by the document's
    /// index ([`Model::place`]); and [`drifted`](Self::drifted) and
    /// [`saved_as`](Self::saved_as) pair the two lists in order. [`rebound`](Self::rebound)
    /// keeps it: its new document has the same features, in the same order.
    features: Vec<(FeatureId, FeatureOutcome)>,
    bodies: Vec<FeatureId>,
    /// Built features whose solids couldn't be measured, in timeline order: why.
    unmeasured: Vec<(FeatureId, Error)>,
    /// Each feature's place in `unmeasured`, by ID: derived from it, whose IDs nothing
    /// changes once it's built.
    unmeasured_index: Arc<FeatureIndex>,
    /// How each feature's solid's elements are named, in timeline order: none for one that
    /// didn't build, or a sketch, which makes no solid.
    naming: Vec<Option<FeatureNaming>>,
    /// Each feature's element names: named in the background once the model is published
    /// (after its recompute has replied, so publishing doesn't wait for them: naming every
    /// element of every feature before replying doubled the cost of a long timeline on the
    /// fake), or, asked for sooner, then, with those of the features it's made from. They're
    /// a function of the model's own data alone, so they're the same whenever they're
    /// named. Shared, as `entries` and `live` are, with every copy of the model, a clone or
    /// one [`rebound`](Self::rebound) to its saved document: each has the same steps and
    /// outcomes, so the same names, and the background's naming of the model it publishes
    /// reaches the copy a save publishes too, which no one else names. A copy whose
    /// outcomes differ is given slots of its own ([`unnamed`](Self::unnamed)).
    maps: Arc<[OnceLock<Option<Arc<ElementMap>>>]>,
    /// Each feature's solid's elements as entries (`elements` and `query`'s), built from its
    /// description and its names the first time they're read, once for the model, so paging
    /// through a large solid costs one build and a copy of each page, not a build a page.
    /// Of its outcomes and names alone, never its document, so shared as `maps` is.
    entries: Arc<[OnceLock<Entries>]>,
    /// Each feature's live body, by index ([`Model::live_body`]): built the first time a
    /// name is looked for in every body, once for the model, from `bodies` and `naming`,
    /// which nothing changes once it's built; shared as `maps` is.
    live: Arc<OnceLock<Vec<Option<usize>>>>,
    /// The engine's maps named so far.
    known: NamedMaps,
    /// Each sketch's diagnosis, paired with its solve's outcome, by its ID, from the answer
    /// its rebuild's solve read ([`Model::diagnosed`]); or why it has none.
    diagnoses: Arc<BTreeMap<FeatureId, Result<Arc<Diagnosed>, Error>>>,
    /// Each sketch on a face whose face was resolved, by its ID: its frame
    /// ([`Model::frame`]).
    frames: Arc<BTreeMap<FeatureId, silico_protocol::FaceFrame>>,
    /// Each sketch on a face, and each construction plane, blocked by the solids its face or
    /// references were looked for in, by its ID: their features ([`Model::blocked_through`]).
    blocked_through: Arc<BTreeMap<FeatureId, Vec<FeatureId>>>,
    /// What each pattern's steps' histories say of its copies, by its ID, each step that
    /// built in order ([`Model::pattern_verdicts`]).
    patterns: Arc<BTreeMap<FeatureId, Arc<[StepVerdict]>>>,
}

/// How many features [`Model::element_map`]'s reads have visited on this thread so far:
/// one a read of a feature named already, or of a primitive.
#[cfg(test)]
pub(crate) fn walked() -> u64 {
    WALKED.with(std::cell::Cell::get)
}

/// How many visits [`Model::live_bodies`]' second pass has made on this thread so far:
/// one for each feature whose uses it read, and one for each of those.
#[cfg(test)]
pub(crate) fn live_visits() -> u64 {
    LIVE_VISITS.with(std::cell::Cell::get)
}

#[cfg(test)]
thread_local! {
    /// How many features [`Model::element_map`]'s reads have visited on this thread (one
    /// for a read of a feature named already): a test's measure of a read's walk down what
    /// a feature's made from.
    static WALKED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// What [`live_visits`] says.
    static LIVE_VISITS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// A feature's solid's elements as entries, or why they couldn't be built
/// ([`Model::entries`]).
type Entries = Result<Arc<[Entry]>, Error>;

/// Element maps named so far, by naming key: shared by the engine and the models it
/// publishes, so a feature named alike in an earlier model isn't named again.
type NamedMaps = Arc<Mutex<BTreeMap<NamingKey, Arc<ElementMap>>>>;

/// How a feature's solid's elements are named, and what from.
#[derive(Debug, Clone)]
struct FeatureNaming {
    key: NamingKey,
    how: Naming,
    /// The features whose solids it's made from, by index.
    uses: Vec<usize>,
    /// Its own steps' results, in order: the last its solid, and a sketch feature's faces
    /// and sweep before it, which it's named from too.
    steps: Vec<Arc<Built>>,
}

/// Models are equal when they're of the same document, built in the same generation, and
/// every feature came to the same: names are a function of those, and the index of the
/// unmeasured solids is derived from them.
impl PartialEq for Model {
    fn eq(&self, other: &Self) -> bool {
        self.source == other.source
            && self.generation == other.generation
            && self.features == other.features
            && self.bodies == other.bodies
            && self.unmeasured == other.unmeasured
    }
}

impl Model {
    /// The generation that built it.
    pub fn generation(&self) -> Generation {
        self.generation
    }

    /// What became of each feature, in timeline order.
    pub fn features(&self) -> &[(FeatureId, FeatureOutcome)] {
        &self.features
    }

    /// What became of the feature `id`, if the document has it.
    pub fn outcome(&self, id: &FeatureId) -> Option<&FeatureOutcome> {
        self.features
            .get(self.place(id)?)
            .map(|(_, outcome)| outcome)
    }

    /// The solids the model ends up with: every built feature no built feature consumes, in
    /// timeline order. A failed or blocked feature consumes nothing, so its inputs stay
    /// bodies, as if it were suppressed.
    pub fn bodies(&self) -> &[FeatureId] {
        &self.bodies
    }

    /// How many errors the failed features have that [`Model::errors`] doesn't list: a
    /// feature's broken references past its first hundred.
    pub fn unlisted_errors(&self) -> u64 {
        self.features
            .iter()
            .map(|(_, outcome)| match outcome {
                FeatureOutcome::Broken { errors, total } => {
                    total.saturating_sub(errors.len() as u64)
                }
                FeatureOutcome::Built { .. }
                | FeatureOutcome::Failed(_)
                | FeatureOutcome::Blocked { .. }
                | FeatureOutcome::Sketch(_)
                | FeatureOutcome::Plane(_)
                | FeatureOutcome::Suppressed => 0,
            })
            .sum()
    }

    /// How many errors the failed features have, listed in [`Model::errors`] or not: one
    /// for a failure, and every broken reference of a feature whose references broke.
    pub fn error_count(&self) -> u64 {
        self.errors().count() as u64 + self.unlisted_errors()
    }

    /// Why each failed feature failed, in timeline order, each error naming its feature:
    /// one for a failure, and one for each broken reference of a feature whose references
    /// broke (its first hundred: [`Model::error_count`] counts them all). A pad, pocket,
    /// revolve, or groove refused for its sketch (no profile, several regions, an axis
    /// across it) has one error, naming it, whose elements are the sketch's at fault; the
    /// sketch, solved, has none (design S3, S5, S6). But a kernel fault met describing the
    /// solid a face sketch's face is on, which names no feature: kept as met, so it's
    /// worded as the solid's read words it, and a read names the sketch it stopped
    /// (`elements::worded_of`).
    pub fn errors(&self) -> impl Iterator<Item = &Error> {
        self.features
            .iter()
            .flat_map(|(_, outcome)| outcome.errors())
    }

    /// The first kernel fault the rebuild met, in timeline order: a failure that says
    /// nothing about the document (a worker that crashed, hung, or couldn't be had, a reply
    /// that couldn't be read, a shortage, a bug), in a feature's failure or in a measure of
    /// its solid. One, however many features it stopped: a sketch solver that couldn't
    /// start fails every sketch with it, and is still one fault (docs/design/m4.1-command-api.md,
    /// section 6, after AR1). None if the rebuild met none.
    pub fn fault(&self) -> Option<&Error> {
        let mut unmeasured = self.unmeasured.iter().peekable();
        for (id, outcome) in &self.features {
            if let Some(fault) = outcome.errors().iter().find(|e| e.code().is_kernel_fault()) {
                return Some(fault);
            }
            if let Some((_, error)) = unmeasured.next_if(|(feature, _)| feature == id)
                && error.code().is_kernel_fault()
            {
                return Some(error);
            }
        }
        None
    }

    /// The names of the elements of the feature `id`'s solid, if it built. The recompute
    /// that published the model names every feature's elements in the background once
    /// it's published; asked before then, this names the feature's now, on the caller's
    /// thread, with those of the features it's made from (and no others).
    pub fn element_map(&self, id: &FeatureId) -> Option<&ElementMap> {
        let i = self.place(id)?;
        // Named already (the model's named, or this one read before): its map, or none, is
        // settled, so it's read as it is, with nothing walked or allocated. A visit to its own
        // feature only, as the walk below would make it.
        if let Some(map) = self.maps.get(i)?.get() {
            #[cfg(test)]
            WALKED.with(|walked| walked.set(walked.get() + 1));
            return map.as_deref();
        }
        // Those it's made from not named yet, all the way down, in timeline order, so each
        // is named after those it's made from. Not past one named already (its map, or
        // none, is settled, so it needs nothing it's made from): once the model's named,
        // a read visits its own feature only, however deep the timeline. An explicit stack:
        // a timeline can be thousands deep.
        let mut needed = std::collections::BTreeSet::new();
        let mut stack = vec![i];
        while let Some(j) = stack.pop() {
            #[cfg(test)]
            WALKED.with(|walked| walked.set(walked.get() + 1));
            let named = self.maps.get(j).is_some_and(|slot| slot.get().is_some());
            if !named
                && needed.insert(j)
                && let Some(Some(naming)) = self.naming.get(j)
            {
                stack.extend(naming.uses.iter().copied());
            }
        }
        for j in needed {
            if let Some(slot) = self.maps.get(j) {
                slot.get_or_init(|| self.name(j));
            }
        }
        self.maps.get(i)?.get()?.as_deref()
    }

    /// Each of the feature `id`'s solid's faces, edges, and vertices described, in the
    /// kernel's numbering, if it built and they were: described as part of the rebuild,
    /// before the model was published, so reading it asks the kernel nothing. Why they
    /// weren't, if they couldn't be, is its `Built::why_undescribed`.
    pub fn description(&self, id: &FeatureId) -> Option<&Description> {
        match self.outcome(id)? {
            FeatureOutcome::Built { built, .. } => built.description(),
            FeatureOutcome::Failed(_)
            | FeatureOutcome::Broken { .. }
            | FeatureOutcome::Blocked { .. }
            | FeatureOutcome::Sketch(_)
            | FeatureOutcome::Plane(_)
            | FeatureOutcome::Suppressed => None,
        }
    }

    /// Each of the feature `id`'s solid's elements as an entry, in the element list's order
    /// (`elements::entries`), if it built and was described ([`Model::description`]): built
    /// the first time they're asked for, naming its elements if they aren't yet, and kept for
    /// the model. A fault if they couldn't be named, or don't fit an entry.
    pub fn entries(&self, id: &FeatureId) -> Option<Result<&[Entry], &Error>> {
        let description = self.description(id)?;
        let slot = self.entries.get(self.place(id)?)?;
        let built = slot.get_or_init(|| match self.element_map(id) {
            Some(map) => crate::elements::entries(map, id, description).map(Arc::from),
            None => Err(crate::elements::fault(
                id,
                "its solid built, but its elements couldn't be named",
            )),
        });
        Some(built.as_deref())
    }

    /// The names of the elements of the feature `id`'s solid if they've been named
    /// already, without naming them, so a caller that mustn't wait (the UI's thread)
    /// never does.
    pub fn named_element_map(&self, id: &FeatureId) -> Option<&ElementMap> {
        self.maps.get(self.place(id)?)?.get()?.as_deref()
    }

    /// The feature `id`'s element map as named so far, never naming it, so a caller that
    /// mustn't wait never does: `None` while its names aren't settled yet (the background
    /// names them once the model is published, [`Recompute::start`]); `Some(None)` once
    /// settled with none (a feature that didn't build, a sketch, one whose names couldn't be
    /// made, or one the document hasn't).
    pub(crate) fn named_so_far(&self, id: &FeatureId) -> Option<Option<&ElementMap>> {
        let Some(slot) = self.place(id).and_then(|i| self.maps.get(i)) else {
            return Some(None);
        };
        slot.get().map(|map| map.as_deref())
    }

    /// This model with none of its elements named yet, as it is when it's published and
    /// before the background has named any: so a test can read it as a client that asks
    /// at once does, with no race against that naming (the app's tests read it as its
    /// selection does a model published a moment ago). Its slots are its own, shared with
    /// no other model, so naming either names nothing of the other.
    #[cfg(any(test, feature = "fake"))]
    pub fn unnamed(&self) -> Model {
        Model {
            maps: (0..self.features.len()).map(|_| OnceLock::new()).collect(),
            entries: (0..self.features.len()).map(|_| OnceLock::new()).collect(),
            live: Arc::default(),
            ..self.clone()
        }
    }

    /// This model with the feature `id`'s elements settled as never named (its solid built,
    /// but its names couldn't be made: Silico's own bug, which no document reaches on the
    /// fake), every other feature's as named so far: so a test can read a solid whose names
    /// couldn't be made, as a client of the published model would find it.
    #[cfg(any(test, feature = "fake"))]
    pub fn unnamable(&self, id: &FeatureId) -> Model {
        let maps = self
            .features
            .iter()
            .zip(self.maps.iter())
            .map(|((feature, _), map)| {
                if feature == id {
                    OnceLock::from(None)
                } else {
                    map.clone()
                }
            })
            .collect();
        Model {
            maps,
            entries: (0..self.features.len()).map(|_| OnceLock::new()).collect(),
            ..self.clone()
        }
    }

    /// Names every feature's elements not yet named, in timeline order, while `go_on` says
    /// to.
    fn name_all(&self, go_on: impl Fn() -> bool) {
        for (j, slot) in self.maps.iter().enumerate() {
            if !go_on() {
                return;
            }
            slot.get_or_init(|| self.name(j));
        }
    }

    /// The place of the feature `id` in the timeline, if the document has it, here as in
    /// the document (`features`): found by the document's index, in logarithmic time, so a
    /// read that looks up each feature isn't quadratic.
    fn place(&self, id: &FeatureId) -> Option<usize> {
        self.source.place(id)
    }

    /// The body the feature `id`'s solid ends up in, if one does: the feature itself, if
    /// it's a body, or the body made from it, through the feature that consumes it, the one
    /// that consumes that, and so on. One at most: the gate lets each solid be consumed
    /// once (`document::validate`), so a feature's consumers make one chain, and it ends at
    /// one body. A feature's map names its elements from its inputs' maps (its `uses`, the
    /// features it consumes) and as its own, so every name in a body's element map is of
    /// that body or of a feature in its chain; never of a sketch, whose names a sweep makes
    /// its own (`OpCode::side`: a sweep keeps neither side of its profile), and whose own
    /// names no body's map holds. So a name's element can be in no body but its feature's
    /// live body: a name is looked for there, not in every body. None for a feature that
    /// didn't build, a sketch, and a feature the document hasn't. (A built feature always
    /// has its naming, whose key is made from its inputs', all built, so each solid a built
    /// feature consumes is in its `uses`.)
    pub(crate) fn live_body(&self, id: &FeatureId) -> Option<&FeatureId> {
        let live = self.live.get_or_init(|| self.live_bodies());
        let body = (*live.get(self.place(id)?)?)?;
        self.features.get(body).map(|(id, _)| id)
    }

    /// Each feature's live body's place in the timeline ([`live_body`](Self::live_body)),
    /// in two passes. The first walks the timeline forward beside the bodies (built
    /// features none consumes, in timeline order), each a feature's place found with no
    /// lookup: a body is its own. The second walks it back: each solid a feature with a
    /// live body consumes (by its naming's `uses`) takes that live body; a feature's
    /// consumer comes after it, so its live body is known by the time it's reached. Each
    /// feature visited once a pass, and each use once: linear in the timeline.
    fn live_bodies(&self) -> Vec<Option<usize>> {
        let _span = tracing::debug_span!("live_bodies", features = self.features.len()).entered();
        let mut live = vec![None; self.features.len()];
        let mut bodies = self.bodies.iter().peekable();
        for (i, (id, _)) in self.features.iter().enumerate() {
            if bodies.next_if(|body| *body == id).is_some()
                && let Some(slot) = live.get_mut(i)
            {
                *slot = Some(i);
            }
        }
        for j in (0..live.len()).rev() {
            let Some(body) = live.get(j).copied().flatten() else {
                continue;
            };
            // The features whose solids it's made from, by place, as its naming has them.
            let uses = self
                .naming
                .get(j)
                .and_then(Option::as_ref)
                .map_or(&[][..], |naming| naming.uses.as_slice());
            // Counted under test (`live_visits`): one visit for the feature, and one for
            // each it uses.
            #[cfg(test)]
            LIVE_VISITS.with(|visits| visits.set(visits.get() + 1 + uses.len() as u64));
            for &used in uses {
                if let Some(slot) = live.get_mut(used) {
                    *slot = Some(body);
                }
            }
        }
        live
    }

    /// The feature `id` as its document holds it, found by the document's index.
    pub(crate) fn feature(&self, id: &FeatureId) -> Option<&Feature> {
        self.source.feature(id).ok()
    }

    /// What the feature `id` is now, as [`Name::parse`](crate::naming::Name::parse) asks
    /// it of each feature a name mentions: none if the document has no such feature.
    pub(crate) fn maker(&self, id: &FeatureId) -> Option<Maker> {
        self.feature(id).and_then(|f| Maker::of(&f.operation))
    }

    /// The `j`th feature's element names, those it's made from named already: from the maps
    /// known by its naming key, or named from its history.
    fn name(&self, j: usize) -> Option<Arc<ElementMap>> {
        let naming = self.naming.get(j)?.as_ref()?;
        if let Some(map) = lock(&self.known).get(&naming.key) {
            return Some(Arc::clone(map));
        }
        let (id, _) = self.features.get(j)?;
        let inputs: Option<Vec<&ElementMap>> = naming
            .uses
            .iter()
            .map(|&u| self.maps.get(u)?.get()?.as_deref())
            .collect();
        let map = named_as(id, &naming.how, &inputs?, &naming.steps, &self.known)?;
        Some(kept_in(&self.known, naming.key, map))
    }

    /// What pattern `id`'s steps' histories say of its copies (docs/design/m6.0-patterns.md,
    /// section 4.2, *Every verdict kept*): one verdict a step, each original's in timeline
    /// order, as far as its steps built; none for a feature that isn't a pattern with a
    /// copy placed (the identity has none).
    pub fn pattern_verdicts(&self, id: &FeatureId) -> Option<&[StepVerdict]> {
        self.patterns.get(id).map(|verdicts| &**verdicts)
    }

    /// The faces draft `id` drafted (docs/ports/draft.md, decision 4): the faces of its base's
    /// solid OCCT gave a new surface, those it lists and those their tangent chains reached,
    /// numbered from 1 in the base's face order, in increasing order, as its step's result
    /// keeps them (made, kept in memory, or read from the cache). None for a feature that
    /// didn't build, or isn't a draft.
    pub fn drafted(&self, id: &FeatureId) -> Option<&[u32]> {
        match self.outcome(id)? {
            FeatureOutcome::Built { built, .. } => built.drafted(),
            FeatureOutcome::Failed(_)
            | FeatureOutcome::Broken { .. }
            | FeatureOutcome::Blocked { .. }
            | FeatureOutcome::Sketch(_)
            | FeatureOutcome::Plane(_)
            | FeatureOutcome::Suppressed => None,
        }
    }

    /// The feature whose solid the feature `id` builds on, its `base` as its rebuild took it:
    /// the base, or, where that's suppressed, the nearest unsuppressed feature up its chain
    /// (`document::suppression::standing`); none for a feature with no base, or whose chain
    /// up from it is suppressed whole. A pattern's references are found in this feature's
    /// map, as its steps find them (docs/design/m6.0-patterns.md, section 2.4).
    pub(crate) fn standing_base(&self, id: &FeatureId) -> Option<&FeatureId> {
        let features = &self.document().features;
        let place = |f: &FeatureId| self.source.place(f);
        let at = place(id)?;
        let standing = crate::document::suppression::standing(features, &place);
        let inputs =
            crate::document::suppression::effective_inputs(features, &standing, &place, at);
        base_of(&inputs)
            .and_then(|stands| features.get(stands))
            .map(|feature| &feature.id)
    }

    /// The document it was built from.
    pub fn document(&self) -> &Document {
        self.source.document()
    }

    /// The sketch `id`'s diagnosis, paired with its solve's outcome, as its rebuild's solve
    /// read them from one answer (the definition states are read from it,
    /// [`crate::sketch_states::states`]); or why there's none: the solver failed, or its reply
    /// couldn't be read, its error naming the sketch. None for a feature that isn't a sketch
    /// this model solved.
    pub fn diagnosed(&self, id: &FeatureId) -> Option<Result<&Diagnosed, &Error>> {
        self.diagnoses
            .get(id)
            .map(|diagnosed| diagnosed.as_ref().map(AsRef::as_ref))
    }

    /// The frame the sketch `id`, on a face or a construction plane, sits on, as its rebuild
    /// resolved it (docs/ports/attacher.md, F1 and F2): none for a sketch on an origin plane,
    /// one whose face or plane couldn't be resolved, and a feature that isn't a sketch.
    pub fn frame(&self, id: &FeatureId) -> Option<&silico_protocol::FaceFrame> {
        self.frames.get(id)
    }

    /// The construction plane `id`, as its rebuild placed it (docs/ports/construction-planes.md,
    /// section 7.3): none for a plane that couldn't be placed, and a feature that isn't a
    /// plane.
    pub fn plane(&self, id: &FeatureId) -> Option<&crate::plane::PlaneAt> {
        match self.outcome(id)? {
            FeatureOutcome::Plane(placed) => Some(placed),
            _ => None,
        }
    }

    /// For the sketch on a face, or the construction plane, `id`, blocked by the solids live
    /// at its place that its face or references could be in (each failed or blocked), their
    /// features, in the order they were looked in: what it was blocked through, as a feature
    /// is through what it uses. Its outcome's `on` is the first one's root alone. None for any
    /// other feature.
    pub(crate) fn blocked_through(&self, id: &FeatureId) -> &[FeatureId] {
        self.blocked_through.get(id).map_or(&[], Vec::as_slice)
    }

    /// This model as `source`'s: the same steps and outcomes, its document `source`. For a
    /// document that differs from the one it was built from only in what a save writes from
    /// it (its fingerprints, with no sketch's solve written), whose rebuild would take every
    /// step from those this one took: a session's save (a commit, an edit's, `format`'s),
    /// whose model is the saved revision's (the design's section 4). Its names, entries, and
    /// live bodies are this model's, shared (its `maps`, `entries`, and `live`): of the
    /// same steps and outcomes, never the document, so the same; named in the background as
    /// this one is, though only this one is the engine's.
    pub(crate) fn rebound(&self, source: Arc<Checked>) -> Model {
        Model {
            source,
            ..self.clone()
        }
    }

    /// The fingerprint of the feature `id`'s solid, if it built and was measured: none if it
    /// didn't (or the document has no such feature), or if a measure can't be written.
    pub fn fingerprint(&self, id: &FeatureId) -> Option<Fingerprint> {
        match self.outcome(id)? {
            FeatureOutcome::Built { built, .. } => built.summary().and_then(Fingerprint::of),
            FeatureOutcome::Failed(_)
            | FeatureOutcome::Broken { .. }
            | FeatureOutcome::Blocked { .. }
            | FeatureOutcome::Sketch(_)
            | FeatureOutcome::Plane(_)
            | FeatureOutcome::Suppressed => None,
        }
    }

    /// Each feature of its document whose record doesn't hold, in timeline order: one
    /// whose solid couldn't be measured (that error, naming it); one whose rebuild measures
    /// otherwise than the fingerprint stored with it (a `drift` error naming the feature
    /// and what moved); and a sketch whose solve differs from what its file holds (a
    /// `drift` error naming the sketch and, as elements, every point, circle, and reference
    /// dimension the solve changes). A feature with no fingerprint stored isn't drift (a
    /// commit whose edits reach it, or `format`, writes one), nor is one that didn't build
    /// or solve (its failure says why).
    pub fn drift(&self) -> Vec<Error> {
        self.drift_except(&BTreeSet::new())
    }

    /// [`drift`](Self::drift), but none of a feature in `except` whose record a save writes
    /// ([`records`](Self::records)): one a session's edits reached since its last save
    /// (docs/design/m4.1-command-api.md, decision 28), whose stored fingerprint, or a
    /// sketch's stored solve, was made from other inputs, so the rebuild isn't held to it
    /// (the commit writes its new one), or one `format` accepts the drift of. A feature in
    /// `except` whose record can't be written (it measures past what a fingerprint holds) is
    /// still said, and so is a solid that couldn't be measured: nothing takes the stored
    /// record's place.
    pub fn drift_except(&self, except: &BTreeSet<FeatureId>) -> Vec<Error> {
        self.drift_left(&self.drifted(), except)
            .map(|(_, error)| error.clone())
            .collect()
    }

    /// Of `drift` (this model's, [`drifted`](Self::drifted)), what's left with `except`
    /// excepted, as [`drift_except`](Self::drift_except) excepts them.
    pub(crate) fn drift_left<'a>(
        &'a self,
        drift: &'a [(FeatureId, Error)],
        except: &'a BTreeSet<FeatureId>,
    ) -> impl Iterator<Item = &'a (FeatureId, Error)> {
        drift.iter().filter(|(id, error)| {
            !(error.code() == ErrorCode::Drift && except.contains(id) && self.records(id))
        })
    }

    /// Why the feature `id`'s built solid couldn't be measured, if it couldn't: the kernel's
    /// refusal of its values (which its [`Built::measure_refused`] holds too, once kept) or
    /// a worker's failure (a crash, a timeout, a reply no shape has), as
    /// [`drift`](Self::drift) says it.
    pub fn unmeasured(&self, id: &FeatureId) -> Option<&Error> {
        let place = self
            .unmeasured_index
            .get(id, |place| self.unmeasured.get(place).map(|(id, _)| id))?;
        self.unmeasured.get(place).map(|(_, error)| error)
    }

    /// [`drift`](Self::drift), each error with the ID of the feature it's of, computed once
    /// for a caller that both picks features by their drift and says it.
    pub fn drifted(&self) -> Vec<(FeatureId, Error)> {
        let mut errors = Vec::new();
        let mut unmeasured = self.unmeasured.iter().peekable();
        for (feature, (_, outcome)) in self.document().features.iter().zip(&self.features) {
            if let Some((_, error)) = unmeasured.next_if(|(id, _)| *id == feature.id) {
                errors.push((feature.id.clone(), error.clone()));
                continue;
            }
            if let (Operation::Sketch(stored), FeatureOutcome::Sketch(solution)) =
                (&feature.operation, outcome)
            {
                let moved = crate::sketch::moved(stored, &solution.written(stored));
                if let Some(first) = moved.first() {
                    let said: Vec<&str> = moved.iter().take(5).map(|m| m.said.as_str()).collect();
                    let more = if moved.len() > 5 { ", …" } else { "" };
                    errors.push((
                        feature.id.clone(),
                        Error::new(
                            ErrorCode::Drift,
                            format!(
                                "sketch {} solves to other values than its file holds: {}{more} ({} in all)",
                                feature.id,
                                said.join(", "),
                                moved.len()
                            ),
                        )
                        .with_feature(feature.id.as_str())
                        .with_elements(moved.iter().map(|m| m.id.as_str()))
                        .with_parameter(first.field.as_str())
                        .with_suggestion(SKETCH_DRIFT),
                    ));
                }
                continue;
            }
            let (Some(stored), FeatureOutcome::Built { built, .. }) =
                (&feature.fingerprint, outcome)
            else {
                continue;
            };
            let Some(summary) = built.summary() else {
                continue;
            };
            let error = match Fingerprint::of(summary) {
                Some(rebuilt) => {
                    let differences = stored.differences(&rebuilt);
                    let Some(first) = differences.first() else {
                        continue;
                    };
                    let moved: Vec<String> = differences
                        .iter()
                        .map(|d| format!("{} {} → {}", d.field, d.stored, d.rebuilt))
                        .collect();
                    Error::new(
                        ErrorCode::Drift,
                        format!(
                            "feature {} rebuilt to other measures than its fingerprint: {}",
                            feature.id,
                            moved.join(", ")
                        ),
                    )
                    .with_parameter(format!("fingerprint.{}", first.field))
                }
                None => Error::new(
                    ErrorCode::Drift,
                    format!(
                        "feature {} rebuilt to measures a fingerprint can't hold (not finite, or too large)",
                        feature.id
                    ),
                )
                .with_parameter("fingerprint"),
            };
            errors.push((
                feature.id.clone(),
                error
                    .with_feature(feature.id.as_str())
                    .with_suggestion(DRIFT),
            ));
        }
        errors
    }

    /// Its document as `silico fmt` writes it: each feature's fingerprint as it rebuilt (a
    /// suppressed one's as stored), and each sketch as it solved (its points, circles' radii, and reference dimensions'
    /// values: [`SketchSolution::written`]). A feature that didn't rebuild or solve, or whose
    /// solid couldn't be measured or written, keeps what's stored with it: there's nothing to
    /// put in its place, and a failure that passes (a worker that hung, say) mustn't lose the
    /// record a later rebuild is checked against.
    pub fn saved(&self) -> Document {
        self.saved_as(|_| Save::Recorded)
    }

    /// Whether a save writes the record of the feature `id` as rebuilt (the rule
    /// [`saved_as`](Self::saved_as) writes by): a fingerprint for a feature that built and
    /// was measured, as a fingerprint can hold it, or the solve of a sketch that solved. Not
    /// for one that failed, was blocked, or couldn't be measured, which keeps what's stored
    /// with it, unless a session's edits reached it ([`Save::AsRebuilt`]).
    pub fn records(&self, id: &FeatureId) -> bool {
        self.outcome(id).and_then(Record::of).is_some()
    }

    /// Its document as a save writes it, each feature as `how` says ([`Save`]), but a
    /// suppressed one, whose stored fingerprint is carried as stored, never checked or
    /// rewritten, whatever `how` says: the one place the rule is held. A session's commit saves the features its edits reached as
    /// rebuilt and every other as stored (decision 28); its `format` saves the reached ones
    /// as rebuilt, those whose drift it isn't told to accept as stored, and the rest as
    /// recorded (decision 31); [`saved`](Self::saved), every feature as recorded.
    pub fn saved_as(&self, how: impl Fn(&FeatureId) -> Save) -> Document {
        let mut document = self.document().clone();
        // The model's features are its document's, in order.
        for (feature, (_, outcome)) in document.features.iter_mut().zip(&self.features) {
            // A suppressed feature's stored fingerprint is carried as stored, never checked
            // or rewritten (M5.0's A10, as amended), whatever reached it; and a suppressed
            // sketch keeps its coordinates, unsolved.
            if feature.suppressed {
                continue;
            }
            let how = how(&feature.id);
            if how == Save::Stored {
                continue;
            }
            match Record::of(outcome) {
                Some(Record::Fingerprint(rebuilt)) => feature.fingerprint = Some(rebuilt),
                Some(Record::Solve(solution)) => {
                    if let Operation::Sketch(sketch) = &mut feature.operation {
                        *sketch = solution.written(sketch);
                    }
                }
                // A sketch's coordinates are its data, not a record of it: kept.
                None if how == Save::AsRebuilt && feature.operation.makes_solid() => {
                    feature.fingerprint = None;
                }
                None => {}
            }
        }
        document
    }
}

/// How a save writes a feature ([`Model::saved_as`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Save {
    /// As the file holds it.
    Stored,
    /// Its record if it has one (its fingerprint as rebuilt, or a sketch's solve), or else
    /// as stored: a feature that didn't build keeps what's stored with it, since a failure
    /// that passes (a worker that hung, say) mustn't lose the record a later rebuild is
    /// checked against.
    Recorded,
    /// As it rebuilt, for a feature a session's edits reached (decision 28, amended): its
    /// record if it has one; or, for a feature that makes a solid and didn't build (it
    /// failed, a reference of its broke, a failure upstream blocked it, a kernel fault
    /// stopped it) or built to measures a fingerprint can't hold, no fingerprint, since
    /// what's stored was measured from the values the edit replaced and is no record of it.
    /// A sketch that didn't solve keeps its stored coordinates, which are its data.
    AsRebuilt,
}

/// What a save writes of a feature as rebuilt: its fingerprint, or a sketch's solve.
enum Record<'a> {
    Fingerprint(Fingerprint),
    Solve(&'a SketchSolution),
}

impl<'a> Record<'a> {
    /// What a save writes for a feature that came to `outcome`: none for one that failed or
    /// was blocked, or whose solid couldn't be measured, or measures past what a fingerprint
    /// holds, which keeps what's stored with it, unless a session's edits reached it
    /// ([`Save::AsRebuilt`]).
    fn of(outcome: &'a FeatureOutcome) -> Option<Self> {
        match outcome {
            FeatureOutcome::Built { built, .. } => built
                .summary()
                .and_then(Fingerprint::of)
                .map(Record::Fingerprint),
            FeatureOutcome::Sketch(solution) => Some(Record::Solve(solution)),
            // A plane has nothing to record: no solid to fingerprint, no solve.
            FeatureOutcome::Failed(_)
            | FeatureOutcome::Broken { .. }
            | FeatureOutcome::Blocked { .. }
            | FeatureOutcome::Plane(_)
            | FeatureOutcome::Suppressed => None,
        }
    }
}

/// What to do about drift: most often the feature, or one it uses, was edited (by hand, or
/// in a merge) since it was saved; otherwise the kernel's results changed.
const DRIFT: &str = "if this feature or one it uses was edited by hand or in a merge since it was saved, run format (or silico fmt) to accept its new fingerprint; if not, this is a determinism bug or a change in the kernel: find which before accepting it";

/// What to do about a sketch's drift: as for a fingerprint's ([`DRIFT`]), for a sketch.
const SKETCH_DRIFT: &str = "if this sketch was edited by hand or in a merge since it was saved, run format (or silico fmt) to accept its new solve; if not, this is a determinism bug or a change in the sketch solver: find which before accepting it";

/// What a recompute came to.
#[derive(Debug, Clone, PartialEq)]
pub enum RunOutcome {
    /// It finished, and its model is now the published one.
    Published(Arc<Model>),
    /// A newer recompute started first: nothing of this one was published.
    Superseded,
}

/// A recompute running in the background: wait for it, poll it, read how far it has got
/// ([`progress`](Self::progress)), or drop it (it runs on).
#[must_use = "a recompute's outcome is only had by waiting for it"]
pub struct Run {
    outcome: Receiver<Result<RunOutcome, Error>>,
    progress: StepCounter,
}

/// How far a recompute has got (docs/design/m4.1-command-api.md, section 6): its steps
/// done, its steps, and the step running, counted as its schedule runs them, under a lock
/// of its own that's held only to count or to read the count, never across a step: so
/// reading it never waits on the recompute's work. A diagnostic, not a result (section
/// 10): which step finishes first depends on scheduling. Clones share the count. Each
/// change is told to whoever waits for one ([`changed_since`](Self::changed_since)): the
/// session's watcher of its rebuild, which wakes the client as the count changes. Its clock
/// (`elapsed`) starts as it's made, on the monotonic clock: a recompute's, as it's asked for
/// ([`Recompute::begin`]).
#[derive(Clone, Default)]
pub struct StepCounter(Arc<(Mutex<Counted>, Condvar)>);

/// A recompute's count of its steps, as [`StepCounter::now`] reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StepCount {
    /// The steps settled: built, failed, kept from before, or never to run (an input
    /// failed, or only refused features need it). All of them once the recompute finishes.
    /// Each counted once, by its key, however many rounds settle it: it never counts a step
    /// twice, and never goes back, round to round.
    pub done: usize,
    /// The steps of its plan: none until its plan is made (after the sketches it sweeps are
    /// solved). A rebuild with sketches on faces plans in rounds, each adding the steps of
    /// the features whose faces the rounds before it placed (docs/ports/attacher.md, *In
    /// rounds*), and within a round those of the features whose faces it places ahead of its
    /// end: so this grows, round to round, and never shrinks.
    pub steps: usize,
    /// The step started last of those running, as its feature and the feature's type
    /// (`f0000001 fillet`): none while no step runs.
    pub running: Option<String>,
    /// Whether the recompute has ended: finished, superseded, or failed.
    pub ended: bool,
    /// Each unsuppressed feature's state, in timeline order: listed from the recompute's
    /// start (each `queued`), and kept once it ends. A diagnostic, as `done` is: which
    /// feature runs first depends on scheduling.
    pub features: FeatureStates,
    /// How long the recompute has run, on the monotonic clock: from its being asked for
    /// ([`Recompute::begin`], before its thread starts) to its count's end (its model
    /// published, or its failure), or to its stop (a cancel, a newer recompute, or its
    /// engine's drop), though its thread may yet drain the requests it has running then;
    /// so far while it runs, and fixed once it ends or stops. A diagnostic, a clock, never a
    /// result (section 10).
    pub elapsed: Duration,
}

/// What's become of a feature's steps in a rebuild (`status.rebuild.features`, issue #367):
/// as the timeline draws it while the rebuild runs, and after it stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    /// Not settled yet: none of its steps running (none started, or one built and the next
    /// not started yet), or its own failure waits on the checks of what it uses, or the
    /// rebuild stopped before it settled; Rebuild resumes it.
    Queued,
    /// A step it owns is running; a sketch, its solve; a sketch on a face reads queued until
    /// its face is placed (by the round that places it, or ahead of that round's end, once
    /// its face's solids are built and described), its solve included, then its outcome:
    /// its result is the sketch placed on its face.
    Running,
    /// Its solid made (its last step settled with a result, or kept from before); a sketch,
    /// solved.
    Built,
    /// Its own problem: a step the kernel refused, a check its result failed, a refusal of
    /// its sketch's profile, a sketch that didn't solve, broken references.
    Failed,
    /// Settled unrun: a feature it uses failed, faulted, or was blocked. Mid-run, it may
    /// read blocked while the input it's blocked on still reads built or queued (that
    /// input's own failure is held until what it uses is firm); it settles to the model's
    /// outcome, and is never taken back.
    Blocked,
    /// A kernel fault stopped it (a worker that crashed, hung, or couldn't be had, a reply
    /// that couldn't be read, a shortage, a bug); what uses it is blocked.
    Faulted,
}

impl StepState {
    /// Every state, in the order the wire's schema lists them.
    pub const ALL: [StepState; 6] = [
        StepState::Queued,
        StepState::Running,
        StepState::Built,
        StepState::Failed,
        StepState::Blocked,
        StepState::Faulted,
    ];

    /// As `status` writes it.
    pub const fn as_str(self) -> &'static str {
        match self {
            StepState::Queued => "queued",
            StepState::Running => "running",
            StepState::Built => "built",
            StepState::Failed => "failed",
            StepState::Blocked => "blocked",
            StepState::Faulted => "faulted",
        }
    }

    /// Failed, or faulted if `error` is a kernel fault.
    fn failed(error: &Error) -> Self {
        if error.code().is_kernel_fault() {
            StepState::Faulted
        } else {
            StepState::Failed
        }
    }

    /// Whether a step's settle or start may move a feature from this state to `to`, as a
    /// rebuild runs: a failure or fault, once said, stays (the first wins, as the model's
    /// outcome does); a blocked feature is never failed by a step that ran though it was no
    /// longer needed; and only a running feature goes back to queued.
    fn may_become(self, to: StepState) -> bool {
        use StepState::{Blocked, Built, Failed, Faulted, Queued, Running};
        match to {
            Running => self == Queued,
            Queued => self == Running,
            Built => matches!(self, Queued | Running),
            Failed | Faulted | Blocked => matches!(self, Queued | Running | Built),
        }
    }

    /// The state a model's outcome says: none for a suppressed feature, which isn't listed.
    fn of_outcome(outcome: &FeatureOutcome) -> Option<Self> {
        Some(match outcome {
            FeatureOutcome::Built { .. } | FeatureOutcome::Sketch(_) | FeatureOutcome::Plane(_) => {
                StepState::Built
            }
            FeatureOutcome::Blocked { .. } => StepState::Blocked,
            FeatureOutcome::Failed(_) | FeatureOutcome::Broken { .. } => {
                if outcome.errors().iter().any(|e| e.code().is_kernel_fault()) {
                    StepState::Faulted
                } else {
                    StepState::Failed
                }
            }
            FeatureOutcome::Suppressed => return None,
        })
    }
}

/// Each unsuppressed feature's [`StepState`] in a rebuild, in timeline order. Its IDs are
/// shared, so a copy costs a byte a feature: `status` reads it as often as it likes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FeatureStates {
    ids: Arc<[FeatureId]>,
    states: Vec<StepState>,
}

impl FeatureStates {
    /// Each feature and its state, in timeline order.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (&FeatureId, StepState)> {
        self.ids.iter().zip(self.states.iter().copied())
    }

    /// How many features are listed.
    pub fn len(&self) -> usize {
        self.states.len()
    }

    /// Whether none is.
    pub fn is_empty(&self) -> bool {
        self.states.is_empty()
    }

    /// The state of the feature `id`, if it's listed: a walk of the list.
    pub fn get(&self, id: &FeatureId) -> Option<StepState> {
        self.iter()
            .find(|(listed, _)| *listed == id)
            .map(|(_, s)| s)
    }
    /// As a rebuild that isn't running says them: none running. A rebuild stopped is said
    /// so (`status`) as its cancel lands, before its recompute has ended and left what it
    /// was running queued ([`StepCounter`]'s end): what was running then is queued.
    pub(crate) fn none_running(&mut self) {
        for state in &mut self.states {
            if *state == StepState::Running {
                *state = StepState::Queued;
            }
        }
    }
}

impl FromIterator<(FeatureId, StepState)> for FeatureStates {
    fn from_iter<I: IntoIterator<Item = (FeatureId, StepState)>>(pairs: I) -> Self {
        let (ids, states): (Vec<FeatureId>, Vec<StepState>) = pairs.into_iter().unzip();
        FeatureStates {
            ids: ids.into(),
            states,
        }
    }
}

/// What became of a step as it settled, for its features' states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Settled {
    /// It made its result.
    Made,
    /// It failed: its features' own failure, a kernel fault or not.
    Failed(StepState),
    /// It panicked, a bug: its features faulted at once, and what uses them blocked, since
    /// the recompute ends with the panic's error (no model to say otherwise).
    Panicked,
    /// It will never run: an input failed, or only refused features' users need it.
    Unrun,
    /// A newer recompute superseded it, or it was cancelled: nothing came of it, and the
    /// recompute ends.
    Superseded,
}

struct Counted {
    count: StepCount,
    /// When the recompute was asked for, on the monotonic clock: when its counter was made
    /// ([`Recompute::begin`]). `count.elapsed` is read from it while the count runs, unless
    /// it was stopped ([`stopped_after`](Self::stopped_after)), and fixed as the count ends.
    started: Instant,
    /// How long after `started` it was stopped (cancelled, superseded by a newer recompute,
    /// or its engine dropped), if it was: its clock's end, though its thread may still be
    /// draining the requests it has running ([`StepCounter::stopped`]). `count.elapsed` is
    /// this from then on, while the count runs; a stop after its end is recorded but never
    /// read, the end having fixed its time.
    stopped_after: Option<Duration>,
    /// Where each feature is listed in `count.features`, by its place in the document: none
    /// for a suppressed feature.
    slots: Vec<Option<usize>>,
    /// How many plans it has made: one a round.
    rounds: usize,
    /// What each step is called, by key: its first feature and that feature's type.
    labels: BTreeMap<Key, String>,
    /// The steps settled, by key, in any round: `done` counts them. A step a round settled
    /// without a result (never to run) is planned unsettled by the next, and settled there
    /// again; counted twice, `done` would reach `steps` with a step still running.
    settled: BTreeSet<Key>,
    /// The steps running, in the order they started.
    running: Vec<Key>,
    /// How many times the count has changed as the recompute ran: a plan made, a step or a
    /// solve started or settled, a check refused. Not the end, which its watcher tells once
    /// it's recorded. What [`StepCounter::changed_since`] waits on, so each change wakes the
    /// client once, whether or not it moved `done` or `steps`.
    changes: u64,
    /// The features whose result's check ([`Check`]: a boolean's solids, a sweep's measures)
    /// isn't decided yet, by place in the document: built, one may yet fail it.
    unchecked: BTreeSet<usize>,
    /// Each feature's own failure, by place, held while a feature it uses, all the way up,
    /// may yet fail its check: the model says it's blocked then, whatever its own problem,
    /// so it reads queued (or built, if it did) until the failure is said or it's blocked.
    held: BTreeMap<usize, StepState>,
    /// Whether each feature, by place, is firm: built, its check passed (or it has none),
    /// and all it uses firm. A failure is said once all a feature uses is firm.
    firm: Vec<bool>,
}

impl Default for Counted {
    /// Nothing counted yet, its clock started now.
    fn default() -> Self {
        Counted {
            count: StepCount::default(),
            started: Instant::now(),
            stopped_after: None,
            slots: Vec::new(),
            rounds: 0,
            labels: BTreeMap::new(),
            settled: BTreeSet::new(),
            running: Vec::new(),
            changes: 0,
            unchecked: BTreeSet::new(),
            held: BTreeMap::new(),
            firm: Vec::new(),
        }
    }
}

impl Counted {
    /// The count as it's read: its `elapsed` the time so far while it runs, fixed once it
    /// has ended ([`StepCounter::ended`]) or stopped ([`StepCounter::stopped`]).
    fn read(&self) -> StepCount {
        let mut count = self.count.clone();
        if !count.ended {
            count.elapsed = self.clock();
        }
        count
    }

    /// How long the recompute has run: to its stop, if it was stopped, else so far.
    fn clock(&self) -> Duration {
        self.stopped_after.unwrap_or_else(|| self.started.elapsed())
    }
}

/// Each feature's state as a round's plan finds it ([`Plan::states`]), by place in the
/// document, with the count's view of what may yet change it.
#[derive(Debug, Default)]
struct Found {
    states: Vec<StepState>,
    /// The features whose check isn't decided yet ([`Counted::unchecked`]).
    unchecked: BTreeSet<usize>,
    /// The failures held for what they use ([`Counted::held`]), each feature queued.
    held: BTreeMap<usize, StepState>,
    /// Which features are firm ([`Counted::firm`]).
    firm: Vec<bool>,
}

impl StepCounter {
    /// The count now.
    pub fn now(&self) -> StepCount {
        lock(&self.0.0).read()
    }

    /// The count once it has changed since the change numbered `seen` (0: the recompute's
    /// start, before anything is solved or planned), or it has ended, and the number of the
    /// change it's at: waited for, each change being told ([`Condvar`]). Of a count that has
    /// ended, at once. A change is any feature's state moving, or a plan's: a step's start
    /// or a sketch's settle wakes a waiter as a step's settle does, with `done` and `steps`
    /// as they were.
    pub fn changed_since(&self, seen: u64) -> (StepCount, u64) {
        let (counted, told) = &*self.0;
        let mut counted = lock(counted);
        while !counted.count.ended && counted.changes == seen {
            counted = told.wait(counted).unwrap_or_else(PoisonError::into_inner);
        }
        (counted.read(), counted.changes)
    }

    /// The number of the change the count is at now (0: none since the recompute's start), as
    /// [`changed_since`](Self::changed_since) numbers them, without waiting.
    pub fn changes(&self) -> u64 {
        lock(&self.0.0).changes
    }

    /// The count changed as `change` changes it: counted, and told to whoever waits.
    fn change(&self, change: impl FnOnce(&mut Counted)) {
        {
            let mut counted = lock(&self.0.0);
            change(&mut counted);
            counted.changes += 1;
        }
        self.0.1.notify_all();
    }

    /// The recompute of `document` started: each of its unsuppressed features listed, in
    /// timeline order, each `queued`, before anything is solved or planned.
    fn listing(&self, document: &Checked) {
        let features = &document.document().features;
        let mut slots = Vec::with_capacity(features.len());
        let mut ids = Vec::with_capacity(features.len());
        for feature in features {
            if feature.suppressed {
                slots.push(None);
            } else {
                slots.push(Some(ids.len()));
                ids.push(feature.id.clone());
            }
        }
        let mut counted = lock(&self.0.0);
        counted.count.features = FeatureStates {
            states: vec![StepState::Queued; ids.len()],
            ids: ids.into(),
        };
        counted.slots = slots;
    }

    /// A round's plan made: `steps` steps, `settled` those of them settled already, each
    /// called as `labels` says, and each feature's state as the plan finds it, by its place
    /// in the document (`found`: a feature not among its states is left as it was), with the
    /// checks, held failures, and firmness the count goes on from. Neither count goes back: a
    /// later round's plan holds the steps of the rounds before it (some settled there
    /// without a result kept, never to run, which it counts unsettled), and a step is counted
    /// once, by its key, whichever rounds settle it. (A plan holds a failure only on a check
    /// of a result kept but not yet measured, which this round's plan is the first to plan:
    /// each round ends with every check of its own decided, so no plan takes a feature back
    /// from built.)
    fn planned(
        &self,
        steps: usize,
        settled: impl IntoIterator<Item = Key>,
        labels: BTreeMap<Key, String>,
        found: &Found,
    ) {
        self.change(|counted| {
            counted.settled.extend(settled);
            for (place, state) in found.states.iter().enumerate() {
                counted.force(place, *state);
            }
            counted.unchecked.clone_from(&found.unchecked);
            counted.held.clone_from(&found.held);
            counted.firm.clone_from(&found.firm);
            let Counted {
                count,
                settled,
                labels: named,
                rounds,
                ..
            } = counted;
            count.steps = count.steps.max(steps);
            count.done = settled.len().min(count.steps);
            *named = labels;
            *rounds += 1;
        });
    }

    /// Sketches' faces placed ahead of their round's end (`Engine::look_ahead`): the plan the
    /// round's jobs run by has `steps` steps now, each called as `labels` says, and the
    /// features at `planned` (by place: the sketches placed, and what's made from them, which
    /// waited on them) are as `found` finds them, each with its check, held failure, and
    /// firmness. Not a round: the rest of the features are left as the round has them, its
    /// plan for them the same. Neither count goes back.
    fn placed_ahead(
        &self,
        steps: usize,
        labels: BTreeMap<Key, String>,
        found: &Found,
        planned: &[usize],
    ) {
        self.change(|counted| {
            for &f in planned {
                if let Some(&state) = found.states.get(f) {
                    counted.force(f, state);
                }
                if found.unchecked.contains(&f) {
                    counted.unchecked.insert(f);
                } else {
                    counted.unchecked.remove(&f);
                }
                match found.held.get(&f) {
                    Some(&state) => counted.held.insert(f, state),
                    None => counted.held.remove(&f),
                };
                if let (Some(firm), Some(&now)) = (counted.firm.get_mut(f), found.firm.get(f)) {
                    *firm = now;
                }
            }
            counted.count.steps = counted.count.steps.max(steps);
            counted.count.done = counted.settled.len().min(counted.count.steps);
            counted.labels = labels;
        });
    }

    /// How many rounds the recompute has planned so far (docs/ports/attacher.md, *In
    /// rounds*): a test's measure of how far it went.
    #[cfg(any(test, feature = "fake"))]
    pub fn rounds(&self) -> usize {
        lock(&self.0.0).rounds
    }

    /// The step `key` of `plan` started: the features that own it running.
    fn started(&self, key: Key, plan: &Plan) {
        self.change(|counted| {
            counted.running.push(key);
            counted.count.running = counted.labels.get(&key).cloned();
            for &f in plan.owners.get(&key).into_iter().flatten() {
                counted.set(f, StepState::Running);
            }
        });
    }

    /// The step `key` of `plan` settled as `outcome` says: run (it was
    /// [`started`](Self::started)) or never to be. Its features' states follow: built once
    /// their last step is made, queued again between steps, failed or faulted by its failure
    /// (and what uses them, blocked), and blocked if it never runs. Superseded, they're left
    /// for the recompute's end ([`ended`](Self::ended)), which leaves what ran queued.
    fn settled(&self, key: Key, outcome: Settled, plan: &Plan) {
        self.change(|counted| counted.settle(key, outcome, plan));
    }

    /// The checks of the features of `plan` at `passed` passed, and those at `failed` failed,
    /// each as its state says (a measure that faulted, faulted): each failure said, and what
    /// uses it blocked, once all it uses is firm ([`Counted::fail`]); each that passed firm
    /// if it's built, and what its firmness decides, decided ([`Counted::firm_up`]).
    fn judged(&self, passed: &[usize], failed: &[(usize, StepState)], plan: &Plan) {
        if passed.is_empty() && failed.is_empty() {
            return;
        }
        self.change(|counted| {
            for &(f, state) in failed {
                counted.unchecked.remove(&f);
                counted.fail(f, state, plan);
            }
            for &f in passed {
                counted.unchecked.remove(&f);
                counted.firm_up(f, plan);
            }
        });
    }

    /// The sketch at `place` in the document started its solve.
    fn sketch_started(&self, place: Option<usize>) {
        if let Some(place) = place {
            self.change(|counted| {
                counted.set(place, StepState::Running);
            });
        }
    }

    /// The sketch at `place` in the document settled as `state`: built if it solved, failed
    /// or faulted if not.
    fn sketch_settled(&self, place: Option<usize>, state: StepState) {
        if let Some(place) = place {
            self.change(|counted| {
                counted.set(place, state);
            });
        }
    }

    /// The solves of the sketches at `places` panicked, a bug: the one solving, faulted,
    /// and what uses it (as `plan` has it, if one is made) blocked.
    fn sketches_panicked(&self, places: impl IntoIterator<Item = usize>, plan: Option<&Plan>) {
        self.change(|counted| {
            for place in places {
                if counted.state(place) == Some(StepState::Running)
                    && counted.set(place, StepState::Faulted)
                    && let Some(plan) = plan
                {
                    counted.block_users(place, plan);
                }
            }
        });
    }

    /// The rebuild's model made: each feature's state as its outcome is, whatever the
    /// rebuild's steps said, so the states a finished rebuild leaves are its model's.
    fn concluded(&self, model: &Model) {
        let mut counted = lock(&self.0.0);
        for (place, (_, outcome)) in model.features.iter().enumerate() {
            if let Some(state) = StepState::of_outcome(outcome) {
                counted.force(place, state);
            }
        }
    }

    /// The recompute ended: every step settled, if it finished, and the time it ran fixed.
    /// Of one that has ended, it changes nothing.
    fn ended(&self, finished: bool) {
        {
            let mut counted = lock(&self.0.0);
            if counted.count.ended {
                return;
            }
            counted.running.clear();
            // Stopped, superseded, or failed: what was running is unsettled, to resume.
            if !finished {
                counted.count.features.none_running();
            }
            let elapsed = counted.clock();
            let count = &mut counted.count;
            if finished {
                count.done = count.steps;
            }
            count.running = None;
            count.elapsed = elapsed;
            count.ended = true;
        }
        // Told, not counted: the watcher tells the end once it's recorded.
        self.0.1.notify_all();
    }

    /// The recompute was stopped (cancelled, superseded by a newer one, or its engine
    /// dropped): its clock ends now, though its thread may yet drain the requests it has
    /// running, so a stopped recompute's time never runs on beside `status`'s `stopped`, or
    /// its `done` when the revision keeps the model it had. Of one stopped already, it
    /// changes nothing (its first stop stands); of one that has ended, nothing either, its
    /// end having fixed its time ([`read`](Counted::read) and [`ended`](Self::ended) read
    /// the stop only while it runs).
    fn stopped(&self) {
        let mut counted = lock(&self.0.0);
        if counted.stopped_after.is_none() {
            counted.stopped_after = Some(counted.started.elapsed());
        }
    }
}

impl Counted {
    /// The step `key` of `plan` settled as `outcome` says ([`StepCounter::settled`]).
    fn settle(&mut self, key: Key, outcome: Settled, plan: &Plan) {
        // A superseded step isn't settled (built, failed, kept, or never to run): the next
        // rebuild resumes it. So a step a stopped recompute drains to its supersede isn't
        // counted (one that made its result, or was found never to run, as the stop came,
        // still is).
        if outcome != Settled::Superseded && self.settled.insert(key) {
            self.count.done = self.settled.len().min(self.count.steps);
        }
        if outcome != Settled::Unrun {
            self.running.retain(|other| *other != key);
            self.count.running = self
                .running
                .last()
                .and_then(|last| self.labels.get(last))
                .cloned();
        }
        for &f in plan.owners.get(&key).into_iter().flatten() {
            match outcome {
                Settled::Made => {
                    let last = plan.features.get(f).and_then(|p| p.steps.last());
                    if last != Some(&key) {
                        self.set(f, StepState::Queued);
                    } else if self.set(f, StepState::Built) {
                        self.firm_up(f, plan);
                    }
                }
                // The recompute is superseded, and ends: its end leaves what ran queued.
                Settled::Superseded => {}
                Settled::Failed(state) => self.fail(f, state, plan),
                Settled::Panicked => {
                    if self.set(f, StepState::Faulted) {
                        self.block_users(f, plan);
                    }
                }
                Settled::Unrun => {
                    if self.set(f, StepState::Blocked) {
                        self.block_users(f, plan);
                    }
                }
            }
        }
    }

    /// The feature at `place` failed on its own, as `state` says (failed or faulted): said,
    /// and what uses it blocked, if all it uses is firm. If not, held, the feature queued
    /// (or left built): the model says it's blocked if what it uses fails its check, so a
    /// failure said now could be taken back. [`firm_up`](Self::firm_up) says it later.
    fn fail(&mut self, place: usize, state: StepState, plan: &Plan) {
        if self.inputs_firm(place, plan) {
            self.held.remove(&place);
            if self.set(place, state) {
                self.block_users(place, plan);
            }
        } else {
            self.held.insert(place, state);
            if self.state(place) == Some(StepState::Running) {
                self.set(place, StepState::Queued);
            }
        }
    }

    /// Whether all the feature at `place` waits on ([`Planned::waits_on`]: its base, tool,
    /// sketch, and planes) is firm.
    fn inputs_firm(&self, place: usize, plan: &Plan) -> bool {
        plan.features
            .get(place)
            .is_some_and(|planned| planned.waits_on().all(|&u| self.firm.get(u) == Some(&true)))
    }

    /// The feature at `place` built, or its check passed: if it's firm now, so may be what's
    /// made from it, all the way down; and each user of a firm feature whose own failure
    /// waits on what it uses (held, or the plan's refusal of its sketch's profile or axis)
    /// says it once all it uses is firm, as the model has it (blocked if an input didn't
    /// build or failed its check; failed if all did and passed).
    fn firm_up(&mut self, place: usize, plan: &Plan) {
        let mut stack = vec![place];
        while let Some(f) = stack.pop() {
            if self.firm.get(f) != Some(&false) || !self.inputs_firm(f, plan) {
                continue;
            }
            let held = self.held.remove(&f).or_else(|| {
                let refused = plan.features.get(f)?.refused.as_ref()?;
                Some(StepState::failed(refused))
            });
            if let Some(state) = held {
                if self.set(f, state) {
                    self.block_users(f, plan);
                }
            } else if self.state(f) == Some(StepState::Built) && !self.unchecked.contains(&f) {
                if let Some(firm) = self.firm.get_mut(f) {
                    *firm = true;
                }
                stack.extend(plan.dependants.get(f).into_iter().flatten().copied());
            }
        }
    }

    /// The state of the feature at `place` in the document, if it's listed.
    fn state(&self, place: usize) -> Option<StepState> {
        let slot = self.slots.get(place).copied().flatten()?;
        self.count.features.states.get(slot).copied()
    }

    /// The feature at `place` in the document moved to `to`, if its state may become that
    /// ([`StepState::may_become`]): whether it moved. A suppressed feature, or one past the
    /// list (a counter that listed no document), isn't listed: nothing moves.
    fn set(&mut self, place: usize, to: StepState) -> bool {
        let Some(state) = self.slot(place) else {
            return false;
        };
        let moved = state.may_become(to);
        if moved {
            *state = to;
        }
        moved
    }

    /// The feature at `place` set to `to`, whatever it was: as a plan or a model finds it.
    fn force(&mut self, place: usize, to: StepState) {
        if let Some(state) = self.slot(place) {
            *state = to;
        }
    }

    fn slot(&mut self, place: usize) -> Option<&mut StepState> {
        let slot = self.slots.get(place).copied().flatten()?;
        self.count.features.states.get_mut(slot)
    }

    /// Every feature of `plan` made from the feature at `place`, all the way down, blocked:
    /// but one failed or faulted, or blocked already (what's made from it was then).
    fn block_users(&mut self, place: usize, plan: &Plan) {
        let mut stack: Vec<usize> = plan.dependants.get(place).cloned().unwrap_or_default();
        while let Some(user) = stack.pop() {
            if self.set(user, StepState::Blocked) {
                stack.extend(plan.dependants.get(user).into_iter().flatten().copied());
            }
        }
    }
}

/// Where the sketch `id` is in `document`, if its solve's start and settle are reported
/// ([`StepCounter::sketch_started`]): not for a sketch on a face. Its solve comes before its
/// face is placed, and the model words it by its placement first (a face broken, or one whose
/// solid didn't build, is its outcome however it solved, as FreeCAD attaches a sketch before
/// solving it): so it's queued until its face is placed (by the round that places it, or
/// ahead of that round's end) and its solve is had, and it's said what it came to, never
/// going back from what its solve said.
fn reported(document: &Checked, id: &FeatureId) -> Option<usize> {
    let place = document.place(id)?;
    match &document.document().features.get(place)?.operation {
        Operation::Sketch(sketch) if sketch.plane.origin().is_none() => None,
        _ => Some(place),
    }
}

/// Features a check refused, each failed ([`StepCounter::judged`]).
fn failed(refused: Vec<usize>) -> Vec<(usize, StepState)> {
    refused
        .into_iter()
        .map(|f| (f, StepState::Failed))
        .collect()
}

/// A recompute's count ended however its thread ends, a panic too, so no one waiting for
/// its next change ([`StepCounter::changed_since`]) waits forever.
struct EndsCount(StepCounter);

impl Drop for EndsCount {
    fn drop(&mut self) {
        self.0.ended(false);
    }
}

impl Run {
    /// How far the recompute has got: shared with it, so it may be kept and read after the
    /// run is waited on, or by another thread.
    pub fn progress(&self) -> StepCounter {
        self.progress.clone()
    }

    /// Waits for the outcome.
    pub fn wait(self) -> Result<RunOutcome, Error> {
        self.outcome.recv().unwrap_or_else(|_| Err(stopped()))
    }

    /// Waits up to `timeout` for the outcome, or gives the run back to wait on again.
    pub fn wait_timeout(self, timeout: Duration) -> Result<Result<RunOutcome, Error>, Self> {
        match self.outcome.recv_timeout(timeout) {
            Ok(outcome) => Ok(outcome),
            Err(RecvTimeoutError::Timeout) => Err(self),
            Err(RecvTimeoutError::Disconnected) => Ok(Err(stopped())),
        }
    }

    /// The outcome, if it has come, or the run back to wait on.
    pub fn try_take(self) -> Result<Result<RunOutcome, Error>, Self> {
        match self.outcome.try_recv() {
            Ok(outcome) => Ok(outcome),
            Err(TryRecvError::Empty) => Err(self),
            Err(TryRecvError::Disconnected) => Ok(Err(stopped())),
        }
    }
}

fn stopped() -> Error {
    Error::bug("the recompute stopped before it finished")
}

/// What a recompute reads of what was kept before it: everything it may ([`Recompute::start`]),
/// or nothing ([`Recompute::start_fresh`]), every step built anew.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reads {
    /// The engine's results, solves, profiles, and named maps, and the cache's entries.
    Kept,
    /// None of them: each is made again, and kept as any recompute's are.
    Nothing,
}

/// Rebuilds documents on a kernel, keeping each step's result by key between recomputes.
/// Dropping it supersedes the recompute running, if any.
pub struct Recompute<K: Kernel + 'static> {
    engine: Arc<Engine<K>>,
}

struct Engine<K> {
    kernel: K,
    /// Where results are kept on disk, if anywhere: given as the engine is made, or once
    /// after ([`Recompute::keep_in`]: an untitled session's, at its first save).
    cache: OnceLock<Cache>,
    state: Mutex<EngineState>,
    /// Signalled when a recompute's sketch thread gives back its turn at the solvers, or a
    /// recompute starts or is cancelled: a recompute waiting for its turn wakes to take it,
    /// or to find it's superseded and wait no longer.
    sketch_turn: Condvar,
    /// Where its sketch solver comes from: its own (the sketch worker, unless
    /// [`Recompute::with_sketches`] gave another), or those [`Recompute::with_solvers`] gave,
    /// which other engines may share. Taken only by the
    /// recompute whose turn it is.
    solvers: Mutex<SketchSolvers>,
    /// A test's hold on the background's naming of each model the engine publishes.
    #[cfg(test)]
    naming_hold: NamingHold,
    /// A test's view of, and hand in, the engine's looks ahead ([`Engine::look_ahead`]).
    #[cfg(test)]
    looks: LookHook,
}

/// Which looks ahead a test makes panic ([`LookHook`]): a test's stand-in for a bug in
/// Silico there.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LookPanics {
    #[default]
    Never,
    /// The engine's first look ahead: in its first rebuild, the one the round starts with,
    /// on its own thread.
    First,
    /// Every later one: in a rebuild of one round, those a round's thread starts as a
    /// feature a sketch waits on settles.
    Watched,
}

/// A test's view of an engine's looks ahead: which panic, and how much they've done.
#[cfg(test)]
#[derive(Default)]
struct LookHook {
    state: Mutex<Looked>,
    changed: Condvar,
}

/// What a [`LookHook`] holds.
#[cfg(test)]
#[derive(Default)]
struct Looked {
    panics: LookPanics,
    /// How many looks ahead have ended, panicked or not.
    ended: usize,
    /// How many passes they've made, each a model of the round so far looked at.
    passes: usize,
    /// How many threads each round has started to serve its jobs, in turn.
    spawned: Vec<usize>,
    /// The number of a round's thread whose start fails, once: a test's stand-in for the
    /// system refusing a thread ([`Recompute::refuse_thread`]).
    refused: Option<usize>,
    /// Whether the start of the next round's look ahead thread fails, once
    /// ([`Recompute::refuse_ahead_thread`]).
    refused_ahead: bool,
}

/// A test's hold on an engine's background naming ([`Recompute::hold_naming`]): while
/// it's held, the background waits before naming the model it published; and the models
/// whose naming has ended, so a test can wait for one, with no sleep.
#[cfg(test)]
#[derive(Default)]
struct NamingHold {
    state: Mutex<NamingHeld>,
    /// Told as the hold is released, and as a model's naming ends.
    changed: Condvar,
}

#[cfg(test)]
#[derive(Default)]
struct NamingHeld {
    held: bool,
    /// Each model whose background naming has ended, in the order they ended.
    ended: Vec<Arc<Model>>,
}

#[cfg(test)]
impl NamingHold {
    /// Waits while the hold is held.
    fn wait_released(&self) {
        let mut state = lock(&self.state);
        while state.held {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// `model`'s naming has ended.
    fn ended(&self, model: &Arc<Model>) {
        lock(&self.state).ended.push(Arc::clone(model));
        self.changed.notify_all();
    }
}

/// Starts a sketch solver.
type SolverStarter = Box<dyn FnMut() -> Result<Box<dyn SketchSolver>, Error> + Send>;

/// Sketch solvers, idle, and how to start another: an engine's own, or shared by engines
/// ([`Recompute::with_solvers`]: a [`Sessions`](crate::command::Sessions)' sessions share
/// one, as they share the kernel pool). Each is lent to one recompute's sketch thread at a
/// time, for all its sketches, and given back when they're solved; another is started only
/// when none is idle. So engines that solve one after another (`silico check` of many
/// files) start one solver between them, and engines that solve at once each have one,
/// none waiting for another's solve. A solver keeps nothing of a solve once it's given
/// back (each solve carries its whole sketch). Clones share the same solvers.
#[derive(Clone)]
pub struct SketchSolvers(Arc<SharedSolvers>);

struct SharedSolvers {
    /// The solvers given back, the last given back taken first, and how many a warm start
    /// is still starting. Taken alone, or after an engine's state or `start`, never before
    /// either.
    idle: Mutex<Idle>,
    /// Told as each solver a warm start started is idle, or failed to start.
    warmed: Condvar,
    /// Starts another when none is idle. Taken alone, or before `idle`; held across the
    /// start, so engines that find none idle start one at a time.
    start: Mutex<SolverStarter>,
}

impl SketchSolvers {
    /// Solvers started as the sketch worker ([`SketchWorker::start`]), the first when a
    /// sketch is first solved.
    pub fn workers() -> Self {
        Self::starting(|| {
            SketchWorker::start().map(|worker| Box::new(worker) as Box<dyn SketchSolver>)
        })
    }

    /// Solvers started with `start` (a stand-in, or one that fails to start, in tests). A
    /// start that fails fails the sketches of the recompute that asked, and isn't kept:
    /// the next recompute to ask starts one again.
    pub fn starting(
        start: impl FnMut() -> Result<Box<dyn SketchSolver>, Error> + Send + 'static,
    ) -> Self {
        Self::of(Vec::new(), Box::new(start))
    }

    /// Whether `other` is these solvers, or a clone of them: the same solvers, idle and
    /// started alike.
    fn same(&self, other: &SketchSolvers) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// `solver`, idle, and others started as the sketch worker.
    fn holding(solver: Box<dyn SketchSolver>) -> Self {
        let workers =
            || SketchWorker::start().map(|worker| Box::new(worker) as Box<dyn SketchSolver>);
        Self::of(vec![solver], Box::new(workers))
    }

    fn of(idle: Vec<Box<dyn SketchSolver>>, start: SolverStarter) -> Self {
        SketchSolvers(Arc::new(SharedSolvers {
            idle: Mutex::new(Idle {
                solvers: idle,
                warming: 0,
            }),
            warmed: Condvar::new(),
            start: Mutex::new(start),
        }))
    }

    /// Starts solvers, here, until `n` are idle or starting (at most as many as the machine
    /// has cores, as a kernel pool's workers are), and waits until each has started or
    /// failed: an app's warm start (M5.0's decision 10), run off its UI thread, so its first
    /// rebuild needn't wait for a sketch worker to start. A solve that comes while they
    /// start waits for one, rather than starting another. A start that fails ends the warm
    /// start, none more tried, and the next solve starts one, as without a warm start.
    /// Called again with as many idle, it starts none more. How many it started.
    pub fn warm(&self, n: usize) -> usize {
        let _span = tracing::info_span!("sketch_solvers_warm", n).entered();
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let n = n.min(cores.min(crate::pool::MAX_WORKERS));
        let wanted = {
            let mut idle = lock(&self.0.idle);
            let wanted = n.saturating_sub(idle.solvers.len().saturating_add(idle.warming));
            idle.warming += wanted;
            wanted
        };
        let mut warming = Warming {
            shared: &self.0,
            left: wanted,
        };
        let mut started = 0;
        while warming.left > 0 {
            let result = (*lock(&self.0.start))();
            let mut idle = lock(&self.0.idle);
            idle.warming -= 1;
            warming.left -= 1;
            match result {
                Ok(solver) => {
                    idle.solvers.push(solver);
                    started += 1;
                }
                Err(e) => {
                    tracing::warn!("a sketch solver started ahead of its solves failed: {e}");
                    // The rest would fail alike: they're counted off, and a solve waiting
                    // starts its own.
                    idle.warming -= warming.left;
                    warming.left = 0;
                }
            }
            drop(idle);
            self.0.warmed.notify_all();
        }
        tracing::debug!(started, "warmed the sketch solvers");
        started
    }

    /// An idle solver, or, with none idle, one a warm start is starting, or one started
    /// now. The idle list is looked at again once the start is this one's: a solver given
    /// back while another engine's start ran is taken, not one more started.
    pub(crate) fn take(&self) -> Result<Box<dyn SketchSolver>, Error> {
        {
            let mut idle = lock(&self.0.idle);
            loop {
                if let Some(solver) = idle.solvers.pop() {
                    return Ok(solver);
                }
                if idle.warming == 0 {
                    break;
                }
                idle = self
                    .0
                    .warmed
                    .wait(idle)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        }
        let mut start = lock(&self.0.start);
        if let Some(solver) = lock(&self.0.idle).solvers.pop() {
            return Ok(solver);
        }
        let started = (*start)();
        if started.is_ok() {
            tracing::debug!("started a sketch solver");
        }
        started
    }

    /// `solver`, idle again.
    pub(crate) fn give_back(&self, solver: Box<dyn SketchSolver>) {
        lock(&self.0.idle).solvers.push(solver);
        self.0.warmed.notify_all();
    }
}

/// The solvers given back, and how many a warm start is still starting.
struct Idle {
    solvers: Vec<Box<dyn SketchSolver>>,
    warming: usize,
}

/// A warm start's count of solvers left to start: those it didn't start (its starter
/// panicked) are counted off as it unwinds, so a solve waiting for them goes on.
struct Warming<'a> {
    shared: &'a SharedSolvers,
    left: usize,
}

impl Drop for Warming<'_> {
    fn drop(&mut self) {
        if self.left > 0 {
            lock(&self.shared.idle).warming -= self.left;
            self.shared.warmed.notify_all();
        }
    }
}

/// A solver, lent to a recompute's sketch thread: given back to its solvers when it's
/// dropped, even by a panic under a solve, and the engine's turn at them with it, so the
/// next recompute doesn't wait for it forever.
struct LentSolver<'a> {
    state: &'a Mutex<EngineState>,
    turn: &'a Condvar,
    solvers: SketchSolvers,
    solver: Option<Box<dyn SketchSolver>>,
}

impl Drop for LentSolver<'_> {
    fn drop(&mut self) {
        let mut state = lock(self.state);
        // A solve that panicked left its stop handle: nothing of it runs now. Cleared before
        // the solver is given back, so no stop of this engine's reaches another's solve.
        state.solving = None;
        // Given back before the turn, so the engine's next recompute finds it idle, and
        // starts none.
        if let Some(solver) = self.solver.take() {
            self.solvers.give_back(solver);
        }
        state.sketching = false;
        drop(state);
        self.turn.notify_all();
    }
}

struct EngineState {
    /// The newest recompute's generation, or a cancel's after it.
    generation: Generation,
    /// The newest recompute's generation, whether or not it was cancelled since.
    newest_started: Generation,
    /// The newest recompute's count, whose clock a cancel, a newer recompute, or the
    /// engine's drop stops ([`StepCounter::stopped`]); kept after its run ends (a stop then
    /// changes nothing); none before the first.
    newest_progress: Option<StepCounter>,
    /// Whether the newest recompute was cancelled when no newer generation was left to
    /// supersede it with: it publishes nothing.
    cancelled: bool,
    /// Whether the engine has been dropped: the published model's background naming stops.
    dropped: bool,
    /// Every step result kept, by key: those the last [`PUBLISHED_KEPT`] published models'
    /// plans use, so going back to one (an undo) runs nothing, and those the newest
    /// recompute's uses, so a superseded one's work isn't lost to the next; nothing more, so
    /// a run of superseded recomputes holds no more than one's.
    results: BTreeMap<Key, StepResult>,
    /// Each sketch solved, by its key, kept as step results are.
    solutions: BTreeMap<Key, SketchResult>,
    /// Solves made outside any recompute and offered to the next ([`Recompute::offer_solve`]:
    /// a sketch edit's judging solve of the text it wrote), by key, the newest first, at most
    /// [`OFFERED_KEPT`]: no plan holds their keys yet, so a trim would drop them from
    /// `solutions`. A recompute that takes one keeps it as a solve of its own.
    offered: VecDeque<(Key, SketchResult)>,
    /// The profile of each sketch a feature sweeps, by its solve's key, kept as solves are.
    profiles: BTreeMap<Key, ProfileResult>,
    /// Whether a recompute's sketch thread has the engine's turn at its solvers: one
    /// recompute's at a time.
    sketching: bool,
    /// The sketch being solved, and how to stop it once a newer recompute starts.
    solving: Option<Solving>,
    /// How many solves have been started: each solve's number.
    solves: u64,
    published_plans: VecDeque<Arc<BTreeSet<Key>>>,
    newest_plan: Option<Arc<BTreeSet<Key>>>,
    published: Option<Arc<Model>>,
    /// Maps named so far, kept for the naming keys the last [`PUBLISHED_KEPT`] published
    /// models have (`published_keys`).
    known: NamedMaps,
    published_keys: VecDeque<BTreeSet<NamingKey>>,
}

/// How many published models' results are kept.
const PUBLISHED_KEPT: usize = 2;

/// How many offered solves are kept ([`EngineState::offered`]): a transaction's edits, each
/// of one sketch, are rebuilt only once a read asks, so one rebuild may take several.
const OFFERED_KEPT: usize = 8;

impl EngineState {
    /// The solve kept for `key`: a recompute's, or else one offered
    /// ([`Recompute::offer_solve`]), and whether it was offered.
    fn kept_solution(&self, key: &Key) -> Option<(&SketchResult, bool)> {
        if let Some(kept) = self.solutions.get(key) {
            return Some((kept, false));
        }
        self.offered
            .iter()
            .find_map(|(offered, result)| (offered == key).then_some((result, true)))
    }

    /// [`kept_solution`](Self::kept_solution), an offered one kept from now on as a
    /// recompute's own solve, as long as a plan uses its key: for a recompute whose plan
    /// holds the key already, so no trim before it's planned drops it.
    fn solution(&mut self, key: &Key) -> Option<SketchResult> {
        let (result, offered) = self.kept_solution(key)?;
        let result = result.clone();
        if offered {
            self.solutions.insert(*key, result.clone());
        }
        Some(result)
    }

    /// Lets go of every result no plan worth keeping uses.
    fn trim(&mut self) {
        let EngineState {
            results,
            solutions,
            profiles,
            published_plans,
            newest_plan,
            ..
        } = self;
        let used = |key: &Key| {
            published_plans
                .iter()
                .chain(newest_plan.iter())
                .any(|plan| plan.contains(key))
        };
        results.retain(|key, _| used(key));
        solutions.retain(|key, _| used(key));
        profiles.retain(|key, _| used(key));
    }

    /// Stops the sketch solve running, if a recompute older than `generation` is running
    /// it, once it has run [`SKETCH_STOP_AFTER`]: now, if it has; otherwise this says how
    /// much longer it may run, and which solve, for [`Engine::stop_later`].
    fn stop_older_solve(&mut self, generation: Generation) -> Option<(Duration, u64)> {
        let solving = self.solving.as_ref()?;
        if solving.generation.0 >= generation.0 {
            return None;
        }
        let ran = solving.started.elapsed();
        if ran < SKETCH_STOP_AFTER {
            return Some((SKETCH_STOP_AFTER - ran, solving.number));
        }
        self.stop_solve();
        None
    }

    /// Stops the sketch solve running, if any, now.
    fn stop_solve(&mut self) {
        if let Some(solving) = self.solving.take() {
            solving.stopper.stop();
        }
    }
}

/// Starts up to `threads` of a recompute's threads, `spawn` starting the `n`th: as many as
/// start, up to the first that doesn't, since a recompute runs with the threads there are;
/// with none, why.
fn start_threads(
    threads: usize,
    mut spawn: impl FnMut(usize) -> std::io::Result<()>,
) -> Result<usize, Error> {
    let mut started = 0;
    for n in 0..threads {
        match spawn(n) {
            Ok(()) => started += 1,
            Err(e) if started == 0 => return Err(crate::worker::thread_error("recompute", &e)),
            Err(_) => break,
        }
    }
    Ok(started)
}

/// A sketch solve running: its recompute's generation, its number among the engine's
/// solves, when it started, and how to stop it.
struct Solving {
    generation: Generation,
    number: u64,
    started: std::time::Instant,
    stopper: SolveStopper,
}

/// How long a superseded sketch solve may run before it's stopped, as ARCHITECTURE.md's
/// rule for superseded work has it (stopped once it has run longer than replacing its
/// worker takes, unless it finishes first): starting a sketch worker again and solving
/// took 6 to 8 ms (the council's skeptic, unloaded). A kernel worker takes about 30 ms to
/// replace, and the pool's grace is `pool::STOP_AFTER`, 50 ms.
pub const SKETCH_STOP_AFTER: Duration = Duration::from_millis(10);

type StepResult = Result<Arc<Built>, Error>;
/// A recompute's sketches' results, by key.
type SketchResults = BTreeMap<Key, SketchResult>;

/// A sketch's solve, as a recompute keeps it: its result (its solution, or why it has
/// none, naming the sketch, as `check` reports it), and the diagnosis read from the same
/// answer, paired with its outcome ([`Diagnosed`]), which the sketch read's states are read
/// from ([`Model::diagnosed`]), or why there's none (the solver failed before it diagnosed
/// the sketch, or its reply couldn't be read).
#[derive(Debug, Clone)]
struct SketchResult {
    result: Result<Arc<SketchSolution>, Error>,
    diagnosed: Result<Arc<Diagnosed>, Error>,
}

impl SketchResult {
    /// `answer`, a solve of the sketch `feature`, as a recompute keeps it, its errors naming
    /// the sketch.
    fn of(answer: &Answer, feature: &FeatureId) -> Self {
        let named = |e: &Error| e.clone().with_feature(feature.as_str());
        match answer.diagnosed() {
            Ok(diagnosed) => SketchResult {
                result: diagnosed
                    .outcome()
                    .map(|solution| Arc::new(solution.clone()))
                    .map_err(named),
                diagnosed: Ok(Arc::new(diagnosed.clone())),
            },
            Err(error) => SketchResult::failed(named(error)),
        }
    }

    /// Whether it follows from the sketch alone, so it's kept, as a step's result is: a
    /// solve with its diagnosis, and a failure only if the sketch would fail again (a
    /// solver that failed diagnosing a sketch the translation refuses may not fail again).
    fn worth_keeping(&self) -> bool {
        self.diagnosed.is_ok()
            && match &self.result {
                Ok(_) => true,
                Err(error) => matches!(
                    error.code(),
                    ErrorCode::InvalidInput
                        | ErrorCode::InvalidResult
                        | ErrorCode::OverConstrained
                        | ErrorCode::SolveFailed
                ),
            }
    }

    /// No solve: `error`, the solver's or a bug's, for both.
    fn failed(error: Error) -> Self {
        SketchResult {
            result: Err(error.clone()),
            diagnosed: Err(error),
        }
    }
}

/// A sketch's solve made outside any recompute, as a recompute would keep its own, under the
/// key it would look it up by: what [`Recompute::offer_solve`] offers.
pub(crate) struct SolveOffer {
    key: Key,
    result: SketchResult,
}

impl SolveOffer {
    /// `answer`, a solve of `document`'s sketch `sketch`, keyed as a recompute keys its own
    /// ([`sketch_key`]: the sketch's ID and its text as written), read as it reads its own
    /// ([`SketchResult::of`]); none for a document with no such sketch, and for a solve a
    /// recompute wouldn't keep ([`SketchResult::worth_keeping`]: a failure that might not
    /// happen again).
    pub(crate) fn of(document: &Checked, sketch: &FeatureId, answer: &Answer) -> Option<Self> {
        let Ok(Feature {
            operation: Operation::Sketch(drawn),
            ..
        }) = document.feature(sketch)
        else {
            return None;
        };
        let result = SketchResult::of(answer, sketch);
        result.worth_keeping().then(|| SolveOffer {
            key: sketch_key(sketch, drawn),
            result,
        })
    }
}

/// A sketch's result in a recompute: its solve's, or the solver's failure, not the
/// sketch's (a worker that couldn't start), which isn't kept, so the next recompute tries
/// again.
#[derive(Clone)]
enum SketchOutcome {
    Solved(SketchResult),
    SolverFailed(Error),
}

impl SketchOutcome {
    fn result(self) -> SketchResult {
        match self {
            SketchOutcome::Solved(result) => result,
            SketchOutcome::SolverFailed(error) => SketchResult::failed(error),
        }
    }
}

/// What a recompute's sketch thread came to, by key.
type SketchRun = BTreeMap<Key, SketchOutcome>;

/// The sketches a recompute's features sweep, solved before its plan: each one's solve and
/// profile (`swept`, those that solved), every solve's result by key, the solves made now
/// (`fresh`) and the profiles made now, which the recompute keeps once its plan's keys say
/// they're worth keeping (kept sooner, a trim drops them: the review found every swept
/// sketch solved twice a recompute).
#[derive(Default)]
struct SolvedFirst {
    swept: BTreeMap<FeatureId, Swept>,
    solutions: SketchResults,
    fresh: SketchRun,
    profiles: Vec<(Key, ProfileResult)>,
}

/// A failure of the sketch solver, not the sketch: as the kernel's own failures, a fault
/// a client reports as its own (`check` and `fmt` exit 2), not the document's. It keeps its
/// own code (a worker that can't be had is `worker_unavailable`, from finding or starting
/// it), and names the feature it was solving.
fn solver_failure(error: Error, feature: &FeatureId) -> SketchOutcome {
    SketchOutcome::SolverFailed(error.with_feature(feature.as_str()))
}

impl<K: Kernel + 'static> Recompute<K> {
    pub fn new(kernel: K) -> Self {
        Self::build(kernel, None)
    }

    /// Rebuilds on `kernel`, keeping each step's result in `cache` too, and taking it from
    /// there when it's kept: a document opened again rebuilds without the kernel.
    pub fn with_cache(kernel: K, cache: Cache) -> Self {
        Self::build(kernel, Some(cache))
    }

    /// Solves sketches with `sketches` rather than the sketch worker (a stand-in, in tests).
    /// It replaces what [`with_solvers`](Self::with_solvers) gave: whichever is called last
    /// holds.
    pub fn with_sketches(self, sketches: impl SketchSolver + 'static) -> Self {
        *lock(&self.engine.solvers) = SketchSolvers::holding(Box::new(sketches));
        self
    }

    /// Solves sketches with `solvers`, which other engines may share (a
    /// [`Sessions`](crate::command::Sessions)' sessions do): a solver lent from them for
    /// each recompute's sketches, and given back after; or, with
    /// [`SketchSolvers::starting`], its own, started another way (a stand-in that fails to
    /// start, in tests). It replaces what [`with_sketches`](Self::with_sketches) gave:
    /// whichever is called last holds.
    pub fn with_solvers(self, solvers: SketchSolvers) -> Self {
        *lock(&self.engine.solvers) = solvers;
        self
    }

    fn build(kernel: K, cache: Option<Cache>) -> Self {
        let generation = kernel.generation();
        Self {
            engine: Arc::new(Engine {
                kernel,
                cache: cache.map_or_else(OnceLock::new, OnceLock::from),
                sketch_turn: Condvar::new(),
                solvers: Mutex::new(SketchSolvers::workers()),
                #[cfg(test)]
                naming_hold: NamingHold::default(),
                #[cfg(test)]
                looks: LookHook::default(),
                state: Mutex::new(EngineState {
                    generation,
                    newest_started: generation,
                    newest_progress: None,
                    cancelled: false,
                    dropped: false,
                    results: BTreeMap::new(),
                    solutions: BTreeMap::new(),
                    offered: VecDeque::new(),
                    profiles: BTreeMap::new(),
                    sketching: false,
                    solving: None,
                    solves: 0,
                    published_plans: VecDeque::new(),
                    newest_plan: None,
                    published: None,
                    known: Arc::default(),
                    published_keys: VecDeque::new(),
                }),
            }),
        }
    }

    pub fn kernel(&self) -> &K {
        &self.engine.kernel
    }

    /// From now on, each step's result is kept in `cache` too, and taken from there when
    /// it's kept, as [`with_cache`](Self::with_cache) gives it: for an engine made with
    /// none (an untitled session's, until its first save gives it the cache beside its
    /// file). A recompute running takes it for the steps it hasn't read or written yet.
    /// Given once: an engine that has a cache keeps it, and one given after is let go.
    pub fn keep_in(&self, cache: Cache) {
        let _ = self.engine.cache.set(cache);
    }

    /// The cache the engine keeps its steps in, if it has one.
    pub fn cache(&self) -> Option<&Cache> {
        self.engine.cache.get()
    }

    /// Offers the engine `offer`, a solve made outside any recompute on one of `solvers` (a
    /// sketch edit's judging solve of the text it wrote, M5.10): the next recompute that
    /// solves that text takes it rather than solving the same text again, since a solve on
    /// the same solvers is deterministic. Taken only where the engine solves on `solvers`
    /// too: one solving elsewhere lets it go. At most [`OFFERED_KEPT`] are kept, the oldest
    /// let go first.
    pub(crate) fn offer_solve(&self, solvers: &SketchSolvers, offer: SolveOffer) {
        if !lock(&self.engine.solvers).same(solvers) {
            return;
        }
        let SolveOffer { key, result } = offer;
        let mut state = lock(&self.engine.state);
        state.offered.retain(|(offered, _)| *offered != key);
        state.offered.push_front((key, result));
        state.offered.truncate(OFFERED_KEPT);
    }

    /// The model the newest finished recompute published, if any has.
    pub fn published(&self) -> Option<Arc<Model>> {
        lock(&self.engine.state).published.clone()
    }

    /// Holds the background's naming of each model published from now on until
    /// [`release_naming`](Self::release_naming): a test's way to read a model, and the
    /// copies made of it, before the background has named any of its elements.
    #[cfg(test)]
    pub(crate) fn hold_naming(&self) {
        lock(&self.engine.naming_hold.state).held = true;
    }

    /// Makes the looks ahead `when` says panic, from now on.
    #[cfg(test)]
    pub(crate) fn panic_looking(&self, when: LookPanics) {
        lock(&self.engine.looks.state).panics = when;
    }

    /// Waits up to `timeout` until `n` looks ahead have ended, panicked or not: whether they
    /// had.
    #[cfg(test)]
    pub(crate) fn wait_looks(&self, n: usize, timeout: Duration) -> bool {
        let hook = &self.engine.looks;
        let state = lock(&hook.state);
        let (state, _) = hook
            .changed
            .wait_timeout_while(state, timeout, |looked| looked.ended < n)
            .unwrap_or_else(PoisonError::into_inner);
        state.ended >= n
    }

    /// How many looks ahead have ended, panicked or not.
    #[cfg(test)]
    pub(crate) fn looks_ended(&self) -> usize {
        lock(&self.engine.looks.state).ended
    }

    /// How many passes the looks ahead have made, each a model of its round so far.
    #[cfg(test)]
    pub(crate) fn look_passes(&self) -> usize {
        lock(&self.engine.looks.state).passes
    }

    /// The most threads any one round has started to serve its jobs.
    #[cfg(test)]
    pub(crate) fn most_threads(&self) -> usize {
        lock(&self.engine.looks.state)
            .spawned
            .iter()
            .copied()
            .max()
            .unwrap_or(0)
    }

    /// How many threads each round has started to serve its jobs, in turn.
    #[cfg(test)]
    pub(crate) fn threads_by_round(&self) -> Vec<usize> {
        lock(&self.engine.looks.state).spawned.clone()
    }

    /// Makes the start of the next round's thread numbered `n` (`recompute-{generation}-{n}`)
    /// fail, once, as the system refusing a thread would.
    #[cfg(test)]
    pub(crate) fn refuse_thread(&self, n: usize) {
        lock(&self.engine.looks.state).refused = Some(n);
    }

    /// Makes the start of the next round's look ahead thread (`recompute-{generation}-ahead`)
    /// fail, once, as the system refusing a thread would.
    #[cfg(test)]
    pub(crate) fn refuse_ahead_thread(&self) {
        lock(&self.engine.looks.state).refused_ahead = true;
    }

    /// Lets the background's naming held by [`hold_naming`](Self::hold_naming) go on.
    #[cfg(test)]
    pub(crate) fn release_naming(&self) {
        lock(&self.engine.naming_hold.state).held = false;
        self.engine.naming_hold.changed.notify_all();
    }

    /// Waits up to `timeout` for the background's naming of `model`, one this engine
    /// published, to end: whether it has.
    #[cfg(test)]
    pub(crate) fn wait_naming_ended(&self, model: &Arc<Model>, timeout: Duration) -> bool {
        let hold = &self.engine.naming_hold;
        let state = lock(&hold.state);
        hold.changed
            .wait_timeout_while(state, timeout, |state| {
                !state.ended.iter().any(|ended| Arc::ptr_eq(ended, model))
            })
            .is_ok_and(|(_, waited)| !waited.timed_out())
    }

    /// Starts rebuilding `document` in the background, superseding the recompute running,
    /// if any; returns at once. A document held already in an `Arc` (a session's) is shared,
    /// not copied.
    pub fn start(&self, document: impl Into<Arc<Checked>>) -> Run {
        self.begin(document.into(), Reads::Kept)
    }

    /// Starts rebuilding `document` as [`start`](Self::start) does, but with every step
    /// built and every sketch solved anew (`check`'s `fresh`, docs/design/m4.1-command-api.md,
    /// section 7; SolidWorks' forced rebuild, Ctrl+Q): nothing is read of what the engine
    /// keeps (its steps' results, the refusals among them, its sketches' solves and profiles,
    /// and the element maps it has named) or of the cache on disk. What it builds is kept
    /// as any recompute's is, in the engine and on disk, so a later recompute hits it; and
    /// its model, once published, is the engine's, with the maps it named. Nothing kept is
    /// cleared: the engine's other models, and other engines on the same cache, keep theirs.
    pub fn start_fresh(&self, document: impl Into<Arc<Checked>>) -> Run {
        self.begin(document.into(), Reads::Nothing)
    }

    /// [`start`](Self::start), reading what's kept as `reads` says
    /// ([`start_fresh`](Self::start_fresh) for [`Reads::Nothing`]).
    pub(crate) fn begin(&self, document: Arc<Checked>, reads: Reads) -> Run {
        let (reply, outcome) = mpsc::sync_channel(1);
        // Its clock starts here, as it's asked for, before its thread starts.
        let progress = StepCounter::default();
        progress.listing(&document);
        let (generation, later, older) = {
            let mut state = lock(&self.engine.state);
            let newest = state.generation.0.max(self.engine.kernel.generation().0);
            let Some(next) = newest.checked_add(1) else {
                let _ = reply.send(Err(Error::new(
                    ErrorCode::ResourceExhausted,
                    "the kernel has no generations left to recompute with",
                )
                .with_suggestion("start a new kernel")));
                progress.ended(false);
                return Run { outcome, progress };
            };
            state.generation = Generation(next);
            state.newest_started = Generation(next);
            state.cancelled = false;
            let older = state.newest_progress.replace(progress.clone());
            let later = state.stop_older_solve(Generation(next));
            (state.generation, later, older)
        };
        // The one this supersedes stopped, its clock with it: after the engine's lock, as a
        // count another thread shares is never locked under it. Should its thread see the
        // newer generation and end first, its own end has fixed its time, and this changes
        // nothing.
        if let Some(older) = older {
            older.stopped();
        }
        if let Some((after, number)) = later {
            Engine::stop_later(&self.engine, after, number);
        }
        // A superseded recompute waiting for the sketch solver stops waiting.
        self.engine.sketch_turn.notify_all();
        self.engine.kernel.advance(generation);
        let engine = Arc::clone(&self.engine);
        let counting = progress.clone();
        // The caller's span, then the recompute's: should the recompute's be filtered out,
        // its work still traces back to the caller.
        let caller = tracing::Span::current();
        // At warning level, as the worker's request span is: a warning during a recompute,
        // at the default level, says which generation and step it was.
        let span = tracing::warn_span!(
            "recompute",
            generation = generation.0,
            fresh = matches!(reads, Reads::Nothing)
        );
        let started = std::thread::Builder::new()
            .name(format!("recompute-{}", generation.0))
            .spawn(move || {
                let _caller = caller.enter();
                let _entered = span.enter();
                let ends = EndsCount(counting.clone());
                let outcome = engine.run(&document, generation, &counting, reads);
                counting.ended(matches!(outcome, Ok(RunOutcome::Published(_))));
                drop(ends);
                let published = match &outcome {
                    Ok(RunOutcome::Published(model)) => Some(Arc::clone(model)),
                    _ => None,
                };
                let _ = reply.send(outcome);
                // The model's names, in the background, so a client asking for them later
                // doesn't wait; stopping once a newer model is published (it's the one to
                // name) or the engine is dropped, but not for a cancel or a newer recompute
                // that publishes nothing, which leave this model the one clients have.
                if let Some(model) = published {
                    #[cfg(test)]
                    engine.naming_hold.wait_released();
                    let _naming = tracing::debug_span!("name_elements").entered();
                    model.name_all(|| {
                        let state = lock(&engine.state);
                        !state.dropped
                            && state
                                .published
                                .as_ref()
                                .is_some_and(|newest| Arc::ptr_eq(newest, &model))
                    });
                    #[cfg(test)]
                    engine.naming_hold.ended(&model);
                }
            });
        if let Err(e) = started {
            let (reply, outcome) = mpsc::sync_channel(1);
            let _ = reply.send(Err(crate::worker::thread_error("recompute", &e)));
            progress.ended(false);
            return Run { outcome, progress };
        }
        Run { outcome, progress }
    }

    /// Supersedes the recompute running, if any: nothing of it is published.
    pub fn cancel(&self) {
        self.supersede(false);
    }

    /// Supersedes the recompute running. Its sketch solve, if it's solving one, is stopped
    /// as superseded work is (ARCHITECTURE.md: once it has run [`SKETCH_STOP_AFTER`]); or,
    /// `at_once`, now (a dropped engine: nothing is left to stop it later, and the process
    /// may be ending).
    fn supersede(&self, at_once: bool) {
        let mut state = lock(&self.engine.state);
        let newest = state.newest_progress.clone();
        let next = state.generation.0.checked_add(1);
        let later = match next {
            Some(next) => {
                state.generation = Generation(next);
                if at_once {
                    state.stop_solve();
                    None
                } else {
                    state.stop_older_solve(Generation(next))
                }
            }
            // No newer generation to stop its steps with: they run on, but it publishes
            // nothing; its solve, if it's solving a sketch, is stopped.
            None => {
                state.cancelled = true;
                state.stop_solve();
                None
            }
        };
        drop(state);
        // Its clock stopped with it (after the engine's lock, as in `begin`).
        if let Some(newest) = newest {
            newest.stopped();
        }
        if let Some((after, number)) = later {
            Engine::stop_later(&self.engine, after, number);
        }
        self.engine.sketch_turn.notify_all();
        if let Some(next) = next {
            self.engine.kernel.advance(Generation(next));
        }
    }
}

impl<K: Kernel + 'static> Drop for Recompute<K> {
    fn drop(&mut self) {
        lock(&self.engine.state).dropped = true;
        self.supersede(true);
    }
}

/// What a step computes.
#[derive(Debug, Clone)]
enum Step {
    Make(Primitive),
    Translate {
        input: Key,
        offset: [f64; 3],
    },
    Boolean {
        op: BooleanOp,
        base: Key,
        tool: Key,
    },
    /// A sketch's profile's faces, as `KernelRequest::make_faces` sends them (design S3):
    /// no inputs, and a history of one, the regions.
    Faces(Arc<FaceRegions>),
    /// `faces` moved by `start`, then swept along `vector`.
    Prism {
        faces: Key,
        start: [f64; 3],
        vector: [f64; 3],
    },
    /// `faces` swept along `direction` through all of `base`, which only sizes it: a
    /// history of one input, the faces.
    PrismThroughAll {
        faces: Key,
        base: Key,
        direction: [f64; 3],
    },
    /// `faces` turned `start` radians about the axis through `origin` along `direction`,
    /// then swept `angle` radians about it.
    Revolution {
        faces: Key,
        origin: [f64; 3],
        direction: [f64; 3],
        start: f64,
        angle: f64,
    },
    /// A helix's sweep of `faces` (docs/ports/helix.md, 7.3): about the axis through
    /// `origin` along `direction`, `pitch` a turn, `whole` turns and `part` of one, its
    /// hand, and `reversed`, as the kernel's `HelixSweep` takes them.
    Helix {
        faces: Key,
        origin: [f64; 3],
        direction: [f64; 3],
        pitch: f64,
        whole: u32,
        part: f64,
        hand: silico_protocol::Hand,
        reversed: bool,
    },
    /// A sweep's sweep of `faces` along `path` (docs/ports/sweep.md, §7): its curves from
    /// where the sweep starts, turning as `orientation` says, each of the face's loops placed
    /// `placement` along it, as the kernel's `Sweep` takes them.
    Sweep {
        faces: Key,
        path: Arc<silico_protocol::SweepPath>,
        orientation: silico_protocol::SweepOrientation,
        placement: f64,
    },
    /// A fillet or chamfer of `base`'s solid: of the edges its feature names, which the
    /// plan holds (`Plan::dresses`), found by name in the base feature's element map when
    /// the step runs. `names` is the digest of what decides which edges those are: the base
    /// feature's naming key and the names as written.
    Dress {
        dressing: EdgeDress,
        base: Key,
        names: [u8; 32],
    },
    /// A shell of `base`'s solid (docs/ports/shell.md, §7): the faces its feature removes,
    /// which the plan holds (`Plan::dresses`), found as a fillet's edges are, every other
    /// face offset by `thickness`, signed as the kernel takes it (negative into the solid),
    /// joined as `join` says. `names` is the digest of the base feature's naming key and the
    /// faces as written.
    Shell {
        base: Key,
        names: [u8; 32],
        thickness: f64,
        join: ShellJoin,
    },
    /// A draft of `base`'s solid (docs/ports/draft.md, section 7.4): the faces its feature
    /// drafts and its neutral plane, which the plan holds (`Plan::dresses`), found as a
    /// shell's faces are, each turned by `angle` (radians, negative where the draft is
    /// `reversed`, as the kernel takes it) about its line on the neutral plane. `names` is the
    /// digest of the base feature's naming key, the faces as written, and the neutral plane
    /// as written, and a plane feature's normal and offset as placed, by their bits.
    Draft {
        base: Key,
        names: [u8; 32],
        angle: f64,
    },
    /// A linear pattern's, polar pattern's, or mirror's step (docs/design/m6.0-patterns.md,
    /// section 2.4): `copies` copies of `tool`'s solid fused into `base`'s or cut from it as
    /// `op` says, each placed where the step works out, when it runs, from its pattern's
    /// references, resolved in its base feature's map and description, and integers, which
    /// the plan holds (`Plan::patterns`). `values` is the digest of what decides the
    /// placements: the base feature's naming key and each reference as written, the
    /// pattern's integers, and which input it copies. No tool, and no copies, is the
    /// identity: it resolves and checks its references and passes its base through.
    Copies {
        base: Key,
        tool: Option<Key>,
        op: CopiesOp,
        copies: usize,
        values: [u8; 32],
    },
    /// A through-all hole's faces (docs/ports/hole.md, 7.3): its section, `diameter` across
    /// with `head`, drawn on `frame` once `base` (the solid of `base_feature`) is built, its
    /// length through all of the base's box and `points`, the box round its hole points in
    /// 3D (lowest corner, highest), by the pocket's rule (`through_all_length`): so a point
    /// moved inside that box leaves it as it is. Refused, in `feature`'s words, if that's
    /// past a kilometre or the head reaches it: its feature's own step (its key holds the
    /// ID, as its refusals do). A history of one input, the region, as a faces step's.
    HoleThrough {
        feature: FeatureId,
        base_feature: FeatureId,
        base: Key,
        frame: silico_protocol::FaceFrame,
        diameter: Length,
        head: HoleHead,
        points_box: [[f64; 3]; 2],
    },
    /// A hole's cut (7.4): `tool`, the revolution of its section at its first point, cut
    /// from `base` with a copy of it moved by each of `offsets` (each other point less the
    /// first, in 3D), in one boolean, the tool too (`with_tool`): no copy for a hole of one
    /// point.
    HoleCut {
        base: Key,
        tool: Key,
        offsets: Arc<[[f64; 3]]>,
    },
    /// A loft's or loft cut's loft (docs/ports/loft.md, section 7): through its sections in
    /// order, each a faces step's face (its loops as the core matched and cut them) or a
    /// point, ruled or smooth, closed or open. A history of one input a section.
    Loft {
        sections: Arc<[LoftInput]>,
        ruled: bool,
        closed: bool,
    },
}

/// One of a loft step's sections: a faces step's, by its key, or a point in model space.
#[derive(Debug, Clone, Copy)]
enum LoftInput {
    Faces(Key),
    Point([f64; 3]),
}

/// A pattern's step, as the plan holds it by its key: what it copies and where to, for the
/// engine to resolve and place when it runs.
#[derive(Debug, Clone)]
struct PatternStep {
    /// The pattern's own feature, by index.
    feature: usize,
    /// Its base feature (its effective base), by index: where its references are found.
    base: usize,
    /// The instances it places, in `skip`'s order: none for the identity.
    instances: Arc<[Instance]>,
    /// A hole's moves from its first point to each other (its cut's), each copied in every
    /// instance after the first's copy, moved by it before the instance's placement; none
    /// for any other original.
    befores: Arc<[[f64; 3]]>,
    /// A mirror's plane feature, as it was placed when the step was planned: none for any
    /// other pattern, and a mirror about an origin plane or a face.
    plane: Option<crate::plane::PlaneAt>,
}

/// What a pattern's step runs with ([`Engine::copied`]): its plan's entry, its step, its
/// inputs' results (its base, then its tool, if it has one), its base feature's solid, whose
/// elements its references name, and what that feature's element map is named from.
struct CopiesJob<'a> {
    pattern: &'a PatternStep,
    step: &'a Step,
    inputs: &'a [Arc<Built>],
    base: &'a Arc<Built>,
    sources: &'a BTreeMap<usize, MapSource>,
}

/// What a fillet's, chamfer's, shell's, or draft's names found ([`Engine::resolve`]): the
/// elements they name, each once, in the order first named; the names by number, for the
/// kernel's errors; a draft's neutral face, where it names one; and the base's map they were
/// found in.
struct Resolved {
    elements: Vec<u32>,
    names: ListedNames,
    neutral: Option<ElementRef>,
    map: Arc<ElementMap>,
}

/// What a shell's step runs with ([`Engine::shelled`]): its plan's entry, its signed
/// thickness and its join (its step's), its inputs' results (its base's), and what its base
/// feature's element map is named from.
struct ShellJob<'a> {
    dress: &'a Dress,
    thickness: f64,
    join: ShellJoin,
    inputs: &'a [Arc<Built>],
    sources: &'a BTreeMap<usize, MapSource>,
}

/// What a draft's step runs with ([`Engine::drafted`]): its plan's entry, its signed angle
/// (its step's), its inputs' results (its base's), and what its base feature's element map
/// is named from.
struct DraftJob<'a> {
    dress: &'a Dress,
    angle: f64,
    inputs: &'a [Arc<Built>],
    sources: &'a BTreeMap<usize, MapSource>,
}

/// The step a fillet, chamfer, shell, or draft feature plans ([`Plan::dress`]): a fillet's
/// or chamfer's of the edges it names, a shell's of the faces it removes, or a draft's of the
/// faces it tapers.
#[derive(Debug, Clone, Copy)]
enum DressStep {
    Edges(EdgeDress),
    Shell {
        thickness: f64,
        join: ShellJoin,
    },
    /// A draft's, its angle signed as the kernel takes it.
    Draft {
        angle: f64,
    },
}

/// What a fillet or chamfer does to each edge.
#[derive(Debug, Clone, Copy)]
enum EdgeDress {
    Fillet { radius: f64 },
    Chamfer { distance: f64 },
}

/// A fillet's or chamfer's edges, a shell's faces removed, or a draft's faces, as its
/// feature names them, and the feature whose solid's elements they name.
#[derive(Debug, Clone)]
struct Dress {
    /// The fillet's, chamfer's, shell's, or draft's own feature, by index.
    feature: usize,
    /// Its base feature, by index.
    base: usize,
    /// Where it stores each name (`edges.N`, `faces.N`), by its place, and the kind of
    /// element each names.
    stores: crate::references::Stores,
    /// The names it stores: a fillet's or chamfer's edges, a shell's or draft's faces.
    names: Vec<ElementName>,
    /// A draft's neutral plane, as its step was planned: none for any other feature.
    neutral: Option<PlannedNeutral>,
}

/// A draft's neutral plane as its step was planned: an origin plane, a face by its stored
/// name, or a plane feature with its place when the step was planned (a plane not placed
/// yet, or that can't be, leaves the draft no step).
#[derive(Debug, Clone)]
enum PlannedNeutral {
    Origin(crate::document::OriginPlane),
    Face(ElementName),
    Plane(FeatureId, crate::plane::PlaneAt),
}

impl PlannedNeutral {
    /// As the file writes it.
    fn as_str(&self) -> &str {
        match self {
            PlannedNeutral::Origin(plane) => plane.as_str(),
            PlannedNeutral::Face(name) => name.as_str(),
            PlannedNeutral::Plane(id, _) => id.as_str(),
        }
    }
}

/// What a feature's element map is named from, for a fillet or chamfer to read its base's:
/// the map, if it's named already, or the feature's solid, to name it from (its inputs'
/// maps first).
enum MapSource {
    Named(Arc<ElementMap>),
    /// Its own steps' results, in order.
    Built(Vec<Arc<Built>>),
}

/// The digest a dress-up's step key holds of what it names (`Step::Dress`'s, `Step::Shell`'s,
/// and `Step::Draft`'s `names`): SHA-256 of its base's naming key, then each name as written,
/// its length first (eight bytes, big-endian). A draft's neutral plane follows as written,
/// after a byte no name's length begins with (0xff), so a face moved between `faces` and
/// `neutral` is another step; and then, for a plane feature, its normal and offset as placed,
/// each by its bits (eight bytes, big-endian), so a plane that moves moves the key. An origin
/// plane's and a face's draft hold no more than they did before planes could be neutral, so
/// their keys are as they were, byte for byte.
fn dress_digest(
    naming: NamingKey,
    names: &[ElementName],
    neutral: Option<&PlannedNeutral>,
) -> [u8; 32] {
    let mut digest = Sha256::new();
    digest.update(naming.0);
    for name in names {
        digest.update((name.as_str().len() as u64).to_be_bytes());
        digest.update(name.as_str().as_bytes());
    }
    if let Some(neutral) = neutral {
        digest.update([0xff]);
        digest.update((neutral.as_str().len() as u64).to_be_bytes());
        digest.update(neutral.as_str().as_bytes());
        if let PlannedNeutral::Plane(_, at) = neutral {
            for v in at.normal.iter().chain([&at.offset]) {
                digest.update(v.to_bits().to_be_bytes());
            }
        }
    }
    digest.finalize().into()
}

impl Step {
    /// The key: SHA-256 of a domain line (`silico recompute 1`) and a line saying what the
    /// step asks of the kernel, every number by its bits. Keys outlive a run (M2.5's cache
    /// keeps them on disk), so any change to what a step sends the kernel for the same
    /// values, or to this spelling, must change the domain line's number.
    fn key(&self) -> Key {
        let bits = |values: &[f64]| -> String {
            values
                .iter()
                .map(|v| format!(" {:016x}", v.to_bits()))
                .collect()
        };
        let line = match self {
            Step::Make(primitive) => {
                format!("make {}{}", primitive.name(), bits(&primitive.values()))
            }
            Step::Translate { input, offset } => format!("translate {input}{}", bits(offset)),
            Step::Boolean { op, base, tool } => format!("{} {base} {tool}", op.word()),
            Step::Faces(regions) => faces_line(regions),
            Step::Prism {
                faces,
                start,
                vector,
            } => format!("prism {faces}{}{}", bits(start), bits(vector)),
            Step::PrismThroughAll {
                faces,
                base,
                direction,
            } => format!("prism-through-all {faces} {base}{}", bits(direction)),
            Step::Revolution {
                faces,
                origin,
                direction,
                start,
                angle,
            } => format!(
                "revolution {faces}{}{}{}",
                bits(origin),
                bits(direction),
                bits(&[*start, *angle])
            ),
            Step::Helix {
                faces,
                origin,
                direction,
                pitch,
                whole,
                part,
                hand,
                reversed,
            } => format!(
                "helix {faces}{}{}{} {whole}{} {} {reversed}",
                bits(origin),
                bits(direction),
                bits(&[*pitch]),
                bits(&[*part]),
                match hand {
                    silico_protocol::Hand::Right => "right",
                    silico_protocol::Hand::Left => "left",
                }
            ),
            Step::Sweep {
                faces,
                path,
                orientation,
                placement,
            } => {
                // "path-sweep", its interim name's word, stays: a key's text keys the rebuild
                // cache, and another word would miss every step already kept.
                let mut line = format!(
                    "path-sweep {faces} {}{} path",
                    match orientation {
                        silico_protocol::SweepOrientation::Follow => "follow",
                        silico_protocol::SweepOrientation::Fixed => "fixed",
                    },
                    bits(&[*placement])
                );
                plane_words(&mut line, path.plane);
                for curve in &path.curves {
                    curve_words(&mut line, curve);
                }
                line
            }
            Step::Dress {
                dressing,
                base,
                names,
            } => match *dressing {
                EdgeDress::Fillet { radius } => {
                    format!("fillet {base} {}{}", crate::hex(names), bits(&[radius]))
                }
                EdgeDress::Chamfer { distance } => {
                    format!("chamfer {base} {}{}", crate::hex(names), bits(&[distance]))
                }
            },
            Step::Shell {
                base,
                names,
                thickness,
                join,
            } => format!(
                "shell {base} {}{} {}",
                crate::hex(names),
                bits(&[*thickness]),
                join.as_str()
            ),
            Step::Draft { base, names, angle } => {
                format!("draft {base} {}{}", crate::hex(names), bits(&[*angle]))
            }
            Step::Copies {
                base,
                tool,
                op,
                copies,
                values,
            } => {
                let op = match op {
                    CopiesOp::Fuse => "fuse",
                    CopiesOp::Cut => "cut",
                };
                let tool = tool.map_or_else(|| "none".to_owned(), |tool| tool.to_string());
                format!("copies {op} {base} {tool} {copies} {}", crate::hex(values))
            }
            Step::HoleThrough {
                feature,
                base_feature,
                base,
                frame,
                diameter,
                head,
                points_box,
            } => {
                let head = match *head {
                    HoleHead::None => "none".to_owned(),
                    HoleHead::Counterbore { diameter, depth } => {
                        format!("counterbore {} {}", diameter.nm(), depth.nm())
                    }
                    HoleHead::Countersink { diameter, angle } => {
                        format!("countersink {} {}", diameter.nm(), angle.ndeg())
                    }
                };
                let corners: Vec<f64> = points_box.iter().flatten().copied().collect();
                format!(
                    "hole-through-all {feature} {base_feature} {base}{}{}{} {} {head} points{}",
                    bits(&frame.origin),
                    bits(&frame.x),
                    bits(&frame.y),
                    diameter.nm(),
                    bits(&corners)
                )
            }
            // `with_tool` written, so a hole's cut never shares a key with a pattern's step of
            // the same base, tool, and moves, whose history numbers its inputs otherwise; a
            // pattern's line is as it was (section 7.4).
            Step::HoleCut {
                base,
                tool,
                offsets,
            } => {
                let moves: Vec<f64> = offsets.iter().flatten().copied().collect();
                format!("copies cut {base} {tool} with_tool{}", bits(&moves))
            }
            Step::Loft {
                sections,
                ruled,
                closed,
            } => {
                use std::fmt::Write as _;
                let mut line = format!(
                    "loft {} {}",
                    if *ruled { "ruled" } else { "smooth" },
                    if *closed { "closed" } else { "open" }
                );
                for section in sections.iter() {
                    match section {
                        LoftInput::Faces(faces) => {
                            let _ = write!(line, " faces {faces}");
                        }
                        LoftInput::Point(at) => {
                            let _ = write!(line, " point{}", bits(at));
                        }
                    }
                }
                line
            }
        };
        let mut hash = Sha256::new();
        hash.update(b"silico recompute 1\n");
        hash.update(line.as_bytes());
        Key(hash.finalize().into())
    }

    /// The steps whose results it takes, in order.
    fn inputs(&self) -> Vec<Key> {
        match *self {
            Step::Loft { ref sections, .. } => sections
                .iter()
                .filter_map(|section| match section {
                    LoftInput::Faces(faces) => Some(*faces),
                    LoftInput::Point(_) => None,
                })
                .collect(),
            Step::Make(_) | Step::Faces(_) => Vec::new(),
            Step::Translate { input, .. } => vec![input],
            Step::Boolean { base, tool, .. } => vec![base, tool],
            Step::Dress { base, .. } | Step::Shell { base, .. } | Step::Draft { base, .. } => {
                vec![base]
            }
            Step::Copies { base, tool, .. } => std::iter::once(base).chain(tool).collect(),
            Step::HoleThrough { base, .. } => vec![base],
            Step::HoleCut { base, tool, .. } => vec![base, tool],
            Step::Prism { faces, .. }
            | Step::Revolution { faces, .. }
            | Step::Helix { faces, .. }
            | Step::Sweep { faces, .. } => vec![faces],
            // The base only sizes the prism.
            Step::PrismThroughAll { faces, base, .. } => vec![faces, base],
        }
    }

    /// How many inputs its result's history has: none for a primitive, which has no
    /// history; one for faces (the regions), which take no step's result; one for a
    /// through-all prism (its faces), whose base only sizes it.
    fn history_inputs(&self) -> usize {
        match self {
            Step::Make(_) => 0,
            Step::Boolean { .. } => 2,
            // The base, then each copy; the identity's is its base's, whatever it is
            // (`fits`).
            Step::Copies { copies, .. } => 1 + copies,
            // The base, the tool, and each copy.
            Step::HoleCut { offsets, .. } => 2 + offsets.len(),
            // The region: its base only sizes it.
            Step::HoleThrough { .. } => 1,
            // One a section, a point's too.
            Step::Loft { sections, .. } => sections.len(),
            // The profile's face and the path.
            Step::Sweep { .. } => 2,
            Step::Translate { .. }
            | Step::Dress { .. }
            | Step::Shell { .. }
            | Step::Draft { .. }
            | Step::Faces(_)
            | Step::Prism { .. }
            | Step::PrismThroughAll { .. }
            | Step::Revolution { .. }
            | Step::Helix { .. } => 1,
        }
    }

    /// The sweep it is, for the rule its paired history keeps (`History::checked_sweep`).
    fn sweep_kind(&self) -> Option<SweepKind> {
        match *self {
            Step::Prism { .. } | Step::PrismThroughAll { .. } => Some(SweepKind::Prism),
            Step::Revolution { angle, .. } => Some(SweepKind::of_turn(angle)),
            // A helix's history is paired and held to its own rule, read with its reply
            // (`History::checked_helix`).
            Step::Make(_)
            | Step::Translate { .. }
            | Step::Boolean { .. }
            | Step::Dress { .. }
            | Step::Shell { .. }
            | Step::Draft { .. }
            | Step::Copies { .. }
            | Step::Faces(_)
            | Step::HoleThrough { .. }
            | Step::HoleCut { .. }
            | Step::Loft { .. }
            | Step::Helix { .. }
            | Step::Sweep { .. } => None,
        }
    }
}

/// A faces step's line (design S3): `faces` and its plane (its word, `SketchPlane::word`:
/// an origin plane's, or `frame` and a face frame's nine numbers by their bits, its origin,
/// x, and y, so a face that moves moves the key: docs/ports/attacher.md, M5.9), then,
/// region by region and loop by loop (each region's outer loop, then its holes), each curve
/// as sent, every number by its bits: `line x0 y0 x1 y1`, `arc cx cy sx sy ex ey r a0 a1`,
/// `circle cx cy r`. Each region starts `region` and each loop `loop`, so regions and holes
/// of the same curves are other lines. No ID: two sketches of one profile share the step,
/// and a construction line toggled, added, or moved leaves it alone. A curve's bits are as
/// sent, a zero of either sign its own: −0 and +0 can be different requests (an arc's angle
/// of ±π). A frame's numbers are taken + 0, a zero of either sign as +0: a frame of −0s
/// places every point where the one of +0s does, so the two are one step.
fn faces_line(regions: &FaceRegions) -> String {
    let mut line = "faces".to_owned();
    plane_words(&mut line, regions.plane);
    for region in &regions.regions {
        line.push_str(" region");
        for curves in region.loops() {
            line.push_str(" loop");
            for curve in curves {
                curve_words(&mut line, curve);
            }
        }
    }
    line
}

/// A sketch's plane as a step's line writes it (`faces_line`): its word, and a face frame's
/// nine numbers by their bits, each a zero of either sign as +0.
fn plane_words(line: &mut String, plane: silico_protocol::SketchPlane) {
    use std::fmt::Write as _;
    let _ = write!(line, " {}", plane.word());
    if let silico_protocol::SketchPlane::Face(frame) = plane {
        for v in [frame.origin, frame.x, frame.y].into_iter().flatten() {
            let _ = write!(line, " {:016x}", (v + 0.0).to_bits());
        }
    }
}

/// A curve as a step's line writes it (`faces_line`): its word and its numbers as sent, by
/// their bits.
fn curve_words(line: &mut String, curve: &silico_protocol::Curve) {
    use std::fmt::Write as _;
    let (word, values): (&str, Vec<f64>) = match *curve {
        silico_protocol::Curve::Line { start, end } => {
            ("line", vec![start[0], start[1], end[0], end[1]])
        }
        silico_protocol::Curve::Arc {
            center,
            start,
            end,
            radius,
            start_angle,
            end_angle,
        } => (
            "arc",
            vec![
                center[0],
                center[1],
                start[0],
                start[1],
                end[0],
                end[1],
                radius,
                start_angle,
                end_angle,
            ],
        ),
        silico_protocol::Curve::Circle { center, radius } => {
            ("circle", vec![center[0], center[1], radius])
        }
    };
    line.push(' ');
    line.push_str(word);
    for v in values {
        let _ = write!(line, " {:016x}", v.to_bits());
    }
}

/// A document's steps, all keyed before anything runs.
struct Plan {
    /// Every step, by key: identical steps are one.
    steps: BTreeMap<Key, Step>,
    /// The steps in the order the timeline first uses them.
    order: Vec<Key>,
    /// The first feature, in timeline order, each step is one of, to name in spans and
    /// errors.
    first_feature: BTreeMap<Key, FeatureId>,
    features: Vec<Planned>,
    /// The steps that make features' solids, which are measured once they're made.
    results: BTreeSet<Key>,
    /// Each fillet's, chamfer's, or shell's step, by key: the edges or faces it names, and of
    /// what.
    dresses: BTreeMap<Key, Dress>,
    /// Each pattern's step, by key: whose it is, its base feature, and what it places.
    patterns: BTreeMap<Key, PatternStep>,
    /// The document planned, where each feature's [`Maker`] is found by its index when a
    /// fillet's names are read back ([`Plan::maker`]), rather than kept for every feature.
    document: Arc<Checked>,
    /// Each sketch to solve, in timeline order: its feature, and its solve's key.
    sketches: Vec<(FeatureId, Key)>,
    /// Each sketch feature's own check of its result, by ID, until its `Planned` takes it.
    checks_of: BTreeMap<FeatureId, SketchFeatureCheck>,
    /// Each step's features (those whose own steps hold it), by index: a step is run while
    /// one of them may still be built.
    owners: BTreeMap<Key, Vec<usize>>,
    /// The features whose checks a step's result (or measure) can decide, by the step's
    /// key: those whose solid it is, and those whose base's solid it is.
    judged_by: BTreeMap<Key, Vec<usize>>,
    /// Each feature's users, by index: those whose base, tool, or sketch it is.
    dependants: Vec<Vec<usize>>,
    /// The features that wait on a sketch's face not resolved yet, by index: each such sketch
    /// and everything made from it. Planned in a later round of the rebuild, once the face's
    /// solid is built ([`Engine::run`]).
    waits: BTreeSet<usize>,
}

/// A sketch feature's fuse or cut (a pad's, pocket's, revolve's, groove's, helix's, or
/// sweep's, or a loft's): its feature, what it is, and its base, for
/// `sketch_feature::check_result`.
#[derive(Debug, Clone)]
struct SketchFeatureCheck {
    feature: FeatureId,
    kind: crate::sketch_feature::Sketched,
    base: FeatureId,
}

/// What a feature's result is checked for once it's built: a sketch feature's one solid and
/// change of volume (design S5, S7), or an M2 boolean's one solid (D2) and change of volume
/// (S7's rule); and of either's cut, a face of its tool's ([`left_no_face`]). Each feature's own,
/// decided when its outcome is (`model`), from its solid's stored measures and history and
/// its base's, however they were had (made, kept in memory, or read from the cache): a step
/// is shared by every feature alike (its key holds no ID), so a check by step would be the
/// first feature's, or none where the step was had another way (the review proved both).
#[derive(Debug, Clone)]
enum Check {
    SketchFeature(SketchFeatureCheck),
    Boolean {
        op: BooleanOp,
        base: FeatureId,
        tool: FeatureId,
    },
    /// A pattern's steps, each in turn on the one before (section 4.2): one solid, its
    /// copies on the base and its base in one piece, and a change of volume by S7's rule.
    Pattern(Arc<PatternCheck>),
    /// A hole's cut (docs/ports/hole.md, 7.4): one solid (S5) and a change of volume (S7),
    /// in a hole's words.
    Hole(HoleCheck),
}

/// A hole's feature and its base, for its check's words.
#[derive(Debug, Clone)]
struct HoleCheck {
    feature: FeatureId,
    base: FeatureId,
}

/// What a pattern's result is checked for, and words its refusal by.
#[derive(Debug)]
struct PatternCheck {
    kind: PatternFeature,
    feature: FeatureId,
    base: FeatureId,
    /// Each step, in order.
    steps: Vec<CheckedStep>,
}

/// One of a pattern's steps, as its check reads it: its original (none for a whole solid's
/// copies), whether it fuses, the instances it places, and how many copies each instance is
/// (a hole's points, one for anything else), its copies in its history instance by instance.
#[derive(Debug)]
struct CheckedStep {
    original: Option<FeatureId>,
    op: CopiesOp,
    instances: Arc<[Instance]>,
    /// The original's hole points in ID order, each instance's copies in a row, where it's
    /// a hole; none for any other original.
    points: Arc<[ElementId]>,
}

/// A solid as the checks read it: its stored summary, and its solids as its last step's
/// history counts them (a primitive is one).
fn measured_of(built: &Built) -> Option<crate::sketch_feature::Measured> {
    let summary = built.summary()?;
    Some(crate::sketch_feature::Measured {
        volume: summary.volume,
        solids: built.history.as_ref().map_or(1, |h| h.result.solids),
        faces: summary.faces,
        edges: summary.edges,
        vertices: summary.vertices,
    })
}

/// A sketch a feature uses (a sketch feature's profile or a sweep's path, a loft's section,
/// a hole's points), solved before the plan is made (design S3): its solve, and its profile,
/// or why it makes none.
#[derive(Debug, Clone)]
struct Swept {
    solution: Arc<SketchSolution>,
    profile: ProfileResult,
}

/// A sketch's profile, or why it makes none, kept by its solve's key as solves are.
type ProfileResult = Result<Arc<Profile>, Arc<crate::profile::Refused>>;

struct Planned {
    id: FeatureId,
    /// Its own steps, in order; the last makes its solid.
    steps: Vec<Key>,
    /// A pattern's originals' faces and sweep steps (a loft's every face section's faces, then
    /// its loft), in timeline order: its
    /// copies' names are the sweeps' (N10, `ElementMap::copy`), so it's named from them too.
    tools: Vec<Key>,
    /// The earlier features it uses, base then tool (or a pattern's originals, in timeline
    /// order), by index.
    uses: Vec<usize>,
    /// How its solid's elements are named; `None` for a sketch, which makes no solid.
    naming: Option<Naming>,
    /// Its naming key, if its steps and those of every feature it's made from could be
    /// planned: of its solid's step, its ID, how it names, and its inputs' naming keys,
    /// so two features whose maps are alike have one.
    naming_key: Option<NamingKey>,
    /// A sketch's solve's key.
    sketch: Option<Key>,
    /// The sketch a pad, pocket, revolve, groove, or hole sweeps, or every section a loft
    /// lofts, then the sketch a sweep's path is drawn in, by index: a sketch that doesn't
    /// solve blocks it.
    sweeps: Vec<usize>,
    /// The planes it names by ID, by index (a sketch on one, a plane from one, a mirror about
    /// one; docs/ports/construction-planes.md, section 7.2): a plane that isn't placed blocks
    /// it, after its base, tool, and sweep ([`Planned::waits_on`]).
    planes: Vec<usize>,
    /// For a sketch on a face, where its face is, as far as the rounds so far have found.
    on_face: OnFace,
    /// Why it isn't built, though what it uses is: a refusal of its sketch's profile or its
    /// axis, found before any step (design S5, S6).
    refused: Option<Error>,
    /// What its result is checked for, once built ([`Check`]).
    check: Option<Check>,
    /// Whether it's suppressed: then it has nothing else, and its outcome is that.
    suppressed: bool,
}

/// Where a sketch on a face or a construction plane is, or where a plane is, as a round of
/// the rebuild plans it.
#[derive(Debug, Clone)]
enum OnFace {
    /// Neither: a sketch on an origin plane, or a feature that's no sketch and no plane.
    No,
    /// On a face whose solid isn't built yet, or a plane not placed yet (or a plane naming an
    /// element whose solid isn't built yet): resolved in a later round.
    Waits,
    /// Resolved: a sketch's frame (`Placed::Frame`), a plane's normal and offset
    /// (`Placed::Plane`), or why it has none.
    Placed(Placed),
}

/// The plane `plane` as the plan so far has it, `features` the features planned before it:
/// placed, or waiting, or blocked on it (it failed, was blocked, or isn't planned).
fn placing_of(
    document: &Checked,
    features: &[Planned],
    plane: &FeatureId,
) -> Result<crate::plane::PlaneAt, crate::plane::Stop> {
    use crate::plane::Stop;
    match document
        .place(plane)
        .and_then(|at| features.get(at))
        .map(|planned| &planned.on_face)
    {
        Some(OnFace::Placed(Placed::Plane(at))) => Ok(*at),
        Some(OnFace::Waits) => Err(Stop::Waits(plane.clone())),
        _ => Err(Stop::Not(Placed::Blocked {
            on: plane.clone(),
            through: Vec::new(),
        })),
    }
}

/// The frame of the sketch `sketch` drawn on the plane `at` as `on` says (its x and its
/// flip; docs/ports/construction-planes.md, section 7.3, as a face sketch's, F1 and F2), or
/// why it has none: its x along the plane's normal (`reference_broken` on `plane.x`, the
/// tokens that work its candidates), or its profile placed there past the model's reach
/// ([`placeable`], `swept` its profile).
fn on_plane(
    document: &Checked,
    sketch: &FeatureId,
    on: &crate::document::FeaturePlane,
    at: &crate::plane::PlaneAt,
    swept: Option<&Swept>,
) -> Placed {
    use silico_protocol::FaceFrameError;
    match at.frame(on.x, on.reversed) {
        Ok(frame) => match placeable(document, sketch, frame, swept) {
            Some(error) => Placed::Failed(error),
            None => Placed::Frame(frame),
        },
        Err(FaceFrameError::AxisAlongNormal(off)) => Placed::Broken(crate::face_plane::parallel(
            sketch,
            on.x,
            at.normal,
            off,
            crate::face_plane::On::Plane(&on.feature),
        )),
        Err(FaceFrameError::Invalid(invalid)) => Placed::Failed(
            Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "plane {}'s frame can't place a sketch: {}",
                    on.feature, invalid.message
                ),
            )
            .with_feature(sketch.as_str())
            .with_parameter("plane")
            .with_suggestion("put the sketch on a plane nearer the model's origin"),
        ),
    }
}

/// A plane's references as a plan finds them, before anything is built: the origin's planes
/// and the planes planned before it. A plane that names an element isn't placed this way: it
/// waits for the rounds.
struct PlannedPlanes<'p> {
    document: &'p Checked,
    features: &'p [Planned],
}

impl PlannedPlanes<'_> {
    fn unlooked(name: &crate::document::ElementName) -> crate::plane::Stop {
        crate::plane::Stop::Not(Placed::Failed(silico_bug(&format!(
            "a plane naming {} was placed before the rounds looked for it",
            crate::references::cut_short(name.as_str())
        ))))
    }
}

impl crate::plane::References for PlannedPlanes<'_> {
    fn plane(&mut self, plane: &FeatureId) -> Result<crate::plane::PlaneAt, crate::plane::Stop> {
        placing_of(self.document, self.features, plane)
    }

    fn face(
        &mut self,
        name: &crate::document::ElementName,
        _: crate::document::NameField,
    ) -> Result<([f64; 3], [f64; 3]), crate::plane::Stop> {
        Err(Self::unlooked(name))
    }

    fn edge(
        &mut self,
        name: &crate::document::ElementName,
        _: crate::document::NameField,
    ) -> Result<silico_protocol::EdgeDescription, crate::plane::Stop> {
        Err(Self::unlooked(name))
    }

    fn vertex(
        &mut self,
        name: &crate::document::ElementName,
        _: crate::document::NameField,
    ) -> Result<[f64; 3], crate::plane::Stop> {
        Err(Self::unlooked(name))
    }
}

/// What a pattern's plan came to ([`Plan::pattern`]).
struct PatternPlan {
    steps: Vec<Key>,
    uses: Vec<usize>,
    tools: Vec<Key>,
    naming: Option<Naming>,
    check: Option<Arc<PatternCheck>>,
}

/// What a sketch feature's plan came to.
enum SketchFeaturePlan {
    /// Its steps, and how its elements are named.
    Steps(Vec<Key>, Arc<SketchFeatureNaming>),
    /// Refused before any step: its sketch's profile, or regions, or its axis.
    Refused(Error),
    /// Its sketch didn't solve, or its base can't be built: blocked on that.
    Waits,
}

/// The sweep step of `feature`, a pad, pocket, revolve, or groove sweeping its sketch's
/// profile on `plane` (the sketch's plane as resolved: an origin plane, or its face's
/// frame), whose faces step is `faces`, onto `base`'s solid if it has one: the start offset,
/// direction, and axis worked out from the sketch's plane and the extent, from the
/// document's integers, so each is exact or rounded once (design S3).
///
/// A pad's or pocket's is [`crate::sketch_feature::prism`]'s, the rule the app's arrows read too;
/// an origin plane's normal is a unit axis, so a length along it is exact, and a face frame's
/// is rounded once. `through_all` sweeps from the plane through all of the base. A revolve
/// turns right-handed about its axis (left-handed `reversed`), its angle by FreeCAD's
/// conversion, `symmetric` from minus half of it.
fn prism_or_revolution_step(
    feature: &crate::document::Feature,
    plane: silico_protocol::SketchPlane,
    axis: Option<([f64; 2], [f64; 2])>,
    faces: Key,
    base: Option<Key>,
) -> Result<Step, Error> {
    use crate::document::{Extent, TurnExtent};
    let unchecked = || {
        silico_bug("a sketch feature's extent isn't one its type takes, though the gate checked it")
            .with_feature(feature.id.as_str())
    };
    let extent = feature.operation.extent().ok_or_else(unchecked)?;
    let Extent::Turn(extent) = extent else {
        let swept = crate::sketch_feature::prism(extent, plane.normal()).ok_or_else(unchecked)?;
        return Ok(match swept.span {
            Some(crate::sketch_feature::Span { start, vector }) => Step::Prism {
                faces,
                start,
                vector,
            },
            None => Step::PrismThroughAll {
                faces,
                base: base.ok_or_else(unchecked)?,
                direction: swept.direction,
            },
        });
    };
    let (origin, line) = axis.ok_or_else(unchecked)?;
    let (angle, reversed, symmetric) = match extent {
        TurnExtent::OneSide { angle, reversed } => (angle, reversed, false),
        TurnExtent::Symmetric { angle } => (angle, false, true),
    };
    // An origin plane's axes are unit axes of model space, so the line's direction
    // in it is its direction in the sketch, exactly. A face frame's are square only to
    // its check's 1e-14, so x·l₀ + y·l₁ can be that far from a unit: normalized, so
    // the revolution's own check of a unit direction (4ε) takes it.
    let (x, y) = (plane.x_axis(), plane.y_axis());
    let sign = if reversed { -1.0 } else { 1.0 };
    let along = [0, 1, 2].map(|k| sign * (x[k] * line[0] + y[k] * line[1]));
    let along = match plane {
        silico_protocol::SketchPlane::Face(_) => silico_protocol::vec3::normalize(along),
        silico_protocol::SketchPlane::Xy
        | silico_protocol::SketchPlane::Xz
        | silico_protocol::SketchPlane::Yz => along,
    };
    let direction = along.map(plus_zero);
    let angle = silico_protocol::radians(angle.degrees());
    Ok(Step::Revolution {
        faces,
        origin: plane.place(origin),
        direction,
        start: if symmetric {
            plus_zero(-(angle / 2.0))
        } else {
            0.0
        },
        angle,
    })
}

/// A helix's sweep of `faces`, as `helix` says, its axis placed on its sketch's `plane` as a
/// revolve's is ([`prism_or_revolution_step`]): its direction the sketch's along the plane's axes,
/// normalized on a face frame, and never negated, the kernel taking `reversed` itself.
fn helix_step(
    plane: silico_protocol::SketchPlane,
    helix: &crate::helix::Helix,
    faces: Key,
) -> Step {
    let (x, y) = (plane.x_axis(), plane.y_axis());
    let line = helix.direction;
    let along = [0, 1, 2].map(|k| x[k] * line[0] + y[k] * line[1]);
    let along = match plane {
        silico_protocol::SketchPlane::Face(_) => silico_protocol::vec3::normalize(along),
        silico_protocol::SketchPlane::Xy
        | silico_protocol::SketchPlane::Xz
        | silico_protocol::SketchPlane::Yz => along,
    };
    Step::Helix {
        faces,
        origin: plane.place(helix.origin),
        direction: along.map(plus_zero),
        pitch: helix.pitch,
        whole: helix.whole,
        part: helix.part,
        hand: helix.hand,
        reversed: helix.reversed,
    }
}

/// A sketch's solve's key: SHA-256 of a domain line (`silico sketch 1`), its feature's ID
/// (a solve's errors name it), and the sketch as the file writes it, plane and elements:
/// what the solve reads, the stored coordinates included. In memory only, on one engine,
/// whose solver doesn't change (a worker is started again only from the same build), so
/// the solver's identity needn't be in it.
fn sketch_key(id: &FeatureId, sketch: &crate::document::Sketch) -> Key {
    let mut hash = Sha256::new();
    hash.update(b"silico sketch 1\n");
    hash.update(id.as_str().as_bytes());
    hash.update(b"\nplane ");
    hash.update(crate::document::write::plane_text(&sketch.plane).as_bytes());
    for (kind, text) in crate::document::sketch_elements(sketch) {
        hash.update(b"\n");
        hash.update(kind.as_bytes());
        hash.update(b" ");
        hash.update(text.as_bytes());
    }
    Key(hash.finalize().into())
}

/// How a feature's solid's elements are named: a primitive's by their numbers (a move
/// keeps them), an operation's from its history, and a sketch feature's from its sketch's
/// IDs and its steps' histories (design S4).
#[derive(Debug, Clone)]
enum Naming {
    Primitive(Primitive),
    Operation(OpCode),
    SketchFeature(Arc<SketchFeatureNaming>),
    Pattern(Arc<PatternNaming>),
    Hole(Arc<HoleNaming>),
    Loft(Arc<LoftNaming>),
}

/// What a loft's or loft cut's names come from beside its steps' histories (docs/ports/
/// loft.md, section 3): each section's sketch and what the matching sent of it, whether it's
/// ruled or closed; and the digest of them, which its naming key holds.
#[derive(Debug)]
struct LoftNaming {
    operation: OpCode,
    sections: Vec<crate::naming::LoftSection>,
    ruled: bool,
    closed: bool,
    digest: [u8; 32],
}

impl LoftNaming {
    fn of(
        operation: OpCode,
        sections: Vec<crate::naming::LoftSection>,
        ruled: bool,
        closed: bool,
    ) -> Self {
        let mut hash = Sha256::new();
        hash.update(NAMING_SCHEME);
        hash.update(b"loft\n");
        hash.update([u8::from(ruled), u8::from(closed)]);
        hash.update((sections.len() as u64).to_be_bytes());
        let id = |hash: &mut Sha256, id: &str| {
            hash.update((id.len() as u64).to_be_bytes());
            hash.update(id.as_bytes());
        };
        for section in &sections {
            id(&mut hash, section.sketch.as_str());
            match &section.shape {
                crate::naming::LoftShape::Point(point) => {
                    hash.update([0]);
                    id(&mut hash, point.as_str());
                }
                crate::naming::LoftShape::Face { outer, hole } => {
                    hash.update([1]);
                    for pieces in [outer, hole] {
                        hash.update((pieces.len() as u64).to_be_bytes());
                        for piece in pieces {
                            id(&mut hash, piece.curve.as_str());
                            hash.update((piece.column as u64).to_be_bytes());
                            match &piece.corner {
                                None => hash.update([0]),
                                Some(crate::loft::Corner::Point(p)) => {
                                    hash.update([1]);
                                    id(&mut hash, p.as_str());
                                }
                                Some(crate::loft::Corner::Circle(c)) => {
                                    hash.update([2]);
                                    id(&mut hash, c.as_str());
                                }
                            }
                        }
                    }
                }
            }
        }
        LoftNaming {
            operation,
            sections,
            ruled,
            closed,
            digest: hash.finalize().into(),
        }
    }
}

/// What a loft's plan came to.
enum LoftPlan {
    /// Its steps (each face section's faces, the loft, and with a base its fuse or cut), and
    /// how its elements are named.
    Steps(Vec<Key>, Arc<LoftNaming>),
    /// Refused before any step: a section, or how they lie, or the matching.
    Refused(Error),
    /// A section didn't solve or isn't placed yet, or its base can't be built: blocked on
    /// that.
    Waits,
}

/// What a hole's names come from beside its steps' histories (docs/ports/hole.md, 7.6): its
/// sketch, its hole points' IDs in order (the first the tool's, each other a copy's, in the
/// cut's order), and the roles of its section's curves and points in the order its faces
/// step sends them.
#[derive(Debug)]
struct HoleNaming {
    sketch: FeatureId,
    points: Vec<ElementId>,
    curves: Vec<Role>,
    vertices: Vec<Role>,
}

/// What a hole's plan came to.
enum HolePlan {
    /// Its steps (its faces, their revolution, and its cut), how its elements are named, and
    /// what its result is checked for.
    Steps(Vec<Key>, Arc<HoleNaming>, Option<HoleCheck>),
    /// Refused before any step: two of its points at one place, once solved.
    Refused(Error),
    /// Its sketch didn't solve, or its base can't be built: blocked on that.
    Waits,
}

/// How a pattern's elements are named (N10): each step's copies, from the map of what it
/// copies, wrapped once (`ElementMap::copy`), and its result from its base's map (the step
/// before's, after the first) and theirs. No step is the identity, which passes its base's
/// map through.
#[derive(Debug)]
struct PatternNaming {
    operation: OpCode,
    steps: Vec<CopyNaming>,
}

/// What one of a pattern's steps copies, and where: a tool's copy (`C`) of an original,
/// named from its sweep step's map (its every element the sweep's own: N10's third item),
/// which the original's faces and sweep steps and its own naming make; or the base's whole
/// solid's (`S`), named from the base's map.
#[derive(Debug)]
struct CopyNaming {
    copied: Copied,
    original: Option<(FeatureId, OriginalNaming)>,
    instances: Arc<[Instance]>,
}

/// How a pattern's original's tool is named: a sketch feature's sweep step, a hole's
/// revolution, named for each of its points, each copied in every instance (its points in
/// ID order, the first's tool unmoved, docs/ports/hole.md, section 7.7), or a loft's loft.
#[derive(Debug)]
enum OriginalNaming {
    SketchFeature(Arc<SketchFeatureNaming>),
    Hole(Arc<HoleNaming>),
    /// A loft's or loft cut's loft, named from its sections' faces and the loft's history.
    Loft(Arc<LoftNaming>),
}

/// What a pad's, pocket's, revolve's, or groove's names come from beside its steps'
/// histories: its type, its sketch, the IDs of the curves and points in the order its
/// faces step sends them, and of each region's outer loop's smallest curve; and the naming
/// key of its faces' map, which every feature of the same faces and IDs shares.
#[derive(Debug)]
struct SketchFeatureNaming {
    operation: OpCode,
    sketch: FeatureId,
    curves: Vec<ElementId>,
    points: Vec<ElementId>,
    regions: Vec<ElementId>,
    faces: NamingKey,
    /// A sweep's path, which its walls and rails are named from too; none for another
    /// sketch feature.
    path: Option<PathNaming>,
}

impl SketchFeatureNaming {
    /// `profile`'s IDs, for `feature` of type `kind`, sweeping `sketch`, whose faces are made
    /// by step `faces`.
    fn of(kind: SketchFeature, sketch: &FeatureId, profile: &Profile, faces: Key) -> Self {
        let mut curves = Vec::new();
        let mut points = Vec::new();
        for region in &profile.regions {
            for edge in std::iter::once(&region.outer)
                .chain(&region.holes)
                .flat_map(|l| &l.curves)
            {
                curves.push(edge.curve.clone());
                // Each curve's start, as the faces request sends its points; a circle has
                // none.
                if let Some([start, _]) = &edge.ends {
                    points.push(start.clone());
                }
            }
        }
        let regions: Vec<ElementId> = profile
            .regions
            .iter()
            .filter_map(|r| r.outer.curves.first().map(|e| e.curve.clone()))
            .collect();
        let mut hash = Sha256::new();
        hash.update(NAMING_SCHEME);
        hash.update(b"faces\n");
        hash.update(faces.0);
        hash.update(sketch.as_str().as_bytes());
        for list in [&curves, &points, &regions] {
            hash.update((list.len() as u64).to_be_bytes());
            for id in list {
                hash.update(id.as_str().as_bytes());
            }
        }
        SketchFeatureNaming {
            operation: kind.into(),
            sketch: sketch.clone(),
            curves,
            points,
            regions,
            faces: NamingKey(hash.finalize().into()),
            path: None,
        }
    }
}

/// A sweep's path as its plan reads it ([`Plan::path`]).
enum PathPlan {
    /// Placed against its profile, to be swept as the orientation says, with what its names
    /// come from.
    Placed(
        Box<(
            PathNaming,
            crate::path::Placed,
            silico_protocol::SweepOrientation,
        )>,
    ),
    Refused(Error),
    /// Its sketch isn't solved, or isn't placed on its face yet.
    Waits,
}

/// What a sweep's names come from beside its profile's (docs/ports/sweep.md, §3): its path's
/// sketch, the IDs of its curves and points in the order the sweep walks them, as the
/// kernel's history numbers them (each curve's start, and an open path's last end; none for
/// a circle, whose one vertex is named from it), and whether it's closed.
#[derive(Debug)]
struct PathNaming {
    sketch: FeatureId,
    curves: Vec<ElementId>,
    points: Vec<ElementId>,
    closed: bool,
}

impl PathNaming {
    fn of(sketch: &FeatureId, placed: &crate::path::Placed) -> Self {
        let closed = placed.path.is_closed();
        let mut points: Vec<ElementId> = placed
            .edges
            .iter()
            .filter_map(|e| e.ends.as_ref().map(|[start, _]| start.clone()))
            .collect();
        if !closed && let Some([_, end]) = placed.edges.last().and_then(|e| e.ends.as_ref()) {
            points.push(end.clone());
        }
        PathNaming {
            sketch: sketch.clone(),
            curves: placed.edges.iter().map(|e| e.curve.clone()).collect(),
            points,
            closed,
        }
    }

    /// Into a naming key's hash: the sketch, the curves, the points, and whether closed.
    fn hash(&self, hash: &mut Sha256) {
        hash.update(b"path\n");
        hash.update((self.sketch.as_str().len() as u64).to_be_bytes());
        hash.update(self.sketch.as_str().as_bytes());
        for list in [&self.curves, &self.points] {
            hash.update((list.len() as u64).to_be_bytes());
            for id in list {
                hash.update(id.as_str().as_bytes());
            }
        }
        hash.update([u8::from(self.closed)]);
    }
}

impl Planned {
    fn key(&self) -> Option<Key> {
        self.steps.last().copied()
    }

    /// The features it waits on, by index: what it uses, the sketch it sweeps, a sweep's path,
    /// and the planes it names by ID. One of them that doesn't build blocks it.
    fn waits_on(&self) -> impl Iterator<Item = &usize> {
        self.uses.iter().chain(&self.sweeps).chain(&self.planes)
    }

    /// The steps its elements are named from: its own, then a pattern's originals' faces
    /// and sweeps.
    fn naming_steps(&self) -> impl Iterator<Item = &Key> {
        self.steps.iter().chain(&self.tools)
    }

    /// A sketch's plane as the rebuild resolved it, `plane` as its document writes it: an
    /// origin plane's, or its face's frame; none for a sketch on a face not resolved yet, or
    /// whose face couldn't be.
    fn plane(&self, plane: &crate::document::Plane) -> Option<silico_protocol::SketchPlane> {
        match (&self.on_face, plane.origin()) {
            (OnFace::No, Some(origin)) => Some(origin.into()),
            (OnFace::Placed(Placed::Frame(frame)), None) => {
                Some(silico_protocol::SketchPlane::Face(*frame))
            }
            _ => None,
        }
    }

    /// A suppressed feature's plan: no steps, nothing used, nothing named.
    fn suppressed(id: FeatureId) -> Self {
        Planned {
            id,
            steps: Vec::new(),
            tools: Vec::new(),
            uses: Vec::new(),
            naming: None,
            naming_key: None,
            sketch: None,
            sweeps: Vec::new(),
            planes: Vec::new(),
            on_face: OnFace::No,
            refused: None,
            check: None,
            suppressed: true,
        }
    }
}

/// The place of the feature whose solid stands for a feature's `base`, of its inputs as it
/// builds on them (`document::suppression::effective_inputs`).
fn base_of(inputs: &[(&'static str, Option<usize>)]) -> Option<usize> {
    inputs
        .iter()
        .find(|(field, _)| *field == "base")
        .and_then(|(_, stands)| *stands)
}

impl Plan {
    /// Each sketch's solve's key, in timeline order, and which of them a pad, pocket,
    /// revolve, or groove sweeps: those are solved before the plan is made (design S3).
    /// A suppressed feature sweeps nothing, so a suppressed sketch, whose every user the gate
    /// has suppressed with it, is no sketch swept, and isn't solved before the plan (nor
    /// after it: the plan lists no suppressed feature's solve).
    fn sketches_of(document: &Checked) -> (Vec<(FeatureId, Key)>, BTreeSet<FeatureId>) {
        let features = &document.document().features;
        let sketches = features
            .iter()
            .filter_map(|f| match &f.operation {
                Operation::Sketch(sketch) => Some((f.id.clone(), sketch_key(&f.id, sketch))),
                _ => None,
            })
            .collect();
        let swept = features
            .iter()
            .filter(|f| !f.suppressed)
            .flat_map(|f| f.operation.sketches().into_iter().map(|(_, s)| s.clone()))
            .collect();
        (sketches, swept)
    }

    /// `document`'s steps, every sketch a feature sweeps solved and profiled in `swept`
    /// (one that didn't solve is missing), and each sketch on a face resolved so far in
    /// `frames`, by ID (docs/ports/attacher.md, *In rounds*): a sketch on a face not there
    /// waits, with everything made from it ([`Plan::waits`]), planned in a later round once
    /// its face's solid is built. A suppressed feature has none, and a feature
    /// whose `base` or `tool` names one builds on that input's effective base, the nearest
    /// unsuppressed feature up its chain (`document::suppression`): its steps take that
    /// feature's solid, and its names that feature's names.
    fn of(
        document: &Arc<Checked>,
        swept: &BTreeMap<FeatureId, Swept>,
        frames: &BTreeMap<FeatureId, Placed>,
    ) -> Plan {
        let features = &document.document().features;
        let place = |id: &FeatureId| document.place(id);
        let standing = crate::document::suppression::standing(features, &place);
        let mut plan = Plan {
            steps: BTreeMap::new(),
            order: Vec::new(),
            first_feature: BTreeMap::new(),
            features: Vec::with_capacity(features.len()),
            results: BTreeSet::new(),
            dresses: BTreeMap::new(),
            patterns: BTreeMap::new(),
            document: Arc::clone(document),
            sketches: Vec::new(),
            checks_of: BTreeMap::new(),
            owners: BTreeMap::new(),
            judged_by: BTreeMap::new(),
            dependants: Vec::new(),
            waits: BTreeSet::new(),
        };
        for (at, feature) in features.iter().enumerate() {
            if feature.suppressed {
                // Nothing to build, solve, or name: what consumes it builds on what stands
                // for it.
                plan.features.push(Planned::suppressed(feature.id.clone()));
                plan.dependants.push(Vec::new());
                continue;
            }
            // Its inputs, each at the feature whose solid stands for it.
            let stands =
                crate::document::suppression::effective_inputs(features, &standing, &place, at);
            let mut own = Vec::new();
            let mut uses = Vec::new();
            let mut tools = Vec::new();
            let mut refused = None;
            let mut sweeps = Vec::new();
            let mut pattern_check = None;
            let mut hole_check = None;
            let naming = match feature.operation.made() {
                Made::Primitive(primitive) => {
                    let made = plan.add(Step::Make(primitive), &feature.id);
                    own.push(made);
                    // A primitive at the origin isn't moved.
                    if let Some(position) = feature.operation.position()
                        && position.iter().any(|length| length.nm() != 0)
                    {
                        let offset = position.map(crate::document::Length::mm);
                        own.push(plan.add(
                            Step::Translate {
                                input: made,
                                offset,
                            },
                            &feature.id,
                        ));
                    }
                    Some(Naming::Primitive(primitive))
                }
                Made::Boolean(op) => {
                    // The gate has checked that both are earlier features, and that neither
                    // input has its whole chain suppressed, so both are planned.
                    if let [(_, Some(b)), (_, Some(t))] = stands.as_slice() {
                        let (b, t) = (*b, *t);
                        uses = vec![b, t];
                        let key = |i: usize| plan.features.get(i).and_then(Planned::key);
                        if let (Some(base), Some(tool)) = (key(b), key(t)) {
                            own.push(plan.add(Step::Boolean { op, base, tool }, &feature.id));
                        }
                    }
                    Some(Naming::Operation(op.into()))
                }
                // A sketch makes no solid: nothing to build or name. Nor does a plane: it's
                // placed as it's planned, or in the rounds (`on_face`).
                Made::Sketch | Made::Plane => None,
                Made::Loft { adds } => {
                    // A loft's base whose whole chain is suppressed stands for nothing: it
                    // builds alone, as one with no base does.
                    uses = stands.iter().filter_map(|(_, stand)| *stand).collect();
                    sweeps = feature
                        .operation
                        .sections()
                        .iter()
                        .filter_map(|section| document.place(section))
                        .collect();
                    match plan.loft(document, feature, adds, &uses, swept) {
                        LoftPlan::Steps(steps, naming) => {
                            own = steps;
                            Some(Naming::Loft(naming))
                        }
                        LoftPlan::Refused(error) => {
                            refused = Some(error);
                            None
                        }
                        LoftPlan::Waits => None,
                    }
                }
                Made::Fillet { radius } => {
                    let dressing = EdgeDress::Fillet { radius };
                    (own, uses) = plan.dress(
                        document,
                        feature,
                        base_of(&stands),
                        DressStep::Edges(dressing),
                    );
                    Some(Naming::Operation(OpCode::Fillet))
                }
                Made::Chamfer { distance } => {
                    let dressing = EdgeDress::Chamfer { distance };
                    (own, uses) = plan.dress(
                        document,
                        feature,
                        base_of(&stands),
                        DressStep::Edges(dressing),
                    );
                    Some(Naming::Operation(OpCode::Chamfer))
                }
                Made::Shell { thickness, join } => {
                    let shell = DressStep::Shell { thickness, join };
                    (own, uses) = plan.dress(document, feature, base_of(&stands), shell);
                    Some(Naming::Operation(OpCode::Shell))
                }
                Made::Draft { angle } => {
                    let draft = DressStep::Draft { angle };
                    (own, uses) = plan.dress(document, feature, base_of(&stands), draft);
                    Some(Naming::Operation(OpCode::Draft))
                }
                Made::Pattern(kind) => {
                    let planned = plan.pattern(document, feature, kind, base_of(&stands));
                    own = planned.steps;
                    uses = planned.uses;
                    tools = planned.tools;
                    pattern_check = planned.check;
                    planned.naming
                }
                Made::Hole => {
                    uses = stands.iter().filter_map(|(_, stand)| *stand).collect();
                    sweeps = feature
                        .operation
                        .sketch()
                        .and_then(|sketch| document.place(sketch))
                        .into_iter()
                        .collect();
                    match plan.hole(document, feature, &uses, swept) {
                        HolePlan::Steps(steps, naming, check) => {
                            own = steps;
                            hole_check = check;
                            Some(Naming::Hole(naming))
                        }
                        HolePlan::Refused(error) => {
                            refused = Some(error);
                            None
                        }
                        HolePlan::Waits => None,
                    }
                }
                Made::SketchFeature(kind) => {
                    // A pad's or revolve's base whose whole chain is suppressed stands for
                    // nothing: it builds alone, as one with no base does.
                    uses = stands.iter().filter_map(|(_, stand)| *stand).collect();
                    sweeps = feature
                        .operation
                        .sketch()
                        .and_then(|sketch| document.place(sketch))
                        .into_iter()
                        .chain(
                            feature
                                .operation
                                .path()
                                .and_then(|path| document.place(path)),
                        )
                        .collect();
                    let planned = plan.sketch_feature(document, feature, kind, &uses, swept);
                    match planned {
                        SketchFeaturePlan::Steps(steps, naming) => {
                            own = steps;
                            Some(Naming::SketchFeature(naming))
                        }
                        SketchFeaturePlan::Refused(error) => {
                            refused = Some(error);
                            None
                        }
                        SketchFeaturePlan::Waits => None,
                    }
                }
            };
            if let Some(result) = own.last() {
                plan.results.insert(*result);
            }
            // Each of a pattern's steps is measured, as its check judges each on the one
            // before (section 4.2).
            if pattern_check.is_some() {
                plan.results.extend(own.iter().copied());
            }
            let inputs: Option<Vec<NamingKey>> = uses
                .iter()
                .map(|&i| plan.features.get(i).and_then(|p| p.naming_key))
                .collect();
            let naming_key = own
                .last()
                .zip(inputs)
                .zip(naming.as_ref())
                .map(|((key, inputs), naming)| naming_key(*key, &feature.id, naming, &inputs));
            let sketch = match &feature.operation {
                Operation::Sketch(sketch) => {
                    let key = sketch_key(&feature.id, sketch);
                    plan.sketches.push((feature.id.clone(), key));
                    Some(key)
                }
                _ => None,
            };
            let on_face = match &feature.operation {
                Operation::Sketch(sketch) => match &sketch.plane {
                    crate::document::Plane::Origin(_) => OnFace::No,
                    crate::document::Plane::Face(_) => match frames.get(&feature.id) {
                        Some(placed) => OnFace::Placed(placed.clone()),
                        None => OnFace::Waits,
                    },
                    // Placed as soon as its plane is, from its plane's normal and offset.
                    crate::document::Plane::Feature(on) => {
                        match placing_of(document, &plan.features, &on.feature) {
                            Ok(at) => OnFace::Placed(on_plane(
                                document,
                                &feature.id,
                                on,
                                &at,
                                swept.get(&feature.id),
                            )),
                            Err(crate::plane::Stop::Waits(_)) => OnFace::Waits,
                            Err(crate::plane::Stop::Not(placed)) => OnFace::Placed(placed),
                        }
                    }
                },
                // A plane that names an element of the model is placed in the rounds, once
                // the solids that element can be in are built; one that names only origin
                // planes and planes is placed now, from those.
                Operation::Plane { method, reversed } => match frames.get(&feature.id) {
                    Some(placed) => OnFace::Placed(placed.clone()),
                    None if crate::plane::names_elements(method) => OnFace::Waits,
                    None => {
                        let mut found = PlannedPlanes {
                            document,
                            features: &plan.features,
                        };
                        match crate::plane::place(&feature.id, method, *reversed, &mut found) {
                            Ok(at) => OnFace::Placed(Placed::Plane(at)),
                            Err(crate::plane::Stop::Waits(_)) => OnFace::Waits,
                            Err(crate::plane::Stop::Not(placed)) => OnFace::Placed(placed),
                        }
                    }
                },
                _ => OnFace::No,
            };
            let planes = feature
                .operation
                .planes()
                .into_iter()
                .filter_map(|(_, plane)| document.place(plane))
                .collect();
            plan.features.push(Planned {
                id: feature.id.clone(),
                steps: own,
                tools,
                uses,
                naming,
                naming_key,
                sketch,
                sweeps,
                planes,
                on_face,
                refused,
                check: match feature.operation.made() {
                    // Its inputs as it builds on them, so its refusal names those.
                    Made::Boolean(op) => match stands.as_slice() {
                        [(_, Some(b)), (_, Some(t))] => {
                            match (features.get(*b), features.get(*t)) {
                                (Some(base), Some(tool)) => Some(Check::Boolean {
                                    op,
                                    base: base.id.clone(),
                                    tool: tool.id.clone(),
                                }),
                                _ => None,
                            }
                        }
                        _ => None,
                    },
                    Made::Pattern(_) => pattern_check.map(Check::Pattern),
                    Made::Hole => hole_check.map(Check::Hole),
                    _ => plan.checks_of.remove(&feature.id).map(Check::SketchFeature),
                },
                suppressed: false,
            });
            // Which features each step serves, which checks its result decides, and what
            // uses what.
            let index = plan.features.len() - 1;
            plan.dependants.push(Vec::new());
            if let Some(planned) = plan.features.last() {
                // A sketch whose face isn't resolved yet waits, and so does what's made from
                // one that waits.
                let waits = matches!(planned.on_face, OnFace::Waits)
                    || planned.waits_on().any(|u| plan.waits.contains(u));
                if waits {
                    plan.waits.insert(index);
                }
                for &u in planned.waits_on() {
                    if let Some(users) = plan.dependants.get_mut(u) {
                        users.push(index);
                    }
                }
                for key in &planned.steps {
                    plan.owners.entry(*key).or_default().push(index);
                }
                if planned.check.is_some() {
                    let base = planned
                        .uses
                        .first()
                        .and_then(|&b| plan.features.get(b))
                        .and_then(Planned::key);
                    // A pattern's every step, each judged on the one before.
                    let own: Vec<Key> = match planned.check {
                        Some(Check::Pattern(_)) => planned.steps.clone(),
                        _ => planned.key().into_iter().collect(),
                    };
                    for key in own.into_iter().chain(base) {
                        plan.judged_by.entry(key).or_default().push(index);
                    }
                }
            }
        }
        plan
    }

    /// The steps of `feature`, a pad, pocket, revolve, or groove of type `kind` (the next
    /// feature planned), whose base is `uses` (if it has one), its sketch solved in
    /// `swept` (design S3): the checks its solved sketch must pass before any kernel step
    /// (S5, S6), then its faces, its sweep, and, with a base, its fuse or cut.
    fn sketch_feature(
        &mut self,
        document: &Checked,
        feature: &crate::document::Feature,
        kind: SketchFeature,
        uses: &[usize],
        swept: &BTreeMap<FeatureId, Swept>,
    ) -> SketchFeaturePlan {
        let operation = &feature.operation;
        // A sketch that didn't solve blocks it; one that made no profile fails it.
        let Some((sketch, solved)) = operation
            .sketch()
            .and_then(|sketch| swept.get(sketch).map(|solved| (sketch, solved)))
        else {
            return SketchFeaturePlan::Waits;
        };
        let profile = match &solved.profile {
            Ok(profile) => profile,
            Err(refused) => {
                return SketchFeaturePlan::Refused(crate::sketch_feature::unprofiled(
                    &feature.id,
                    kind,
                    sketch,
                    refused,
                ));
            }
        };
        if let Err(error) = crate::sketch_feature::check_regions(&feature.id, kind, sketch, profile)
        {
            return SketchFeaturePlan::Refused(error);
        }
        let mut axis = None;
        if matches!(kind, SketchFeature::Revolve | SketchFeature::Groove) {
            let checked =
                crate::sketch_feature::check_axis(document, &feature.id, &solved.solution, profile);
            match checked {
                Ok(line) => axis = Some((line.origin, line.direction)),
                Err(error) => return SketchFeaturePlan::Refused(error),
            }
        }
        // The sketch's plane as resolved: an origin plane's, or its face's frame. A sketch on
        // a face not resolved yet, or whose face couldn't be, makes it wait or blocks it.
        let Some(plane) = document
            .place(sketch)
            .and_then(|at| self.features.get(at))
            .and_then(|planned| planned.plane(&profile.plane))
        else {
            return SketchFeaturePlan::Waits;
        };
        // A helix is checked on its plane, which its steepness's box is taken in.
        let mut helix = None;
        if matches!(kind, SketchFeature::Helix | SketchFeature::HelixCut) {
            match crate::helix::check(document, &feature.id, &solved.solution, profile, plane) {
                Ok(checked) => helix = Some(checked),
                Err(error) => return SketchFeaturePlan::Refused(error),
            }
        }
        // A sweep's path, read from its sketch and placed against the profile (§7).
        let mut along = None;
        if matches!(kind, SketchFeature::Sweep | SketchFeature::SweepCut) {
            match self.path(document, feature, profile, plane, swept) {
                PathPlan::Placed(placed) => {
                    let (naming, placed, orientation) = *placed;
                    along = Some((naming, (placed, orientation)));
                }
                PathPlan::Refused(error) => return SketchFeaturePlan::Refused(error),
                PathPlan::Waits => return SketchFeaturePlan::Waits,
            }
        }
        // The base's solid, if it has one: a base that can't be planned has failed, and
        // blocks it.
        let base = match uses.first() {
            Some(&b) => match self.features.get(b).and_then(Planned::key) {
                Some(key) => Some((b, key)),
                None => return SketchFeaturePlan::Waits,
            },
            None => None,
        };
        let faces = self.add(Step::Faces(Arc::new(profile.faces(plane))), &feature.id);
        let mut path_naming = None;
        let step = match (helix, along) {
            (Some(helix), _) => helix_step(plane, &helix, faces),
            (None, Some((naming, (placed, orientation)))) => {
                path_naming = Some(naming);
                Step::Sweep {
                    faces,
                    path: Arc::new(placed.path),
                    orientation,
                    placement: placed.placement,
                }
            }
            (None, None) => {
                match prism_or_revolution_step(feature, plane, axis, faces, base.map(|b| b.1)) {
                    Ok(step) => step,
                    Err(error) => return SketchFeaturePlan::Refused(error),
                }
            }
        };
        let sweep = self.add(step, &feature.id);
        let mut steps = vec![faces, sweep];
        if let Some((b, base)) = base {
            let op = if kind.adds() {
                BooleanOp::Fuse
            } else {
                BooleanOp::Cut
            };
            let key = self.add(
                Step::Boolean {
                    op,
                    base,
                    tool: sweep,
                },
                &feature.id,
            );
            if let Some(base_id) = self.feature_id(b).cloned() {
                self.checks_of.insert(
                    feature.id.clone(),
                    SketchFeatureCheck {
                        feature: feature.id.clone(),
                        kind: kind.into(),
                        base: base_id,
                    },
                );
            }
            steps.push(key);
        }
        let mut naming = SketchFeatureNaming::of(kind, sketch, profile, faces);
        naming.path = path_naming;
        SketchFeaturePlan::Steps(steps, Arc::new(naming))
    }

    /// The path of `feature`, a sweep or sweep cut whose profile, `profile`, is its sketch's
    /// on `plane` (as resolved), its path's sketch solved in `swept`
    /// (docs/ports/sweep.md, §7): that sketch's curves read as one chain
    /// (`profile::chain`), its plane as resolved, and the chain placed against the
    /// profile's region (`path::place`) as its orientation says, with what its names come
    /// from; or why it can't be, or that it waits on its sketch's solve or plane.
    fn path(
        &self,
        document: &Checked,
        feature: &crate::document::Feature,
        profile: &Profile,
        plane: silico_protocol::SketchPlane,
        swept: &BTreeMap<FeatureId, Swept>,
    ) -> PathPlan {
        let (Operation::Sweep {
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
        }) = &feature.operation
        else {
            return PathPlan::Refused(
                silico_bug("a sweep's path was planned for another feature")
                    .with_feature(feature.id.as_str()),
            );
        };
        // A path sketch that didn't solve blocks it.
        let Some(solved) = swept.get(path) else {
            return PathPlan::Waits;
        };
        let Some(Operation::Sketch(drawn)) = document.feature(path).ok().map(|f| &f.operation)
        else {
            return PathPlan::Refused(
                silico_bug("a sweep's path isn't a sketch, which the gate refuses")
                    .with_feature(feature.id.as_str()),
            );
        };
        let sweeping = crate::path::Sweeping {
            feature: &feature.id,
            profile: sketch,
            path,
        };
        let word = feature.operation.type_name().replace('_', " ");
        let chain = match crate::profile::chain(&feature.id, drawn, &solved.solution) {
            Ok(chain) => chain,
            Err(refused) => {
                return PathPlan::Refused(crate::path::unchained(sweeping, &word, drawn, &refused));
            }
        };
        // The path's plane as resolved: a sketch on a face not placed yet makes it wait.
        let Some(path_plane) = document
            .place(path)
            .and_then(|at| self.features.get(at))
            .and_then(|planned| planned.plane(&chain.plane))
        else {
            return PathPlan::Waits;
        };
        let Some(region) = profile.regions.first() else {
            return PathPlan::Refused(
                silico_bug("a sweep's profile has no region, which its profile refuses")
                    .with_feature(feature.id.as_str()),
            );
        };
        let orientation = orientation.kernel();
        match crate::path::place(sweeping, &chain, path_plane, plane, region, orientation) {
            Ok(placed) => {
                let naming = PathNaming::of(path, &placed);
                PathPlan::Placed(Box::new((naming, placed, orientation)))
            }
            Err(error) => PathPlan::Refused(error),
        }
    }

    /// The steps of `feature`, a loft or loft cut (the next feature planned, `adds` for a
    /// loft), whose base is `uses` (if it has one; a loft cut's always), its sections solved
    /// in `swept` (docs/ports/loft.md, section 7): each section read and judged, and the
    /// sections matched, before any kernel step ([`crate::loft_sections::read`]), then each
    /// face section's faces as the matching sent them, the loft, and, with a base, its fuse
    /// or cut.
    fn loft(
        &mut self,
        document: &Checked,
        feature: &crate::document::Feature,
        adds: bool,
        uses: &[usize],
        swept: &BTreeMap<FeatureId, Swept>,
    ) -> LoftPlan {
        let (Operation::Loft {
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
        }) = &feature.operation
        else {
            return LoftPlan::Refused(
                silico_bug("a loft's plan was asked of another feature")
                    .with_feature(feature.id.as_str()),
            );
        };
        // Every section solved, drawn, and on its plane as resolved: one that isn't blocks
        // it, or makes it wait for its round.
        let mut inputs = Vec::with_capacity(sections.len());
        for sketch in sections {
            let Some(solved) = swept.get(sketch) else {
                return LoftPlan::Waits;
            };
            let Some(drawn) = document
                .feature(sketch)
                .ok()
                .and_then(|f| match &f.operation {
                    Operation::Sketch(drawn) => Some(drawn),
                    _ => None,
                })
            else {
                return LoftPlan::Waits;
            };
            let Some(plane) = document
                .place(sketch)
                .and_then(|at| self.features.get(at))
                .and_then(|planned| planned.plane(&drawn.plane))
            else {
                return LoftPlan::Waits;
            };
            inputs.push(crate::loft_sections::Input {
                sketch,
                drawn,
                plane,
                solution: &solved.solution,
                profile: solved.profile.as_deref().map_err(|refused| &**refused),
            });
        }
        let word = feature.operation.type_name();
        let read = match crate::loft_sections::read(&feature.id, word, *closed, &inputs) {
            Ok(read) => read,
            Err(error) => return LoftPlan::Refused(error),
        };
        // The base's solid, if it has one: a base that can't be planned has failed, and
        // blocks it.
        let base = match uses.first() {
            Some(&b) => match self.features.get(b).and_then(Planned::key) {
                Some(key) => Some((b, key)),
                None => return LoftPlan::Waits,
            },
            None => None,
        };
        let mut steps = Vec::new();
        let mut sent = Vec::with_capacity(read.matched.len());
        let mut named = Vec::with_capacity(read.matched.len());
        for ((matched, read), sketch) in read.matched.iter().zip(&read.read).zip(sections) {
            match (matched, read) {
                (
                    crate::loft::Matched::Face {
                        regions,
                        outer_from,
                        hole_from,
                        outer_starts,
                        hole_starts,
                        ..
                    },
                    crate::loft_sections::Read::Face { outer, hole },
                ) => {
                    let faces = self.add(Step::Faces(Arc::new(regions.clone())), &feature.id);
                    steps.push(faces);
                    sent.push(LoftInput::Faces(faces));
                    // Each piece sent, by the drawn curve it is of and where it starts.
                    let pieces =
                        |from: &[usize], starts: &[crate::loft::Start], ids: &[ElementId]| {
                            from.iter()
                                .zip(starts)
                                .map(|(&f, start)| {
                                    Some(crate::naming::LoftPiece {
                                        curve: ids.get(f)?.clone(),
                                        column: start.column,
                                        corner: start.corner.clone(),
                                    })
                                })
                                .collect::<Option<Vec<_>>>()
                        };
                    let (Some(outer), Some(hole)) = (
                        pieces(outer_from, outer_starts, outer),
                        pieces(hole_from, hole_starts, hole),
                    ) else {
                        return LoftPlan::Refused(
                            silico_bug("a loft's matching sent a piece of no curve of its section")
                                .with_feature(feature.id.as_str()),
                        );
                    };
                    named.push(crate::naming::LoftSection {
                        sketch: sketch.clone(),
                        shape: crate::naming::LoftShape::Face { outer, hole },
                    });
                }
                (crate::loft::Matched::Point(at), crate::loft_sections::Read::Point(point)) => {
                    sent.push(LoftInput::Point(at.map(plus_zero)));
                    named.push(crate::naming::LoftSection {
                        sketch: sketch.clone(),
                        shape: crate::naming::LoftShape::Point(point.clone()),
                    });
                }
                _ => {
                    return LoftPlan::Refused(
                        silico_bug("a loft's section was matched as another kind than it was read")
                            .with_feature(feature.id.as_str()),
                    );
                }
            }
        }
        let loft = self.add(
            Step::Loft {
                sections: sent.into(),
                ruled: *ruled,
                closed: *closed,
            },
            &feature.id,
        );
        steps.push(loft);
        if let Some((b, base)) = base {
            let op = if adds {
                BooleanOp::Fuse
            } else {
                BooleanOp::Cut
            };
            let key = self.add(
                Step::Boolean {
                    op,
                    base,
                    tool: loft,
                },
                &feature.id,
            );
            if let Some(base_id) = self.feature_id(b).cloned() {
                self.checks_of.insert(
                    feature.id.clone(),
                    SketchFeatureCheck {
                        feature: feature.id.clone(),
                        kind: crate::sketch_feature::Sketched::Loft { adds },
                        base: base_id,
                    },
                );
            }
            steps.push(key);
        }
        let operation = if adds { OpCode::Loft } else { OpCode::LoftCut };
        LoftPlan::Steps(
            steps,
            Arc::new(LoftNaming::of(operation, named, *ruled, *closed)),
        )
    }

    /// The steps of `feature`, a hole (the next feature planned), whose base is `uses`, its
    /// sketch solved in `swept` (docs/ports/hole.md, 7.3 and 7.4): its points, in ID order,
    /// each placed in 3D on the sketch's plane as resolved, refused if two are at one place;
    /// its section on the frame at its first point, its x the sketch's and its y the hole's
    /// direction (−n, or n `reversed`), drawn now for a blind hole and, through all, once its
    /// base is measured; their revolution a whole turn about the frame's y, the tool; and the
    /// cut of the tool and a copy of it at each other point from its base. With how its
    /// elements are named, and what its result is checked for.
    fn hole(
        &mut self,
        document: &Checked,
        feature: &crate::document::Feature,
        uses: &[usize],
        swept: &BTreeMap<FeatureId, Swept>,
    ) -> HolePlan {
        let Operation::Hole {
            sketch,
            diameter,
            head,
            extent,
            ..
        } = &feature.operation
        else {
            return HolePlan::Refused(
                silico_bug("a hole's plan was asked of another feature")
                    .with_feature(feature.id.as_str()),
            );
        };
        // A sketch that didn't solve blocks it.
        let Some(solved) = swept.get(sketch) else {
            return HolePlan::Waits;
        };
        let Some(drawn) = document
            .feature(sketch)
            .ok()
            .and_then(|f| match &f.operation {
                Operation::Sketch(drawn) => Some(drawn),
                _ => None,
            })
        else {
            return HolePlan::Waits;
        };
        // Its base's solid: one that can't be planned has failed, and blocks it.
        let Some((b, base)) = uses.first().and_then(|&b| {
            self.features
                .get(b)
                .and_then(Planned::key)
                .map(|key| (b, key))
        }) else {
            return HolePlan::Waits;
        };
        // The sketch's plane as resolved: an origin plane's, or its face's frame.
        let Some(plane) = document
            .place(sketch)
            .and_then(|at| self.features.get(at))
            .and_then(|planned| planned.plane(&drawn.plane))
        else {
            return HolePlan::Waits;
        };
        let ids = crate::hole::hole_points(drawn);
        let mut placed = Vec::with_capacity(ids.len());
        for id in &ids {
            let Some(at) = solved.solution.point(id) else {
                return HolePlan::Refused(
                    silico_bug("a hole's point isn't in its sketch's solve")
                        .with_feature(feature.id.as_str()),
                );
            };
            placed.push((*id, at, plane.place(at)));
        }
        if let Some(error) = crate::hole::coincident(&feature.id, sketch, &placed)
            .or_else(|| crate::hole::too_far(&feature.id, sketch, &placed))
        {
            return HolePlan::Refused(error);
        }
        let Some(&(_, _, first)) = placed.first() else {
            // A sketch with no point a hole goes at: the rebuild's to refuse, not the gate's,
            // so the sketch can be edited through it (section 7.5).
            return HolePlan::Refused(
                crate::hole::no_point(sketch.as_str(), drawn)
                    .map(|refusal| refusal.into_error(feature.id.as_str()))
                    .unwrap_or_else(|| {
                        silico_bug("a hole has points but none was placed")
                            .with_feature(feature.id.as_str())
                    }),
            );
        };
        let n = plane.normal();
        let direction = if extent.reversed() { n } else { n.map(|c| -c) }.map(plus_zero);
        let frame = silico_protocol::FaceFrame {
            origin: first.map(plus_zero),
            x: plane.x_axis(),
            y: direction,
        };
        if let Err(invalid) = frame.check() {
            return HolePlan::Refused(
                Error::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "hole {}'s first point can't be drilled from: {}",
                        feature.id, invalid.message
                    ),
                )
                .with_feature(feature.id.as_str())
                .with_parameter("sketch")
                .with_suggestion("move the sketch's points nearer the model's origin"),
            );
        }
        let base_id = self.feature_id(b).cloned();
        let faces = match *extent {
            HoleExtent::Blind {
                depth, drill_point, ..
            } => {
                let section = crate::hole::section(
                    *diameter,
                    *head,
                    crate::hole::End::Blind { depth, drill_point },
                );
                Step::Faces(Arc::new(
                    section.faces(silico_protocol::SketchPlane::Face(frame)),
                ))
            }
            HoleExtent::ThroughAll { .. } => {
                let Some(base_feature) = base_id.clone() else {
                    return HolePlan::Waits;
                };
                Step::HoleThrough {
                    feature: feature.id.clone(),
                    base_feature,
                    base,
                    frame,
                    diameter: *diameter,
                    head: *head,
                    // Each point's place is `SketchPlane::place`'s, a zero of either sign
                    // as +0, so no corner is −0, and the key's bits of a box are its place's.
                    points_box: placed.iter().fold(
                        [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]],
                        |[low, high], &(_, _, at)| {
                            [
                                std::array::from_fn(|k| low[k].min(at[k])),
                                std::array::from_fn(|k| high[k].max(at[k])),
                            ]
                        },
                    ),
                }
            }
        };
        let (curves, vertices) = crate::hole::roles(*head, *extent);
        let faces = self.add(faces, &feature.id);
        let tool = self.add(
            Step::Revolution {
                faces,
                origin: frame.origin,
                direction,
                start: 0.0,
                angle: silico_protocol::radians(360.0),
            },
            &feature.id,
        );
        let offsets: Arc<[[f64; 3]]> = placed
            .iter()
            .skip(1)
            .map(|&(_, _, at)| silico_protocol::vec3::sub(at, first).map(plus_zero))
            .collect();
        let cut = self.add(
            Step::HoleCut {
                base,
                tool,
                offsets,
            },
            &feature.id,
        );
        let naming = HoleNaming {
            sketch: sketch.clone(),
            points: ids.into_iter().cloned().collect(),
            curves,
            vertices,
        };
        let check = base_id.map(|base| HoleCheck {
            feature: feature.id.clone(),
            base,
        });
        HolePlan::Steps(vec![faces, tool, cut], Arc::new(naming), check)
    }

    /// The steps of `feature`, a linear pattern, polar pattern, or mirror of type `kind`
    /// (the next feature planned), on its base at `base` (its effective base), by place
    /// (docs/design/m6.0-patterns.md, section 2.4): one step for each original, in timeline
    /// order, each on the one before, its tool the original's sweep step, reused, never
    /// rebuilt; or one for the base's whole solid, its tool the base's result; or, placing
    /// no copy, the identity, one step that passes its base through. With the features it
    /// uses (its base, then its originals in timeline order), the originals' faces and sweep
    /// steps its names are read from, how its elements are named, and what its result is
    /// checked for. A base or an original that can't be planned leaves it no steps: it's
    /// blocked on that.
    fn pattern(
        &mut self,
        document: &Checked,
        feature: &crate::document::Feature,
        kind: PatternFeature,
        base: Option<usize>,
    ) -> PatternPlan {
        let operation = &feature.operation;
        let features = &document.document().features;
        // The originals, in timeline order, whatever order `copies.features` lists them in.
        let mut originals: Vec<usize> = operation
            .originals()
            .iter()
            .filter_map(|id| document.place(id))
            .collect();
        originals.sort_unstable();
        originals.dedup();
        let mut planned = PatternPlan {
            steps: Vec::new(),
            uses: base.into_iter().chain(originals.iter().copied()).collect(),
            tools: Vec::new(),
            naming: None,
            check: None,
        };
        // The gate has checked the base is an earlier feature with something unsuppressed up
        // its chain, so it's planned; one whose steps couldn't be blocks this.
        let Some(b) = base else {
            return planned;
        };
        // A mirror about a plane feature mirrors about the plane as it's placed: one that
        // isn't placed yet, or can't be, leaves it no steps (it waits, or is blocked, on it).
        let plane = match operation {
            Operation::Mirror {
                plane: PlaneReference::Feature(plane),
                ..
            } => match placing_of(document, &self.features, plane) {
                Ok(at) => Some(at),
                Err(_) => return planned,
            },
            _ => None,
        };
        let (Some(base_key), Some(base_naming)) = (
            self.features.get(b).and_then(Planned::key),
            self.features.get(b).and_then(|p| p.naming_key),
        ) else {
            return planned;
        };
        // Each original's sweep (its tool) and faces, and its naming and kind.
        let mut tools = Vec::with_capacity(originals.len());
        for &o in &originals {
            let (Some(original), Some(made)) = (self.features.get(o), features.get(o)) else {
                return planned;
            };
            // A sweep's tool is its sweep; a hole's its revolution at its first point, each
            // other point's hole a copy of it moved from there (its cut's moves) first.
            let tool = match (
                &original.naming,
                original.steps.as_slice(),
                made.operation.made(),
            ) {
                (
                    Some(Naming::SketchFeature(naming)),
                    [faces, sweep, ..],
                    Made::SketchFeature(sweeps),
                ) => (
                    original.id.clone(),
                    OriginalNaming::SketchFeature(Arc::clone(naming)),
                    vec![*faces],
                    *sweep,
                    if sweeps.adds() {
                        CopiesOp::Fuse
                    } else {
                        CopiesOp::Cut
                    },
                    Arc::<[[f64; 3]]>::from([]),
                ),
                (Some(Naming::Hole(naming)), [faces, turned, cut], Made::Hole) => {
                    let Some(Step::HoleCut { offsets, .. }) = self.steps.get(cut) else {
                        return planned;
                    };
                    (
                        original.id.clone(),
                        OriginalNaming::Hole(Arc::clone(naming)),
                        vec![*faces],
                        *turned,
                        CopiesOp::Cut,
                        Arc::clone(offsets),
                    )
                }
                // A loft's tool is its loft, made of each face section's faces.
                (Some(Naming::Loft(naming)), steps, Made::Loft { adds }) => {
                    let faces = naming
                        .sections
                        .iter()
                        .filter(|s| matches!(s.shape, crate::naming::LoftShape::Face { .. }))
                        .count();
                    let (Some(made), Some(&loft)) = (steps.get(..faces), steps.get(faces)) else {
                        return planned;
                    };
                    (
                        original.id.clone(),
                        OriginalNaming::Loft(Arc::clone(naming)),
                        made.to_vec(),
                        loft,
                        if adds { CopiesOp::Fuse } else { CopiesOp::Cut },
                        Arc::<[[f64; 3]]>::from([]),
                    )
                }
                _ => return planned,
            };
            tools.push(tool);
        }
        // What decides the placements, but which input is copied: the base feature's naming
        // key and each reference as written, a word or a name alike, then the integers.
        let mut digest = Sha256::new();
        digest.update(base_naming.0);
        for (field, text) in crate::pattern::references(operation) {
            for part in [field.as_str(), text] {
                digest.update((part.len() as u64).to_be_bytes());
                digest.update(part.as_bytes());
            }
        }
        digest.update(crate::pattern::values(operation).as_bytes());
        // A mirror about a plane: the plane's normal and offset, by their bits, so an edit that
        // moves the plane moves the key (docs/ports/construction-planes.md, section 7.4). A
        // mirror about an origin plane or a face hashes nothing more.
        if let Some(at) = plane {
            digest.update(b"\nplane");
            for c in at.normal.into_iter().chain([at.offset]) {
                digest.update(c.to_bits().to_be_bytes());
            }
        }
        let instances: Arc<[Instance]> = crate::pattern::placed(operation).into();
        let index = self.features.len();
        let values = |copied: &str, step: usize| -> [u8; 32] {
            let mut digest = digest.clone();
            digest.update(format!("\n{copied} {step}").as_bytes());
            digest.finalize().into()
        };
        let pattern_step = PatternStep {
            feature: index,
            base: b,
            instances: Arc::clone(&instances),
            befores: Arc::from([]),
            plane,
        };
        if instances.is_empty() {
            // The identity: no copy placed, its references still resolved and checked.
            let key = self.add(
                Step::Copies {
                    base: base_key,
                    tool: None,
                    op: CopiesOp::Fuse,
                    copies: 0,
                    values: values("identity", 0),
                },
                &feature.id,
            );
            self.patterns.insert(key, pattern_step);
            planned.steps.push(key);
            planned.naming = Some(Naming::Pattern(Arc::new(PatternNaming {
                operation: kind.into(),
                steps: Vec::new(),
            })));
            return planned;
        }
        let mut copies = Vec::new();
        let mut checked = Vec::new();
        let mut on = base_key;
        if operation
            .copies()
            .is_some_and(|c| *c == crate::document::Copies::Solid)
        {
            let key = self.add(
                Step::Copies {
                    base: base_key,
                    tool: Some(base_key),
                    op: CopiesOp::Fuse,
                    copies: instances.len(),
                    values: values("S", 0),
                },
                &feature.id,
            );
            self.patterns.insert(key, pattern_step);
            planned.steps.push(key);
            copies.push(CopyNaming {
                copied: Copied::Solid,
                original: None,
                instances: Arc::clone(&instances),
            });
            checked.push(CheckedStep {
                original: None,
                op: CopiesOp::Fuse,
                instances: Arc::clone(&instances),
                points: Arc::from([]),
            });
        } else {
            for (step, (id, naming, faces, sweep, op, befores)) in tools.into_iter().enumerate() {
                // A hole's step copies each of its holes in every instance, and its key holds
                // their moves from the first, which a sweep's step hasn't (its key as it was).
                let values = if befores.is_empty() {
                    values("C", step)
                } else {
                    let mut digest = Sha256::new();
                    digest.update(values("H", step));
                    for before in befores.iter().flatten() {
                        digest.update(before.to_bits().to_be_bytes());
                    }
                    digest.finalize().into()
                };
                let key = self.add(
                    Step::Copies {
                        base: on,
                        tool: Some(sweep),
                        op,
                        copies: instances.len() * (1 + befores.len()),
                        values,
                    },
                    &feature.id,
                );
                self.patterns.insert(
                    key,
                    PatternStep {
                        befores: Arc::clone(&befores),
                        ..pattern_step.clone()
                    },
                );
                planned.steps.push(key);
                planned.tools.extend(faces.into_iter().chain([sweep]));
                let points: Arc<[ElementId]> = match &naming {
                    OriginalNaming::Hole(hole) => Arc::from(hole.points.as_slice()),
                    OriginalNaming::SketchFeature(_) | OriginalNaming::Loft(_) => Arc::from([]),
                };
                copies.push(CopyNaming {
                    copied: Copied::Tool,
                    original: Some((id.clone(), naming)),
                    instances: Arc::clone(&instances),
                });
                checked.push(CheckedStep {
                    original: Some(id),
                    op,
                    instances: Arc::clone(&instances),
                    points,
                });
                on = key;
            }
        }
        planned.naming = Some(Naming::Pattern(Arc::new(PatternNaming {
            operation: kind.into(),
            steps: copies,
        })));
        planned.check = self.feature_id(b).cloned().map(|base| {
            Arc::new(PatternCheck {
                kind,
                feature: feature.id.clone(),
                base,
                steps: checked,
            })
        });
        planned
    }

    /// Whether feature `i`'s result passes its check ([`Check`]), from what `done` holds:
    /// yes, no, or not yet known (its solid, or its base's, not yet built or measured). A
    /// feature with no check: yes. The verdict is a function of the step's key alone (its
    /// result and its base's), the same for every feature sharing it; `model` words each
    /// feature's own refusal.
    fn verdict(&self, i: usize, done: &BTreeMap<Key, StepResult>) -> Option<bool> {
        let planned = self.features.get(i)?;
        let Some(check) = &planned.check else {
            return Some(true);
        };
        if let Check::Pattern(pattern) = check {
            let base = planned
                .uses
                .first()
                .and_then(|&b| self.features.get(b))
                .and_then(Planned::key)?;
            let steps: Option<Vec<&Built>> = std::iter::once(&base)
                .chain(&planned.steps)
                .map(|key| match done.get(key) {
                    Some(Ok(built)) => Some(&**built),
                    _ => None,
                })
                .collect();
            return pattern_holds(pattern, &steps?);
        }
        let built = match done.get(&planned.key()?) {
            Some(Ok(built)) => built,
            _ => return None,
        };
        // The base's measures: a sweep's and a boolean's base is its first input.
        let before = || {
            let base = planned
                .uses
                .first()
                .and_then(|&b| self.features.get(b))
                .and_then(Planned::key)?;
            match done.get(&base) {
                Some(Ok(base)) => measured_of(base),
                _ => None,
            }
        };
        let holds = match check {
            Check::Boolean { op, .. } => {
                if built.history.as_ref().map_or(1, |h| h.result.solids) > 1 {
                    return Some(false);
                }
                Some(crate::sketch_feature::boolean_change_holds(
                    *op,
                    &before()?,
                    &measured_of(built)?,
                ))
            }
            Check::SketchFeature(check) => Some(crate::sketch_feature::result_holds(
                check.kind,
                &before()?,
                &measured_of(built)?,
            )),
            Check::Hole(_) => Some(crate::sketch_feature::hole_result_holds(
                &before()?,
                &measured_of(built)?,
            )),
            // Judged above, every step.
            Check::Pattern(_) => None,
        }?;
        Some(holds && left_no_face(check, built).is_none())
    }

    /// The features refused so far, from `done`, and every feature made from one (its base,
    /// tool, or sketch one, all the way down).
    fn refusals(&self, done: &BTreeMap<Key, StepResult>) -> Refusals {
        let mut refusals = Refusals::default();
        for (i, planned) in self.features.iter().enumerate() {
            let after = planned.waits_on().any(|u| refusals.dead.contains(u));
            let refused = self.verdict(i, done) == Some(false);
            if refused {
                refusals.refused.insert(i);
            }
            if after || refused {
                refusals.dead.insert(i);
            }
        }
        refusals
    }

    /// Each feature's state as a round's plan finds it, by place (a suppressed feature's
    /// is never read): from the results `done` holds (kept, read from the cache, or carried
    /// from the rounds before), the steps `doomed` (an input failed), the sketches `solved`
    /// so far, the features `refusals` holds, and the solids `unmeasured`. As the model words
    /// its outcomes, in timeline order: a sketch is placed, then solved (one whose face isn't
    /// resolved yet is queued); a feature using one that failed, faulted, or was blocked is
    /// blocked; one that waits on a face queued; then its own failure (the plan's refusal, a
    /// check's, a measure's, or its steps' first) if it has one, said once all it uses is
    /// firm (built, its check passed, and all it uses firm) and queued until then, since
    /// the model says blocked if what it uses fails its check; then built once its last step
    /// is made; and otherwise queued. With them, the checks not decided yet, the failures
    /// held, and which features are firm, for the count to go on from ([`Found`]).
    fn states(
        &self,
        done: &BTreeMap<Key, StepResult>,
        doomed: &BTreeSet<Key>,
        solved: &SketchResults,
        refusals: &Refusals,
        unmeasured: &BTreeMap<Key, Error>,
    ) -> Found {
        let mut states: Vec<StepState> = Vec::with_capacity(self.features.len());
        let mut firm: Vec<bool> = Vec::with_capacity(self.features.len());
        let mut unchecked = BTreeSet::new();
        let mut held = BTreeMap::new();
        for (i, planned) in self.features.iter().enumerate() {
            let unbuilt = |u: &usize| {
                matches!(
                    states.get(*u),
                    Some(StepState::Failed | StepState::Faulted | StepState::Blocked)
                )
            };
            let inputs_firm = planned.waits_on().all(|u| firm.get(*u) == Some(&true));
            if planned.check.is_some()
                && self.verdict(i, done).is_none()
                && self.unmeasured_failure(i, done, unmeasured).is_none()
            {
                unchecked.insert(i);
            }
            let state = if planned.suppressed {
                StepState::Queued
            } else if planned.sketch.is_some() && planned.waits_on().any(unbuilt) {
                // A sketch on a plane that isn't placed.
                StepState::Blocked
            } else if let Some(key) = planned.sketch {
                match (&planned.on_face, solved.get(&key)) {
                    (OnFace::Waits, _) => StepState::Queued,
                    (OnFace::Placed(Placed::Broken(_)), _) => StepState::Failed,
                    (OnFace::Placed(Placed::Failed(error)), _) => StepState::failed(error),
                    (OnFace::Placed(Placed::Blocked { .. }), _) => StepState::Blocked,
                    // A sketch is placed on a frame, never as a plane: one that is is a bug's,
                    // as `model` says.
                    (OnFace::Placed(Placed::Plane(_)), _) => StepState::Failed,
                    (OnFace::No | OnFace::Placed(Placed::Frame(_)), Some(solved)) => {
                        match &solved.result {
                            Ok(_) => StepState::Built,
                            Err(error) => StepState::failed(error),
                        }
                    }
                    (OnFace::No | OnFace::Placed(Placed::Frame(_)), None) => StepState::Queued,
                }
            } else if planned.waits_on().any(unbuilt) {
                StepState::Blocked
            } else if self.waits.contains(&i) {
                StepState::Queued
            } else if let OnFace::Placed(placed) = &planned.on_face {
                // A plane, placed or not: it has no steps. One placed on a sketch's frame is a
                // bug's, as `model` says.
                match placed {
                    Placed::Plane(_) => StepState::Built,
                    Placed::Frame(_) | Placed::Broken(_) => StepState::Failed,
                    Placed::Failed(error) => StepState::failed(error),
                    Placed::Blocked { .. } => StepState::Blocked,
                }
            } else {
                let own = if let Some(error) = &planned.refused {
                    Some(StepState::failed(error))
                } else if refusals.refused.contains(&i) {
                    Some(StepState::Failed)
                } else if let Some(error) = self.unmeasured_failure(i, done, unmeasured) {
                    Some(StepState::failed(error))
                } else {
                    planned.steps.iter().find_map(|key| match done.get(key) {
                        Some(Err(error)) => Some(StepState::failed(error)),
                        _ => None,
                    })
                };
                match (own, planned.steps.last().map(|key| done.get(key))) {
                    (Some(state), _) if inputs_firm => state,
                    // The plan's refusal is the count's to say, from the plan, once all it
                    // uses is firm; any other failure is held for it.
                    (Some(state), _) => {
                        if planned.refused.is_none() {
                            held.insert(i, state);
                        }
                        StepState::Queued
                    }
                    _ if planned.steps.iter().any(|key| doomed.contains(key)) => StepState::Blocked,
                    (None, Some(Some(Ok(_)))) => StepState::Built,
                    (None, _) => StepState::Queued,
                }
            };
            firm.push(state == StepState::Built && inputs_firm && !unchecked.contains(&i));
            states.push(state);
        }
        Found {
            states,
            unchecked,
            held,
            firm,
        }
    }

    /// The features whose checks the result (or measure) of `key`, now that `done` holds it,
    /// has passed.
    fn passed(&self, key: &Key, done: &BTreeMap<Key, StepResult>) -> Vec<usize> {
        self.judged_by
            .get(key)
            .into_iter()
            .flatten()
            .copied()
            .filter(|&f| self.verdict(f, done) == Some(true))
            .collect()
    }

    /// The features whose checks the measure of `key` decided they fail for want of a
    /// measure ([`unmeasured_failure`](Self::unmeasured_failure)), each with its state.
    fn unmeasured_failures(
        &self,
        key: &Key,
        done: &BTreeMap<Key, StepResult>,
        unmeasured: &BTreeMap<Key, Error>,
    ) -> Vec<(usize, StepState)> {
        self.judged_by
            .get(key)
            .into_iter()
            .flatten()
            .filter_map(|&f| {
                let error = self.unmeasured_failure(f, done, unmeasured)?;
                Some((f, StepState::failed(error)))
            })
            .collect()
    }

    /// What the check of the feature at `i` fails with for want of a measure, as the model
    /// finds it ([`checked`]): a sweep's check, its solid built, and that solid's measure
    /// refused, or else, its solid measured, its base's. None while a measure it needs is
    /// still to come, or if none is refused.
    fn unmeasured_failure<'a>(
        &self,
        i: usize,
        done: &BTreeMap<Key, StepResult>,
        unmeasured: &'a BTreeMap<Key, Error>,
    ) -> Option<&'a Error> {
        let planned = self.features.get(i)?;
        if let Some(Check::Pattern(_)) = &planned.check {
            // Any of its steps' measures refused, once built, or its base's.
            let base = planned
                .uses
                .first()
                .and_then(|&b| self.features.get(b))
                .and_then(Planned::key);
            return base
                .iter()
                .chain(&planned.steps)
                .find_map(|key| match done.get(key) {
                    Some(Ok(_)) => unmeasured.get(key),
                    _ => None,
                });
        }
        let Some(Check::SketchFeature(_) | Check::Hole(_)) = &planned.check else {
            return None;
        };
        let key = planned.key()?;
        let Some(Ok(built)) = done.get(&key) else {
            return None;
        };
        if let Some(error) = unmeasured.get(&key) {
            return Some(error);
        }
        measured_of(built)?;
        let base = planned
            .uses
            .first()
            .and_then(|&b| self.features.get(b))
            .and_then(Planned::key)?;
        unmeasured.get(&base)
    }

    /// Adds to `refusals` the features `key`'s result (or measure) refuses, now that `done`
    /// holds it, and every feature made from one: those it refuses, by index.
    fn judge(
        &self,
        key: &Key,
        done: &BTreeMap<Key, StepResult>,
        refusals: &mut Refusals,
    ) -> Vec<usize> {
        let mut refused = Vec::new();
        for &f in self.judged_by.get(key).into_iter().flatten() {
            if refusals.refused.contains(&f) || self.verdict(f, done) != Some(false) {
                continue;
            }
            refused.push(f);
            refusals.refused.insert(f);
            let mut stack = vec![f];
            while let Some(i) = stack.pop() {
                if refusals.dead.insert(i) {
                    stack.extend(self.dependants.get(i).into_iter().flatten().copied());
                }
            }
        }
        refused
    }

    /// Whether step `key` is to be run: it serves a feature that isn't dead, or a refused
    /// feature that's reported as its own refusal (made from no other refused one), whose
    /// outcome is read from every one of its steps. A refused feature's last step may be
    /// kept or cached without its earlier ones (a cache entry dropped, a write that
    /// failed), so those are built again, as a fresh recompute builds them.
    fn needed(&self, key: &Key, refusals: &Refusals) -> bool {
        self.owners.get(key).is_none_or(|owners| {
            owners.iter().any(|&f| {
                !refusals.dead.contains(&f)
                    || (refusals.refused.contains(&f) && !self.made_from_dead(f, refusals))
            })
        })
    }

    /// Whether feature `i` is made from a dead feature: then it's blocked on it, and its
    /// own steps aren't read.
    fn made_from_dead(&self, i: usize, refusals: &Refusals) -> bool {
        self.features
            .get(i)
            .is_some_and(|planned| planned.waits_on().any(|u| refusals.dead.contains(u)))
    }

    /// The step of a fillet, chamfer, shell, or draft `feature` (the next feature planned), of
    /// its base `base`, by place (its effective base: the feature whose solid stands for the
    /// one it names): its steps, and the features it uses. A draft about a plane feature
    /// drafts about the plane as it's placed: one that isn't placed yet, or can't be, leaves
    /// it no steps (it waits, or is blocked, on it), as a mirror's does.
    fn dress(
        &mut self,
        document: &Checked,
        feature: &crate::document::Feature,
        base: Option<usize>,
        dress_step: DressStep,
    ) -> (Vec<Key>, Vec<usize>) {
        // The gate has checked that the base is an earlier feature, with something
        // unsuppressed up its chain, so it's planned.
        let Some(b) = base else {
            return (Vec::new(), Vec::new());
        };
        let planned = self.features.get(b);
        let (Some(base), Some(naming)) = (
            planned.and_then(Planned::key),
            planned.and_then(|p| p.naming_key),
        ) else {
            return (Vec::new(), vec![b]);
        };
        // The edges it rounds or bevels, or the faces it removes or drafts: every name it
        // stores but a draft's neutral face, which is the draft's plane.
        let names: Vec<ElementName> = feature
            .operation
            .stored_names()
            .filter(|(field, _)| *field != crate::document::NameField::Neutral)
            .map(|(_, name)| name.clone())
            .collect();
        let neutral = match &feature.operation {
            Operation::Draft { neutral, .. } => Some(match neutral {
                PlaneReference::Origin(plane) => PlannedNeutral::Origin(*plane),
                PlaneReference::Face(name) => PlannedNeutral::Face(name.clone()),
                PlaneReference::Feature(plane) => {
                    match placing_of(document, &self.features, plane) {
                        Ok(at) => PlannedNeutral::Plane(plane.clone(), at),
                        Err(_) => return (Vec::new(), vec![b]),
                    }
                }
            }),
            _ => None,
        };
        let digest = dress_digest(naming, &names, neutral.as_ref());
        let (step, stores): (Step, crate::references::Stores) = match dress_step {
            DressStep::Edges(dressing) => (
                Step::Dress {
                    dressing,
                    base,
                    names: digest,
                },
                (crate::document::NameField::Edge, ElementKind::Edge),
            ),
            DressStep::Shell { thickness, join } => (
                Step::Shell {
                    base,
                    names: digest,
                    thickness,
                    join,
                },
                (crate::document::NameField::Removed, ElementKind::Face),
            ),
            DressStep::Draft { angle } => (
                Step::Draft {
                    base,
                    names: digest,
                    angle,
                },
                (crate::document::NameField::Drafted, ElementKind::Face),
            ),
        };
        let key = self.add(step, &feature.id);
        self.dresses.insert(
            key,
            Dress {
                feature: self.features.len(),
                base: b,
                stores,
                names,
                neutral,
            },
        );
        (vec![key], vec![b])
    }

    /// How the feature `id` makes its elements, as [`Name::parse`](crate::naming::Name::parse)
    /// asks it of each feature a name mentions: found in the planned document by its index,
    /// for only the features a fillet's or chamfer's names mention.
    fn maker(&self, id: &FeatureId) -> Option<Maker> {
        let feature = self.document.feature(id).ok()?;
        Maker::of(&feature.operation)
    }

    /// Each step's progress label, by key: the ID and type of the first feature it's
    /// planned for (`4kq2m7vd pad`), its type found by `document`'s index, one lookup a
    /// step, so labelling a long timeline isn't quadratic.
    fn labels(&self, document: &Checked) -> BTreeMap<Key, String> {
        self.first_feature
            .iter()
            .map(|(key, id)| {
                let kind = document
                    .feature(id)
                    .map_or("", |feature| feature.operation.type_name());
                (*key, format!("{id} {kind}"))
            })
            .collect()
    }

    fn add(&mut self, step: Step, feature: &FeatureId) -> Key {
        let key = step.key();
        if self.steps.insert(key, step).is_none() {
            self.order.push(key);
            self.first_feature.insert(key, feature.clone());
        }
        key
    }

    /// What feature `base`'s element map is named from, by index: its map, if `known`
    /// holds it; or its solid, from `done`, and what its inputs' maps are named from, each
    /// alike. So naming it reads only the solids of the features whose maps aren't named
    /// yet: in a chain of fillets, each named as the next is resolved, one or two. Or the
    /// step whose solid it needs, not built yet (a cache can hold a feature's solid
    /// without those it was made from), for the fillet to wait for.
    fn sources(
        &self,
        base: usize,
        done: &BTreeMap<Key, StepResult>,
        known: &NamedMaps,
    ) -> Result<BTreeMap<usize, MapSource>, Key> {
        let mut sources = BTreeMap::new();
        let mut stack = vec![base];
        while let Some(i) = stack.pop() {
            if sources.contains_key(&i) {
                continue;
            }
            // A feature that can't be named (a sketch, or one whose steps couldn't be
            // planned) is left out, and naming what's made from it fails (`map_of`).
            let Some(planned) = self.features.get(i) else {
                continue;
            };
            let (Some(naming), Some(_)) = (planned.naming_key, planned.key()) else {
                continue;
            };
            let named = lock(known).get(&naming).map(Arc::clone);
            if let Some(map) = named {
                sources.insert(i, MapSource::Named(map));
                continue;
            }
            // Every one of its own steps, since a sketch feature's map is named from each
            // (design S3, MA1): the first not built yet is waited for (a cache can hold the
            // last without the others, which the schedule then runs: they're planned).
            let mut steps = Vec::with_capacity(planned.steps.len() + planned.tools.len());
            for key in planned.naming_steps() {
                match done.get(key) {
                    Some(Ok(built)) => steps.push(Arc::clone(built)),
                    // Not built yet, or failed (which blocks the fillet: it never runs).
                    _ => return Err(*key),
                }
            }
            sources.insert(i, MapSource::Built(steps));
            stack.extend(planned.uses.iter().copied());
        }
        Ok(sources)
    }

    /// Feature `j`'s element map, named from `sources` (`Plan::sources`): each map named
    /// already as it is, or named from its feature's history and its inputs' maps (each
    /// named first, in timeline order, and kept in `known`), as a published model names
    /// them.
    fn map_of(
        &self,
        j: usize,
        sources: &BTreeMap<usize, MapSource>,
        known: &NamedMaps,
    ) -> Option<Arc<ElementMap>> {
        let mut named: BTreeMap<usize, Arc<ElementMap>> = BTreeMap::new();
        // Ascending, so each feature comes after those it's made from.
        for (&i, source) in sources.range(..=j) {
            let steps = match source {
                MapSource::Named(map) => {
                    named.insert(i, Arc::clone(map));
                    continue;
                }
                MapSource::Built(steps) => steps,
            };
            let planned = self.features.get(i)?;
            let key = planned.naming_key?;
            // Named meanwhile, by another fillet's step.
            let meanwhile = lock(known).get(&key).map(Arc::clone);
            if let Some(map) = meanwhile {
                named.insert(i, map);
                continue;
            }
            let inputs: Option<Vec<&ElementMap>> = planned
                .uses
                .iter()
                .map(|u| named.get(u).map(Arc::as_ref))
                .collect();
            let map = named_as(
                &planned.id,
                planned.naming.as_ref()?,
                &inputs?,
                steps,
                known,
            )?;
            let map = kept_in(known, key, map);
            named.insert(i, map);
        }
        named.remove(&j)
    }

    /// Feature `i`'s ID.
    fn feature_id(&self, i: usize) -> Option<&FeatureId> {
        self.features.get(i).map(|p| &p.id)
    }

    /// The feature to name for step `key`.
    fn feature(&self, key: &Key) -> &str {
        self.first_feature.get(key).map_or("", FeatureId::as_str)
    }
}

/// Whether `built` could be what `step` makes: no history for a primitive, and for any
/// other step a history of as many inputs as it has ([`Step::history_inputs`]: one for a
/// faces step, which takes no step's result, and one for a through-all prism, whose base
/// only sizes it) that holds together, and, for a sweep of faces, a helix (by its turns), a
/// sweep along a path, and a loft, the raw history kept, pairs and keeps its rule
/// (`History::checked_sweep`, `History::checked_helix`, `History::checked_path_sweep`,
/// `History::checked_loft`), as their readers hold a reply.
fn fits(step: &Step, built: &Built) -> bool {
    // The identity passes its base through, history and all: its base's, whatever its
    // step, which holds together.
    if let Step::Copies { tool: None, .. } = step {
        return built
            .history
            .as_ref()
            .is_none_or(|history| history.validate(history.inputs.len()).is_ok());
    }
    match (step.history_inputs(), &built.history) {
        (0, None) => true,
        (inputs, Some(history)) if inputs > 0 => {
            history.validate(inputs).is_ok()
                && step
                    .sweep_kind()
                    .is_none_or(|kind| history.checked_sweep(kind).is_ok())
                && match step {
                    Step::Helix { whole, part, .. } => history
                        .checked_helix(silico_protocol::helix_turns(*whole, *part))
                        .is_ok(),
                    Step::Sweep { path, .. } => {
                        history.checked_path_sweep(path.is_closed()).is_ok()
                    }
                    Step::Loft { ruled, closed, .. } => {
                        history.checked_loft(*ruled, *closed).is_ok()
                    }
                    _ => true,
                }
        }
        _ => false,
    }
}

/// How much a result knows of its measure, least first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum MeasureKnown {
    Nothing,
    /// Why the kernel refused it, which, for the session, may not last.
    Refused,
    /// Its summary, its description not had (not yet asked, or failed).
    Summary,
    /// Its summary, and why its description was refused or hung, kept.
    Kept,
    /// Its summary, and its description: a kept refusal or hang never replaces it.
    Whole,
}

/// How much `built` knows of its measure.
fn measure_known(built: &Built) -> MeasureKnown {
    match (built.summary(), built.described(), built.measure_refused()) {
        (Some(_), Some(Described::Whole(_)), _) => MeasureKnown::Whole,
        (Some(_), Some(Described::Refused(_)), _) => MeasureKnown::Kept,
        (Some(_), _, _) => MeasureKnown::Summary,
        (None, _, Some(_)) => MeasureKnown::Refused,
        (None, _, None) => MeasureKnown::Nothing,
    }
}

/// Whether a recompute's `result` for a step is kept in place of `kept_now`, what's kept
/// for it: a result, unless what's kept knows more of its measure; a failure, if it follows
/// from the step's values, and nothing kept is a result (a step's result is a function of
/// its key, so a failure beside one was a passing one: a superseded recompute's, say, short
/// of memory, finishing last).
fn replaces(kept_now: Option<&StepResult>, result: &StepResult) -> bool {
    match (kept_now, result) {
        (Some(Ok(old)), Ok(new)) => measure_known(new) >= measure_known(old),
        (_, Ok(_)) => true,
        (Some(Ok(_)), Err(_)) => false,
        (_, Err(error)) => kept(error) || kept_hang(error),
    }
}

/// Whether a step's failure follows from its values, so asking again would fail again.
fn kept(error: &Error) -> bool {
    matches!(
        error.code(),
        ErrorCode::InvalidInput | ErrorCode::KernelFailed | ErrorCode::InvalidResult
    )
}

/// A step whose request hangs, kept for the session ([`kept_if_hung`]): a pattern's copies
/// step (docs/design/m6.0-patterns.md, section 4.2, *A hang kept*), a hole's cut, the same
/// copies request (docs/ports/hole.md, 7.4), a shell's (docs/ports/shell.md, §2: OCCT's
/// intersection join at exactly a fillet's radius never returns), a draft's
/// (docs/ports/draft.md, 7.1), and a helix's sweep (docs/ports/helix.md, section 7.3, *A
/// hang kept*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hang {
    Copies,
    Hole,
    Shell,
    Draft,
    Helix,
}

impl Hang {
    const ALL: [Hang; 5] = [
        Hang::Copies,
        Hang::Hole,
        Hang::Shell,
        Hang::Draft,
        Hang::Helix,
    ];

    /// Why it's kept: the advice its error says, as a description's that hung says
    /// [`HUNG_KEPT`].
    fn why(self) -> &'static str {
        match self {
            Hang::Copies => {
                "making this pattern's copies, or describing what it references, hung, which a \
                 busy machine can cause as well as the shapes; the session keeps that rather \
                 than wait on it at every rebuild"
            }
            Hang::Hole => {
                "cutting this hole's holes hung, which a busy machine can cause as well as the \
                 shapes; the session keeps that rather than wait on it at every rebuild"
            }
            Hang::Shell => {
                "shelling this solid hung, which a busy machine can cause as well as the \
                 shapes; the session keeps that rather than wait on it at every rebuild"
            }
            Hang::Draft => {
                "drafting this solid, or describing its neutral face, hung, which a busy \
                 machine can cause as well as the shapes; the session keeps that rather than \
                 wait on it at every rebuild"
            }
            Hang::Helix => {
                "sweeping this helix hung, which a busy machine can cause as well as the \
                 shapes; the session keeps that rather than wait on it at every rebuild"
            }
        }
    }

    /// What its error suggests: asking again, and what to change if it hangs again.
    fn suggestion(self) -> &'static str {
        match self {
            Hang::Copies => {
                "check with fresh (silico check --fresh) to ask the kernel again; if the copies hang again, lower a count"
            }
            Hang::Hole => {
                "check with fresh (silico check --fresh) to ask the kernel again; if the hole hangs again, change its diameter or head, or drill fewer points at once"
            }
            Hang::Shell => crate::shell::HUNG,
            Hang::Draft => crate::draft::HUNG,
            Hang::Helix => crate::helix::HUNG,
        }
    }
}

/// `error`, a step's request's, kept for the session if it's a hang ([`hung`]): `what`, one
/// of [`Hang`]'s steps (a pattern's copies request or a reference's description, section
/// 4.2, *A hang kept*; a hole's cut; a shell's thick solid; a draft's; a helix's sweep), so
/// an edit downstream of it doesn't hold a worker for the kernel's timeout at every
/// rebuild. Its advice says so, and to check with fresh to ask again. The one rule every
/// step that keeps a hang keeps it by.
fn kept_if_hung(error: Error, what: Hang) -> Error {
    if !hung(&error) {
        return error;
    }
    error
        .with_advice(crate::worker::Advice::TryAgain {
            once_more: false,
            why: what.why().to_owned(),
        })
        .reworded(what.suggestion())
}

/// Whether `error` is a step's hang kept for the session ([`kept_if_hung`]), as a
/// description's is ([`hung`]): never on disk, since a hang isn't a fact about the shape
/// (`cache::lasting`).
fn kept_hang(error: &Error) -> bool {
    error.code() == ErrorCode::WorkerTimeout
        && matches!(
            error.advice(),
            Some(crate::worker::Advice::TryAgain { why, .. })
                if Hang::ALL.iter().any(|hang| why == hang.why())
        )
}

/// Why a description that hung is kept, and that it may not hang again: the advice a read of
/// the solid's elements words as `check` with `fresh` to try it again.
const HUNG_KEPT: &str = "describing this solid hung, which a busy machine can cause as well \
     as the solid; the session keeps that rather than wait on it at every rebuild";

/// Whether `error` is a hang of a worker that had started, which `measure` keeps for the
/// session beside the solid's summary, with [`HUNG_KEPT`] as its advice, as it keeps a
/// refusal for the solid's values ([`kept`]): not asked again until something changes its
/// step (a fresh rebuild asks again). A describe that hangs would likely hang again on the
/// same solid, and each rebuild asking it again would hold a worker for the kernel's
/// timeout (a viewport reading every rebuild would ask it every time). Not on disk: a hang
/// isn't a fact about the shape (`cache::lasting`), so the next session asks once again. A
/// worker that hadn't started (a slow first launch, whose advice is to try again) says
/// nothing about the solid, and is asked again, as a crash is.
fn hung(error: &Error) -> bool {
    error.code() == ErrorCode::WorkerTimeout
        && !matches!(error.advice(), Some(crate::worker::Advice::TryAgain { .. }))
}

/// A job a recompute's threads run: making a step, or measuring a feature's solid.
#[derive(Debug, Clone, Copy)]
enum Job {
    Make(Key),
    Measure(Key),
}

impl Job {
    fn key(self) -> Key {
        match self {
            Job::Make(key) | Job::Measure(key) => key,
        }
    }

    /// What the job does, for its span.
    fn name(self) -> &'static str {
        match self {
            Job::Make(_) => "make",
            Job::Measure(_) => "measure",
        }
    }
}

/// What a job came to.
enum Ran {
    Made(Outcome<Built>),
    /// A fillet's or chamfer's edges that name none of its base's: the first hundred,
    /// each its `reference_broken` error, and how many there are. The step isn't run.
    Unresolved(crate::references::Broken),
    /// The solid, measured: a copy, made outside the schedule's lock.
    Measured(Outcome<Built>),
}

impl Ran {
    /// Logs, at info, why the step failed, if it did: the first broken reference of one it
    /// couldn't run, or its error. A failure is the document's, not the process's, so it's
    /// no warning; the rebuild's result reports it too.
    fn log_failure(&self) {
        let error = match self {
            Ran::Made(Outcome::Done(Err(error))) | Ran::Measured(Outcome::Done(Err(error))) => {
                error
            }
            Ran::Unresolved(broken) => match broken.errors.first() {
                Some(error) => error,
                None => return,
            },
            _ => return,
        };
        error.log("the step failed");
    }
}

/// An error that's a bug in Silico.
fn silico_bug(message: &str) -> Error {
    Error::bug(message)
}

/// What every round of one rebuild shares ([`Engine::run`]): its document, the sketches it
/// solved before its first plan, its generation, its count of steps, what it reads of what's
/// kept, the element maps its features are named with, and the faces placed ahead of their
/// rounds' ends.
#[derive(Clone, Copy)]
struct Rebuild<'a> {
    document: &'a Arc<Checked>,
    first: &'a SolvedFirst,
    generation: Generation,
    progress: &'a StepCounter,
    reads: Reads,
    known: &'a NamedMaps,
    ahead: &'a Mutex<Ahead>,
}

/// The sketches on faces a rebuild has placed ahead of the ends of their rounds
/// ([`Engine::look_ahead`]), so their features' steps run beside the rest of the round
/// rather than after it (docs/ports/attacher.md, *In rounds*: a slow branch a sketch doesn't
/// come from never delays it). A sketch is placed ahead only on a frame, and only once every
/// feature its face's solids are made from has settled: its frame is then the one the end of
/// the round that places it finds, from the same solids, so the rounds, their plans, and the
/// model are as they'd be without it, and a step run ahead is one a later round's plan holds
/// by the same key, which it takes as built. Kept from round to round, so a round's plan
/// for its jobs starts with every frame placed ahead before it.
#[derive(Default)]
struct Ahead {
    /// Each sketch placed ahead, its face's frame (`Placed::Frame`); and each plane placed
    /// ahead, its normal and offset (`Placed::Plane`).
    frames: BTreeMap<FeatureId, Placed>,
    /// The sketches, by place, whose faces were found settled but on no frame (refused,
    /// blocked, or found by a name no solid built from its makers holds): left for the end
    /// of the round that places them, as every refusal is, since a broken name's candidates
    /// are read from every live solid.
    left: BTreeSet<usize>,
}

/// What a look ahead finds of a sketch's face or a plane's references ([`ahead_faces`]).
enum Look {
    /// A sketch placed on this frame, the solids its face can be in settled.
    Frame(silico_protocol::FaceFrame),
    /// A plane placed here, the solids its references are in settled.
    Plane(crate::plane::PlaneAt),
    /// Settled, but on no frame: left for its round's end.
    Left,
    /// Not settled yet: the features, by place, that its face's solids are made from
    /// (those solids themselves among them), to wait for.
    Unsettled(BTreeSet<usize>),
}

/// The sketches on faces a schedule waits on to look ahead again ([`Engine::look_ahead`]),
/// each until every feature its face's solids are made from has settled
/// ([`settled_feature`]).
#[derive(Default)]
struct Watch {
    /// For each sketch, by place, how many of those features haven't settled yet.
    pending: BTreeMap<usize, usize>,
    /// Each of those features not settled yet, by place: the sketches waiting on it.
    unsettled: BTreeMap<usize, Vec<usize>>,
}

impl Watch {
    /// The watch of `sketches`, each with the features it waits on, as `s` has them settled
    /// under `plan`; or none, if one of them has nothing left to wait on (it settled since it
    /// was looked at, and is to be looked at again).
    fn of(s: &Schedule, plan: &Plan, sketches: Vec<(usize, BTreeSet<usize>)>) -> Option<Watch> {
        let mut watch = Watch::default();
        for (sketch, features) in sketches {
            let mut pending = 0;
            for f in features {
                if !settled_feature(plan, f, &s.done, &s.measuring) {
                    pending += 1;
                    watch.unsettled.entry(f).or_default().push(sketch);
                }
            }
            if pending == 0 {
                return None;
            }
            watch.pending.insert(sketch, pending);
        }
        Some(watch)
    }

    /// The features of `plan` whose step `key` just settled in `s`, each counted settled for
    /// the sketches waiting on it if it has: whether any of those sketches has nothing left to
    /// wait on, and is to be looked at again.
    fn settled(s: &mut Schedule, plan: &Plan, key: &Key) -> bool {
        let mut look = false;
        for &f in plan.owners.get(key).into_iter().flatten() {
            if !s.watch.unsettled.contains_key(&f)
                || !settled_feature(plan, f, &s.done, &s.measuring)
            {
                continue;
            }
            for sketch in s.watch.unsettled.remove(&f).unwrap_or_default() {
                if let Some(pending) = s.watch.pending.get_mut(&sketch) {
                    *pending = pending.saturating_sub(1);
                    look |= *pending == 0;
                }
            }
        }
        look
    }
}

/// Whether the feature at `f` of `plan` has settled in a schedule (`done`, its results, and
/// `measuring`, the solids whose measures are still to come): a step of its own failed, or
/// each is built and none is still to be measured. So its outcome is the one the end of its
/// round finds, once all it's made from has settled too. A feature with no steps (a sketch,
/// or one refused or blocked by its plan) has settled as it's planned.
fn settled_feature(
    plan: &Plan,
    f: usize,
    done: &BTreeMap<Key, StepResult>,
    measuring: &BTreeSet<Key>,
) -> bool {
    let Some(planned) = plan.features.get(f) else {
        return true;
    };
    for key in &planned.steps {
        match done.get(key) {
            None => return false,
            Some(Err(_)) => return true,
            Some(Ok(_)) if measuring.contains(key) => return false,
            Some(Ok(_)) => {}
        }
    }
    true
}

/// The features of `plan`, by place, that the features at `from` are made from, all the way
/// up (their bases, tools, originals, and sketches), and those at `from` themselves.
fn made_from(plan: &Plan, from: &BTreeSet<usize>) -> BTreeSet<usize> {
    let mut features = BTreeSet::new();
    let mut stack: Vec<usize> = from.iter().copied().collect();
    while let Some(f) = stack.pop() {
        if !features.insert(f) {
            continue;
        }
        if let Some(planned) = plan.features.get(f) {
            stack.extend(planned.waits_on().copied());
        }
    }
    features
}

/// What a schedule has settled: each step's result, the solids that couldn't be measured,
/// and the fillets' and chamfers' steps whose edges didn't resolve.
#[derive(Clone, Copy)]
struct Results<'a> {
    done: &'a BTreeMap<Key, StepResult>,
    unmeasured: &'a BTreeMap<Key, Error>,
    unresolved: &'a BTreeMap<Key, crate::references::Broken>,
}

/// What a round of a rebuild takes from those before it: its number, from 0, and the
/// results they had, by key, with the solids they couldn't measure, the solids they measured
/// or tried to, and the fillets whose edges didn't resolve: the steps they hold aren't asked
/// again, nor the measures (a measure a worker failed is asked again by the next rebuild,
/// not the next round).
#[derive(Default)]
struct Carried {
    round: usize,
    done: BTreeMap<Key, StepResult>,
    unmeasured: BTreeMap<Key, Error>,
    measured: BTreeSet<Key>,
    unresolved: BTreeMap<Key, crate::references::Broken>,
}

/// A round built ([`Engine::build_round`]): its schedule as it ended, and its plan's keys,
/// its steps' and solves'.
struct Round {
    schedule: Schedule,
    keys: Arc<BTreeSet<Key>>,
}

/// Whether a round that runs `capacity` jobs at once has room for more beside `running` jobs
/// running and `ready` queued for a thread. The steps a look ahead places are queued behind
/// those ready, so a job ready counts as one running does: counted apart, a round whose
/// threads were all busy would still have room on a kernel with more slots than its
/// threads, and be looked ahead for at each sketch's settle.
fn has_room(running: usize, ready: usize, capacity: usize) -> bool {
    running.saturating_add(ready) < capacity
}

/// A recompute's steps in flight.
struct Schedule {
    /// The plan its jobs run by: the round's, or, once sketches' faces are placed ahead of
    /// the round's end ([`Engine::look_ahead`]), the round's with those frames too, which
    /// holds every step of the round's, each the same, and the steps of the features made from
    /// those sketches besides.
    plan: Arc<Plan>,
    /// Results so far: the kept ones it started with, and its own.
    done: BTreeMap<Key, StepResult>,
    /// Steps that can't run, since an input failed (in this recompute, or an earlier one
    /// whose failure was kept): never started, and decided blocked or failed from `done`.
    doomed: BTreeSet<Key>,
    /// For each step not yet run, how many of its inputs aren't built yet.
    waiting: BTreeMap<Key, usize>,
    /// The steps that use each step.
    users: BTreeMap<Key, Vec<Key>>,
    ready: VecDeque<Job>,
    /// Features' solids that couldn't be measured, by their steps' keys: why.
    unmeasured: BTreeMap<Key, Error>,
    /// Features' solids measured, or tried, in this rebuild (any round), by their steps'
    /// keys: none is measured twice in one rebuild.
    measured: BTreeSet<Key>,
    /// The solids whose measures are queued or running, by their steps' keys.
    measuring: BTreeSet<Key>,
    /// The summaries of solids whose measures are still describing them, by their steps'
    /// keys: a through-all hole's faces take their base's box from it (`Step::HoleThrough`),
    /// waiting for the summary alone, not the description.
    summarized: BTreeMap<Key, ShapeSummary>,
    /// How many jobs are running, and the look ahead a round starts with while it runs
    /// ([`Engine::look_ahead`]): the round ends once none is and none is ready.
    running: usize,
    /// How many of its threads wait for a job.
    idle: usize,
    /// How many threads it has started.
    threads: usize,
    /// How many threads it has started, as counted apart from `threads`: a test's.
    #[cfg(test)]
    spawned: usize,
    /// The sketches on faces it waits on to look ahead again.
    watch: Watch,
    /// Whether a look ahead runs now: one at a time.
    looking: bool,
    /// Whether a look ahead is due and hasn't run: a sketch on a face has nothing left to
    /// wait on, and a look was running, or the kernel had no room for what it would place
    /// ([`take_look`](Self::take_look)).
    look_due: bool,
    superseded: bool,
    /// A step that panicked, a bug in Silico: the recompute stops, and fails with this.
    broken: Option<Error>,
    /// Fillets' and chamfers' steps whose edges didn't all resolve, by key: their broken
    /// references' errors (the first hundred), and how many there are.
    unresolved: BTreeMap<Key, crate::references::Broken>,
    /// Features refused by their result's check, and every feature made from one: a step
    /// only these need isn't started (one already running finishes, unused).
    refusals: Refusals,
}

impl Schedule {
    fn results(&self) -> Results<'_> {
        Results {
            done: &self.done,
            unmeasured: &self.unmeasured,
            unresolved: &self.unresolved,
        }
    }

    /// Whether the recompute is stopping: superseded, or a bug's panic broke it.
    fn stopped(&self) -> bool {
        self.superseded || self.broken.is_some()
    }

    /// Whether nothing is left to run: every thread stops.
    fn finished(&self) -> bool {
        self.stopped() || (self.ready.is_empty() && self.running == 0)
    }

    /// Whether the thread of a job ending now is to look ahead ([`Engine::look_ahead`]),
    /// marked as looking if so: a look is due, none is running, the recompute isn't stopping,
    /// and the round has room ([`has_room`]) beside `besides` jobs running (all but its own)
    /// and those ready, for `capacity` (its kernel's, [`Kernel::capacity`], at most its
    /// threads). A look while the round is full would place steps that wait behind those, so
    /// it waits too, and then takes every sketch whose face has settled meanwhile at once: a
    /// wide document's looks are as many as the times the round has room, not one a sketch.
    /// Every job's end asks (`Engine::job_ended`), so a look put off is taken by the next job
    /// to end with room, whatever feature it settles, and the round's last job to end, which
    /// finds none running beside it, takes a look still due unless the jobs ready then leave
    /// no room (as many as the capacity). A job ready that leaves the queue unrun (a step
    /// only refused features need, or one waiting on its base, until that's built) doesn't
    /// end, so it doesn't ask: a look still due when the queue empties so, with no job left
    /// to end, is the round's end's, which places what it would have, as a round without a
    /// look ahead does.
    fn take_look(&mut self, besides: usize, capacity: usize) -> bool {
        let room = has_room(besides, self.ready.len(), capacity);
        let take = self.look_due && !self.looking && !self.stopped() && room;
        if take {
            self.looking = true;
            self.look_due = false;
        }
        take
    }

    /// Each step of `to`, a plan holding every step of `from` (the plan its jobs ran by) and
    /// more, that `from` hasn't: taken from `fetched` (kept in memory, or read from the
    /// cache) or built so far, or left out if an input failed, or else scheduled, as a
    /// round's steps are ([`Engine::build_round`]); and the solids among them built but not
    /// measured yet, measured. `to` is the plan its jobs run by from now on.
    fn extend(&mut self, from: &Plan, to: Arc<Plan>, fetched: BTreeMap<Key, StepResult>) {
        for (key, result) in fetched {
            self.done.entry(key).or_insert(result);
        }
        // Its features refused already, by results kept or read from the cache: the same,
        // for `from`'s features, as the round's checks have them so far.
        self.refusals = to.refusals(&self.done);
        self.schedule(
            &to,
            to.order
                .iter()
                .filter(|key| !from.steps.contains_key(key))
                .copied(),
        );
        let results: Vec<Key> = to.results.difference(&from.results).copied().collect();
        self.measure_kept(results);
        self.plan = to;
    }

    /// Each of `keys`, steps of `plan` in the order it first uses them, scheduled: taken as
    /// it is if it has a result (kept, read from the cache, or carried); left out if it
    /// can't run, since an input failed (in this recompute, or an earlier one whose failure
    /// was kept), and decided blocked or failed from `done`; ready if every input is built;
    /// or else waiting for those that aren't.
    fn schedule(&mut self, plan: &Plan, keys: impl IntoIterator<Item = Key>) {
        for key in keys {
            if self.done.contains_key(&key) {
                continue;
            }
            let inputs = plan.steps.get(&key).map(Step::inputs).unwrap_or_default();
            let cant = inputs.iter().any(|input| {
                self.doomed.contains(input) || matches!(self.done.get(input), Some(Err(_)))
            });
            if cant {
                self.doomed.insert(key);
                continue;
            }
            let mut unbuilt = 0;
            for input in inputs {
                if !self.done.contains_key(&input) {
                    unbuilt += 1;
                    self.users.entry(input).or_default().push(key);
                }
            }
            if unbuilt == 0 {
                self.ready.push_back(Job::Make(key));
            } else {
                self.waiting.insert(key, unbuilt);
            }
        }
    }

    /// Each of `results`, solids built before (kept, or from the cache, or carried from the
    /// rounds before) but not summarized or described yet, measured, unless the kernel
    /// refused to for their values (it would again), or a round before this one measured
    /// them or tried to (a worker that failed is asked again by the next rebuild).
    fn measure_kept(&mut self, results: impl IntoIterator<Item = Key>) {
        for key in results {
            if let Some(Ok(built)) = self.done.get(&key) {
                if built.needs_measure() {
                    self.measure(key);
                } else if let Some(error) = built.measure_refused() {
                    self.unmeasured.insert(key, error.clone());
                }
            }
        }
    }

    /// The solid of step `key` measured by a job of its own, unless it has been in this
    /// rebuild.
    fn measure(&mut self, key: Key) {
        if self.measured.insert(key) {
            self.measuring.insert(key);
            self.ready.push_back(Job::Measure(key));
        }
    }
}

/// What a round's threads share ([`Engine::serve`]): its schedule, the rebuild's
/// generation, count, and maps, and, to look ahead ([`Engine::look_ahead`]), its document,
/// the sketches it sweeps, the frames placed by the rounds before, the sketches solved, and
/// the faces placed ahead.
struct Serving<'a> {
    schedule: Mutex<Schedule>,
    changed: Condvar,
    /// How many jobs it runs at once: its kernel's capacity ([`Kernel::capacity`]), at
    /// least one, and at most its threads, [`MOST_AT_ONCE`].
    capacity: usize,
    rebuild: Rebuild<'a>,
    frames: &'a BTreeMap<FeatureId, Placed>,
    solutions: &'a SketchResults,
    /// The recompute's span, for its threads' steps: so a worker's call traces back to the
    /// recompute, and the edit that started it (ARCHITECTURE.md, invariant 9).
    parent: tracing::Span,
}

impl Serving<'_> {
    /// The look ahead a round starts with, its thread unstarted: counted as running, and
    /// looking, no longer; if it was the last job, every thread is told nothing is left.
    fn stopped_running(&self) {
        let mut s = lock(&self.schedule);
        s.looking = false;
        s.running = s.running.saturating_sub(1);
        let finished = s.finished();
        drop(s);
        if finished {
            self.changed.notify_all();
        }
    }
}

/// Every step's and solve's key of `plan`: what's worth keeping for it.
fn keys_of(plan: &Plan) -> Arc<BTreeSet<Key>> {
    Arc::new(
        plan.steps
            .keys()
            .copied()
            .chain(plan.sketches.iter().map(|(_, key)| *key))
            .collect(),
    )
}

/// The frames `frames` places, the rounds' so far, and with them each `ahead` placed that
/// they don't hold yet.
fn with_ahead(frames: &BTreeMap<FeatureId, Placed>, ahead: &Ahead) -> BTreeMap<FeatureId, Placed> {
    let mut with = frames.clone();
    for (id, placed) in &ahead.frames {
        with.entry(id.clone()).or_insert_with(|| placed.clone());
    }
    with
}

/// The places of the sketches on faces `plan` has waiting that `ahead` hasn't left for their
/// rounds' ends: those a look ahead may place.
fn to_look(plan: &Plan, ahead: &Ahead) -> Vec<usize> {
    plan.features
        .iter()
        .enumerate()
        .filter(|(at, planned)| {
            matches!(planned.on_face, OnFace::Waits) && !ahead.left.contains(at)
        })
        .map(|(at, _)| at)
        .collect()
}

/// Features refused by their result's check, and what's made from them, by index.
#[derive(Default)]
struct Refusals {
    /// Each feature its own check refused.
    refused: BTreeSet<usize>,
    /// Those and every feature made from one (its base, tool, or sketch one, all the way
    /// down).
    dead: BTreeSet<usize>,
}

impl<K: Kernel + 'static> Engine<K> {
    /// Rebuilds `document` for `generation`, in rounds (docs/ports/attacher.md, *In
    /// rounds*): each round plans the steps of every feature whose sketches' planes are
    /// known, builds them, and then resolves the face of each sketch on a face whose live
    /// solids that built; the next plans again with those frames, the steps already built
    /// kept, by key, in memory. It ends when a round resolves nothing new, and the model of
    /// that round, the last, is published, once. Each round's plan is a function of the
    /// document and the frames before it, so the rounds and the model don't depend on which
    /// thread finishes first. Sketches are solved in the first round only: later rounds find
    /// every solve done. Within a round, a sketch whose face's solids have settled is placed
    /// ahead of the round's end ([`look_ahead`](Self::look_ahead)), and the steps of what's
    /// made from it run beside the rest of the round, so a slow branch it doesn't come from
    /// never delays it; its frame is the one the round that places it finds, so the rounds
    /// and the model are the same, and a later round takes those steps as built.
    fn run(
        &self,
        document: &Arc<Checked>,
        generation: Generation,
        progress: &StepCounter,
        reads: Reads,
    ) -> Result<RunOutcome, Error> {
        let kept = reads == Reads::Kept;
        // Every sketch a feature sweeps is solved, and its profile made, before the plan
        // (design S3): a sweep's steps depend on its profile. Unchanged sketches cost
        // nothing (their solves and profiles are kept by key), unless nothing kept is read.
        let first = match self.solve_swept(document, generation, reads, progress)? {
            Some(first) => first,
            None => return Ok(RunOutcome::Superseded),
        };
        // The maps its features are named with: those named before, or, reading nothing
        // kept, none, each named again from what this recompute built (and, once its model
        // is published, the engine's).
        let known: NamedMaps = if kept {
            Arc::clone(&lock(&self.state).known)
        } else {
            NamedMaps::default()
        };
        let ahead = Mutex::new(Ahead::default());
        let rebuild = Rebuild {
            document,
            first: &first,
            generation,
            progress,
            reads,
            known: &known,
            ahead: &ahead,
        };
        let mut solutions: SketchResults = BTreeMap::new();
        let mut frames: BTreeMap<FeatureId, Placed> = BTreeMap::new();
        let mut carried = Carried::default();
        let (model, keys) = loop {
            let round = carried.round;
            // A recompute cancelled or superseded meanwhile plans no more rounds: a warm
            // round asks nothing of the kernel, so nothing else would stop it.
            if round > 0 {
                let state = lock(&self.state);
                if state.generation != generation || state.cancelled {
                    return Ok(RunOutcome::Superseded);
                }
            }
            let plan = Arc::new(Plan::of(document, &first.swept, &frames));
            let Some(Round { schedule, keys }) =
                self.build_round(&rebuild, &plan, &frames, carried, &mut solutions)?
            else {
                return Ok(RunOutcome::Superseded);
            };
            let model = model(
                document,
                &plan,
                schedule.results(),
                &solutions,
                generation,
                Arc::clone(&known),
            );
            let Faces { placed, waiting } = placed_faces(document, &plan, &model, &first.swept);
            if !placed.is_empty() {
                tracing::debug!(round, faces = placed.len(), "sketches' faces resolved");
                frames.extend(placed);
            } else if !waiting.is_empty() {
                // Nothing new, yet some still wait: none ever will be placed (every round
                // places the first that waits, so this is a bug's), and each is blocked,
                // naming the feature it waits for, in one round more.
                frames.extend(waiting.into_iter().map(|(id, on)| {
                    (
                        id,
                        Placed::Blocked {
                            on,
                            through: Vec::new(),
                        },
                    )
                }));
            } else {
                progress.concluded(&model);
                break (model, keys);
            }
            carried = Carried {
                round: round + 1,
                done: schedule.done,
                unmeasured: schedule.unmeasured,
                measured: schedule.measured,
                unresolved: schedule.unresolved,
            };
        };
        let model = Arc::new(model);
        let mut state = lock(&self.state);
        if state.generation != generation || state.cancelled {
            return Ok(RunOutcome::Superseded);
        }
        // Named anew, its maps are the engine's from here: those named before, of the
        // histories it built again, aren't read again.
        if !kept {
            state.known = known;
        }
        // Maps only the models worth keeping name are kept: theirs, and their sketches'
        // faces'.
        let named: BTreeSet<NamingKey> = model
            .naming
            .iter()
            .flatten()
            .flat_map(|n| {
                let faces: Vec<NamingKey> = match &n.how {
                    Naming::SketchFeature(sweep) => vec![sweep.faces],
                    // A pattern's copies of its originals' tools are named from their
                    // sketches' faces too.
                    Naming::Pattern(pattern) => pattern
                        .steps
                        .iter()
                        .filter_map(|step| match &step.original {
                            Some((_, OriginalNaming::SketchFeature(sweep))) => Some(sweep.faces),
                            Some((_, OriginalNaming::Hole(_) | OriginalNaming::Loft(_))) | None => {
                                None
                            }
                        })
                        .collect(),
                    Naming::Primitive(_)
                    | Naming::Operation(_)
                    | Naming::Hole(_)
                    | Naming::Loft(_) => Vec::new(),
                };
                std::iter::once(n.key).chain(faces)
            })
            .collect();
        state.published_keys.push_front(named);
        state.published_keys.truncate(PUBLISHED_KEPT);
        let kept: BTreeSet<NamingKey> = state.published_keys.iter().flatten().copied().collect();
        lock(&state.known).retain(|key, _| kept.contains(key));
        state.published = Some(Arc::clone(&model));
        state.published_plans.push_front(keys);
        state.published_plans.truncate(PUBLISHED_KEPT);
        state.trim();
        Ok(RunOutcome::Published(model))
    }

    /// One round of `rebuild` ([`run`](Self::run)): `round_plan`'s steps built, those `carried`
    /// from the rounds before taken as they are, and the rest read from what the engine
    /// keeps and the cache (unless nothing kept is read) or run; and, the first round, every
    /// sketch not solved before the plan solved beside them, into `solutions`. `round_plan`
    /// is planned with `frames`, those the rounds before placed; beside its steps, those of the
    /// features made from the sketches whose faces were placed ahead of their rounds' ends
    /// ([`look_ahead`](Self::look_ahead)), before or during this one, so its jobs and its
    /// progress go by the plan with those frames too. The schedule as it ended, and its
    /// plan's keys (its steps' and solves'); or none, if a newer recompute superseded this one
    /// meanwhile.
    fn build_round(
        &self,
        rebuild: &Rebuild<'_>,
        round_plan: &Arc<Plan>,
        frames: &BTreeMap<FeatureId, Placed>,
        carried: Carried,
        solutions: &mut SketchResults,
    ) -> Result<Option<Round>, Error> {
        let Rebuild {
            document,
            first,
            generation,
            progress,
            reads,
            ahead,
            ..
        } = *rebuild;
        let kept = reads == Reads::Kept;
        let first_round = carried.round == 0;
        // The round's plan, with the frames placed ahead in the rounds before that it doesn't
        // hold yet: steps carried from those rounds, mostly.
        let plan = {
            let ahead = lock(ahead);
            if ahead.frames.keys().all(|id| frames.contains_key(id)) {
                Arc::clone(round_plan)
            } else {
                Arc::new(Plan::of(
                    document,
                    &first.swept,
                    &with_ahead(frames, &ahead),
                ))
            }
        };
        let plan = &plan;
        let keys = keys_of(plan);
        let mut done = carried.done;
        {
            let mut state = lock(&self.state);
            // The newest recompute's plan is worth keeping results for, whether or not it
            // finishes: an older one finishing later keeps what this one will use.
            if state.newest_started == generation {
                state.newest_plan = Some(Arc::clone(&keys));
            }
            if first_round {
                // The sketches solved before the plan, and their profiles, kept now that
                // the plan's keys hold them.
                state.profiles.extend(first.profiles.iter().cloned());
            }
            // Reading nothing kept, every sketch is solved.
            if kept {
                for (_, key) in &plan.sketches {
                    if !solutions.contains_key(key)
                        && let Some(result) = state.solution(key)
                    {
                        solutions.insert(*key, result);
                    }
                }
            }
            if first_round {
                solutions.extend(first.solutions.iter().map(|(k, r)| (*k, r.clone())));
            }
        }
        if first_round {
            self.keep_solutions(&first.fresh);
        }
        // The sketches not solved before, solved on a thread of their own: in the first
        // round, which leaves none for the rounds after.
        let to_solve: Vec<(FeatureId, Key)> = plan
            .sketches
            .iter()
            .filter(|(_, key)| !solutions.contains_key(key))
            .cloned()
            .collect();
        // Reading nothing kept, every step is built: else what's kept in memory, and on disk
        // for this kernel, for the steps not carried.
        if kept {
            self.read_kept(plan, plan.order.iter().copied(), &mut done);
        }
        let mut schedule = Schedule {
            plan: Arc::clone(plan),
            done,
            doomed: BTreeSet::new(),
            measuring: BTreeSet::new(),
            summarized: BTreeMap::new(),
            waiting: BTreeMap::new(),
            users: BTreeMap::new(),
            ready: VecDeque::new(),
            unmeasured: carried.unmeasured,
            measured: carried.measured,
            unresolved: carried.unresolved,
            refusals: Refusals::default(),
            running: 0,
            idle: 0,
            threads: 0,
            #[cfg(test)]
            spawned: 0,
            watch: Watch::default(),
            looking: false,
            look_due: false,
            superseded: false,
            broken: None,
        };
        // Features refused already, by results kept or read from the cache.
        schedule.refusals = plan.refusals(&schedule.done);
        // Its steps, each taken, left out (an input failed in an earlier recompute, and its
        // failure was kept), or scheduled.
        schedule.schedule(plan, plan.order.iter().copied());
        // Features' solids built before, measured if they need it.
        schedule.measure_kept(plan.results.iter().copied());
        tracing::debug!(
            steps = plan.order.len(),
            to_run = schedule.ready.len() + schedule.waiting.len(),
            "recompute planned"
        );
        // Settled before any runs: those kept, and those that can't run.
        let settled = plan
            .order
            .iter()
            .filter(|key| schedule.done.contains_key(key) || schedule.doomed.contains(key))
            .copied();
        let found = plan.states(
            &schedule.done,
            &schedule.doomed,
            solutions,
            &schedule.refusals,
            &schedule.unmeasured,
        );
        progress.planned(plan.order.len(), settled, plan.labels(document), &found);
        // Whether a sketch's face may yet be placed ahead of the round's end: looked at
        // first on a thread of its own, counted as running meanwhile. Only in a round with
        // steps to run, which placing it ahead lets what's made from it run beside: in one
        // with none (a rebuild after an edit past it, or of a document unchanged) the round's
        // end places it as soon, and a look ahead would only plan each level twice. Decided
        // from the plan and what's kept, so which round a step runs in never depends on
        // which thread finishes first.
        let looks = !(schedule.ready.is_empty() && schedule.waiting.is_empty())
            && !to_look(&schedule.plan, &lock(ahead)).is_empty();
        if looks {
            schedule.running += 1;
            schedule.looking = true;
        }
        let threads = (schedule.ready.len() + schedule.waiting.len()).min(MOST_AT_ONCE);
        let shared = Serving {
            schedule: Mutex::new(schedule),
            changed: Condvar::new(),
            capacity: self.kernel.capacity().clamp(1, MOST_AT_ONCE),
            rebuild: *rebuild,
            frames,
            solutions,
            parent: tracing::Span::current(),
        };
        let serving = &shared;
        let solved = std::thread::scope(|scope| -> Result<Option<SketchRun>, Error> {
            let sketches = if to_solve.is_empty() {
                None
            } else {
                let spawned = std::thread::Builder::new()
                    .name(format!("recompute-{}-sketches", generation.0))
                    .spawn_scoped(scope, || {
                        let _entered = serving.parent.enter();
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            self.solve_sketches(document, &to_solve, generation, progress)
                        }))
                    })
                    .map_err(|e| crate::worker::thread_error("recompute", &e))?;
                Some(spawned)
            };
            self.servers(serving, scope, threads)?;
            if looks {
                #[cfg(test)]
                let refused = std::mem::take(&mut lock(&self.looks.state).refused_ahead);
                #[cfg(not(test))]
                let refused = false;
                let looking = if refused {
                    Err(std::io::Error::other("a test's refused thread"))
                } else {
                    std::thread::Builder::new()
                        .name(format!("recompute-{}-ahead", generation.0))
                        .spawn_scoped(scope, move || {
                            let _entered = serving.parent.enter();
                            self.look_ahead_caught(serving, scope);
                            self.job_ended(serving, scope);
                        })
                        .map(drop)
                };
                // No look ahead: what waits is placed at the round's end, as without one.
                if looking.is_err() {
                    serving.stopped_running();
                }
            }
            let Some(sketches) = sketches else {
                return Ok(Some(SketchRun::new()));
            };
            match sketches.join() {
                Ok(Ok(solved)) => Ok(solved),
                // A panic under a solve is a bug in Silico, as under a step.
                Ok(Err(panic)) | Err(panic) => {
                    progress.sketches_panicked(
                        to_solve.iter().filter_map(|(id, _)| reported(document, id)),
                        Some(&**plan),
                    );
                    Err(Error::bug("a sketch's solve panicked")
                        .with_cause(panic_text(panic.as_ref())))
                }
            }
        })?;
        let schedule = shared
            .schedule
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        #[cfg(test)]
        {
            lock(&self.looks.state).spawned.push(schedule.spawned);
        }
        if let Some(error) = schedule.broken {
            return Err(error);
        }
        self.keep(&schedule.done);
        // A superseded solve gives nothing to keep or publish.
        let Some(solved) = solved else {
            return Ok(None);
        };
        self.keep_solutions(&solved);
        solutions.extend(solved.into_iter().map(|(key, s)| (key, s.result())));
        if schedule.superseded {
            return Ok(None);
        }
        Ok(Some(Round { schedule, keys }))
    }

    /// What the engine keeps of `keys`, steps of `plan`, not in `done` already, put there:
    /// each one kept in memory, and the rest read from the cache on disk for this kernel.
    fn read_kept(
        &self,
        plan: &Plan,
        keys: impl IntoIterator<Item = Key>,
        done: &mut BTreeMap<Key, StepResult>,
    ) {
        let keys: Vec<Key> = keys
            .into_iter()
            .filter(|key| !done.contains_key(key))
            .collect();
        {
            let state = lock(&self.state);
            for key in &keys {
                if let Some(result) = state.results.get(key) {
                    done.insert(*key, result.clone());
                }
            }
        }
        let Some(cache) = self.cache.get() else {
            return;
        };
        let kernel = self.kernel.identity();
        for key in &keys {
            if !done.contains_key(key)
                && let Some(built) = cache.get(kernel, key)
            {
                // A seal says this user's Silico wrote the bytes, not that what it wrote
                // fits the step: a history that doesn't is a miss, as a worker's reply
                // with one would be refused.
                if plan.steps.get(key).is_some_and(|step| fits(step, &built)) {
                    done.insert(*key, Ok(Arc::new(built)));
                } else {
                    tracing::warn!(key = %key, "a cache entry doesn't fit its step: rebuilding it");
                }
            }
        }
    }

    /// Starts up to `n` more of the round's threads ([`serve`](Self::serve)), no more than
    /// [`MOST_AT_ONCE`] in all. An error only if none of them could start; the threads
    /// started before serve what's ready.
    fn servers<'scope, 'env: 'scope>(
        &'env self,
        serving: &'env Serving<'env>,
        scope: &'scope std::thread::Scope<'scope, 'env>,
        n: usize,
    ) -> Result<(), Error> {
        // Reserved first, so a look ahead starting more meanwhile counts them, and names its
        // own after them; what didn't start given back.
        let (n, first) = {
            let mut s = lock(&serving.schedule);
            let n = n.min(MOST_AT_ONCE.saturating_sub(s.threads));
            let first = s.threads;
            s.threads += n;
            (n, first)
        };
        let started = start_threads(n, |k| {
            #[cfg(test)]
            {
                let mut looked = lock(&self.looks.state);
                if looked.refused == Some(first + k) {
                    looked.refused = None;
                    return Err(std::io::Error::other("a test's refused thread"));
                }
            }
            std::thread::Builder::new()
                .name(format!(
                    "recompute-{}-{}",
                    serving.rebuild.generation.0,
                    first + k
                ))
                .spawn_scoped(scope, move || {
                    let _entered = serving.parent.enter();
                    self.serve(serving, scope);
                })
                .map(drop)
        });
        let mut s = lock(&serving.schedule);
        s.threads -= n - started.as_ref().map_or(0, |started| *started);
        #[cfg(test)]
        {
            s.spawned += started.as_ref().map_or(0, |started| *started);
        }
        started.map(drop)
    }

    /// The sketches `document`'s features use (`Operation::sketches`), each solved
    /// (those not solved before, now, for `generation`) and its profile made: by sketch,
    /// those that solved. None if a newer recompute supersedes this one meanwhile.
    fn solve_swept(
        &self,
        document: &Arc<Checked>,
        generation: Generation,
        reads: Reads,
        progress: &StepCounter,
    ) -> Result<Option<SolvedFirst>, Error> {
        let (sketches, swept) = Plan::sketches_of(document);
        let used: Vec<(FeatureId, Key)> = sketches
            .into_iter()
            .filter(|(id, _)| swept.contains(id))
            .collect();
        if used.is_empty() {
            return Ok(Some(SolvedFirst::default()));
        }
        let _span = tracing::debug_span!("solve_swept", sketches = used.len()).entered();
        let mut solutions = SketchResults::new();
        let mut profiles = BTreeMap::<Key, ProfileResult>::new();
        if reads != Reads::Nothing {
            let state = lock(&self.state);
            for (_, key) in &used {
                // An offered solve is kept as this recompute's own once its plan holds the
                // key (`build_round` takes it again then): kept sooner, a trim drops it.
                if let Some((result, _)) = state.kept_solution(key) {
                    solutions.insert(*key, result.clone());
                }
                if let Some(profile) = state.profiles.get(key) {
                    profiles.insert(*key, profile.clone());
                }
            }
        }
        let to_solve: Vec<(FeatureId, Key)> = used
            .iter()
            .filter(|(_, key)| !solutions.contains_key(key))
            .cloned()
            .collect();
        let mut fresh = SketchRun::new();
        if !to_solve.is_empty() {
            // A panic under a solve is a bug in Silico, as under a step.
            let solved = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.solve_sketches(document, &to_solve, generation, progress)
            }))
            .map_err(|panic| {
                // What sweeps it isn't planned yet: blocked as a plan of the document has it.
                let plan = Plan::of(document, &BTreeMap::new(), &BTreeMap::new());
                progress.sketches_panicked(
                    to_solve.iter().filter_map(|(id, _)| reported(document, id)),
                    Some(&plan),
                );
                Error::bug("a sketch's solve panicked").with_cause(panic_text(panic.as_ref()))
            })?;
            let Some(solved) = solved else {
                return Ok(None);
            };
            solutions.extend(solved.iter().map(|(key, s)| (*key, s.clone().result())));
            fresh = solved;
        }
        let mut swept_sketches = BTreeMap::new();
        let mut made = Vec::new();
        for (id, key) in &used {
            let Some(SketchResult {
                result: Ok(solution),
                ..
            }) = solutions.get(key)
            else {
                continue;
            };
            let profile = match profiles.get(key) {
                Some(profile) => profile.clone(),
                None => {
                    let profile = crate::profile::profile(document, id, solution)
                        .map(Arc::new)
                        .map_err(Arc::new);
                    made.push((*key, profile.clone()));
                    profiles.insert(*key, profile.clone());
                    profile
                }
            };
            swept_sketches.insert(
                id.clone(),
                Swept {
                    solution: Arc::clone(solution),
                    profile,
                },
            );
        }
        Ok(Some(SolvedFirst {
            swept: swept_sketches,
            solutions,
            fresh,
            profiles: made,
        }))
    }

    /// Keeps a recompute's results by key, but for failures that might not happen again,
    /// and only what the plans worth keeping use: a superseded recompute's, if it's the
    /// newest, and the published ones'.
    ///
    /// A result already kept isn't replaced by one that knows less of its measure
    /// ([`replaces`]): a superseded recompute finishing last would otherwise put back what a
    /// newer one had measured.
    fn keep(&self, done: &BTreeMap<Key, StepResult>) {
        let mut state = lock(&self.state);
        for (key, result) in done {
            if replaces(state.results.get(key), result) {
                state.results.insert(*key, result.clone());
            }
        }
        state.trim();
    }

    /// Stops solve `number` after `after`, if it's still running then (a superseded solve
    /// that hadn't run [`SKETCH_STOP_AFTER`] when a newer recompute started). On a thread of
    /// its own, which holds the engine no longer than that; if none can start, the solve is
    /// stopped now.
    fn stop_later(engine: &Arc<Self>, after: Duration, number: u64) {
        let stop = move |engine: &Self| {
            let mut state = lock(&engine.state);
            if state.solving.as_ref().is_some_and(|s| s.number == number) {
                state.stop_solve();
            }
        };
        let held = Arc::clone(engine);
        let spawned = std::thread::Builder::new()
            .name("recompute-stop-solve".to_owned())
            .spawn(move || {
                std::thread::sleep(after);
                stop(&held);
            });
        if spawned.is_err() {
            stop(engine);
        }
    }

    /// Keeps a recompute's solves by key, as [`keep`](Self::keep) keeps steps' results: a
    /// failure only if it follows from the sketch (it would fail again), and only with its
    /// diagnosis (a solver that failed diagnosing a sketch the translation refuses may not
    /// fail again).
    fn keep_solutions(&self, solved: &SketchRun) {
        let mut state = lock(&self.state);
        for (key, outcome) in solved {
            let SketchOutcome::Solved(result) = outcome else {
                continue;
            };
            if result.worth_keeping() {
                state.solutions.insert(*key, result.clone());
            }
        }
        state.trim();
    }

    /// Solves `to_solve`'s sketches of `document`, one at a time, for `generation`: each
    /// solve's result by key; or none, once a newer recompute supersedes this one (the
    /// solve it was in is stopped then, [`EngineState::stop_older_solve`]).
    fn solve_sketches(
        &self,
        document: &Checked,
        to_solve: &[(FeatureId, Key)],
        generation: Generation,
        progress: &StepCounter,
    ) -> Option<SketchRun> {
        let mut solved = SketchRun::new();
        let superseded = |state: &EngineState| state.generation != generation || state.cancelled;
        // The engine's turn at its solvers, once no other recompute of its has it; or none,
        // once this one is superseded (a newer recompute's start wakes the wait), never
        // waiting for a newer one's solve.
        {
            let mut state = lock(&self.state);
            loop {
                if superseded(&state) {
                    return None;
                }
                if !state.sketching {
                    state.sketching = true;
                    break;
                }
                state = self
                    .sketch_turn
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        }
        let mut lent = LentSolver {
            state: &self.state,
            turn: &self.sketch_turn,
            solvers: lock(&self.solvers).clone(),
            solver: None,
        };
        match lent.solvers.take() {
            Ok(solver) => lent.solver = Some(solver),
            // Every sketch fails with it, not kept: the next recompute tries again.
            Err(error) => {
                let state = StepState::failed(&error);
                for (id, key) in to_solve {
                    progress.sketch_settled(reported(document, id), state);
                    solved.insert(*key, solver_failure(error.clone(), id));
                }
                return Some(solved);
            }
        }
        let solver = lent.solver.as_mut()?;
        for (id, key) in to_solve {
            let place = reported(document, id);
            let stopper = match solver.stopper() {
                Ok(stopper) => stopper,
                // The solver's failure, not the sketch's: not kept.
                Err(error) => {
                    progress.sketch_settled(place, StepState::failed(&error));
                    solved.insert(*key, solver_failure(error, id));
                    continue;
                }
            };
            {
                let mut state = lock(&self.state);
                if superseded(&state) {
                    return None;
                }
                state.solves += 1;
                let number = state.solves;
                state.solving = stopper.map(|stopper| Solving {
                    generation,
                    number,
                    started: std::time::Instant::now(),
                    stopper,
                });
            }
            progress.sketch_started(place);
            let result = solve_diagnosed(document, id, solver.as_mut());
            let mut state = lock(&self.state);
            state.solving = None;
            // Superseded: the recompute ends, leaving the sketch queued.
            if superseded(&state) {
                return None;
            }
            drop(state);
            let settled = match &result.result {
                Ok(_) => StepState::Built,
                Err(error) => StepState::failed(error),
            };
            progress.sketch_settled(place, settled);
            solved.insert(*key, SketchOutcome::Solved(result));
        }
        Some(solved)
    }

    /// One of a recompute's threads: runs ready jobs (steps, and measures of features'
    /// solids) until none are left to run, each by the plan the schedule's jobs run by
    /// ([`Schedule::plan`]), which its progress is told of; and looks ahead
    /// ([`look_ahead`](Self::look_ahead)) when a job settles the last feature a sketch on a
    /// face waits on.
    fn serve<'scope, 'env: 'scope>(
        &'env self,
        serving: &'env Serving<'env>,
        scope: &'scope std::thread::Scope<'scope, 'env>,
    ) {
        let Serving {
            schedule, changed, ..
        } = serving;
        let Rebuild {
            generation,
            progress,
            known,
            ..
        } = serving.rebuild;
        loop {
            let (job, inputs, sources, named_on, plan) = {
                let mut s = lock(schedule);
                let (job, sources, named_on, plan) = loop {
                    if s.finished() {
                        changed.notify_all();
                        return;
                    }
                    let Some(job) = s.ready.pop_front() else {
                        s.idle += 1;
                        s = changed.wait(s).unwrap_or_else(PoisonError::into_inner);
                        s.idle -= 1;
                        continue;
                    };
                    let plan = Arc::clone(&s.plan);
                    // A step only refused features' users need isn't started: they're
                    // reported blocked, whatever ran.
                    if let Job::Make(key) = job
                        && !plan.needed(&key, &s.refusals)
                    {
                        progress.settled(key, Settled::Unrun, &plan);
                        continue;
                    }
                    // A fillet's, chamfer's, or pattern's base is built: what the elements
                    // it names are named from. Or a solid that isn't built yet, which it
                    // waits for (and, if it failed, waits for forever: the failure blocks
                    // it). A pattern's base's solid too, whose elements it describes.
                    let names_base = match job {
                        Job::Make(key) => plan
                            .dresses
                            .get(&key)
                            .map(|d| d.base)
                            .or_else(|| plan.patterns.get(&key).map(|p| p.base)),
                        Job::Measure(_) => None,
                    };
                    let sources = match names_base.map(|b| plan.sources(b, &s.done, known)) {
                        None => None,
                        Some(Ok(sources)) => Some(sources),
                        Some(Err(unbuilt)) => {
                            s.users.entry(unbuilt).or_default().push(job.key());
                            s.waiting.insert(job.key(), 1);
                            continue;
                        }
                    };
                    // A through-all hole's faces take their base's box from its summary, which
                    // the base's measure, a job of its own, takes once it's made: waited for
                    // while it's to come, rather than the base summarized twice, and released
                    // once it's had, before the description (a measure that fails releases
                    // it, and it asks itself).
                    if let Job::Make(key) = job
                        && let Some(Step::HoleThrough { base, .. }) = plan.steps.get(&key)
                        && s.measuring.contains(base)
                        && !s.summarized.contains_key(base)
                        && matches!(s.done.get(base), Some(Ok(built)) if built.summary().is_none())
                    {
                        s.users.entry(*base).or_default().push(key);
                        s.waiting.insert(key, 1);
                        continue;
                    }
                    let pattern_base = match job {
                        Job::Make(key) => plan.patterns.get(&key).map(|p| p.base),
                        Job::Measure(_) => None,
                    };
                    let named_on = match pattern_base
                        .and_then(|b| plan.features.get(b))
                        .and_then(Planned::key)
                    {
                        None => None,
                        Some(base) => match s.done.get(&base) {
                            Some(Ok(built)) => Some(Arc::clone(built)),
                            _ => {
                                s.users.entry(base).or_default().push(job.key());
                                s.waiting.insert(job.key(), 1);
                                continue;
                            }
                        },
                    };
                    break (job, sources, named_on, plan);
                };
                s.running += 1;
                if let Job::Make(key) = job {
                    progress.started(key, &plan);
                }
                // A step's inputs' results; a measure's, its step's own.
                let keys = match job {
                    Job::Make(key) => plan.steps.get(&key).map(Step::inputs).unwrap_or_default(),
                    Job::Measure(key) => vec![key],
                };
                // An input summarized but still being described is given with its summary
                // ([`with_summary`]): a through-all hole's faces read their base's box from it.
                let inputs: Vec<Arc<Built>> = keys
                    .iter()
                    .filter_map(|input| match s.done.get(input) {
                        Some(Ok(built)) => Some(with_summary(built, s.summarized.get(input))),
                        _ => None,
                    })
                    .collect();
                (job, inputs, sources, named_on, plan)
            };
            let key = job.key();
            // A panic under a job is a bug in Silico: caught, so the recompute ends with an
            // error rather than waiting forever on a job that will never finish.
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _span = tracing::warn_span!(
                    "recompute_step",
                    feature = plan.feature(&key),
                    key = %key,
                    job = job.name(),
                )
                .entered();
                let ran = match job {
                    Job::Make(key) if let Some(pattern) = plan.patterns.get(&key) => {
                        let sources = sources.unwrap_or_default();
                        match (plan.steps.get(&key), named_on.as_ref()) {
                            (Some(step), Some(base)) => {
                                let job = CopiesJob {
                                    pattern,
                                    step,
                                    inputs: &inputs,
                                    base,
                                    sources: &sources,
                                };
                                self.copied(&plan, &job, known, generation)
                            }
                            _ => Ran::Made(Outcome::Done(Err(silico_bug(
                                "a pattern's step ran before its base was built",
                            )))),
                        }
                    }
                    Job::Make(key) => match (plan.steps.get(&key), plan.dresses.get(&key)) {
                        (
                            Some(&Step::Shell {
                                thickness, join, ..
                            }),
                            Some(dress),
                        ) => {
                            let sources = sources.unwrap_or_default();
                            let job = ShellJob {
                                dress,
                                thickness,
                                join,
                                inputs: &inputs,
                                sources: &sources,
                            };
                            self.shelled(&plan, &job, known, generation)
                        }
                        (Some(&Step::Draft { angle, .. }), Some(dress)) => {
                            let sources = sources.unwrap_or_default();
                            let job = DraftJob {
                                dress,
                                angle,
                                inputs: &inputs,
                                sources: &sources,
                            };
                            self.drafted(&plan, &job, known, generation)
                        }
                        (Some(&Step::Dress { dressing, .. }), Some(dress)) => {
                            let sources = sources.unwrap_or_default();
                            match self.resolve(&plan, dress, &sources, known) {
                                Ok(resolved) => Ran::Made(self.dressed(
                                    dressing,
                                    &inputs,
                                    &resolved.elements,
                                    resolved.names,
                                    generation,
                                )),
                                Err(broken) => Ran::Unresolved(broken),
                            }
                        }
                        // The plan holds names only for a fillet's, chamfer's, shell's, or
                        // draft's step.
                        (Some(_), Some(_)) => Ran::Made(Outcome::Done(Err(silico_bug(
                            "a step the plan holds names for isn't a fillet's, chamfer's, shell's, or draft's",
                        )))),
                        (Some(step), None) => {
                            Ran::Made(self.step(step.clone(), &inputs, generation))
                        }
                        (None, _) => Ran::Made(Outcome::Done(Err(silico_bug(
                            "a recompute step wasn't planned",
                        )))),
                    },
                    Job::Measure(_) => match inputs.first() {
                        Some(built) => {
                            // Once summarized, what waits for the summary alone is ready.
                            let summarized = |summary: &ShapeSummary| {
                                let mut s = lock(schedule);
                                s.summarized.insert(key, summary.clone());
                                let woken = release(&mut s, key);
                                drop(s);
                                for _ in 0..woken {
                                    changed.notify_one();
                                }
                            };
                            Ran::Measured(self.measure(built, generation, &summarized))
                        }
                        None => Ran::Measured(Outcome::Done(Err(silico_bug(
                            "a feature's solid was measured before it was made",
                        )))),
                    },
                };
                // In the step's span, so a session's logs hold why its feature failed.
                ran.log_failure();
                ran
            }));
            let mut s = lock(schedule);
            // The plan the schedule's jobs run by now: the one this job ran by, or one
            // holding it and the steps of frames placed ahead meanwhile.
            let plan = Arc::clone(&s.plan);
            let ran = match outcome {
                Ok(ran) => ran,
                Err(panic) => {
                    // A bug's failure, as a fault's: its features faulted, and what uses them
                    // blocked, not left queued under a faulted rebuild.
                    progress.settled(key, Settled::Panicked, &plan);
                    s.running -= 1;
                    let said = panic
                        .downcast_ref::<&str>()
                        .map(|said| (*said).to_owned())
                        .or_else(|| panic.downcast_ref::<String>().cloned())
                        .unwrap_or_else(|| "a panic with no message".to_owned());
                    s.broken = Some(
                        Error::bug("a recompute step panicked")
                            .with_feature(plan.feature(&key))
                            .with_cause(said),
                    );
                    drop(s);
                    changed.notify_all();
                    return;
                }
            };
            let mut woken = 0;
            let mut to_keep = None;
            if let Job::Make(key) = job {
                let settled = match &ran {
                    Ran::Made(Outcome::Done(Ok(_))) => Settled::Made,
                    Ran::Made(Outcome::Done(Err(error))) => {
                        Settled::Failed(StepState::failed(error))
                    }
                    Ran::Unresolved(broken) => Settled::Failed(
                        if broken.errors.iter().any(|e| e.code().is_kernel_fault()) {
                            StepState::Faulted
                        } else {
                            StepState::Failed
                        },
                    ),
                    Ran::Made(Outcome::Superseded) | Ran::Measured(_) => Settled::Superseded,
                };
                progress.settled(key, settled, &plan);
            }
            match ran {
                Ran::Made(Outcome::Superseded) | Ran::Measured(Outcome::Superseded) => {
                    s.superseded = true;
                }
                Ran::Unresolved(broken) => {
                    // The step fails on its first broken reference, so nothing that uses it
                    // runs; the feature says them all.
                    let first = broken.errors.first().cloned().unwrap_or_else(|| {
                        silico_bug("a fillet's edges were refused, though none is broken")
                    });
                    s.done.insert(key, Err(first));
                    s.unresolved.insert(key, broken);
                }
                Ran::Made(Outcome::Done(result)) => {
                    let made = result.is_ok();
                    let result = result.map(Arc::new);
                    // A feature's solid is kept on disk once it's measured, with its
                    // summary and description (written now too, it could land after, and
                    // over, that).
                    if let Ok(built) = &result
                        && !plan.results.contains(&key)
                    {
                        to_keep = Some(Arc::clone(built));
                    }
                    s.done.insert(key, result);
                    if made {
                        woken += release(&mut s, key);
                        let Schedule { done, refusals, .. } = &mut *s;
                        let refused = failed(plan.judge(&key, done, refusals));
                        progress.judged(&plan.passed(&key, done), &refused, &plan);
                        // A feature's solid is measured once it's made, by a job of its own:
                        // what uses it doesn't wait for that.
                        // This thread takes a job itself next (it has nothing to write: a
                        // feature's solid is written once measured), so the measure wakes no
                        // other.
                        if plan.results.contains(&key) {
                            s.measure(key);
                        }
                    }
                }
                Ran::Measured(Outcome::Done(Ok(measured))) => {
                    // The measured copy takes the result's place, here and once kept; the
                    // result itself is never changed, since a published model may hold it.
                    let measured = Arc::new(measured);
                    to_keep = Some(Arc::clone(&measured));
                    s.done.insert(key, Ok(measured));
                    // Measured: so not unmeasured, whatever an earlier try said.
                    s.unmeasured.remove(&key);
                    // The checks this measure decides (its feature's, and those whose base it
                    // is): what only refused features need is no longer started.
                    let Schedule {
                        done,
                        refusals,
                        unmeasured,
                        ..
                    } = &mut *s;
                    let mut refused = failed(plan.judge(&key, done, refusals));
                    // Its base's measure refused, a sweep made from it fails its check.
                    refused.extend(plan.unmeasured_failures(&key, done, unmeasured));
                    progress.judged(&plan.passed(&key, done), &refused, &plan);
                }
                Ran::Measured(Outcome::Done(Err(error))) => {
                    // A solid that couldn't be measured is kept on disk all the same, so the
                    // next open needn't make it again. With the refusal, if it follows from
                    // the solid's values: kept for the session (not asked again), and on disk
                    // only if the cache keeps it (`cache::lasting`: not `kernel_failed`,
                    // which it writes unmeasured). Unmeasured if not, so the next recompute
                    // measures it.
                    if let Some(Ok(built)) = s.done.get(&key) {
                        let built = if kept(&error) {
                            let refused = Arc::new(built.with_refused_measure(error.clone()));
                            s.done.insert(key, Ok(Arc::clone(&refused)));
                            refused
                        } else {
                            Arc::clone(built)
                        };
                        to_keep = Some(built);
                    }
                    s.unmeasured.insert(key, error);
                    // The checks that needed it fail now, as the model will say: its own
                    // sweep's, and those of the sweeps made from it.
                    progress.judged(
                        &[],
                        &plan.unmeasured_failures(&key, &s.done, &s.unmeasured),
                        &plan,
                    );
                }
            }
            if let Job::Measure(key) = job {
                s.measuring.remove(&key);
                // What waited for the measure (a through-all hole's faces) is ready now.
                woken += release(&mut s, key);
            }
            // The last feature a sketch on a face waits on settled: a look ahead is due, taken
            // before this job stops counting as running, so the round can't end meanwhile,
            // if the round has room ([`Schedule::take_look`]).
            if Watch::settled(&mut s, &plan, &key) {
                s.look_due = true;
            }
            // A job counts as running until its result is written to the cache, so a
            // recompute doesn't end before its results are on disk; the jobs it made ready
            // start meanwhile.
            drop(s);
            for _ in 0..woken {
                changed.notify_one();
            }
            if let (Some(cache), Some(built)) = (self.cache.get(), to_keep) {
                cache.put(self.kernel.identity(), &key, &built);
            }
            self.job_ended(serving, scope);
        }
    }

    /// A job's end on its thread, the job still counted as running: each look ahead due
    /// taken first, as the round has room for it ([`Schedule::take_look`]), so a look put
    /// off for a full round is taken by a job that ends with room; then the job counted as
    /// running no longer, and, once nothing is left, every thread told.
    fn job_ended<'scope, 'env: 'scope>(
        &'env self,
        serving: &'env Serving<'env>,
        scope: &'scope std::thread::Scope<'scope, 'env>,
    ) {
        loop {
            let mut s = lock(&serving.schedule);
            let besides = s.running.saturating_sub(1);
            if s.take_look(besides, serving.capacity) {
                drop(s);
                self.look_ahead_caught(serving, scope);
                continue;
            }
            s.running -= 1;
            let finished = s.finished();
            drop(s);
            if finished {
                serving.changed.notify_all();
            }
            return;
        }
    }

    /// [`look_ahead`](Self::look_ahead), a panic under it caught as a job's is: a bug in
    /// Silico, so the recompute stops, and fails with it, rather than waiting forever on a
    /// look that will never end. Its error is the rebuild's, as a sketch solve's panic's is;
    /// no feature is marked faulted for it, as none is the look's own.
    fn look_ahead_caught<'scope, 'env: 'scope>(
        &'env self,
        serving: &'env Serving<'env>,
        scope: &'scope std::thread::Scope<'scope, 'env>,
    ) {
        let looked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.look_ahead(serving, scope);
        }));
        #[cfg(test)]
        {
            lock(&self.looks.state).ended += 1;
            self.looks.changed.notify_all();
        }
        let mut s = lock(&serving.schedule);
        s.looking = false;
        if let Err(panic) = looked {
            if s.broken.is_none() {
                s.broken = Some(
                    Error::bug("a look ahead at sketches' faces panicked")
                        .with_cause(panic_text(panic.as_ref())),
                );
            }
            drop(s);
            serving.changed.notify_all();
        }
    }

    /// Places, ahead of the round's end, the face of each sketch waiting in the plan the
    /// schedule's jobs run by whose face's solids have all settled on a frame
    /// ([`ahead_faces`]), and feeds the steps of the features made from it into the round's
    /// schedule ([`Schedule::extend`]), starting threads for them as needed; again, as those
    /// settle, for the sketches on their faces; and then watches the sketches still waiting
    /// for the features they wait on ([`Watch`]), to look again once one has none left. A
    /// sketch whose face settles on no frame is left for the round's end (docs/ports/
    /// attacher.md, *In rounds*: its refusal waits for every live solid). One look at a time,
    /// under the rebuild's [`Ahead`]. Each pass of its loop places a sketch, or leaves one,
    /// or watches those still waiting (and ends), or finds one of those settled meanwhile and
    /// passes again, which then places or leaves it: so a look passes at most twice for each
    /// sketch it places or leaves, and once more.
    fn look_ahead<'scope, 'env: 'scope>(
        &'env self,
        serving: &'env Serving<'env>,
        scope: &'scope std::thread::Scope<'scope, 'env>,
    ) {
        let Rebuild {
            document,
            first,
            generation,
            progress,
            reads,
            known,
            ahead,
        } = serving.rebuild;
        let mut ahead = lock(ahead);
        // A test's stand-in for a bug in Silico under a look ahead.
        #[cfg(test)]
        {
            let looked = lock(&self.looks.state);
            // Looks run one at a time, and a test's rebuild's first is its round's own.
            let first = looked.ended == 0;
            let panics = match looked.panics {
                LookPanics::Never => false,
                LookPanics::First => first,
                LookPanics::Watched => !first,
            };
            drop(looked);
            if panics {
                std::panic::resume_unwind(Box::new("a look ahead's test panic"));
            }
        }
        loop {
            // What's settled so far, and the plan the jobs run by: only a look changes it.
            let (plan, done, unmeasured, unresolved, measuring) = {
                let s = lock(&serving.schedule);
                if s.stopped() {
                    return;
                }
                (
                    Arc::clone(&s.plan),
                    s.done.clone(),
                    s.unmeasured.clone(),
                    s.unresolved.clone(),
                    s.measuring.clone(),
                )
            };
            let sketches = to_look(&plan, &ahead);
            if sketches.is_empty() {
                lock(&serving.schedule).watch = Watch::default();
                return;
            }
            let settled = Results {
                done: &done,
                unmeasured: &unmeasured,
                unresolved: &unresolved,
            };
            #[cfg(test)]
            {
                lock(&self.looks.state).passes += 1;
            }
            let model = model(
                document,
                &plan,
                settled,
                serving.solutions,
                generation,
                Arc::clone(known),
            );
            let mut placed = Vec::new();
            let mut unsettled = Vec::new();
            for (sketch, look) in ahead_faces(document, &plan, &model, sketches, &done, &measuring)
            {
                let Some(at) = document.place(&sketch) else {
                    continue;
                };
                match look {
                    Look::Frame(frame)
                        if placeable(document, &sketch, frame, first.swept.get(&sketch))
                            .is_none() =>
                    {
                        placed.push((sketch, Placed::Frame(frame)));
                    }
                    Look::Plane(plane) => {
                        placed.push((sketch, Placed::Plane(plane)));
                    }
                    Look::Frame(_) | Look::Left => {
                        ahead.left.insert(at);
                    }
                    Look::Unsettled(features) => unsettled.push((at, features)),
                }
            }
            if placed.is_empty() {
                let mut s = lock(&serving.schedule);
                if s.stopped() {
                    return;
                }
                // None of them settled meanwhile: watched until one has. One that has is
                // looked at again.
                if let Some(watch) = Watch::of(&s, &plan, unsettled) {
                    s.watch = watch;
                    return;
                }
                continue;
            }
            tracing::debug!(faces = placed.len(), "sketches' faces placed ahead");
            ahead.frames.extend(placed);
            let to = Arc::new(Plan::of(
                document,
                &first.swept,
                &with_ahead(serving.frames, &ahead),
            ));
            let mut fetched = BTreeMap::new();
            if reads == Reads::Kept {
                let new = to
                    .order
                    .iter()
                    .filter(|key| !plan.steps.contains_key(key) && !done.contains_key(key))
                    .copied()
                    .collect::<Vec<_>>();
                self.read_kept(&to, new, &mut fetched);
            }
            let labels = to.labels(document);
            let more = {
                let mut s = lock(&serving.schedule);
                if s.stopped() {
                    return;
                }
                s.extend(&plan, Arc::clone(&to), fetched);
                // What the round's progress says of the features planned now: as a round's
                // plan finds them, those the rounds before it settled among them.
                let found = to.states(
                    &s.done,
                    &s.doomed,
                    serving.solutions,
                    &s.refusals,
                    &s.unmeasured,
                );
                let planned: Vec<usize> = plan.waits.difference(&to.waits).copied().collect();
                progress.placed_ahead(to.order.len(), labels, &found, &planned);
                s.ready.len().saturating_sub(s.idle)
            };
            serving.changed.notify_all();
            // The threads running serve what's ready if none more can start.
            let _ = self.servers(serving, scope, more);
        }
    }

    /// Runs one step on the kernel, for `generation`.
    fn step(&self, step: Step, inputs: &[Arc<Built>], generation: Generation) -> Outcome<Built> {
        map(self.make(step, inputs, generation), |(shape, history)| {
            Built::new(shape, history, None)
        })
    }

    /// Runs a fillet's or chamfer's step on the kernel, of `edges` (resolved, the document
    /// naming them as `names` says, so the kernel's errors name them so), for `generation`.
    fn dressed(
        &self,
        dressing: EdgeDress,
        inputs: &[Arc<Built>],
        edges: &[u32],
        names: ListedNames,
        generation: Generation,
    ) -> Outcome<Built> {
        let Some(base) = inputs.first() else {
            return Outcome::Done(Err(silico_bug(
                "a fillet's step ran before its base was built",
            )));
        };
        let request = match dressing {
            EdgeDress::Fillet { radius } => KernelRequest::fillet(&base.shape, edges, radius),
            EdgeDress::Chamfer { distance } => KernelRequest::chamfer(
                &base.shape,
                edges,
                crate::kernel::ChamferSize::Equal { distance },
                false,
            ),
        };
        match request {
            Ok(request) => map(
                self.kernel
                    .submit(generation, request.with_edge_names(names))
                    .wait(),
                |data| Built::new(data.shape, Some(data.history), None),
            ),
            Err(e) => Outcome::Done(Err(e)),
        }
    }

    /// The element numbers `dress`'s names find in its base feature's solid (a fillet's
    /// edges, a shell's or draft's faces), its map named from `sources` (`Plan::sources`),
    /// the names by number, a draft's neutral face where it names one (found in the same
    /// call), and the map; or, for every name that finds none (or an element whose name is
    /// unstable, N3), its `reference_broken` error, with candidates (N4, N6).
    fn resolve(
        &self,
        plan: &Plan,
        dress: &Dress,
        sources: &BTreeMap<usize, MapSource>,
        known: &NamedMaps,
    ) -> Result<Resolved, crate::references::Broken> {
        // How many maps the names are read from, named or to be named: one or two in a
        // chain of fillets, each named as the next is resolved.
        let _span = tracing::debug_span!(
            "resolve",
            names = dress.names.len(),
            sources = sources.len()
        )
        .entered();
        let Some(map) = plan.map_of(dress.base, sources, known) else {
            return Err(crate::references::Broken::bug(silico_bug(
                "a dress-up's base was built, but its elements couldn't be named",
            )));
        };
        let Some(feature) = plan.feature_id(dress.feature) else {
            return Err(crate::references::Broken::bug(silico_bug(
                "a dress-up's feature wasn't planned",
            )));
        };
        let neutral = match &dress.neutral {
            Some(PlannedNeutral::Face(name)) => {
                Some((crate::document::NameField::Neutral, name, ElementKind::Face))
            }
            _ => None,
        };
        let (elements, names, neutral) =
            crate::references::resolve(feature, &dress.names, dress.stores, neutral, &map, &|f| {
                plan.maker(f)
            })?;
        Ok(Resolved {
            elements,
            names,
            neutral,
            map,
        })
    }

    /// Runs a shell's step of `dress`'s faces, by `job`'s signed thickness and join
    /// (docs/ports/shell.md, §7): each face
    /// found by name in its base feature's element map, named from `sources` (each broken
    /// one `reference_broken` with candidates, as a fillet's edges are); then the thick solid
    /// of the step's base, for `generation`, its refusals worded as the shell's, its faces
    /// named by that map. A request that hangs is kept for the session ([`Hang::Shell`]).
    fn shelled(
        &self,
        plan: &Plan,
        job: &ShellJob<'_>,
        known: &NamedMaps,
        generation: Generation,
    ) -> Ran {
        let ShellJob {
            dress,
            thickness,
            join,
            inputs,
            sources,
        } = *job;
        let bug = |message: &str| Ran::Made(Outcome::Done(Err(silico_bug(message))));
        let resolved = match self.resolve(plan, dress, sources, known) {
            Ok(resolved) => resolved,
            Err(broken) => return Ran::Unresolved(broken),
        };
        let Some(base) = plan.feature_id(dress.base) else {
            return bug("a shell's base wasn't planned");
        };
        // In increasing order, as the kernel hands OCCT them; each face once (two names
        // finding one face remove it once).
        let mut faces = resolved.elements;
        faces.sort_unstable();
        let Some(on) = inputs.first() else {
            return bug("a shell's step ran before its base was built");
        };
        let words = crate::shell::Shell {
            base,
            thickness,
            map: &resolved.map,
        };
        let request =
            match KernelRequest::thick_solid(&on.shape, &faces, thickness, join.thick_join()) {
                Ok(request) => request,
                Err(error) => return Ran::Made(Outcome::Done(Err(words.refused(error)))),
            };
        let _span = tracing::debug_span!("thick_solid", faces = faces.len()).entered();
        match self.kernel.submit(generation, request).wait() {
            Outcome::Done(Ok(data)) => Ran::Made(Outcome::Done(Ok(Built::new(
                data.shape,
                Some(data.history),
                None,
            )))),
            Outcome::Done(Err(error)) => Ran::Made(Outcome::Done(Err(kept_if_hung(
                words.refused(error),
                Hang::Shell,
            )))),
            Outcome::Superseded => Ran::Made(Outcome::Superseded),
        }
    }

    /// Runs a draft's step of `dress`'s faces, by `job`'s signed angle (docs/ports/draft.md,
    /// section 7.4): each face, and the neutral face where the draft names one, found by name
    /// in its base feature's element map, named from `sources` (each broken one
    /// `reference_broken` with candidates, as a fillet's edges are); the neutral plane
    /// resolved, an origin plane's exactly and a face's from its description, its outward
    /// normal the pull; then the draft of the step's base, for `generation`, its refusals
    /// worded as the draft's, the face OCCT blamed described to say why, and a draft that
    /// drafts nothing refused. A request that hangs is kept for the session
    /// ([`Hang::Draft`]), whether it's the draft's or a description's.
    fn drafted(
        &self,
        plan: &Plan,
        job: &DraftJob<'_>,
        known: &NamedMaps,
        generation: Generation,
    ) -> Ran {
        let DraftJob {
            dress,
            angle,
            inputs,
            sources,
        } = *job;
        let bug = |message: &str| Ran::Made(Outcome::Done(Err(silico_bug(message))));
        // Its faces and its neutral face, found at once, so every broken one is said.
        let resolved = match self.resolve(plan, dress, sources, known) {
            Ok(resolved) => resolved,
            Err(broken) => return Ran::Unresolved(broken),
        };
        let (Some(feature), Some(base)) =
            (plan.feature_id(dress.feature), plan.feature_id(dress.base))
        else {
            return bug("a draft's feature or its base wasn't planned");
        };
        let Some(Operation::Draft { angle: written, .. }) = plan
            .document
            .feature(feature)
            .ok()
            .map(|feature| &feature.operation)
        else {
            return bug("a draft's step isn't a draft's");
        };
        let Some(neutral) = &dress.neutral else {
            return bug("a draft's step holds no neutral plane");
        };
        let Some(on) = inputs.first() else {
            return bug("a draft's step ran before its base was built");
        };
        // In increasing order, as the kernel hands OCCT them; each face once (two names
        // finding one face draft it once).
        let mut faces = resolved.elements;
        faces.sort_unstable();
        let words = crate::draft::Draft {
            base,
            angle: *written,
            map: &resolved.map,
            faces: &resolved.names,
        };
        // The base's faces described as the step needs them, each kept once described: face
        // `face`, asked of the kernel with the `count` faces from `first` (at most
        // DESCRIBE_BATCH, holding `face`) in one request where it isn't kept, each request
        // asked once (one that failed, or hung, fails again at once), or why not: `None` if
        // it was superseded.
        let mut described: BTreeMap<u32, silico_protocol::FaceDescription> = BTreeMap::new();
        let mut failed: BTreeMap<(u32, u32), Error> = BTreeMap::new();
        let mut describe = |face: u32,
                            first: u32,
                            count: u32|
         -> Option<Result<silico_protocol::FaceDescription, Error>> {
            if let Some(known) = described.get(&face) {
                return Some(Ok(known.clone()));
            }
            if let Some(error) = failed.get(&(first, count)) {
                return Some(Err(error.clone()));
            }
            let request = match KernelRequest::describe(&on.shape, ElementKind::Face, first, count)
            {
                Ok(request) => request,
                Err(error) => return Some(Err(error)),
            };
            match self.kernel.submit(generation, request).wait() {
                Outcome::Done(Ok(batch)) => {
                    described.extend((first..).zip(batch.description.faces));
                    Some(
                        described
                            .get(&face)
                            .cloned()
                            .ok_or_else(|| silico_bug("the kernel described no face of a draft's")),
                    )
                }
                Outcome::Done(Err(error)) => {
                    let error = kept_if_hung(error, Hang::Draft);
                    failed.insert((first, count), error.clone());
                    Some(Err(error))
                }
                Outcome::Superseded => None,
            }
        };
        let neutral = match neutral {
            PlannedNeutral::Origin(plane) => crate::draft::origin_neutral(*plane),
            PlannedNeutral::Plane(plane, at) => match crate::draft::plane_neutral(plane, at) {
                Ok(neutral) => neutral,
                Err(error) => return Ran::Made(Outcome::Done(Err(error))),
            },
            PlannedNeutral::Face(name) => {
                let Some(element) = resolved.neutral else {
                    return bug("a draft's neutral face wasn't found with its faces");
                };
                let placed = match describe(element.index, element.index, 1) {
                    Some(Ok(face)) => crate::draft::neutral_face(name, base, &face),
                    Some(Err(error)) => Err(error),
                    None => return Ran::Made(Outcome::Superseded),
                };
                match placed {
                    Ok(plane) => plane,
                    Err(error) => return Ran::Made(Outcome::Done(Err(error))),
                }
            }
        };
        let crate::draft::PointNormal { point, normal } = neutral;
        let request = match KernelRequest::draft(&on.shape, &faces, angle, point, normal, normal) {
            Ok(request) => request,
            Err(error) => return Ran::Made(Outcome::Done(Err(words.refused(error, None)))),
        };
        let _span = tracing::debug_span!("draft", faces = faces.len()).entered();
        match self.kernel.submit(generation, request).wait() {
            Outcome::Done(Ok(data)) if data.drafted.is_empty() => {
                Ran::Made(Outcome::Done(Err(words.nothing_drafted(&faces))))
            }
            Outcome::Done(Ok(data)) => Ran::Made(Outcome::Done(Ok(Built::new(
                data.built.shape,
                Some(data.built.history),
                None,
            )
            .with_drafted(data.drafted)))),
            Outcome::Done(Err(error)) => {
                // Why OCCT refused to add a face, where the face it blamed says.
                let why =
                    match crate::draft::blamed_face(&error).map(|face| describe(face, face, 1)) {
                        Some(None) => return Ran::Made(Outcome::Superseded),
                        Some(Some(Ok(face))) => Some(crate::draft::why(&face, normal)),
                        Some(Some(Err(_))) | None => None,
                    };
                // Two faces in one plane joined along an edge, where OCCT failed, if the
                // base's topology and its faces' planes show one: the faces described a batch
                // at a time, in one request for a base of at most DESCRIBE_BATCH faces, each
                // batch asked once. A batch fails whole for any one face the kernel can't
                // describe, so a face of a batch that failed is asked alone, once. A hang, of
                // a batch or of a face alone, ends the search, asking nothing more: waiting
                // again for each face would only repeat it. A description superseded
                // supersedes the step, asking nothing more.
                let mut superseded = false;
                let mut hung = false;
                let mut plane = |face: u32| {
                    if superseded || hung {
                        return None;
                    }
                    let batch = describe(face, crate::draft::batch_start(face)?, DESCRIBE_BATCH);
                    let described = match batch {
                        Some(Err(error)) if !kept_hang(&error) => describe(face, face, 1),
                        batch => batch,
                    };
                    match described {
                        Some(Ok(description)) => match description.surface {
                            silico_protocol::Surface::Plane { normal, location } => {
                                Some(crate::draft::PointNormal {
                                    point: location,
                                    normal: silico_protocol::vec3::normalize(normal),
                                })
                            }
                            _ => None,
                        },
                        Some(Err(error)) => {
                            hung = kept_hang(&error);
                            None
                        }
                        None => {
                            superseded = true;
                            None
                        }
                    }
                };
                let seam = on.history.as_ref().and_then(|history| {
                    crate::draft::find_seam(&error, &faces, &history.topology, &mut plane)
                });
                if superseded {
                    return Ran::Made(Outcome::Superseded);
                }
                let worded = match seam {
                    Some(seam) => words.seam_refused(seam, &error),
                    None => words.refused(error, why),
                };
                Ran::Made(Outcome::Done(Err(kept_if_hung(worded, Hang::Draft))))
            }
            Outcome::Superseded => Ran::Made(Outcome::Superseded),
        }
    }

    /// Runs a pattern's step, `job`'s (docs/design/m6.0-patterns.md, section 2.4): its
    /// references found in its base feature's element map (`references::find`, each broken
    /// one `reference_broken` with candidates, as a fillet's edges are); each named element
    /// described on the base feature's solid, and the references resolved from those
    /// descriptions and checked; then each instance placed, the placements checked, and the
    /// copies of the tool made on the step's base in one request, for `generation`. The
    /// identity places nothing: it passes its base through. A request that hangs is kept for
    /// the session ([`Hang::Copies`]), whether it's the copies' or a reference's description.
    fn copied(
        &self,
        plan: &Plan,
        job: &CopiesJob<'_>,
        known: &NamedMaps,
        generation: Generation,
    ) -> Ran {
        let bug = |message: &str| Ran::Made(Outcome::Done(Err(silico_bug(message))));
        let Step::Copies { op, .. } = *job.step else {
            return bug("a pattern's step isn't a copies step");
        };
        let Some(feature) = plan
            .feature_id(job.pattern.feature)
            .and_then(|id| plan.document.feature(id).ok())
        else {
            return bug("a pattern's feature wasn't planned");
        };
        let id = &feature.id;
        let operation = &feature.operation;
        let makers = |f: &FeatureId| plan.maker(f);
        // Each name it stores, with its field's path and the kind its own word says (the
        // gate has checked the word is one the field takes), found in its base's map.
        let wanted = crate::pattern::wanted(operation, &makers);
        let mut found: Vec<(&ElementName, crate::kernel::ElementRef)> = Vec::new();
        if !wanted.is_empty() {
            let _span = tracing::debug_span!("resolve", references = wanted.len()).entered();
            let Some(map) = plan.map_of(job.pattern.base, job.sources, known) else {
                return bug("a pattern's base was built, but its elements couldn't be named");
            };
            match crate::references::find(id, &wanted, &map, &makers) {
                Ok(elements) => {
                    found = wanted
                        .iter()
                        .map(|(_, name, _)| *name)
                        .zip(elements)
                        .collect();
                }
                Err(broken) => return Ran::Unresolved(broken),
            }
        }
        // Each found element described alone on the base feature's solid.
        let mut superseded = false;
        let mut geometry = |name: &ElementName| -> Result<crate::pattern::Geometry, Error> {
            let Some(&(_, element)) = found.iter().find(|(n, _)| *n == name) else {
                return Err(silico_bug(
                    "a pattern's reference wasn't found before it was described",
                ));
            };
            let request = KernelRequest::describe(&job.base.shape, element.kind, element.index, 1)?;
            match self.kernel.submit(generation, request).wait() {
                Outcome::Done(Ok(batch)) => match element.kind {
                    ElementKind::Face => batch
                        .description
                        .faces
                        .first()
                        .cloned()
                        .map(crate::pattern::Geometry::Face),
                    ElementKind::Edge => batch
                        .description
                        .edges
                        .first()
                        .cloned()
                        .map(crate::pattern::Geometry::Edge),
                    ElementKind::Vertex | ElementKind::Solid => None,
                }
                .ok_or_else(|| {
                    silico_bug("the kernel described no element of a pattern's reference")
                }),
                Outcome::Done(Err(error)) => {
                    Err(kept_if_hung(error, Hang::Copies).with_feature(id.as_str()))
                }
                Outcome::Superseded => {
                    superseded = true;
                    Err(stopped())
                }
            }
        };
        let resolved = crate::pattern::resolve(id, operation, job.pattern.plane, &mut geometry);
        if superseded {
            return Ran::Made(Outcome::Superseded);
        }
        let resolved = match resolved {
            Ok(resolved) => resolved,
            Err(error) => return Ran::Made(Outcome::Done(Err(error))),
        };
        let Some(on) = job.inputs.first() else {
            return bug("a pattern's step ran before its base was built");
        };
        // The identity: nothing placed, its base passed through.
        if job.pattern.instances.is_empty() {
            return Ran::Made(Outcome::Done(Ok((**on).clone())));
        }
        let placements =
            match crate::pattern::placements(id, operation, &resolved, &job.pattern.instances) {
                Ok(placements) => placements,
                Err(error) => return Ran::Made(Outcome::Done(Err(error))),
            };
        let Some(tool) = job.inputs.get(1) else {
            return bug("a pattern's step ran before its tool was built");
        };
        // A hole's: each instance's copy of its first hole, then of each other, moved there
        // from the first before the instance's placement (docs/ports/hole.md, 7.7).
        let placements: Vec<Placement> = placements
            .iter()
            .flat_map(|&then| {
                std::iter::once(Placement::from(then)).chain(
                    job.pattern
                        .befores
                        .iter()
                        .map(move |&before| Placement::Moved { before, then }),
                )
            })
            .collect();
        let request = match KernelRequest::copies(op, &on.shape, &tool.shape, &placements, false) {
            Ok(request) => request,
            Err(error) => return Ran::Made(Outcome::Done(Err(error.with_feature(id.as_str())))),
        };
        let _span = tracing::debug_span!("copies", copies = placements.len()).entered();
        match self.kernel.submit(generation, request).wait() {
            Outcome::Done(Ok(data)) => Ran::Made(Outcome::Done(Ok(Built::new(
                data.shape,
                Some(data.history),
                None,
            )))),
            Outcome::Done(Err(error)) => {
                Ran::Made(Outcome::Done(Err(kept_if_hung(error, Hang::Copies))))
            }
            Outcome::Superseded => Ran::Made(Outcome::Superseded),
        }
    }

    /// Measures `built`, a feature's solid, on the kernel, for `generation`: a copy of it
    /// with its summary, unless it has one, and what became of its description, a batch at a
    /// time ([`Engine::describe`]), so a read of the model it's published in asks the kernel
    /// nothing. A summary refused or failed is the measure's failure; a description refused
    /// or failed is kept beside the summary, which stands: only element reads report it.
    /// `summarized` is told a summary the kernel gave as soon as it's had, before the
    /// description: what waits for it alone (a through-all hole's faces) needn't wait for that.
    fn measure(
        &self,
        built: &Built,
        generation: Generation,
        summarized: &dyn Fn(&ShapeSummary),
    ) -> Outcome<Built> {
        let (built, summary) = match built.summary() {
            Some(summary) => (built.clone(), summary.clone()),
            None => match self
                .kernel
                .submit(generation, KernelRequest::summarize(&built.shape))
                .wait()
            {
                Outcome::Done(Ok(summary)) => {
                    summarized(&summary);
                    (built.summarized(summary.clone()), summary)
                }
                Outcome::Done(Err(error)) => return Outcome::Done(Err(error)),
                Outcome::Superseded => return Outcome::Superseded,
            },
        };
        let described = match self.describe(&built.shape, &summary, generation) {
            Outcome::Superseded => return Outcome::Superseded,
            Outcome::Done(Ok(description)) => Described::Whole(description),
            // A hang is kept, but may be a busy machine's: the read that meets it is told
            // so, and to check with fresh to ask again.
            Outcome::Done(Err(error)) if hung(&error) => {
                Described::Refused(error.with_advice(crate::worker::Advice::TryAgain {
                    once_more: false,
                    why: HUNG_KEPT.to_owned(),
                }))
            }
            Outcome::Done(Err(error)) if kept(&error) => Described::Refused(error),
            Outcome::Done(Err(error)) => Described::Failed(error),
        };
        Outcome::Done(Ok(built.with_described(described)))
    }

    /// Each of `shape`'s faces, edges, and vertices described, for `generation`: in one
    /// request if `summary` counts at most [`DESCRIBE_BATCH`](crate::kernel::DESCRIBE_BATCH)
    /// of them in all ([`KernelRequest::describe_all`]), else in batches of at most that many
    /// planned from its counts, [`DESCRIBE_AT_ONCE`] of them in flight at a time (each carries
    /// the shape), joined in order. Each batch's total is checked against the summary's count, and the
    /// whole against the summary, before it's taken. A batch that fails gives the
    /// description up: the batches still in flight are dropped, which cancels them
    /// ([`Pending`]), so no worker is spent on what won't be used.
    fn describe(
        &self,
        shape: &ShapeData,
        summary: &ShapeSummary,
        generation: Generation,
    ) -> Outcome<Description> {
        let all = u64::from(summary.faces) + u64::from(summary.edges) + u64::from(summary.vertices);
        if all <= u64::from(DESCRIBE_BATCH) {
            let description = match self
                .kernel
                .submit(generation, KernelRequest::describe_all(shape))
                .wait()
            {
                Outcome::Done(Ok(description)) => description,
                Outcome::Done(Err(error)) => return Outcome::Done(Err(error)),
                Outcome::Superseded => return Outcome::Superseded,
            };
            // As many of each kind as the summary counts.
            return match crate::kernel::description_fault(summary, &description) {
                None => Outcome::Done(Ok(description)),
                Some(fault) => Outcome::Done(Err(crate::kernel::description_error(fault))),
            };
        }
        let mut planned = silico_protocol::batches(summary.faces, summary.edges, summary.vertices);
        let mut description = Description {
            faces: Vec::new(),
            edges: Vec::new(),
            vertices: Vec::new(),
        };
        let large = [summary.faces, summary.edges, summary.vertices]
            .iter()
            .any(|&n| n > DESCRIBE_BATCH);
        let at_once = if large { DESCRIBE_AT_ONCE } else { 1 };
        // Given up at a failure by returning: the batches still in flight are dropped with it,
        // which cancels them ([`Pending`]: one still waiting is dropped unrun).
        let mut in_flight: VecDeque<(ElementKind, Pending<DescribedBatch>)> = VecDeque::new();
        loop {
            while in_flight.len() < at_once
                && let Some((kind, first, count)) = planned.next()
            {
                let request = match KernelRequest::describe(shape, kind, first, count) {
                    Ok(request) => request,
                    Err(error) => return Outcome::Done(Err(error)),
                };
                in_flight.push_back((kind, self.kernel.submit(generation, request)));
            }
            let Some((kind, pending)) = in_flight.pop_front() else {
                break;
            };
            match pending.wait() {
                Outcome::Done(Ok(batch)) => {
                    if let Some(fault) = crate::kernel::total_fault(summary, kind, batch.total) {
                        return Outcome::Done(Err(fault));
                    }
                    description.faces.extend(batch.description.faces);
                    description.edges.extend(batch.description.edges);
                    description.vertices.extend(batch.description.vertices);
                }
                Outcome::Done(Err(error)) => return Outcome::Done(Err(error)),
                // The generation's other requests are superseded with it.
                Outcome::Superseded => return Outcome::Superseded,
            }
        }
        match crate::kernel::description_fault(summary, &description) {
            None => Outcome::Done(Ok(description)),
            Some(fault) => Outcome::Done(Err(crate::kernel::description_error(fault))),
        }
    }

    /// What one step makes on the kernel, for `generation`: its shape, and its history.
    fn make(
        &self,
        step: Step,
        inputs: &[Arc<Built>],
        generation: Generation,
    ) -> Outcome<(ShapeData, Option<History>)> {
        let shape = |i: usize| inputs.get(i).map(|built| &built.shape);
        let built = |data: BuiltData| (data.shape, Some(data.history));
        let missing = || {
            Outcome::Done(Err(Error::bug(
                "a recompute step ran before its inputs were built",
            )))
        };
        match step {
            Step::Make(primitive) => match KernelRequest::make(primitive) {
                Ok(request) => map(self.kernel.submit(generation, request).wait(), |shape| {
                    (shape, None)
                }),
                Err(e) => Outcome::Done(Err(e)),
            },
            Step::Translate { offset, .. } => match shape(0) {
                Some(input) => match KernelRequest::translate(input, offset) {
                    Ok(request) => map(self.kernel.submit(generation, request).wait(), built),
                    Err(e) => Outcome::Done(Err(e)),
                },
                None => missing(),
            },
            Step::Boolean { op, .. } => match (shape(0), shape(1)) {
                (Some(base), Some(tool)) => map(
                    self.kernel
                        .submit(generation, KernelRequest::boolean(op, base, tool))
                        .wait(),
                    built,
                ),
                _ => missing(),
            },
            // Run by `dressed`, once its edges are resolved.
            Step::Dress { .. } => Outcome::Done(Err(silico_bug(
                "a fillet's step ran without its edges resolved",
            ))),
            // Run by `shelled`, once its faces are resolved.
            Step::Shell { .. } => Outcome::Done(Err(silico_bug(
                "a shell's step ran without its faces resolved",
            ))),
            // Run by `drafted`, once its faces and neutral plane are resolved.
            Step::Draft { .. } => Outcome::Done(Err(silico_bug(
                "a draft's step ran without its faces resolved",
            ))),
            // Run by `copied`, once its references are resolved.
            Step::Copies { .. } => Outcome::Done(Err(silico_bug(
                "a pattern's step ran without its references resolved",
            ))),
            Step::HoleCut { offsets, .. } => match (shape(0), shape(1)) {
                (Some(base), Some(tool)) => {
                    let placements: Vec<silico_protocol::Placement> = offsets
                        .iter()
                        .map(|&offset| silico_protocol::Placement::Translation { offset })
                        .collect();
                    match KernelRequest::copies(CopiesOp::Cut, base, tool, &placements, true) {
                        Ok(request) => {
                            let _span = tracing::debug_span!("hole_cut", holes = offsets.len() + 1)
                                .entered();
                            // A hang kept for the session, as a pattern's copies step keeps
                            // one: the same request ([`Hang::Hole`]).
                            match self.kernel.submit(generation, request).wait() {
                                Outcome::Done(Err(error)) => {
                                    Outcome::Done(Err(kept_if_hung(error, Hang::Hole)))
                                }
                                outcome => map(outcome, built),
                            }
                        }
                        Err(e) => Outcome::Done(Err(e)),
                    }
                }
                _ => missing(),
            },
            Step::HoleThrough {
                feature,
                base_feature,
                frame,
                diameter,
                head,
                points_box,
                ..
            } => {
                let Some(base) = inputs.first() else {
                    return missing();
                };
                // The base's box, as its measure gives it: measured already, or asked for.
                let bounds = match base.summary() {
                    Some(summary) => summary.bounds,
                    None => match self
                        .kernel
                        .submit(generation, KernelRequest::summarize(&base.shape))
                        .wait()
                    {
                        Outcome::Done(Ok(summary)) => summary.bounds,
                        Outcome::Done(Err(e)) => return Outcome::Done(Err(e)),
                        Outcome::Superseded => return Outcome::Superseded,
                    },
                };
                let faces = crate::hole::through_faces(
                    &feature,
                    &base_feature,
                    bounds,
                    &points_box,
                    frame,
                    diameter,
                    head,
                );
                match faces.and_then(|faces| KernelRequest::make_faces(&faces)) {
                    Ok(request) => map(self.kernel.submit(generation, request).wait(), built),
                    Err(e) => Outcome::Done(Err(e)),
                }
            }
            Step::Loft {
                sections,
                ruled,
                closed,
            } => {
                // Each face section's face, in its order among the inputs.
                let mut faces = inputs.iter();
                let mut sent = Vec::with_capacity(sections.len());
                for section in sections.iter() {
                    sent.push(match *section {
                        LoftInput::Faces(_) => match faces.next() {
                            Some(built) => silico_protocol::LoftSection::Face(built.shape.clone()),
                            None => return missing(),
                        },
                        LoftInput::Point(at) => silico_protocol::LoftSection::Point(at),
                    });
                }
                match KernelRequest::loft(&sent, ruled, closed) {
                    Ok(request) => {
                        let _span =
                            tracing::debug_span!("loft", sections = sections.len()).entered();
                        map(self.kernel.submit(generation, request).wait(), built)
                    }
                    Err(e) => Outcome::Done(Err(e)),
                }
            }
            Step::Faces(regions) => match KernelRequest::make_faces(&regions) {
                Ok(request) => map(self.kernel.submit(generation, request).wait(), built),
                Err(e) => Outcome::Done(Err(e)),
            },
            Step::Prism { start, vector, .. } => match shape(0) {
                Some(faces) => match KernelRequest::prism(faces, start, vector) {
                    Ok(request) => map(self.kernel.submit(generation, request).wait(), built),
                    Err(e) => Outcome::Done(Err(e)),
                },
                None => missing(),
            },
            Step::PrismThroughAll { direction, .. } => match (shape(0), shape(1)) {
                (Some(faces), Some(base)) => {
                    match KernelRequest::prism_through_all(faces, base, direction) {
                        Ok(request) => map(self.kernel.submit(generation, request).wait(), built),
                        Err(e) => Outcome::Done(Err(e)),
                    }
                }
                _ => missing(),
            },
            Step::Revolution {
                origin,
                direction,
                start,
                angle,
                ..
            } => match shape(0) {
                Some(faces) => {
                    let axis = crate::kernel::Axis { origin, direction };
                    match KernelRequest::revolution(faces, axis, start, angle) {
                        Ok(request) => map(self.kernel.submit(generation, request).wait(), built),
                        Err(e) => Outcome::Done(Err(e)),
                    }
                }
                None => missing(),
            },
            Step::Helix {
                origin,
                direction,
                pitch,
                whole,
                part,
                hand,
                reversed,
                ..
            } => match shape(0) {
                Some(faces) => {
                    let axis = crate::kernel::Axis { origin, direction };
                    match KernelRequest::helix(faces, axis, pitch, whole, part, hand, reversed) {
                        // A sweep that hangs is kept for the session ([`Hang::Helix`]).
                        Ok(request) => {
                            match map(self.kernel.submit(generation, request).wait(), built) {
                                Outcome::Done(Err(error)) => {
                                    Outcome::Done(Err(kept_if_hung(error, Hang::Helix)))
                                }
                                other => other,
                            }
                        }
                        Err(e) => Outcome::Done(Err(e)),
                    }
                }
                None => missing(),
            },
            Step::Sweep {
                path,
                orientation,
                placement,
                ..
            } => match shape(0) {
                Some(faces) => {
                    match KernelRequest::sweep_along(faces, &path, orientation, placement) {
                        Ok(request) => map(self.kernel.submit(generation, request).wait(), built),
                        Err(e) => Outcome::Done(Err(e)),
                    }
                }
                None => missing(),
            },
        }
    }
}

/// What a panic said, if it said anything.
fn panic_text(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<&str>()
        .map(|said| (*said).to_owned())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic with no message".to_owned())
}

/// `built`, with `summary`, the one its measure has had this round, if it holds none yet: a
/// solid summarized but still being described. A through-all hole's faces read their base's
/// box from it (`Step::HoleThrough`), waiting for that summary rather than the description.
/// Any other step reads only its inputs' shapes, so it's given to every step alike: the
/// summary is the solid's own, the one its measured copy will hold.
fn with_summary(built: &Arc<Built>, summary: Option<&ShapeSummary>) -> Arc<Built> {
    match (built.summary(), summary) {
        (None, Some(summary)) => Arc::new(built.summarized(summary.clone())),
        _ => Arc::clone(built),
    }
}

/// Releases step `key`'s users waiting on it, now that it's built: each made ready once
/// nothing else holds it. How many were.
fn release(s: &mut Schedule, key: Key) -> usize {
    let mut woken = 0;
    for user in s.users.remove(&key).unwrap_or_default() {
        let now_ready = s.waiting.get_mut(&user).is_some_and(|n| {
            *n = n.saturating_sub(1);
            *n == 0
        });
        if now_ready {
            s.waiting.remove(&user);
            s.ready.push_back(Job::Make(user));
            woken += 1;
        }
    }
    woken
}

fn map<T, U>(outcome: Outcome<T>, f: impl FnOnce(T) -> U) -> Outcome<U> {
    match outcome {
        Outcome::Done(result) => Outcome::Done(result.map(f)),
        Outcome::Superseded => Outcome::Superseded,
    }
}

/// What a round finds of the faces of the sketches, and the references of the construction
/// planes, its plan has waiting ([`placed_faces`]): those it places (a sketch's frame, a
/// plane's normal and offset, or why there's none), and those that still wait, each with
/// the feature whose solid it waits for, by feature.
#[derive(Default)]
struct Faces {
    placed: BTreeMap<FeatureId, Placed>,
    waiting: BTreeMap<FeatureId, FeatureId>,
}

/// What the round's `model` finds of the face of each sketch on a face, and of the
/// references of each construction plane, that `plan` has waiting (docs/ports/attacher.md,
/// *Where the face is looked for*; docs/ports/construction-planes.md, section 7.4), each
/// looked for in the solids live at its place ([`faces_at`]) and placed there
/// (`face_plane::place`, `plane::place`, through [`resolved`]). A sketch
/// placed on a frame whose profile (in `swept`) would reach past a kilometre there is
/// refused ([`beyond_reach`](crate::face_plane::beyond_reach)).
fn placed_faces(
    document: &Checked,
    plan: &Plan,
    model: &Model,
    swept: &BTreeMap<FeatureId, Swept>,
) -> Faces {
    use crate::face_plane::Resolved;
    let mut faces = Faces::default();
    let waiting = plan
        .features
        .iter()
        .enumerate()
        .filter(|(_, planned)| matches!(planned.on_face, OnFace::Waits))
        .map(|(at, _)| at);
    let maker = |f: &FeatureId| plan.maker(f);
    // The planes placed so far in this look, for a plane built on one placed before it here.
    let mut planes: BTreeMap<FeatureId, Placed> = BTreeMap::new();
    let found = faces_at(
        document,
        model,
        &plan.waits,
        waiting,
        &maker,
        |feature, related, others, _| {
            let made = resolved(document, plan, feature, related, others, &maker, &planes);
            if let (Operation::Plane { .. }, Resolved::Placed(placed)) = (&feature.operation, &made)
            {
                planes.insert(feature.id.clone(), placed.clone());
            }
            made
        },
    );
    for (sketch, found) in found {
        match found {
            AtPlace::Waits(on) | AtPlace::Found(Resolved::Waits(on)) => {
                faces.waiting.insert(sketch, on);
            }
            AtPlace::Unnamed(solid) => {
                faces.placed.insert(
                    sketch.clone(),
                    Placed::Failed(
                        silico_bug(&format!(
                            "{solid}'s solid built, but its elements couldn't be named"
                        ))
                        .with_feature(sketch.as_str()),
                    ),
                );
            }
            AtPlace::Found(Resolved::Placed(Placed::Frame(frame))) => {
                let placed = match placeable(document, &sketch, frame, swept.get(&sketch)) {
                    Some(error) => Placed::Failed(error),
                    None => Placed::Frame(frame),
                };
                faces.placed.insert(sketch, placed);
            }
            AtPlace::Found(Resolved::Placed(placed)) => {
                faces.placed.insert(sketch, placed);
            }
        }
    }
    faces
}

/// What a round finds of `feature`, a sketch on a face or a plane that names an element of
/// the model, among `related` and `others`, the solids live at its place ([`faces_at`]): a
/// sketch's face placed by `face_plane::place`; a plane by `plane::place`, its references
/// found as a face sketch's face is ([`LivePlanes`]), a plane it's built on as `planes` (those
/// placed earlier in the same look) or the plan has it.
fn resolved<'m>(
    document: &Checked,
    plan: &Plan,
    feature: &crate::document::Feature,
    related: &[Live<'m>],
    others: &dyn Fn() -> Vec<Live<'m>>,
    maker: &dyn Fn(&FeatureId) -> Option<Maker>,
    planes: &BTreeMap<FeatureId, Placed>,
) -> crate::face_plane::Resolved {
    use crate::face_plane::Resolved;
    use crate::plane::Stop;
    match &feature.operation {
        Operation::Sketch(drawn) => match drawn.plane.face() {
            Some(face) => crate::face_plane::place(&feature.id, face, related, others, maker),
            None => Resolved::Placed(Placed::Failed(
                silico_bug("a sketch on no face was looked for as one on a face")
                    .with_feature(feature.id.as_str()),
            )),
        },
        Operation::Plane { method, reversed } => {
            let mut found = LivePlanes {
                document,
                plan,
                plane: &feature.id,
                related,
                others,
                maker,
                planes,
            };
            match crate::plane::place(&feature.id, method, *reversed, &mut found) {
                Ok(at) => Resolved::Placed(Placed::Plane(at)),
                Err(Stop::Waits(on)) => Resolved::Waits(on),
                Err(Stop::Not(placed)) => Resolved::Placed(placed),
            }
        }
        _ => Resolved::Placed(Placed::Failed(
            silico_bug("a feature that's no sketch or plane was looked for as one")
                .with_feature(feature.id.as_str()),
        )),
    }
}

/// A plane's references as a round finds them, among the solids live at its place: each name
/// looked for as a face sketch's face is (`face_plane::found_element`), in the solids built
/// from its makers, `related`, `others` read for a broken one's candidates; and a plane it's
/// built on as those placed earlier in the same look, `planes`, or the plan has it.
struct LivePlanes<'r, 'm> {
    document: &'r Checked,
    plan: &'r Plan,
    plane: &'r FeatureId,
    related: &'r [Live<'m>],
    others: &'r dyn Fn() -> Vec<Live<'m>>,
    maker: &'r dyn Fn(&FeatureId) -> Option<Maker>,
    planes: &'r BTreeMap<FeatureId, Placed>,
}

impl LivePlanes<'_, '_> {
    /// The element of `kind` that `name`, in `field`, names.
    fn found(
        &self,
        name: &crate::document::ElementName,
        field: crate::document::NameField,
        kind: ElementKind,
    ) -> Result<crate::face_plane::Found, crate::plane::Stop> {
        use crate::face_plane::Found;
        use crate::plane::Stop;
        let seeker = crate::face_plane::Seeker::plane(self.plane, field);
        match crate::face_plane::found_element(
            &seeker,
            name.as_str(),
            kind,
            self.related,
            self.others,
            self.maker,
        ) {
            Ok(Found::Not(placed)) => Err(Stop::Not(placed)),
            // As met: describing the solid, which names no feature of its own.
            Ok(Found::Undescribed(error)) => Err(Stop::Not(Placed::Failed(error))),
            Ok(found) => Ok(found),
            Err(on) => Err(Stop::Waits(on)),
        }
    }

    /// A bug's stop: an element found as another kind than its field's.
    fn retyped(&self, field: crate::document::NameField) -> crate::plane::Stop {
        crate::plane::Stop::Not(Placed::Failed(
            silico_bug(&format!(
                "a plane's {field} was found as another kind of element than it names"
            ))
            .with_feature(self.plane.as_str()),
        ))
    }
}

impl crate::plane::References for LivePlanes<'_, '_> {
    fn plane(&mut self, plane: &FeatureId) -> Result<crate::plane::PlaneAt, crate::plane::Stop> {
        use crate::plane::Stop;
        match self.planes.get(plane) {
            Some(Placed::Plane(at)) => Ok(*at),
            Some(_) => Err(Stop::Not(Placed::Blocked {
                on: plane.clone(),
                through: Vec::new(),
            })),
            None => placing_of(self.document, &self.plan.features, plane),
        }
    }

    fn face(
        &mut self,
        name: &crate::document::ElementName,
        field: crate::document::NameField,
    ) -> Result<([f64; 3], [f64; 3]), crate::plane::Stop> {
        match self.found(name, field, ElementKind::Face)? {
            crate::face_plane::Found::Plane { normal, location } => {
                match silico_protocol::FaceFrame::unit_normal(normal) {
                    Ok(normal) => Ok((normal, location)),
                    // `describe` gives a plane's normal as a unit, to its tolerance: one that
                    // isn't is a fault in Silico's.
                    Err(invalid) => Err(crate::plane::Stop::Not(Placed::Failed(
                        silico_bug(&format!(
                            "the kernel described a plane's face so no plane can be made of it: {}",
                            invalid.message
                        ))
                        .with_feature(self.plane.as_str())
                        .with_elements([crate::references::cut_short(name.as_str())]),
                    ))),
                }
            }
            _ => Err(self.retyped(field)),
        }
    }

    fn edge(
        &mut self,
        name: &crate::document::ElementName,
        field: crate::document::NameField,
    ) -> Result<silico_protocol::EdgeDescription, crate::plane::Stop> {
        match self.found(name, field, ElementKind::Edge)? {
            crate::face_plane::Found::Edge(edge) => Ok(edge),
            _ => Err(self.retyped(field)),
        }
    }

    fn vertex(
        &mut self,
        name: &crate::document::ElementName,
        field: crate::document::NameField,
    ) -> Result<[f64; 3], crate::plane::Stop> {
        match self.found(name, field, ElementKind::Vertex)? {
            crate::face_plane::Found::Vertex(point) => Ok(point),
            _ => Err(self.retyped(field)),
        }
    }
}

/// What a look ahead ([`Engine::look_ahead`]) finds of the face of each sketch at `sketches`
/// (places of sketches on faces, and of construction planes, `plan` has waiting: a plane is
/// placed as a sketch's face is, by `plane::place`), in `model`, the model of `plan` as far
/// as the round has built it (`done`, with the measures still to come `measuring`), looked
/// for as the round's end looks for it ([`faces_at`]): on a frame, if every solid its face
/// may be in is built and described in `model`, and `face_plane::place` finds a frame there;
/// settled on none, if those solids are all built and described but it finds none, or if
/// every feature they're made from has settled ([`settled_feature`]); or else the features
/// to wait for. A built and described solid there is one the round's end finds the same
/// (its outcome follows from what it's made from, settled too, or it wouldn't read built),
/// and a frame is found from those solids alone, so a frame found here is the round's
/// end's. A sketch whose name's makers' chains wait on a face not placed yet, or whose solid
/// couldn't be named, isn't looked at: the plan that places those, or the round's end, does.
fn ahead_faces(
    document: &Checked,
    plan: &Plan,
    model: &Model,
    sketches: Vec<usize>,
    done: &BTreeMap<Key, StepResult>,
    measuring: &BTreeSet<Key>,
) -> Vec<(FeatureId, Look)> {
    use crate::face_plane::Resolved;
    let maker = |f: &FeatureId| plan.maker(f);
    // The planes placed so far in this look, for a plane built on one placed before it here;
    // and those not settled yet, with what each waits to settle, for a plane built on one.
    let mut planes: BTreeMap<FeatureId, Placed> = BTreeMap::new();
    let mut unsettled: BTreeMap<FeatureId, BTreeSet<usize>> = BTreeMap::new();
    let found = faces_at(
        document,
        model,
        &plan.waits,
        sketches,
        &maker,
        |feature, related, others, tails| {
            let described = related.iter().all(|solid| {
                matches!(
                    solid,
                    Live::Built {
                        description: Ok(_),
                        ..
                    }
                )
            });
            if described {
                let made = resolved(document, plan, feature, related, others, &maker, &planes);
                return match made {
                    Resolved::Placed(Placed::Frame(frame)) => Look::Frame(frame),
                    Resolved::Placed(Placed::Plane(at)) => {
                        planes.insert(feature.id.clone(), Placed::Plane(at));
                        Look::Plane(at)
                    }
                    // On a plane not settled yet in this look: unsettled as it is, so it's
                    // looked at again once that plane is placed, not left for the round's end.
                    Resolved::Waits(on) => match unsettled.get(&on).cloned() {
                        Some(features) => {
                            unsettled.insert(feature.id.clone(), features.clone());
                            Look::Unsettled(features)
                        }
                        None => Look::Left,
                    },
                    Resolved::Placed(_) => Look::Left,
                };
            }
            let features = made_from(plan, tails);
            if features
                .iter()
                .all(|&f| settled_feature(plan, f, done, measuring))
            {
                Look::Left
            } else {
                if let Operation::Plane { .. } = feature.operation {
                    unsettled.insert(feature.id.clone(), features.clone());
                }
                Look::Unsettled(features)
            }
        },
    );
    found
        .into_iter()
        .filter_map(|(sketch, at)| match at {
            AtPlace::Found(look) => Some((sketch, look)),
            AtPlace::Waits(_) => None,
            AtPlace::Unnamed(_) => Some((sketch, Look::Left)),
        })
        .collect()
}

/// What [`faces_at`] finds at a sketch's place.
enum AtPlace<R> {
    /// What was made of the face, from the solids live there.
    Found(R),
    /// A link before the sketch of a chain one of its name's makers begins waits, not built
    /// yet: that link's feature.
    Waits(FeatureId),
    /// A solid that could hold the face built, but its elements couldn't be named (a bug's):
    /// its feature.
    Unnamed(FeatureId),
}

/// The default `x` of a sketch on a face, `plane.face` of the sketch at `at` in `document`,
/// as `add_feature` names it when the request leaves it out (M4.1 section 5; F1): its face
/// looked for in `model`, as a rebuild looks for it ([`faces_at`]), and the face's
/// `default_x` taken, or why it can't be (`face_plane::default_x`). `model` is the model of
/// the document the sketch is added to: every feature before its place is that document's,
/// unchanged, so the solids live there are as the model has them. None for a feature at
/// `at` that isn't a sketch on a face.
pub(crate) fn default_x(document: &Checked, model: &Model, at: usize) -> Option<Defaulted> {
    let maker = |f: &FeatureId| {
        document
            .feature(f)
            .ok()
            .and_then(|feature| Maker::of(&feature.operation))
    };
    let found = faces_at(
        document,
        model,
        &BTreeSet::new(),
        [at],
        &maker,
        |sketch, related, others, _| match &sketch.operation {
            Operation::Sketch(drawn) => match drawn.plane.face() {
                Some(face) => {
                    crate::face_plane::default_x(&sketch.id, &face.face, related, others, &maker)
                }
                None => Defaulted::Undescribed(
                    silico_bug("a sketch on no face was looked for as one on a face")
                        .with_feature(sketch.id.as_str()),
                ),
            },
            _ => Defaulted::Undescribed(
                silico_bug("a feature that isn't a sketch was looked for as one on a face")
                    .with_feature(sketch.id.as_str()),
            ),
        },
    );
    let (sketch, found) = found.into_iter().next()?;
    Some(match found {
        AtPlace::Found(defaulted) => defaulted,
        AtPlace::Waits(on) => Defaulted::Waits(on),
        AtPlace::Unnamed(solid) => Defaulted::Refused(Placed::Failed(
            silico_bug(&format!(
                "{solid}'s solid built, but its elements couldn't be named"
            ))
            .with_feature(sketch.as_str()),
        )),
    })
}

/// What `resolve` makes of the face of each sketch on a face, or the references of each
/// construction plane, at the places `sketches` (in timeline order) of `document`, each
/// looked for in the solids live at its place in the timeline (docs/ports/attacher.md,
/// *Where the face is looked for*), as `model` has them: those made by features before it,
/// unsuppressed, and consumed by none before it (a suppressed feature's base passed
/// through, `document::suppression::consumed`): M4.1 section 5's rule for `add_feature`.
/// Only those built from one of its name's makers can hold it, so only they're `resolve`'s
/// `related` solids, waited for, or block it; the rest, `others`, are read for a broken
/// name's candidates, and the related solids' places are `resolve`'s last argument. A
/// feature in `waits` (by place) isn't built yet, so its solid waits. By sketch, in order; a
/// place that isn't a sketch on a face or a plane is passed over, and a plane that names no
/// element is given no solids.
///
/// Linear in the timeline each round, however many sketches wait: each solid has at most
/// one consumer (the gate's consumed-solid rule), so what's made from a maker is one chain
/// of consumers, and the solid of it live at a sketch's place is the chain's last link
/// before the sketch. Each maker's chain is walked once a round, up to its first link that
/// waits (every link after it waits too: each uses the one before), and each feature's
/// inputs are read once a round; the solids live at each sketch's place are kept as the
/// timeline is walked, for a broken name's candidates.
fn faces_at<'m, R>(
    document: &Checked,
    model: &'m Model,
    waits: &BTreeSet<usize>,
    sketches: impl IntoIterator<Item = usize>,
    maker: &dyn Fn(&FeatureId) -> Option<Maker>,
    mut resolve: impl FnMut(
        &crate::document::Feature,
        &[Live<'m>],
        &dyn Fn() -> Vec<Live<'m>>,
        &BTreeSet<usize>,
    ) -> R,
) -> Vec<(FeatureId, AtPlace<R>)> {
    let features = &document.document().features;
    let mut found = Vec::new();
    let mut sketches = sketches.into_iter().peekable();
    if sketches.peek().is_none() {
        return found;
    }
    // Once a round: what stands for each feature's solid, and each solid's consumer (by
    // place, through what stands for each input), with the solids each feature consumes:
    // so a solid is live at a sketch's place exactly when none consumes it before the
    // sketch. Each a function of earlier features alone, so the same for every sketch.
    let place = |id: &FeatureId| document.place(id);
    let standing = crate::document::suppression::standing(features, &place);
    let mut consumer: Vec<Option<usize>> = vec![None; features.len()];
    let mut consumes: Vec<Vec<usize>> = vec![Vec::new(); features.len()];
    for (c, feature) in features.iter().enumerate() {
        face_walked(1);
        if feature.suppressed {
            continue;
        }
        let inputs = crate::document::suppression::effective_inputs(features, &standing, &place, c);
        for (_, stands) in inputs {
            if let Some(s) = stands
                && let Some(slot) = consumer.get_mut(s)
                && slot.is_none()
            {
                *slot = Some(c);
                if let Some(consumed) = consumes.get_mut(c) {
                    consumed.push(s);
                }
            }
        }
    }
    // The feature `j`'s solid as the round has it.
    let live = |j: usize, feature: &crate::document::Feature| -> Option<Result<Live<'m>, ()>> {
        if waits.contains(&j) {
            return Some(Ok(Live::Waits(feature.id.clone())));
        }
        match model.outcome(&feature.id)? {
            FeatureOutcome::Built { built, .. } => {
                // A built feature's map is named from its history: none is a bug's.
                let Some(map) = model.element_map(&feature.id) else {
                    return Some(Err(()));
                };
                let description = match built.description() {
                    Some(description) => Ok(description),
                    None => Err(built
                        .why_undescribed()
                        .or_else(|| model.unmeasured(&feature.id))
                        .cloned()
                        .unwrap_or_else(|| {
                            silico_bug("a live solid built, but it wasn't described")
                                .with_feature(feature.id.as_str())
                        })),
                };
                Some(Ok(Live::Built { map, description }))
            }
            FeatureOutcome::Failed(_) | FeatureOutcome::Broken { .. } => Some(Ok(Live::Failed {
                root: feature.id.clone(),
                solid: feature.id.clone(),
            })),
            FeatureOutcome::Blocked { on } => Some(Ok(Live::Failed {
                root: on.clone(),
                solid: feature.id.clone(),
            })),
            // Not live: a sketch makes no solid, and a suppressed feature is left out.
            FeatureOutcome::Sketch(_) | FeatureOutcome::Plane(_) | FeatureOutcome::Suppressed => {
                None
            }
        }
    };
    // Each maker's chain of consumers, by place, walked once a round on first need: its
    // links in order, and whether its last waits (the walk stops there: so does the rest).
    let mut chains: BTreeMap<usize, (Vec<usize>, bool)> = BTreeMap::new();
    let walk = |maker: usize| -> (Vec<usize>, bool) {
        let mut links = vec![maker];
        let mut at = maker;
        loop {
            face_walked(1);
            if waits.contains(&at) {
                return (links, true);
            }
            match consumer.get(at).copied().flatten() {
                Some(next) => {
                    links.push(next);
                    at = next;
                }
                None => return (links, false),
            }
        }
    };
    // The solids live at the place reached so far, by place: those made before it, not
    // suppressed, and consumed by none before it.
    let mut alive: BTreeSet<usize> = BTreeSet::new();
    let mut reached = 0;
    for at in sketches {
        let Some(sketch) = features.get(at) else {
            continue;
        };
        let names = looked_for(sketch);
        // A plane that names no element, on a plane that waits, is looked at too, with no
        // solids: placed in the same look as the plane it's on (section 7.4).
        if names.is_empty() && !matches!(sketch.operation, Operation::Plane { .. }) {
            continue;
        }
        face_walked(1);
        for (j, feature) in features.iter().enumerate().take(at).skip(reached) {
            face_walked(1);
            for consumed in consumes.get(j).into_iter().flatten() {
                alive.remove(consumed);
            }
            if !feature.suppressed && feature.operation.makes_solid() {
                alive.insert(j);
            }
        }
        reached = reached.max(at);
        // The features before it its name's makers, by place; and the solid of each one's
        // chain live here, its last link before the sketch: unless a link before the
        // sketch waits, when it waits for that link's.
        let makers: BTreeSet<usize> = names
            .iter()
            .filter_map(|text| crate::naming::Name::parse(text, maker).ok())
            .flat_map(|name| {
                name.features()
                    .into_iter()
                    .filter_map(|id| document.place(id).filter(|&p| p < at))
                    .collect::<Vec<_>>()
            })
            .collect();
        let mut tails: BTreeSet<usize> = BTreeSet::new();
        let mut waits_on = None;
        for maker in makers {
            let (links, last_waits) = chains.entry(maker).or_insert_with(|| walk(maker));
            let before = links.partition_point(|&link| link < at);
            let Some(&tail) = before.checked_sub(1).and_then(|i| links.get(i)) else {
                continue;
            };
            if *last_waits && before == links.len() {
                // The chain's last link walked, which waits, is before the sketch.
                waits_on = waits_on.or_else(|| features.get(tail).map(|f| f.id.clone()));
                continue;
            }
            if alive.contains(&tail) {
                tails.insert(tail);
            }
        }
        if let Some(on) = waits_on {
            found.push((sketch.id.clone(), AtPlace::Waits(on)));
            continue;
        }
        let mut related = Vec::new();
        let mut unnamed = None;
        for &j in &tails {
            let Some(feature) = features.get(j) else {
                continue;
            };
            match live(j, feature) {
                Some(Ok(solid)) => related.push(solid),
                Some(Err(())) => {
                    unnamed = Some(feature.id.clone());
                    break;
                }
                None => {}
            }
        }
        if let Some(solid) = unnamed {
            found.push((sketch.id.clone(), AtPlace::Unnamed(solid)));
            continue;
        }
        // The rest of the live solids, read only for a broken name's candidates (a solid
        // whose map couldn't be named offers none).
        let others = || {
            alive
                .iter()
                .filter(|j| !tails.contains(j))
                .filter_map(|&j| live(j, features.get(j)?)?.ok())
                .collect()
        };
        let made = resolve(sketch, &related, &others, &tails);
        found.push((sketch.id.clone(), AtPlace::Found(made)));
    }
    found
}

/// The names of elements of the model that `feature` is placed by, looked for in the solids
/// live at its place: a sketch on a face's face; a construction plane's references that are
/// names (its `from` face, its hinge, its points, its edge), in the order it stores them.
/// None for any other feature, and for a plane that names no element (it's placed from the
/// origin's planes and other planes: as it's planned, or in the look that places the plane
/// it's on).
fn looked_for(feature: &crate::document::Feature) -> Vec<&str> {
    match &feature.operation {
        Operation::Sketch(drawn) => drawn
            .plane
            .face()
            .map(|face| face.face.as_str())
            .into_iter()
            .collect(),
        Operation::Plane { .. } => feature
            .operation
            .stored_names()
            .map(|(_, name)| name.as_str())
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
thread_local! {
    /// What [`face_walks`] says.
    static FACE_WALKS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many steps [`placed_faces`] has taken on this thread so far: one for each feature
/// whose inputs it read, each link of a maker's chain walked, each sketch whose face it
/// looked for, and each feature passed to keep the solids live at a sketch's place.
#[cfg(test)]
pub(crate) fn face_walks() -> u64 {
    FACE_WALKS.with(std::cell::Cell::get)
}

/// `steps` more of [`placed_faces`]' walk, for [`face_walks`].
fn face_walked(steps: u64) {
    #[cfg(test)]
    FACE_WALKS.with(|walks| walks.set(walks.get() + steps));
    #[cfg(not(test))]
    let _ = steps;
}

/// Why the sketch `sketch` of `document`, its face's frame resolved as `frame`, can't be
/// placed there, if it can't (docs/ports/attacher.md, *The frame*): its profile (`swept`'s,
/// if a feature sweeps it), or the axis a revolve or groove of it turns about, placed past
/// a kilometre on any axis of the model ([`beyond_reach`](crate::face_plane::beyond_reach)):
/// `invalid_input` naming the sketch and `plane`, in the document's terms, so no later
/// request is refused naming a value the document never wrote. (A frame no sketch can be
/// placed on at all is refused as it's made: `face_plane::place`.) An axis that's no axis
/// of the profile is its feature's own refusal, left to its plan.
fn placeable(
    document: &Checked,
    sketch: &FeatureId,
    frame: silico_protocol::FaceFrame,
    swept: Option<&Swept>,
) -> Option<Error> {
    let swept = swept?;
    let profile = swept.profile.as_ref().ok()?;
    let plane = silico_protocol::SketchPlane::Face(frame);
    if let Some(error) = crate::face_plane::beyond_reach(sketch, &profile.faces(plane)) {
        return Some(error);
    }
    document.document().features.iter().find_map(|feature| {
        let made = feature.operation.made();
        let turns = matches!(
            made,
            Made::SketchFeature(SketchFeature::Revolve | SketchFeature::Groove)
        );
        let helix = matches!(
            made,
            Made::SketchFeature(SketchFeature::Helix | SketchFeature::HelixCut)
        );
        if feature.suppressed || !(turns || helix) || feature.operation.sketch() != Some(sketch) {
            return None;
        }
        let line = if helix {
            crate::sketch_feature::axis_line(document, &feature.id, &swept.solution).ok()?
        } else {
            crate::sketch_feature::check_axis(document, &feature.id, &swept.solution, profile).ok()?
        };
        let at = plane.place(line.origin);
        let within = at
            .iter()
            .all(|c| c.is_finite() && c.abs() <= silico_protocol::MAX_LENGTH);
        let named = feature.operation.axis().map_or("axis", |a| a.as_str());
        (!within).then(|| {
            Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "{}'s axis {named}, placed on the sketch's face's frame, passes through {at:?}: past 1e6 mm (a kilometre) of the model's origin, as far as an axis may be",
                    feature.id
                ),
            )
            .with_feature(sketch.as_str())
            .with_parameter("plane")
            .with_element(named)
            .with_suggestion(format!(
                "draw {}'s axis nearer the face's origin, or put the sketch on a face nearer the model's origin",
                feature.id
            ))
        })
    })
}

/// What became of each feature of `source`, from its steps' results (`settled`), and the
/// bodies.
fn model(
    source: &Arc<Checked>,
    plan: &Plan,
    settled: Results<'_>,
    solutions: &SketchResults,
    generation: Generation,
    known: NamedMaps,
) -> Model {
    let done = settled.done;
    let mut features: Vec<(FeatureId, FeatureOutcome)> = Vec::with_capacity(plan.features.len());
    let mut diagnoses = BTreeMap::new();
    for planned in &plan.features {
        // A feature it waits on that didn't build blocks it, on the failure at the root: its
        // base, then the sketch it sweeps, then the planes it names ([`Planned::waits_on`]).
        let blocked = planned.waits_on().find_map(|&i| match features.get(i) {
            Some((id, FeatureOutcome::Failed(_) | FeatureOutcome::Broken { .. })) => {
                Some(id.clone())
            }
            Some((_, FeatureOutcome::Blocked { on })) => Some(on.clone()),
            // A feature uses a suppressed one only through what stands for it.
            Some((
                _,
                FeatureOutcome::Built { .. }
                | FeatureOutcome::Sketch(_)
                | FeatureOutcome::Plane(_)
                | FeatureOutcome::Suppressed,
            ))
            | None => None,
        });
        // A sketch's solve is read whatever holds it back: one on a plane that isn't placed
        // is solved all the same, as one on a face is before it's placed, so its read gives
        // its 2D.
        if !planned.suppressed
            && let Some(solved) = planned.sketch.and_then(|key| solutions.get(&key))
        {
            diagnoses.insert(planned.id.clone(), solved.diagnosed.clone());
        }
        let outcome = match (blocked, planned.sketch) {
            _ if planned.suppressed => FeatureOutcome::Suppressed,
            (Some(on), _) => FeatureOutcome::Blocked { on },
            (None, Some(key)) => {
                let solved = solutions.get(&key);
                // A sketch on a face is placed before it's solved, as FreeCAD attaches it
                // before its solve: a face that couldn't be resolved is its outcome.
                match (&planned.on_face, solved) {
                    (OnFace::Placed(Placed::Broken(error)), _) => FeatureOutcome::Broken {
                        errors: vec![error.clone()],
                        total: 1,
                    },
                    (OnFace::Placed(Placed::Blocked { on, .. }), _) => {
                        FeatureOutcome::Blocked { on: on.clone() }
                    }
                    (OnFace::Placed(Placed::Failed(error)), _) => {
                        FeatureOutcome::Failed(error.clone())
                    }
                    // Every round resolves the first sketch on a face waiting (all it
                    // could be on is before it, and built): one left waiting is a bug.
                    (OnFace::Waits, _) => FeatureOutcome::Failed(
                        silico_bug("a sketch's face was never resolved")
                            .with_feature(planned.id.as_str()),
                    ),
                    // A sketch is placed on a frame, never as a plane.
                    (OnFace::Placed(Placed::Plane(_)), _) => FeatureOutcome::Failed(
                        silico_bug("a sketch was placed as a plane, not on a frame")
                            .with_feature(planned.id.as_str()),
                    ),
                    (OnFace::No | OnFace::Placed(Placed::Frame(_)), Some(solved)) => {
                        match &solved.result {
                            Ok(solution) => FeatureOutcome::Sketch(Arc::clone(solution)),
                            Err(error) => FeatureOutcome::Failed(error.clone()),
                        }
                    }
                    (OnFace::No | OnFace::Placed(Placed::Frame(_)), None) => {
                        FeatureOutcome::Failed(
                            silico_bug("a sketch wasn't solved").with_feature(planned.id.as_str()),
                        )
                    }
                }
            }
            // A plane: placed, or why not, as the plan or the rounds found it.
            (None, None) if matches!(planned.on_face, OnFace::Placed(_) | OnFace::Waits) => {
                match &planned.on_face {
                    OnFace::Placed(Placed::Plane(at)) => FeatureOutcome::Plane(*at),
                    OnFace::Placed(Placed::Broken(error)) => FeatureOutcome::Broken {
                        errors: vec![error.clone()],
                        total: 1,
                    },
                    OnFace::Placed(Placed::Blocked { on, .. }) => {
                        FeatureOutcome::Blocked { on: on.clone() }
                    }
                    OnFace::Placed(Placed::Failed(error)) => FeatureOutcome::Failed(error.clone()),
                    // Every round places the first plane waiting: one left waiting, or placed
                    // on a sketch's frame, is a bug.
                    OnFace::Placed(Placed::Frame(_)) | OnFace::Waits | OnFace::No => {
                        FeatureOutcome::Failed(
                            silico_bug("a plane was never placed")
                                .with_feature(planned.id.as_str()),
                        )
                    }
                }
            }
            (None, None) => match &planned.refused {
                Some(error) => FeatureOutcome::Failed(error.clone()),
                None => checked(
                    planned,
                    feature_outcome(planned, done, settled.unresolved),
                    &features,
                    done,
                    settled.unmeasured,
                ),
            },
        };
        features.push((planned.id.clone(), outcome));
    }
    let mut consumed = vec![false; features.len()];
    for (planned, (_, outcome)) in plan.features.iter().zip(&features) {
        if matches!(outcome, FeatureOutcome::Built { .. }) {
            for &i in &planned.uses {
                if let Some(c) = consumed.get_mut(i) {
                    *c = true;
                }
            }
        }
    }
    let bodies = features
        .iter()
        .zip(&consumed)
        .filter(|((_, outcome), consumed)| {
            !**consumed && matches!(outcome, FeatureOutcome::Built { .. })
        })
        .map(|((id, _), _)| id.clone())
        .collect();
    // Built features whose solids couldn't be measured: why, naming the feature.
    let unmeasured = features
        .iter()
        .filter_map(|(id, outcome)| match outcome {
            FeatureOutcome::Built { key, .. } => settled
                .unmeasured
                .get(key)
                .map(|error| (id.clone(), error.clone().with_feature(id.as_str()))),
            FeatureOutcome::Failed(_)
            | FeatureOutcome::Broken { .. }
            | FeatureOutcome::Blocked { .. }
            | FeatureOutcome::Sketch(_)
            | FeatureOutcome::Plane(_)
            | FeatureOutcome::Suppressed => None,
        })
        .collect::<Vec<_>>();
    let naming = naming(plan, &features, done);
    let maps = (0..features.len()).map(|_| OnceLock::new()).collect();
    let entries = (0..features.len()).map(|_| OnceLock::new()).collect();
    let unmeasured_index = Arc::new(FeatureIndex::new(unmeasured.iter().map(|(id, _)| id)));
    let frames = plan
        .features
        .iter()
        .filter_map(|planned| match &planned.on_face {
            OnFace::Placed(Placed::Frame(frame)) => Some((planned.id.clone(), *frame)),
            OnFace::No | OnFace::Waits | OnFace::Placed(_) => None,
        })
        .collect();
    let blocked_through = plan
        .features
        .iter()
        .filter(|planned| !planned.suppressed)
        .filter_map(|planned| match &planned.on_face {
            OnFace::Placed(Placed::Blocked { through, .. }) => {
                Some((planned.id.clone(), through.clone()))
            }
            OnFace::No | OnFace::Waits | OnFace::Placed(_) => None,
        })
        .collect();
    // Every verdict kept (section 4.2): each pattern's copies, step by step, as far as its
    // steps built, whatever its own outcome.
    let patterns = plan
        .features
        .iter()
        .filter_map(|planned| {
            let Some(Check::Pattern(check)) = &planned.check else {
                return None;
            };
            let verdicts: Vec<StepVerdict> = check
                .steps
                .iter()
                .zip(&planned.steps)
                .map_while(|(step, key)| match done.get(key) {
                    Some(Ok(built)) => built.history.as_ref().map(|history| {
                        crate::pattern::verdict(
                            history,
                            &step.instances,
                            &step.points,
                            step.original.clone(),
                            step.op,
                        )
                    }),
                    _ => None,
                })
                .collect();
            Some((planned.id.clone(), verdicts.into()))
        })
        .collect();
    Model {
        source: Arc::clone(source),
        generation,
        features,
        bodies,
        unmeasured,
        unmeasured_index,
        naming,
        maps,
        entries,
        live: Arc::default(),
        known,
        diagnoses: Arc::new(diagnoses),
        frames: Arc::new(frames),
        blocked_through: Arc::new(blocked_through),
        patterns: Arc::new(patterns),
    }
}

/// `feature`, a sketch of `document`, solved by `solver` as [`crate::sketch::solve`] solves
/// it, its diagnosis kept with its result: the answer's, read from the same reply; or, for a
/// sketch the translation refuses, whose constraints never reach the solver, the diagnosis
/// of its geometry alone beside that refusal ([`Diagnosed::untranslated`]), one solve of no
/// constraint. A solver that fails that diagnosis leaves the sketch's result the
/// translation's refusal, and its diagnosis the solver's failure.
fn solve_diagnosed(
    document: &Checked,
    feature: &FeatureId,
    solver: &mut dyn SketchSolver,
) -> SketchResult {
    let named = |e: Error| e.with_feature(feature.as_str());
    let sketch = match document.feature(feature) {
        Ok(Feature {
            operation: Operation::Sketch(sketch),
            ..
        }) => sketch,
        Ok(_) => {
            return SketchResult::failed(named(silico_bug(
                "a feature that isn't a sketch was solved as one",
            )));
        }
        Err(error) => return SketchResult::failed(error),
    };
    let _span = tracing::info_span!("solve sketch", feature = feature.as_str()).entered();
    match Translation::new(sketch) {
        Ok(translation) => match translation.solve(solver) {
            Ok(answer) => SketchResult::of(&answer, feature),
            Err(error) => SketchResult::failed(named(error)),
        },
        Err(refusal) => SketchResult {
            result: Err(named(refusal)),
            diagnosed: Diagnosed::untranslated(sketch, solver)
                .and_then(|diagnosed| {
                    diagnosed.ok_or_else(|| {
                        silico_bug("a sketch the translation refused was translated")
                    })
                })
                .map(Arc::new)
                .map_err(named),
        },
    }
}

/// What a feature's element names are a function of: its solid's step (what made it, and
/// so its history), its own ID and how it names (the names hold it), and its inputs'
/// naming keys. A feature with the same key is named alike, so a recompute takes its map
/// from the model before it rather than naming its elements again: an edit names only the
/// features it changes (`/break-it` found every map rebuilt on every edit).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct NamingKey([u8; 32]);

impl fmt::Debug for NamingKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "NamingKey({})", crate::hex(&self.0))
    }
}

/// How each built feature's elements are named, in timeline order: a primitive's by their
/// numbers, a boolean's from its inputs' names and its step's history
/// (docs/ports/naming.md), each with its naming key.
fn naming(
    plan: &Plan,
    features: &[(FeatureId, FeatureOutcome)],
    done: &BTreeMap<Key, StepResult>,
) -> Vec<Option<FeatureNaming>> {
    let mut naming: Vec<Option<FeatureNaming>> = Vec::with_capacity(features.len());
    for (planned, (_, outcome)) in plan.features.iter().zip(features) {
        let (FeatureOutcome::Built { .. }, Some(how)) = (outcome, planned.naming.as_ref()) else {
            naming.push(None);
            continue;
        };
        // Its own steps' results: a built feature's are all built.
        let steps: Option<Vec<Arc<Built>>> = planned
            .naming_steps()
            .map(|step| match done.get(step) {
                Some(Ok(built)) => Some(Arc::clone(built)),
                _ => None,
            })
            .collect();
        // (A feature whose inputs aren't named isn't either: naming it needs their maps.)
        // `features` are the plan's, in its order, and a built one's key is its last step's
        // (`feature_outcome`).
        naming.push(
            planned
                .naming_key
                .zip(steps)
                .map(|(key, steps)| FeatureNaming {
                    key,
                    how: how.clone(),
                    uses: planned.uses.clone(),
                    steps,
                }),
        );
    }
    naming
}

/// Feature `id`'s element map, as `how` names it: a primitive's by its numbers, an
/// operation's from its inputs' maps and its last step's history, and a sketch feature's in
/// three passes, one a step (design S3): its sketch's faces (that map kept in `known` by its
/// own key, so features sharing a sketch name it once), their sweep, and, with a base, its
/// fuse or cut of the base's map and the sweep's. `steps` are the feature's own steps'
/// results, in order (none with no history: no map). The one place maps are made, so the
/// names a model gives and those a fillet's references are found among are always the same.
fn named_as(
    id: &FeatureId,
    how: &Naming,
    inputs: &[&ElementMap],
    steps: &[Arc<Built>],
    known: &NamedMaps,
) -> Option<ElementMap> {
    let history = |i: usize| steps.get(i).and_then(|built| built.history.as_ref());
    Some(match how {
        Naming::Primitive(primitive) => ElementMap::primitive(id.clone(), primitive),
        Naming::Operation(operation) => ElementMap::operation(
            id.clone(),
            *operation,
            inputs,
            history(steps.len().checked_sub(1)?)?,
        ),
        Naming::SketchFeature(sweep) => {
            let swept = swept_map(id, sweep, history(0)?, history(1)?, known);
            match (inputs, steps.len()) {
                ([], 2) => swept,
                ([base], 3) => {
                    ElementMap::operation(id.clone(), sweep.operation, &[base, &swept], history(2)?)
                }
                _ => return None,
            }
        }
        Naming::Pattern(pattern) => {
            let base = inputs.first()?;
            // The identity passes its base's map through.
            if pattern.steps.is_empty() {
                return Some((*base).clone());
            }
            // Its own steps, then its originals' faces and sweeps (a loft's faces and loft).
            let (own, tools) = steps.split_at_checked(pattern.steps.len())?;
            let mut on: Option<ElementMap> = None;
            let mut tool = 0;
            for (step, copies) in own.iter().zip(&pattern.steps) {
                // What each instance copies: a sweep's tool, a hole's every hole (its points
                // in ID order, as its copies are placed), or the base's solid.
                let copied: Vec<ElementMap> = match (&copies.original, copies.copied) {
                    (Some((original, OriginalNaming::SketchFeature(sweep))), Copied::Tool) => {
                        let faces = tools.get(tool)?.history.as_ref()?;
                        let swept = tools.get(tool + 1)?.history.as_ref()?;
                        tool += 2;
                        vec![swept_map(original, sweep, faces, swept, known)]
                    }
                    (Some((original, OriginalNaming::Hole(hole))), Copied::Tool) => {
                        let faces = tools.get(tool)?.history.as_ref()?;
                        let turned = tools.get(tool + 1)?.history.as_ref()?;
                        tool += 2;
                        hole_tools(original, hole, faces, turned)
                    }
                    (Some((original, OriginalNaming::Loft(loft))), Copied::Tool) => {
                        let faces = loft
                            .sections
                            .iter()
                            .filter(|s| matches!(s.shape, crate::naming::LoftShape::Face { .. }))
                            .count();
                        let histories: Option<Vec<&History>> = (tool..tool + faces)
                            .map(|t| tools.get(t).and_then(|built| built.history.as_ref()))
                            .collect();
                        let lofted = tools.get(tool + faces)?.history.as_ref()?;
                        tool += faces + 1;
                        vec![ElementMap::loft(
                            original.clone(),
                            loft.operation,
                            &loft.sections,
                            &histories?,
                            lofted,
                            loft.ruled,
                            loft.closed,
                        )]
                    }
                    (None, Copied::Solid) => vec![(*base).clone()],
                    _ => return None,
                };
                let placed: Option<Vec<ElementMap>> = copies
                    .instances
                    .iter()
                    .flat_map(|instance| {
                        copied.iter().map(move |map| {
                            ElementMap::copy(
                                map,
                                id.clone(),
                                pattern.operation,
                                copies.copied,
                                instance,
                            )
                        })
                    })
                    .collect();
                let placed = placed?;
                let before = on.as_ref().unwrap_or(base);
                let maps: Vec<&ElementMap> = std::iter::once(before).chain(placed.iter()).collect();
                on = Some(ElementMap::operation(
                    id.clone(),
                    pattern.operation,
                    &maps,
                    step.history.as_ref()?,
                ));
            }
            on?
        }
        Naming::Loft(loft) => {
            // Each face section's faces, then the loft, then its fuse or cut.
            let faces = loft
                .sections
                .iter()
                .filter(|s| matches!(s.shape, crate::naming::LoftShape::Face { .. }))
                .count();
            let histories: Option<Vec<&History>> = (0..faces).map(history).collect();
            let lofted = ElementMap::loft(
                id.clone(),
                loft.operation,
                &loft.sections,
                &histories?,
                history(faces)?,
                loft.ruled,
                loft.closed,
            );
            match (inputs, steps.len().checked_sub(faces)?) {
                ([], 1) => lofted,
                ([base], 2) => ElementMap::operation(
                    id.clone(),
                    loft.operation,
                    &[base, &lofted],
                    history(faces + 1)?,
                ),
                _ => return None,
            }
        }
        Naming::Hole(hole) => {
            let ([base], [_, _, _]) = (inputs, steps) else {
                return None;
            };
            let (faces, turned, cut) = (history(0)?, history(1)?, history(2)?);
            let tools = hole_tools(id, hole, faces, turned);
            let maps: Vec<&ElementMap> = std::iter::once(*base).chain(tools.iter()).collect();
            ElementMap::operation(id.clone(), OpCode::Hole, &maps, cut)
        }
    })
}

/// Hole `id`'s tool's map at each of its points, in ID order: each named from its section at
/// its own point (`ElementMap::hole_profile`), by its faces' history `faces`, then its
/// revolution's, `turned`, the same for every hole: the first point's the tool's, each
/// other's its copy's, numbered as the tool's (`Copies`' history). A hole's cut names its
/// solid from them, and a pattern copies each (docs/ports/hole.md, 7.6 and 7.7).
fn hole_tools(
    id: &FeatureId,
    hole: &HoleNaming,
    faces: &History,
    turned: &History,
) -> Vec<ElementMap> {
    hole.points
        .iter()
        .map(|point| {
            let point = Arc::new(Name::Sketch {
                feature: hole.sketch.clone(),
                kind: ElementKind::Vertex,
                id: point.clone(),
            });
            let profile =
                ElementMap::hole_profile(id.clone(), &point, &hole.curves, &hole.vertices, faces);
            ElementMap::swept(id.clone(), OpCode::Hole, &profile, turned)
        })
        .collect()
}

/// The map of feature `id`'s sweep of its sketch's profile's faces (S3's second pass): the
/// faces' map, kept in `known` by its own key, so features sharing a sketch name it once,
/// from `faces`, the faces step's history, then the sweep's from it by `swept`, the sweep's.
/// A sketch feature's names pass through it, and a pattern's copies of the feature's tool
/// are named from it (N10).
fn swept_map(
    id: &FeatureId,
    sweep: &SketchFeatureNaming,
    faces: &History,
    swept: &History,
    known: &NamedMaps,
) -> ElementMap {
    let named = lock(known).get(&sweep.faces).map(Arc::clone);
    let faces = match named {
        Some(map) => map,
        None => kept_in(
            known,
            sweep.faces,
            ElementMap::sketch(
                sweep.sketch.clone(),
                &sweep.curves,
                &sweep.points,
                &sweep.regions,
                faces,
            ),
        ),
    };
    match (&sweep.path, sweep.operation) {
        // A sweep's walls and rails are named from its path too (docs/ports/sweep.md, §3).
        (Some(path), _) => {
            let along = ElementMap::path(path.sketch.clone(), &path.curves, &path.points);
            ElementMap::path_swept(
                id.clone(),
                sweep.operation,
                &faces,
                &along,
                swept,
                path.closed,
            )
        }
        (None, OpCode::Helix | OpCode::HelixCut) => {
            ElementMap::helix(id.clone(), sweep.operation, &faces, swept)
        }
        (None, _) => ElementMap::swept(id.clone(), sweep.operation, &faces, swept),
    }
}

/// `map`, kept in `known` by its naming key; or the one kept there first, so a map named in
/// two threads at once is one map.
fn kept_in(known: &NamedMaps, key: NamingKey, map: ElementMap) -> Arc<ElementMap> {
    Arc::clone(lock(known).entry(key).or_insert_with(|| Arc::new(map)))
}

/// What a hole's names come from beside its steps' histories, into a naming key's hash: its
/// sketch, its section's roles, and every hole point's ID.
fn hole_naming_hash(hash: &mut Sha256, hole: &HoleNaming) {
    hash.update((hole.sketch.as_str().len() as u64).to_be_bytes());
    hash.update(hole.sketch.as_str().as_bytes());
    for list in [&hole.curves, &hole.vertices] {
        hash.update((list.len() as u64).to_be_bytes());
        for role in list {
            hash.update((role.word().len() as u64).to_be_bytes());
            hash.update(role.word().as_bytes());
        }
    }
    hash.update((hole.points.len() as u64).to_be_bytes());
    for point in &hole.points {
        hash.update(point.as_str().as_bytes());
    }
}

/// What a sketch feature's names come from beside its steps' histories, into a naming key's
/// hash: its faces' map's key, and a sweep's path's IDs, which its steps' keys leave out
/// (two paths alike but for an ID make one step and two maps).
fn sketch_feature_naming_hash(hash: &mut Sha256, sweep: &SketchFeatureNaming) {
    hash.update(sweep.faces.0);
    if let Some(path) = &sweep.path {
        path.hash(hash);
    }
}

/// A feature's naming key: of the naming scheme, its solid's step `key`, its ID, how it
/// names, and its inputs' naming keys.
fn naming_key(key: Key, id: &FeatureId, how: &Naming, inputs: &[NamingKey]) -> NamingKey {
    let mut hash = Sha256::new();
    hash.update(NAMING_SCHEME);
    hash.update(key.0);
    hash.update(id.as_str().as_bytes());
    hash.update([match how {
        Naming::Primitive(_) => 0,
        Naming::Operation(op) => *op as u8 + 1,
        Naming::SketchFeature(sweep) => sweep.operation as u8 + 1,
        Naming::Pattern(pattern) => pattern.operation as u8 + 1,
        Naming::Hole(_) => OpCode::Hole as u8 + 1,
        Naming::Loft(loft) => loft.operation as u8 + 1,
    }]);
    // A loft's names come from its sections' IDs and its columns, which its steps' keys
    // leave out.
    if let Naming::Loft(loft) = how {
        hash.update(loft.digest);
    }
    // A hole's names come from its sketch's point IDs and its section's roles, which its
    // steps' keys leave out (docs/ports/hole.md, 7.4: its naming key every hole point's ID).
    if let Naming::Hole(hole) = how {
        hole_naming_hash(&mut hash, hole);
    }
    // A sketch feature's names come from its sketch's IDs too, which its steps' keys leave
    // out (design S3): two profiles alike but for an ID make one faces step and two maps.
    if let Naming::SketchFeature(sweep) = how {
        sketch_feature_naming_hash(&mut hash, sweep);
    }
    // A pattern's names come from which input each step copies, as a tool's (with its
    // sweep's names) or the solid's, and the instances it places (section 2.4).
    if let Naming::Pattern(pattern) = how {
        hash.update((pattern.steps.len() as u64).to_be_bytes());
        for step in &pattern.steps {
            hash.update([step.copied.letter() as u8]);
            if let Some((original, naming)) = &step.original {
                hash.update((original.as_str().len() as u64).to_be_bytes());
                hash.update(original.as_str().as_bytes());
                match naming {
                    OriginalNaming::SketchFeature(sweep) => {
                        sketch_feature_naming_hash(&mut hash, sweep)
                    }
                    OriginalNaming::Hole(hole) => hole_naming_hash(&mut hash, hole),
                    OriginalNaming::Loft(loft) => hash.update(loft.digest),
                }
            }
            hash.update((step.instances.len() as u64).to_be_bytes());
            for instance in step.instances.iter() {
                hash.update((instance.offsets().len() as u64).to_be_bytes());
                for offset in instance.offsets() {
                    hash.update(offset.to_be_bytes());
                }
            }
        }
    }
    for input in inputs {
        hash.update(input.0);
    }
    NamingKey(hash.finalize().into())
}

/// `outcome`, `planned`'s, as its result's check decides it (`Check`): a built feature
/// whose solid fails it is failed, in its own words, so what uses it is blocked on it. Read
/// from the solid's stored summary and history and its base's (`features`, decided before
/// it), the same whether the solid was made, kept, or read from the cache. A sketch feature's
/// solid that couldn't be measured can't be checked, and fails with why (`unmeasured`); an
/// M2 boolean's is built unchecked for its change, and says why, as before S7's rule reached
/// M2 booleans. A solid with no measure and no word why is Silico's fault, and fails as one
/// either way.
fn checked(
    planned: &Planned,
    outcome: FeatureOutcome,
    features: &[(FeatureId, FeatureOutcome)],
    done: &BTreeMap<Key, StepResult>,
    unmeasured: &BTreeMap<Key, Error>,
) -> FeatureOutcome {
    let (FeatureOutcome::Built { key, built }, Some(check)) = (&outcome, &planned.check) else {
        return outcome;
    };
    if let Check::Pattern(pattern) = check {
        return match pattern_checked(pattern, planned, features, done, unmeasured) {
            Ok(()) => outcome,
            Err(error) => FeatureOutcome::Failed(error),
        };
    }
    // Its base's measures and its own, or why they couldn't be had: a sweep's and a
    // boolean's base is its first input.
    let measures = || -> Result<_, Unmeasured> {
        let base = planned
            .uses
            .first()
            .and_then(|&b| features.get(b))
            .and_then(|(_, outcome)| match outcome {
                FeatureOutcome::Built { key, built } => Some((*key, built)),
                _ => None,
            });
        let base_key = base.map(|(key, _)| key);
        let base = base.and_then(|(_, built)| measured_of(built));
        match (base, measured_of(built)) {
            (Some(before), Some(after)) => Ok((before, after)),
            _ => Err(
                match unmeasured
                    .get(key)
                    .or_else(|| base_key.and_then(|k| unmeasured.get(&k)))
                {
                    Some(why) => Unmeasured::Said(why.clone().with_feature(planned.id.as_str())),
                    None => Unmeasured::Bug(
                        silico_bug("a feature's solid or its base's wasn't measured")
                            .with_feature(planned.id.as_str()),
                    ),
                },
            ),
        }
    };
    let decided = match check {
        Check::Boolean { op, base, tool } => {
            let solids = built.history.as_ref().map_or(1, |h| h.result.solids);
            // Its change judged where both solids were measured: an M2 boolean whose solid or
            // base couldn't be, and that says why (`unmeasured`), is built, as before S7's
            // rule reached it; a measure missing for no reason is Silico's fault.
            crate::sketch_feature::check_boolean_solids(&planned.id, *op, base, tool, solids)
                .and_then(|()| match measures() {
                    Ok((before, after)) => crate::sketch_feature::check_boolean_change(
                        &planned.id,
                        *op,
                        base,
                        &before,
                        &after,
                    ),
                    Err(Unmeasured::Said(_)) => Ok(()),
                    Err(Unmeasured::Bug(error)) => Err(error),
                })
        }
        Check::SketchFeature(check) => {
            measures()
                .map_err(Unmeasured::error)
                .and_then(|(before, after)| {
                    crate::sketch_feature::check_result(
                        &check.feature,
                        check.kind,
                        &check.base,
                        &before,
                        &after,
                    )
                })
        }
        Check::Hole(hole) => measures()
            .map_err(Unmeasured::error)
            .and_then(|(before, after)| {
                crate::sketch_feature::check_hole_result(&hole.feature, &hole.base, &before, &after)
            }),
        Check::Pattern(_) => Ok(()),
    };
    // An M2 cut that couldn't be measured is built, as above: what it took isn't known.
    let decided = decided.and_then(|()| match (left_no_face(check, built), measures()) {
        (Some((word, base)), Ok((before, after))) => Err(crate::sketch_feature::no_face_left(
            &planned.id,
            word,
            base,
            &before,
            &after,
        )),
        _ => Ok(()),
    });
    match decided {
        Ok(()) => outcome,
        Err(error) => FeatureOutcome::Failed(error),
    }
}

/// The word and the base of `check`'s feature, where it's a cut by one tool and no face of
/// `built`, its result, is that tool's. A cut that takes something from one solid and leaves
/// one leaves a wall, and the wall is its tool's: so one with none took nothing real, or OCCT
/// got it wrong (docs/ports/booleans.md, *Where Silico differs on purpose*). Read from the
/// history, never the names, which give a pocket's flat ends to its sketch; and "none" is none
/// at all, as a right cut's can all be its base's too. A pattern, a mirror, and a hole, each a
/// step of copies, aren't asked: a right copy's walls can all lie inside its neighbours'
/// (docs/design/m6.0-patterns.md, section 4.3), and their warnings say what changed nothing.
fn left_no_face<'a>(check: &'a Check, built: &Built) -> Option<(&'static str, &'a FeatureId)> {
    let (word, base) = match check {
        Check::Boolean {
            op: op @ BooleanOp::Cut,
            base,
            ..
        } => (op.word(), base),
        Check::SketchFeature(check) if !check.kind.adds() => (check.kind.word(), &check.base),
        Check::Boolean { .. } | Check::SketchFeature(_) | Check::Hole(_) | Check::Pattern(_) => {
            return None;
        }
    };
    let history = built.history.as_ref().filter(|h| h.inputs.len() > 1)?;
    crate::pattern::result_faces(history, 1)
        .is_empty()
        .then_some((word, base))
}

/// Whether a pattern's steps pass its check ([`PatternCheck`]), `built` its base's solid
/// then each step's, in order: each step's result one solid, then changed from the one
/// before by S7's rule (section 4.2). None while a measure it needs is still to come.
fn pattern_holds(check: &PatternCheck, built: &[&Built]) -> Option<bool> {
    let mut before = measured_of(built.first()?)?;
    for (CheckedStep { op, .. }, step) in check.steps.iter().zip(built.iter().skip(1)) {
        if step.history.as_ref().map_or(1, |h| h.result.solids) > 1 {
            return Some(false);
        }
        let after = measured_of(step)?;
        if !crate::sketch_feature::pattern_change_holds(check.kind, *op, &before, &after) {
            return Some(false);
        }
        before = after;
    }
    Some(true)
}

/// A pattern's check (section 4.2), from its base's solid and its steps' in `done`: the
/// first step's refusal, in its words, or why a measure it needs couldn't be had.
fn pattern_checked(
    check: &PatternCheck,
    planned: &Planned,
    features: &[(FeatureId, FeatureOutcome)],
    done: &BTreeMap<Key, StepResult>,
    unmeasured: &BTreeMap<Key, Error>,
) -> Result<(), Error> {
    let id = &check.feature;
    let unbuilt =
        || silico_bug("a pattern's solid or its base's wasn't measured").with_feature(id.as_str());
    let base = planned
        .uses
        .first()
        .and_then(|&b| features.get(b))
        .and_then(|(_, outcome)| match outcome {
            FeatureOutcome::Built { key, .. } => Some(*key),
            _ => None,
        })
        .ok_or_else(unbuilt)?;
    let measured = |key: &Key| -> Result<crate::sketch_feature::Measured, Error> {
        let Some(Ok(built)) = done.get(key) else {
            return Err(unbuilt());
        };
        match measured_of(built) {
            Some(measured) => Ok(measured),
            None => Err(match unmeasured.get(key) {
                Some(why) => why.clone().with_feature(id.as_str()),
                None => unbuilt(),
            }),
        }
    };
    let mut before = measured(&base)?;
    let several = check.steps.len() > 1;
    for (n, (step, key)) in check.steps.iter().zip(&planned.steps).enumerate() {
        let Some(Ok(built)) = done.get(key) else {
            return Err(unbuilt());
        };
        let which = crate::sketch_feature::PatternStep {
            copying: step.original.as_ref().filter(|_| several),
            later: n > 0,
        };
        let op = &step.op;
        if let Some(history) = &built.history {
            let verdict = crate::pattern::verdict(
                history,
                &step.instances,
                &step.points,
                step.original.clone(),
                step.op,
            );
            let bounds = built.summary().and_then(|summary| summary.bounds);
            if let Some(error) =
                crate::pattern::solids_refused(id, check.kind, &check.base, &verdict, which, bounds)
            {
                return Err(error);
            }
        }
        let after = measured(key)?;
        crate::sketch_feature::check_pattern_change(
            id,
            check.kind,
            *op,
            &check.base,
            which,
            &before,
            &after,
        )?;
        before = after;
    }
    Ok(())
}

/// Why a checked feature's measures, or its base's, couldn't be had ([`checked`]).
enum Unmeasured {
    /// The measure failed, or was refused, and said so (`unmeasured`).
    Said(Error),
    /// No measure and no word why: Silico's fault.
    Bug(Error),
}

impl Unmeasured {
    fn error(self) -> Error {
        match self {
            Unmeasured::Said(error) | Unmeasured::Bug(error) => error,
        }
    }
}

/// A feature whose inputs built: built, if its own steps did, or failed on the first that
/// didn't.
fn feature_outcome(
    planned: &Planned,
    done: &BTreeMap<Key, StepResult>,
    unresolved: &BTreeMap<Key, crate::references::Broken>,
) -> FeatureOutcome {
    let unbuilt = || {
        FeatureOutcome::Failed(
            Error::bug("a feature's step wasn't run, though its inputs built")
                .with_feature(planned.id.as_str()),
        )
    };
    for key in &planned.steps {
        match done.get(key) {
            Some(Ok(_)) => {}
            Some(Err(_)) if let Some(broken) = unresolved.get(key) => {
                return FeatureOutcome::Broken {
                    errors: broken.errors.clone(),
                    total: broken.total,
                };
            }
            Some(Err(error)) => {
                return FeatureOutcome::Failed(
                    boolean_refused(planned, key, error).with_feature(planned.id.as_str()),
                );
            }
            None => return unbuilt(),
        }
    }
    match planned.key().and_then(|key| match done.get(&key) {
        Some(Ok(built)) => Some((key, Arc::clone(built))),
        _ => None,
    }) {
        Some((key, built)) => FeatureOutcome::Built { key, built },
        None => unbuilt(),
    }
}

/// `error`, why `planned`'s step `key` failed, in the feature's own words where it's the
/// kernel's refusal of the boolean that joins it to its base or takes it from it, or of a
/// pattern's copies: the step is shared by every feature alike, so its own words name none.
/// Any other error, as it is.
fn boolean_refused(planned: &Planned, key: &Key, error: &Error) -> Error {
    use crate::sketch_feature::{HoleChange, PatternChange, boolean_refused as refused};
    let id = &planned.id;
    match &planned.check {
        Some(Check::Boolean { op, base, .. }) => refused(error, id, *op, base),
        Some(Check::SketchFeature(check)) => refused(error, id, check.kind, &check.base),
        Some(Check::Hole(hole)) => refused(error, id, HoleChange, &hole.base),
        Some(Check::Pattern(check)) => {
            let step = planned
                .steps
                .iter()
                .zip(&check.steps)
                .find(|(k, _)| *k == key);
            match step {
                Some((_, step)) => {
                    let kind = PatternChange {
                        kind: check.kind,
                        op: step.op,
                    };
                    refused(error, id, kind, &check.base)
                }
                None => error.clone(),
            }
        }
        None => error.clone(),
    }
}

#[cfg(test)]
impl Model {
    /// This model with feature `id`'s outcome replaced by `outcome`: a test's stand-in for
    /// outcomes no document reaches on the fake (Silico's own bug naming a base's elements).
    /// Its slots its own ([`Model::unnamed`]): its outcomes aren't this model's.
    pub(crate) fn with_outcome(&self, id: &FeatureId, outcome: FeatureOutcome) -> Model {
        let mut model = self.unnamed();
        for (feature, held) in &mut model.features {
            if feature == id {
                *held = outcome.clone();
            }
        }
        model
    }

    /// This model with the sketch `id` placed on `frame`: a test's stand-in for a frame no
    /// document reaches (every face and plane the gate admits lies within a kilometre of
    /// the origin). Its slots its own ([`Model::unnamed`]), as [`Model::with_outcome`]'s.
    pub(crate) fn framed(&self, id: &FeatureId, frame: silico_protocol::FaceFrame) -> Model {
        let mut model = self.unnamed();
        let mut frames = (*model.frames).clone();
        frames.insert(id.clone(), frame);
        model.frames = Arc::new(frames);
        model
    }

    /// This model with feature `id`'s solid measured as `summary` says, if it built: a
    /// test's stand-in for measures past what a fingerprint holds, which no solid the gate
    /// admits has (a kilometre each way is 1e18 mm³, and a volume holds to 1.7e32).
    /// Its slots its own ([`Model::unnamed`]): its outcomes aren't this model's.
    pub(crate) fn measured_as(&self, id: &FeatureId, summary: ShapeSummary) -> Model {
        let mut model = self.unnamed();
        for (feature, outcome) in &mut model.features {
            if feature == id
                && let FeatureOutcome::Built { built, .. } = outcome
            {
                *built = Arc::new(Built::new(
                    built.shape.clone(),
                    built.history.clone(),
                    Some(summary.clone()),
                ));
            }
        }
        model
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box, a sketch on its top padded onto it, and an unrelated box beside it.
    fn padded_beside_a_box() -> Vec<String> {
        vec![
            r#"{"id": "b0000001", "type": "box", "v": 1, "name": "B", "position": [0, 0, 0], "length": 10, "width": 10, "height": 10}"#
                .to_owned(),
            face_sketch("s0000001", "b0000001.box.Face6", 1.0),
            face_pad("p0000001", "b0000001", "s0000001"),
            r#"{"id": "b0000002", "type": "box", "v": 1, "name": "C", "position": [30, 0, 0], "length": 1, "width": 1, "height": 1}"#
                .to_owned(),
        ]
    }

    /// `run`'s failure, which must be a look ahead's panic, caught: not a hang; and, as
    /// `look_ahead_caught` says, no feature marked faulted for it.
    #[track_caller]
    fn failed_by_the_looks_panic(run: Run) {
        let progress = run.progress();
        let Ok(outcome) = run.wait_timeout(Duration::from_secs(60)) else {
            panic!("the rebuild hung on the look ahead's panic");
        };
        let Err(error) = outcome else {
            panic!("not failed: {outcome:?}");
        };
        assert_eq!(error.code(), ErrorCode::Internal);
        assert_eq!(error.message(), "a look ahead at sketches' faces panicked");
        assert_eq!(error.cause(), Some("a look ahead's test panic"));
        let count = progress.now();
        assert!(count.ended, "{count:?}");
        assert!(
            count
                .features
                .iter()
                .all(|(_, state)| state != StepState::Faulted),
            "{count:?}"
        );
    }

    #[test]
    fn a_look_ahead_that_panics_ends_the_rebuild_with_silicos_bug_and_never_hangs_it() {
        // Robustness, PR #614's review: a panic under a look ahead, on its own thread,
        // ended it with the round's job still counted as running, so no thread ever found
        // the round finished, and the rebuild waited forever. Caught as a job's panic is, it
        // fails the rebuild with an internal error that says so.
        let engine = Recompute::new(crate::fake::FakeKernel::new(2).unwrap())
            .with_sketches(crate::fake::FakeSketches::new());
        engine.panic_looking(LookPanics::First);
        failed_by_the_looks_panic(engine.start(checked_of(&padded_beside_a_box())));
    }

    #[test]
    fn a_look_ahead_a_settled_feature_starts_that_panics_ends_the_rebuild_too() {
        // PR #614's review, round 2: the same, for a look a round's thread starts as the
        // box the sketch waits on settles. The box's measure is held until the round's first
        // look has ended, having found it unsettled and watched it; let go, its settle starts
        // the look that panics, while its job still counts as running.
        let kernel = crate::fake::FakeKernel::new(2).unwrap();
        let hold = kernel.hold(|op| match op {
            crate::kernel::Op::Summarize { shape } => {
                crate::fake::FakeKernel::describe(shape).is_some_and(|made| made.starts_with("box"))
            }
            _ => false,
        });
        let engine = Recompute::new(kernel).with_sketches(crate::fake::FakeSketches::new());
        engine.panic_looking(LookPanics::Watched);
        let run = engine.start(checked_of(&padded_beside_a_box()));
        assert!(engine.wait_looks(1, Duration::from_secs(60)));
        hold.release();
        failed_by_the_looks_panic(run);
        assert_eq!(engine.looks_ended(), 2);
    }

    #[test]
    fn what_a_feature_is_made_from_is_its_bases_and_sketches_all_the_way_up() {
        // Mutants, PR #614: a pad of a sketch on a box's face is made from the pad itself,
        // its sketch, and the box, and not from a box beside them (by hand, from the
        // document).
        let document = Arc::new(checked_of(&padded_beside_a_box()));
        let plan = Plan::of(&document, &BTreeMap::new(), &BTreeMap::new());
        assert_eq!(
            made_from(&plan, &BTreeSet::from([2])),
            BTreeSet::from([0, 1, 2])
        );
        assert_eq!(made_from(&plan, &BTreeSet::from([3])), BTreeSet::from([3]));
    }

    #[test]
    fn a_look_ahead_waits_for_a_feature_a_sketch_waits_on_to_settle_whole_not_step_by_step() {
        // Mutants, PR #614: s2, on p1's top, waits on p1, whose faces, prism, and fuse
        // settle in turn: it's looked at again once p1 has settled whole, not as each step
        // does. With the box's measure, the prisms, and the fuses held and let go in turn,
        // the rebuild looks ahead three times: at its start (the box unsettled), as the box
        // settles (s1 placed, s2 watched, p1's fuse held), and as p1 settles (s2 placed).
        let kernel = crate::fake::FakeKernel::new(2).unwrap();
        kernel.answer_instead(|op| {
            let crate::kernel::Op::DescribeAll { shape } = op else {
                return None;
            };
            let mut description = crate::fake::FakeKernel::described(shape)?;
            for face in &mut description.faces {
                face.surface = silico_protocol::Surface::Plane {
                    normal: [0.0, 0.0, 1.0],
                    location: [0.0, 0.0, 10.0],
                };
            }
            Some(silico_protocol::Reply::DescribedAll(description))
        });
        let measure = kernel.hold(|op| match op {
            crate::kernel::Op::Summarize { shape } => {
                crate::fake::FakeKernel::describe(shape).is_some_and(|made| made.starts_with("box"))
            }
            _ => false,
        });
        let prisms = kernel.hold(|op| matches!(op, crate::kernel::Op::Prism { .. }));
        let fuses = kernel.hold(|op| matches!(op, crate::kernel::Op::Boolean { .. }));
        let engine = Recompute::new(kernel).with_sketches(crate::fake::FakeSketches::new());
        let mut features = padded_beside_a_box();
        features.extend([
            face_sketch(
                "s0000002",
                "p0000001.pad.Face(G s0000001.sketch.Face1)",
                3.0,
            ),
            face_pad("p0000002", "p0000001", "s0000002"),
        ]);
        let run = engine.start(checked_of(&features));
        let wait = Duration::from_secs(60);
        assert!(engine.wait_looks(1, wait));
        measure.release();
        assert!(engine.wait_looks(2, wait));
        prisms.release();
        fuses.release();
        match run.wait_timeout(wait) {
            Ok(Ok(RunOutcome::Published(model))) => {
                for built in ["p0000001", "p0000002"] {
                    let id = FeatureId::new(built).unwrap();
                    assert!(
                        matches!(model.outcome(&id), Some(FeatureOutcome::Built { .. })),
                        "{built}: {:?}",
                        model.outcome(&id)
                    );
                }
            }
            Ok(other) => panic!("not published: {other:?}"),
            Err(_) => panic!("the rebuild didn't finish"),
        }
        assert_eq!(engine.looks_ended(), 3);
    }

    /// `k` boxes in a row, 20 mm apart, each with a sketch on its top, padded onto it: each
    /// sketch's square at its own place, so no two pads share a step.
    fn wide(k: usize) -> Vec<String> {
        let mut features = Vec::new();
        for i in 0..k {
            let x = 20.0 * i as f64;
            features.push(format!(
                r#"{{"id": "b{i:07}", "type": "box", "v": 1, "name": "B", "position": [{x}, 0, 0], "length": 10, "width": 10, "height": 10}}"#
            ));
            features.push(face_sketch(
                &format!("s{i:07}"),
                &format!("b{i:07}.box.Face6"),
                x + 1.0,
            ));
            features.push(face_pad(
                &format!("p{i:07}"),
                &format!("b{i:07}"),
                &format!("s{i:07}"),
            ));
        }
        features
    }

    /// An engine on a fake kernel of `size` threads that describes every face as the
    /// plane z = 10, so every sketch on a face is placed and padded.
    fn planar_engine(size: usize) -> Recompute<crate::fake::FakeKernel> {
        Recompute::new(planar_kernel(size)).with_sketches(crate::fake::FakeSketches::new())
    }

    /// A fake kernel of `size` threads that describes every face as the plane z = 10.
    fn planar_kernel(size: usize) -> crate::fake::FakeKernel {
        let kernel = crate::fake::FakeKernel::new(size).unwrap();
        kernel.answer_instead(|op| {
            let crate::kernel::Op::DescribeAll { shape } = op else {
                return None;
            };
            let mut description = crate::fake::FakeKernel::described(shape)?;
            for face in &mut description.faces {
                face.surface = silico_protocol::Surface::Plane {
                    normal: [0.0, 0.0, 1.0],
                    location: [0.0, 0.0, 10.0],
                };
            }
            Some(silico_protocol::Reply::DescribedAll(description))
        });
        kernel
    }

    /// `features` rebuilt on `engine`, every pad built.
    fn published_wide(engine: &Recompute<crate::fake::FakeKernel>, features: &[String], k: usize) {
        every_pad_built(engine.start(checked_of(features)), k);
    }

    /// `run` published within a minute, with the pads of `wide(k)`'s first `k` boxes built.
    fn every_pad_built(run: Run, k: usize) {
        match run.wait_timeout(Duration::from_secs(60)) {
            Ok(Ok(RunOutcome::Published(model))) => {
                for i in 0..k {
                    let pad = FeatureId::new(&format!("p{i:07}")).unwrap();
                    assert!(
                        matches!(model.outcome(&pad), Some(FeatureOutcome::Built { .. })),
                        "{pad}: {:?}",
                        model.outcome(&pad)
                    );
                }
            }
            Ok(other) => panic!("not published: {other:?}"),
            Err(_) => panic!("the rebuild didn't finish"),
        }
    }

    #[test]
    fn a_wide_rebuild_looks_ahead_as_often_as_its_kernel_has_room_not_once_a_sketch() {
        // M5's milestone review: each look ahead models and plans the whole document, so one
        // a sketch, as each box settled, cost a wide part's cold rebuild its sketches times
        // its features. On a kernel of one thread the boxes queue behind one another, so a
        // look waits while the kernel is full, and takes every sketch whose box has settled
        // at once: a look at the round's start, which finds no box settled, and then at
        // most a few once the kernel empties, however many boxes there are.
        for k in [40, 80] {
            let engine = planar_engine(1);
            published_wide(&engine, &wide(k), k);
            let (looks, passes) = (engine.looks_ended(), engine.look_passes());
            assert!(looks <= 4, "{k} boxes: {looks} looks");
            assert!(passes <= 8, "{k} boxes: {passes} passes");
            // Each look passes at least once: the round's first finds every sketch waiting.
            assert!(
                passes >= looks && looks >= 1,
                "{k} boxes: {looks} looks, {passes} passes"
            );
        }
    }

    #[test]
    fn a_look_ahead_starts_no_thread_past_most_at_once() {
        // M5's milestone review: a round starts at most MOST_AT_ONCE threads in all, a look
        // ahead's among them. Eighty boxes give the round's start its 64; its look ahead,
        // placing eighty pads' steps once the kernel empties, finds them all started.
        let engine = planar_engine(1);
        published_wide(&engine, &wide(80), 80);
        assert_eq!(engine.most_threads(), MOST_AT_ONCE);
    }

    #[test]
    fn a_look_ahead_waits_while_the_jobs_ready_fill_a_round_whose_kernel_runs_as_many_as_its_threads()
     {
        // M5's milestone review: a look's steps are queued behind the round's jobs ready, so
        // those count against its room as the jobs running do. Eighty boxes on a kernel of
        // MOST_AT_ONCE threads (every box one make, each moved but b0), the moves of b1 to
        // b63 held: 63 of the round's threads wait on them, and the one left runs the rest,
        // settling b0 and b64 to b79 one at a time. Each settle finds 63 jobs running beside
        // it, so the round has room only once nothing else is ready, at the last: one look
        // then, besides the round's first (let finish before the boxes' make is let go),
        // placing all seventeen sketches settled. Counting the jobs running alone, it had
        // room at every settle: a look each.
        let engine = planar_engine(MOST_AT_ONCE);
        assert_eq!(looks_with_b1_to_b63_moved_held(&engine, engine.kernel()), 2);
    }

    /// How many prisms `fake` has been asked for.
    fn prisms_asked(fake: &crate::fake::FakeKernel) -> usize {
        fake.asked()
            .iter()
            .filter(|call| matches!(call.op, crate::kernel::Op::Prism { .. }))
            .count()
    }

    /// Waits up to a minute until `fake` has been asked for `n` prisms.
    fn wait_prisms(fake: &crate::fake::FakeKernel, n: usize) {
        let deadline = std::time::Instant::now() + Duration::from_secs(60);
        while prisms_asked(fake) < n {
            assert!(
                std::time::Instant::now() < deadline,
                "{} prisms asked",
                prisms_asked(fake)
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// `wide(80)` rebuilt on `engine`, whose kernel's work is `fake`'s (MOST_AT_ONCE threads
    /// or more), with the moves of b1 to b63 held: the looks ahead ended once the seventeen
    /// pads whose boxes settle meanwhile (b0's, and b64's to b79's) have had their prisms
    /// asked, which are asked once their sketches are placed, on the one thread that looks,
    /// so every look before them has ended. The rebuild is then let finish, and published.
    fn looks_with_b1_to_b63_moved_held<K: Kernel + 'static>(
        engine: &Recompute<K>,
        fake: &crate::fake::FakeKernel,
    ) -> usize {
        use crate::kernel::{Op, Primitive};
        let make = fake.hold(|op| matches!(op, Op::MakePrimitive(Primitive::Box { .. })));
        let moves = fake.hold(
            |op| matches!(op, Op::Translate { offset, .. } if (20.0..=1260.0).contains(&offset[0])),
        );
        let run = engine.start(checked_of(&wide(80)));
        assert!(engine.wait_looks(1, Duration::from_secs(60)));
        make.release();
        wait_prisms(fake, 17);
        let looks = engine.looks_ended();
        moves.release();
        assert!(matches!(
            run.wait_timeout(Duration::from_secs(60)),
            Ok(Ok(RunOutcome::Published(_)))
        ));
        looks
    }

    /// A kernel that says nothing of its capacity, so has the trait's default, unbounded: a
    /// fake's work, the fake shared with the test, which holds and counts its requests.
    struct Silent(Arc<crate::fake::FakeKernel>);

    impl Kernel for Silent {
        fn identity(&self) -> &str {
            self.0.identity()
        }

        fn generation(&self) -> Generation {
            self.0.generation()
        }

        fn advance(&self, generation: Generation) {
            self.0.advance(generation);
        }

        fn submit<T: Send + 'static>(
            &self,
            generation: Generation,
            request: KernelRequest<T>,
        ) -> crate::pool::Pending<T> {
            self.0.submit(generation, request)
        }
    }

    #[test]
    fn a_look_ahead_on_a_kernel_of_more_threads_than_a_round_waits_while_the_rounds_threads_are_full()
     {
        // M5's milestone review, round 5 (T5-M1): the room is the kernel's capacity at most
        // the round's threads, MOST_AT_ONCE. The rebuild of the test above on a kernel of
        // twice as many threads: the round still runs at most MOST_AT_ONCE jobs, 63 of them
        // the held moves, so each of the seventeen settles but the last finds the jobs
        // running beside it and those ready (63 + 16 down to 63 + 1) at least MOST_AT_ONCE,
        // no room: two looks, as there. Taken uncapped, the room is 128, which 63 + 16 never
        // reaches: a look at each settle, eighteen in all.
        let engine = planar_engine(2 * MOST_AT_ONCE);
        assert_eq!(looks_with_b1_to_b63_moved_held(&engine, engine.kernel()), 2);
    }

    #[test]
    fn a_look_ahead_on_a_kernel_that_says_nothing_of_its_capacity_waits_while_the_rounds_threads_are_full()
     {
        // M5's milestone review, round 5 (T5-M1): a kernel that keeps the trait's unbounded
        // capacity has the round's own room, MOST_AT_ONCE: two looks, as on the fake of as
        // many threads. Taken uncapped, the room is usize::MAX: a look at each settle,
        // eighteen in all.
        let fake = Arc::new(planar_kernel(2 * MOST_AT_ONCE));
        let engine = Recompute::new(Silent(Arc::clone(&fake)))
            .with_sketches(crate::fake::FakeSketches::new());
        assert_eq!(engine.kernel().capacity(), usize::MAX);
        assert_eq!(looks_with_b1_to_b63_moved_held(&engine, &fake), 2);
    }

    #[test]
    fn a_look_put_off_while_the_round_is_full_is_taken_by_a_later_job_that_ends_with_room() {
        // M5's milestone review, round 5 (T5-M2): a look due while the round is full is kept,
        // and taken by the next job to end with room, whatever feature it settles. The
        // eighty boxes above, on a kernel of MOST_AT_ONCE threads, with a box x0 besides, at
        // -100 with no sketch on it, last in the document, its measure held. Every box is the
        // one make they share, b0's own, moved (but b0): once the make is let go, its users
        // are queued in the document's order, the moves of b1 to b79 and then x0's, and b0's
        // measure after them. The first 63, b1 to b63's, hold 63 of the round's 64 threads,
        // and the one left runs the rest in the order they're queued: the moves of b64 to b79
        // and x0, then the measures, each queued as its box is made, so b0's, b64's to
        // b79's, and x0's last. Each of the seventeen boxes' measures settles a box a sketch
        // waits on, so a look falls due, and finds 63 jobs running beside it and at least
        // x0's measure ready: 64, no room. x0's measure, let go, ends with 63 running beside
        // it and none ready: room, so the look due is taken then, placing the seventeen
        // sketches, whose pads' prisms are asked while the moves are still held. A look
        // dropped for want of room is never taken there: no prism is asked until the moves
        // are let go.
        use crate::kernel::{Op, Primitive};
        fn of_x0(op: &Op) -> bool {
            matches!(op, Op::Summarize { shape }
                if crate::fake::FakeKernel::describe(shape)
                    .is_some_and(|made| made.ends_with(", -100, 0, 0)")))
        }
        let engine = planar_engine(MOST_AT_ONCE);
        let fake = engine.kernel();
        let make = fake.hold(|op| matches!(op, Op::MakePrimitive(Primitive::Box { .. })));
        let moves = fake.hold(
            |op| matches!(op, Op::Translate { offset, .. } if (20.0..=1260.0).contains(&offset[0])),
        );
        let x0 = fake.hold(of_x0);
        let mut features = wide(80);
        features.push(
            r#"{"id": "x0000000", "type": "box", "v": 1, "name": "X", "position": [-100, 0, 0], "length": 10, "width": 10, "height": 10}"#
                .to_owned(),
        );
        let run = engine.start(checked_of(&features));
        let wait = Duration::from_secs(60);
        assert!(engine.wait_looks(1, wait));
        make.release();
        // x0's measure is asked by the one thread left, after the seventeen boxes' measures,
        // each settled, its look put off.
        let deadline = std::time::Instant::now() + wait;
        while !fake.asked().iter().any(|call| of_x0(&call.op)) {
            assert!(std::time::Instant::now() < deadline, "x0 wasn't measured");
            std::thread::sleep(Duration::from_millis(5));
        }
        let measured = fake
            .asked()
            .iter()
            .filter(|call| matches!(call.op, Op::Summarize { .. }) && !of_x0(&call.op))
            .count();
        assert_eq!(measured, 17);
        assert_eq!(engine.looks_ended(), 1);
        assert_eq!(prisms_asked(fake), 0);
        x0.release();
        wait_prisms(fake, 17);
        let looks = engine.looks_ended();
        moves.release();
        assert!(matches!(
            run.wait_timeout(wait),
            Ok(Ok(RunOutcome::Published(_)))
        ));
        assert_eq!(looks, 2);
    }

    #[test]
    fn a_thread_a_round_couldnt_start_is_given_back_so_its_look_ahead_starts_one_in_its_place() {
        // #614's mutants: a thread the system refuses is given back to the round's count of
        // threads started. Eighty boxes ask for MOST_AT_ONCE threads at the round's start,
        // and the second is refused, so one starts; the look ahead, placing eighty pads'
        // steps once the kernel empties, starts the other 63: MOST_AT_ONCE in all, as with
        // none refused. Kept as started, the refused 63 would leave it none to start.
        //
        // The boxes' one make is held until the round's first look has ended, finding no box
        // settled, so every box settles after it, on the one thread, and a later look, once
        // the kernel empties, places all eighty sketches at once. Let run, a first look
        // whose thread started late places the sketches of the boxes the one thread had
        // settled by then, starting threads only for what's ready at that moment, and those
        // threads, idle by the next look, serve what it places: fewer than MOST_AT_ONCE in
        // all, by how far the one thread had got (47 to 62 in 9 of 3,000 runs under load,
        // before the hold).
        use crate::kernel::{Op, Primitive};
        let engine = planar_engine(1);
        engine.refuse_thread(1);
        let make = engine
            .kernel()
            .hold(|op| matches!(op, Op::MakePrimitive(Primitive::Box { .. })));
        let run = engine.start(checked_of(&wide(80)));
        assert!(engine.wait_looks(1, Duration::from_secs(60)));
        make.release();
        every_pad_built(run, 80);
        // The refusal came, and the round that met it, the first, started MOST_AT_ONCE: not
        // a later round, which starts afresh.
        assert_eq!(lock(&engine.engine.looks.state).refused, None);
        assert_eq!(engine.threads_by_round().first(), Some(&MOST_AT_ONCE));
    }

    #[test]
    fn a_round_whose_look_ahead_thread_cant_start_places_its_sketches_at_its_end() {
        // #623's mutants: the round's own look ahead, counted as running before its thread
        // starts, is counted so no longer if the thread can't start, so the round still
        // ends, and places its sketches' faces there, as a round without a look ahead does:
        // every pad built, with no look taken. Kept as running, the round never ended.
        let engine = planar_engine(2);
        engine.refuse_ahead_thread();
        published_wide(&engine, &wide(4), 4);
        assert!(!lock(&engine.engine.looks.state).refused_ahead);
        assert_eq!(engine.looks_ended(), 0);
    }

    #[test]
    fn a_round_has_room_to_look_ahead_while_its_jobs_running_and_ready_are_fewer_than_its_kernel_runs()
     {
        // (other jobs running, jobs ready, capacity, room), each counted by hand: room while
        // running and ready together are fewer than the capacity.
        for (running, ready, capacity, room) in [
            (0, 0, 1, true),
            (1, 0, 1, false),
            (0, 1, 1, false),
            (2, 1, 4, true),
            (2, 2, 4, false),
            (3, 0, 4, true),
            // Every thread of a wide round busy, sixteen boxes queued: no room, though the
            // kernel runs as many as the round's threads.
            (63, 16, 64, false),
            (63, 0, 64, true),
            (usize::MAX, 1, usize::MAX, false),
        ] {
            assert_eq!(
                has_room(running, ready, capacity),
                room,
                "{running} running, {ready} ready, capacity {capacity}"
            );
        }
    }

    #[test]
    fn only_a_round_with_steps_to_run_looks_ahead_so_a_warm_rebuild_never_does() {
        // PR #614's review, round 2: a look ahead in a round with nothing to run overlaps
        // nothing and plans each level twice. A first rebuild, its first round with the
        // boxes to make, looks ahead; a second of the same document, on the same engine,
        // whose every round has nothing to run, never does.
        let engine = Recompute::new(crate::fake::FakeKernel::new(2).unwrap())
            .with_sketches(crate::fake::FakeSketches::new());
        let publish = || match engine
            .start(checked_of(&padded_beside_a_box()))
            .wait_timeout(Duration::from_secs(60))
        {
            Ok(Ok(RunOutcome::Published(_))) => {}
            Ok(other) => panic!("not published: {other:?}"),
            Err(_) => panic!("the rebuild didn't finish"),
        };
        publish();
        let cold = engine.looks_ended();
        assert!(cold >= 1, "{cold}");
        publish();
        assert_eq!(engine.looks_ended(), cold);
    }

    #[test]
    fn a_key_reads_back_from_the_64_lowercase_hex_digits_it_writes_and_from_nothing_else() {
        // By hand: 0x00, 0x01, ..., 0x1f, written two digits a byte.
        let mut bytes = [0u8; 32];
        for (at, byte) in bytes.iter_mut().enumerate() {
            *byte = at as u8;
        }
        let text: String = (0..32u8).map(|b| format!("{b:02x}")).collect();
        assert_eq!(text.len(), 64);
        assert_eq!(Key::parse(&text), Some(Key(bytes)));
        assert_eq!(Key(bytes).to_string(), text);
        assert_eq!(Key::parse(&"f".repeat(64)), Some(Key([0xff; 32])));
        assert_eq!(Key::parse(&"a9".repeat(32)), Some(Key([0xa9; 32])));
        for bad in [
            String::new(),
            "0".repeat(63),
            "0".repeat(65),
            "0".repeat(128),
            format!("A{}", "0".repeat(63)),
            format!("{}F", "0".repeat(63)),
            format!("g{}", "0".repeat(63)),
            format!("{} ", "0".repeat(63)),
            format!("-{}", "0".repeat(63)),
            format!("é{}", "0".repeat(62)),
        ] {
            assert_eq!(Key::parse(&bad), None, "{bad}");
        }
    }

    /// A plan of a document with no features: no step has an owner.
    fn empty_plan() -> Plan {
        Plan::of(
            &Arc::new(checked_of(&[])),
            &BTreeMap::new(),
            &BTreeMap::new(),
        )
    }

    /// Spins until `gap` has passed since `from` on the test's own monotonic clock: time let
    /// pass, never slept.
    fn spin_past(from: Instant, gap: Duration) {
        while from.elapsed() < gap {
            std::thread::yield_now();
        }
    }

    #[test]
    fn a_stopped_counts_clock_ends_at_its_stop_and_its_end_keeps_that_time() {
        // Stopped: its clock read at its stop from then on, though it hasn't ended, between
        // what the test's clock measures before its making and just after the stop; stopped
        // again, nothing changes; ended, its time is its stop's.
        let before = Instant::now();
        let counter = StepCounter::default();
        let made = Instant::now();
        spin_past(made, Duration::from_millis(5));
        counter.stopped();
        let after = before.elapsed();
        let at_stop = counter.now();
        assert!(!at_stop.ended);
        assert!(at_stop.elapsed >= Duration::from_millis(5));
        assert!(
            at_stop.elapsed <= after,
            "{:?} past {after:?}",
            at_stop.elapsed
        );
        spin_past(Instant::now(), Duration::from_millis(20));
        counter.stopped();
        assert_eq!(counter.now().elapsed, at_stop.elapsed);
        counter.ended(false);
        let ended = counter.now();
        assert!(ended.ended);
        assert_eq!(ended.elapsed, at_stop.elapsed);
        // Ended first: a stop after its end leaves the time its end fixed.
        let finished = StepCounter::default();
        finished.ended(true);
        let end = finished.now().elapsed;
        spin_past(Instant::now(), Duration::from_millis(20));
        finished.stopped();
        assert_eq!(finished.now().elapsed, end);
    }

    #[test]
    fn a_superseded_or_cancelled_runs_clock_ends_as_it_stops_though_its_step_is_still_held() {
        // A run held at its box past its supersede (as the pool lets a running request go on
        // for its grace): superseded by a newer run, then, another time, cancelled. Each
        // one's clock ends as it's stopped, though its box is still held and its count
        // hasn't ended: at most what the test's clock measures from before its start to just
        // after the stop; read again 20 ms on, the same; and its count's end, once the box is
        // let go, keeps it, its `done` as it was at the stop (the drained box isn't settled).
        let wait = Duration::from_secs(60);
        let block = r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 5, "features": [{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10}]}"#;
        let checked = |text: &str| {
            Arc::new(Checked::new(crate::document::read(text.as_bytes()).unwrap()).unwrap())
        };
        for superseded in [true, false] {
            let engine = Recompute::new(crate::fake::FakeKernel::new(2).unwrap());
            let hold = engine.kernel().hold_past_supersede(|op| {
                matches!(op, crate::kernel::Op::MakePrimitive(Primitive::Box { .. }))
            });
            let before = Instant::now();
            let first = engine.start(checked(block));
            assert!(engine.kernel().wait_running(1, wait));
            spin_past(before, Duration::from_millis(5));
            let newer = superseded.then(|| {
                engine.start(checked(
                    &block.replace(r#""length": 40"#, r#""length": 41"#),
                ))
            });
            if !superseded {
                engine.cancel();
            }
            let after = before.elapsed();
            let progress = first.progress();
            let at_stop = progress.now();
            assert!(
                !at_stop.ended,
                "superseded {superseded}: its box is still held"
            );
            assert!(
                at_stop.elapsed <= after,
                "{:?} past {after:?}",
                at_stop.elapsed
            );
            spin_past(Instant::now(), Duration::from_millis(20));
            assert_eq!(progress.now().elapsed, at_stop.elapsed);
            hold.release();
            assert!(matches!(
                first.wait_timeout(wait),
                Ok(Ok(RunOutcome::Superseded))
            ));
            let ended = progress.now();
            assert!(ended.ended);
            assert_eq!(
                (ended.elapsed, ended.done),
                (at_stop.elapsed, at_stop.done),
                "superseded {superseded}: its end kept its stop's time and done"
            );
            if let Some(newer) = newer {
                assert!(matches!(
                    newer.wait_timeout(wait),
                    Ok(Ok(RunOutcome::Published(_)))
                ));
            }
        }
    }

    #[test]
    fn a_step_counts_change_is_waited_for_and_nothing_else_ends_the_wait() {
        // `changed_since`: a waiter returns once the count changes (a plan, a step's or a
        // sketch's start or settle, whether or not it moves `done` or `steps`), or it ends;
        // never while nothing changes (the watcher would spin, waking for nothing): a
        // refusal of nothing, or a sketch's solve that isn't reported, changes nothing.
        let counter = StepCounter::default();
        counter.listing(&checked_of(&[
            r#"{"id": "b0000001", "type": "box", "v": 1, "name": "A", "position": [0, 0, 0], "length": 1, "width": 1, "height": 1}"#.to_owned(),
        ]));
        let plan = empty_plan();
        let (said, answer) = mpsc::channel();
        let waiting = counter.clone();
        let waiter = std::thread::spawn(move || {
            let mut seen = 0;
            for _ in 0..6 {
                let (count, changes) = waiting.changed_since(seen);
                let _ = said.send((count, changes));
                seen = changes;
            }
        });
        let quiet = Duration::from_millis(200);
        let wait = Duration::from_secs(60);
        let nothing = |why: &str| {
            assert!(answer.recv_timeout(quiet).is_err(), "returned with {why}");
        };
        nothing("nothing changed");
        counter.planned(2, [], BTreeMap::new(), &Found::default());
        let (planned, one) = answer.recv_timeout(wait).unwrap();
        assert_eq!(
            (planned.done, planned.steps, planned.ended, one),
            (0, 2, false, 1)
        );
        nothing("nothing changed");
        counter.judged(&[], &[], &plan);
        counter.sketch_started(None);
        counter.sketch_settled(None, StepState::Built);
        nothing("a refusal of nothing, or a solve not reported");
        // A step's start: neither count moves, but the step running does.
        let key = Key([7; 32]);
        counter.started(key, &plan);
        let (started, two) = answer.recv_timeout(wait).unwrap();
        assert_eq!((started.done, started.steps, two), (0, 2, 2));
        nothing("nothing changed");
        // A sketch's settle, with no plan's count moving: the box's state moves.
        counter.sketch_settled(Some(0), StepState::Failed);
        let (sketch, three) = answer.recv_timeout(wait).unwrap();
        assert_eq!((sketch.done, sketch.steps, three), (0, 2, 3));
        assert_eq!(
            sketch.features.get(&FeatureId::new("b0000001").unwrap()),
            Some(StepState::Failed)
        );
        counter.settled(key, Settled::Made, &plan);
        let (settled, four) = answer.recv_timeout(wait).unwrap();
        assert_eq!((settled.done, settled.steps, four), (1, 2, 4));
        // The end is told, not counted: the watcher tells it once it's recorded.
        counter.ended(true);
        let (ended, at) = answer.recv_timeout(wait).unwrap();
        assert_eq!((ended.done, ended.steps, ended.ended, at), (2, 2, true, 4));
        // Of a count that has ended, at once.
        let (again, _) = answer.recv_timeout(wait).unwrap();
        assert!(again.ended);
        waiter.join().unwrap();
    }

    #[test]
    fn a_counts_clock_runs_from_its_making_and_is_fixed_at_its_end() {
        // Bounds by the test's own monotonic clock, read around the counter's making and
        // each reading; time let pass by spinning on that clock, never by a sleep.
        let before = Instant::now();
        let counter = StepCounter::default();
        let made = Instant::now();
        // Running: the time so far, at least what passed since it was made, at most what
        // passed since before.
        spin_past(made, Duration::from_millis(5));
        let running = counter.now();
        let wall = before.elapsed();
        assert!(!running.ended);
        assert!(
            running.elapsed >= Duration::from_millis(5) && running.elapsed <= wall,
            "{:?}, not 5 ms to {wall:?}",
            running.elapsed
        );
        // It grows: read 2 ms after the first reading answered, at least 2 ms more.
        let answered = Instant::now();
        spin_past(answered, Duration::from_millis(2));
        let later = counter.now();
        assert!(later.elapsed >= running.elapsed + Duration::from_millis(2));
        // A waiter is given the time so far too.
        counter.planned(1, [], BTreeMap::new(), &Found::default());
        let (planned, _) = counter.changed_since(0);
        assert!(planned.elapsed >= later.elapsed);
        // Ended: fixed between what passed since it was made before the end, and what
        // passed since before after it.
        let ending = Instant::now();
        counter.ended(true);
        let wall = before.elapsed();
        let fixed = counter.now();
        assert!(fixed.ended);
        assert!(
            fixed.elapsed >= ending.duration_since(made) && fixed.elapsed <= wall,
            "{:?}, not {:?} to {wall:?}",
            fixed.elapsed,
            ending.duration_since(made)
        );
        // However long after, and however read, and an end said again changes nothing.
        spin_past(Instant::now(), Duration::from_millis(2));
        assert_eq!(counter.now().elapsed, fixed.elapsed);
        assert_eq!(counter.changed_since(0).0.elapsed, fixed.elapsed);
        counter.ended(false);
        assert_eq!(counter.now(), fixed);
    }

    #[test]
    fn a_later_rounds_plan_never_takes_the_count_back() {
        // Found by the robustness review: each round's plan set the count to its own, and a
        // later round counts unsettled the steps the round before settled without a result
        // (never to run): `done` went back. The steps of a later round's plan hold the
        // earlier's, so `steps` only grows; `done` stays at least what it was.
        let counter = StepCounter::default();
        let keys = |n: u8| (0..n).map(|k| Key([k; 32]));
        counter.planned(5, keys(5), BTreeMap::new(), &Found::default());
        assert_eq!((counter.now().done, counter.now().steps), (5, 5));
        counter.planned(8, keys(3), BTreeMap::new(), &Found::default());
        assert_eq!((counter.now().done, counter.now().steps), (5, 8));
        counter.planned(7, keys(6), BTreeMap::new(), &Found::default());
        assert_eq!((counter.now().done, counter.now().steps), (6, 8));
        assert_eq!(counter.rounds(), 3);
    }

    #[test]
    fn a_feature_state_is_a_byte_and_a_counts_copy_shares_its_ids() {
        // Issue #367's cost: `status` copies each state, a byte a feature, and never the
        // IDs, which every copy shares with the counter.
        assert_eq!(std::mem::size_of::<StepState>(), 1);
        let counter = StepCounter::default();
        counter.listing(&checked_of(&[
            r#"{"id": "b0000001", "type": "box", "v": 1, "name": "A", "position": [0, 0, 0], "length": 1, "width": 1, "height": 1}"#.to_owned(),
            r#"{"id": "b0000002", "type": "box", "v": 1, "name": "B", "suppressed": true, "position": [0, 0, 0], "length": 1, "width": 1, "height": 1}"#.to_owned(),
            r#"{"id": "b0000003", "type": "box", "v": 1, "name": "C", "position": [0, 0, 0], "length": 1, "width": 1, "height": 1}"#.to_owned(),
        ]));
        let (one, two) = (counter.now(), counter.now());
        assert!(Arc::ptr_eq(&one.features.ids, &two.features.ids));
        // The suppressed one isn't listed; the rest are, queued, in order.
        let listed: Vec<(&str, StepState)> = one
            .features
            .iter()
            .map(|(id, state)| (id.as_str(), state))
            .collect();
        assert_eq!(
            listed,
            [
                ("b0000001", StepState::Queued),
                ("b0000003", StepState::Queued)
            ]
        );
    }

    #[test]
    fn a_states_moves_are_the_ones_a_rebuild_may_make() {
        // By hand, from the decision: a failure or fault stays (the first wins); blocked
        // overrides what isn't failed; built only from queued or running; queued again only
        // from running; running only from queued.
        use StepState::{Blocked, Built, Failed, Faulted, Queued, Running};
        let allowed: [(StepState, &[StepState]); 6] = [
            (Queued, &[Running, Built, Failed, Blocked, Faulted]),
            (Running, &[Queued, Built, Failed, Blocked, Faulted]),
            (Built, &[Failed, Blocked, Faulted]),
            (Failed, &[]),
            (Blocked, &[]),
            (Faulted, &[]),
        ];
        for (from, to) in allowed {
            for state in StepState::ALL {
                assert_eq!(
                    from.may_become(state),
                    to.contains(&state),
                    "{from:?} to {state:?}"
                );
            }
        }
        // The words, as the wire's schema lists them.
        assert_eq!(
            StepState::ALL.map(StepState::as_str),
            ["queued", "running", "built", "failed", "blocked", "faulted"]
        );
    }

    #[test]
    fn a_rebuild_that_ends_unfinished_leaves_what_ran_queued_and_a_finished_one_leaves_it() {
        // A sketch's solve started and never settled (its rebuild superseded mid-solve):
        // stopped, it's queued, to resume; what had settled stays. Finished, nothing moves.
        let document = checked_of(&[
            r#"{"id": "b0000001", "type": "box", "v": 1, "name": "A", "position": [0, 0, 0], "length": 1, "width": 1, "height": 1}"#.to_owned(),
            r#"{"id": "b0000002", "type": "box", "v": 1, "name": "B", "position": [0, 0, 0], "length": 2, "width": 1, "height": 1}"#.to_owned(),
        ]);
        let of = |counter: &StepCounter| -> Vec<StepState> {
            counter.now().features.iter().map(|(_, s)| s).collect()
        };
        let stopped = StepCounter::default();
        stopped.listing(&document);
        // Listed, the two boxes are there: neither none, nor any other count.
        assert!(!stopped.now().features.is_empty());
        assert_eq!(stopped.now().features.len(), 2);
        stopped.sketch_settled(Some(0), StepState::Built);
        stopped.sketch_started(Some(1));
        assert_eq!(of(&stopped), [StepState::Built, StepState::Running]);
        stopped.ended(false);
        assert_eq!(of(&stopped), [StepState::Built, StepState::Queued]);
        let finished = StepCounter::default();
        finished.listing(&document);
        finished.sketch_started(Some(1));
        finished.ended(true);
        assert_eq!(of(&finished), [StepState::Queued, StepState::Running]);
        // A place past the list (none listed) moves nothing, and doesn't panic.
        let empty = StepCounter::default();
        empty.sketch_started(Some(7));
        empty.sketch_settled(None, StepState::Failed);
        assert!(empty.now().features.is_empty());
    }

    #[test]
    fn a_step_settled_in_two_rounds_is_counted_once_so_done_stays_under_steps_while_one_runs() {
        // From #344's review: a step settled without a result in one round (never to run)
        // is planned unsettled by the next, and settled there again. Counted each time,
        // `done` reached `steps` while another step still ran. Round 1: the step a alone,
        // settled unrun (1 of 1). Round 2: a and b, neither kept (so none settled by the
        // plan); a settled unrun again, b started and running: 1 of 2, by hand.
        let counter = StepCounter::default();
        let plan = empty_plan();
        let (a, b) = (Key([1; 32]), Key([2; 32]));
        counter.planned(1, [], BTreeMap::new(), &Found::default());
        counter.settled(a, Settled::Unrun, &plan);
        assert_eq!((counter.now().done, counter.now().steps), (1, 1));
        counter.planned(2, [], BTreeMap::new(), &Found::default());
        assert_eq!((counter.now().done, counter.now().steps), (1, 2));
        counter.started(b, &plan);
        counter.settled(a, Settled::Unrun, &plan);
        assert_eq!((counter.now().done, counter.now().steps), (1, 2));
        // b settles: 2 of 2; and a step a plan counts settled that a later settle names
        // again is counted once too.
        counter.settled(b, Settled::Made, &plan);
        assert_eq!((counter.now().done, counter.now().steps), (2, 2));
        counter.planned(3, [a, b], BTreeMap::new(), &Found::default());
        counter.settled(b, Settled::Unrun, &plan);
        assert_eq!((counter.now().done, counter.now().steps), (2, 3));
    }

    /// A rectangle sketch `id` on the face `face` (token `+x`), as a document writes it, its
    /// corners from (`x`, 1), 1 × 1.
    fn face_sketch(id: &str, face: &str, x: f64) -> String {
        // Its points p1… to p4…, and its lines n1… to n4…, each the sketch's ID's last six.
        let tail = &id[2..];
        let points: Vec<String> = [(x, 1.0), (x + 1.0, 1.0), (x + 1.0, 2.0), (x, 2.0)]
            .iter()
            .zip(1..)
            .map(|((px, py), n)| {
                format!(r#"{{"id": "p{n}{tail}", "x": {px}, "y": {py}, "construction": false}}"#)
            })
            .collect();
        let lines: Vec<String> = (1..=4)
            .map(|n| {
                format!(
                    r#"{{"id": "n{n}{tail}", "from": "p{n}{tail}", "to": "p{}{tail}", "construction": false}}"#,
                    n % 4 + 1
                )
            })
            .collect();
        format!(
            r#"{{"id": "{id}", "type": "sketch", "v": 1, "name": "S", "plane": {{"face": "{face}", "x": "+x", "reversed": false}}, "points": [{}], "lines": [{}], "circles": [], "arcs": [], "constraints": []}}"#,
            points.join(", "),
            lines.join(", ")
        )
    }

    /// A pad `id` of `sketch`, 1 long, onto `base`.
    fn face_pad(id: &str, base: &str, sketch: &str) -> String {
        format!(
            r#"{{"id": "{id}", "type": "pad", "v": 1, "name": "P", "base": "{base}", "sketch": "{sketch}", "extent": {{"type": "one_side", "length": 1, "reversed": false}}}}"#
        )
    }

    #[test]
    fn a_planned_plane_never_finds_an_element_and_says_so_as_a_bug_if_asked() {
        // A plane that names an element waits for the rounds (`plane::names_elements`), so
        // the plan's references never look one up; asked, they answer that Silico is at
        // fault, never with a place.
        use crate::plane::{References, Stop};
        let document = checked_of(&[]);
        let mut found = PlannedPlanes {
            document: &document,
            features: &[],
        };
        let name = crate::document::ElementName::new("b0000001.box.Face6").unwrap();
        let bug = |stop: Stop| match stop {
            Stop::Not(Placed::Failed(error)) => {
                assert_eq!(error.code(), ErrorCode::Internal);
                assert_eq!(
                    error.message(),
                    "a plane naming b0000001.box.Face6 was placed before the rounds looked for it"
                );
            }
            other => panic!("{other:?}"),
        };
        bug(found
            .face(&name, crate::document::NameField::From)
            .unwrap_err());
        bug(found
            .edge(&name, crate::document::NameField::SquareTo)
            .unwrap_err());
        bug(found
            .vertex(&name, crate::document::NameField::Point(0))
            .unwrap_err());
    }

    fn checked_of(features: &[String]) -> Checked {
        let text = format!(
            r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "features": [{}]}}"#,
            features.join(", ")
        );
        Checked::new(crate::document::read(text.as_bytes()).unwrap()).unwrap()
    }

    /// `document` rebuilt on the fake, on this thread (so [`face_walks`] counts its walk):
    /// the walk's steps, and the rounds.
    fn walked_rebuilding(document: Checked) -> (u64, usize, Arc<Model>) {
        let engine = Recompute::new(crate::fake::FakeKernel::new(2).unwrap())
            .with_sketches(crate::fake::FakeSketches::new());
        let generation = lock(&engine.engine.state).generation;
        let progress = StepCounter::default();
        let before = face_walks();
        let outcome = engine
            .engine
            .run(&Arc::new(document), generation, &progress, Reads::Kept)
            .unwrap();
        let RunOutcome::Published(model) = outcome else {
            panic!("not published");
        };
        (face_walks() - before, progress.rounds(), model)
    }

    /// Whether a feature read `was` in one copy of a count may read `is` in a later one, as
    /// a rebuild may move it, by hand from the decision: unsettled (queued, or running)
    /// becomes anything; built may yet fail its check, or fault, or be blocked; failed,
    /// faulted, and blocked are final. Copies may skip states between them, so this is the
    /// moves' closure, not each move.
    fn may_follow(was: StepState, is: StepState) -> bool {
        use StepState::{Blocked, Built, Failed, Faulted, Queued, Running};
        was == is
            || matches!(was, Queued | Running)
            || (was == Built && matches!(is, Failed | Faulted | Blocked))
    }

    /// Each feature's states over `copies` of a count, in the order they were taken, never
    /// go back ([`may_follow`]), and nothing reads running in a copy of a count that has
    /// ended.
    #[track_caller]
    fn never_back(copies: &[StepCount]) {
        for pair in copies.windows(2) {
            let [before, after] = pair else { continue };
            assert_eq!(before.features.len(), after.features.len());
            for ((feature, was), (_, is)) in before.features.iter().zip(after.features.iter()) {
                assert!(
                    may_follow(was, is),
                    "{feature} went from {was:?} to {is:?}: {copies:#?}"
                );
            }
        }
        for copy in copies.iter().filter(|copy| copy.ended) {
            for (feature, state) in copy.features.iter() {
                assert_ne!(state, StepState::Running, "{feature} running once ended");
            }
        }
    }

    #[test]
    fn a_rebuild_in_rounds_never_takes_a_feature_back_and_ends_with_its_models_outcome() {
        // A box, two sketches on its top in turn, each padded onto the last, and a third on
        // its top that nothing sweeps: planned in rounds, the sketches waiting on their faces.
        // The fake types no face a plane, so the first sketch's face is broken: failed, as its
        // own problem; its pad, the second sketch, its pad, and the third sketch blocked on
        // it (their faces' names are found through the first pad's solid); the box built.
        // After the last round, nothing is queued. And a counter told nothing but the model's
        // outcomes says the same: the states a finished rebuild leaves are its model's.
        //
        // On the way, a copy of the count is taken as each sketch's solve starts and each
        // kernel request is made (by the fakes' own rules), and as often as a waiter on its
        // changes is woken: no feature ever goes back in them. Once, the swept sketches
        // solved before the first plan read running, then built, and the first round's plan
        // took them back to queued (they wait on their faces), then failed or blocked.
        let mut features = vec![
            r#"{"id": "b0000001", "type": "box", "v": 1, "name": "B", "position": [0, 0, 0], "length": 10, "width": 10, "height": 10}"#
                .to_owned(),
        ];
        for n in 1..=2 {
            let sketch = format!("s{n:07}");
            let base = if n == 1 {
                "b0000001".to_owned()
            } else {
                format!("p{:07}", n - 1)
            };
            features.push(face_sketch(&sketch, "b0000001.box.Face6", n as f64));
            features.push(face_pad(&format!("p{n:07}"), &base, &sketch));
        }
        features.push(face_sketch("s0000003", "b0000001.box.Face6", 3.0));
        let document = Arc::new(checked_of(&features));
        let progress = StepCounter::default();
        progress.listing(&document);
        let copies: Arc<Mutex<Vec<StepCount>>> = Arc::default();
        // Each copy taken with the list held, so the list is in the order they were taken.
        let copy = {
            let (copies, progress) = (Arc::clone(&copies), progress.clone());
            move || {
                let mut copies = lock(&copies);
                copies.push(progress.now());
            }
        };
        let kernel = crate::fake::FakeKernel::new(2).unwrap();
        let on_request = copy.clone();
        kernel.refuse(move |_| {
            on_request();
            None
        });
        let sketches = crate::fake::FakeSketches::new();
        let on_solve = copy.clone();
        sketches.answer(move |system| {
            on_solve();
            Ok(crate::fake::FakeSketches::as_sent(system))
        });
        let engine = Recompute::new(kernel).with_sketches(sketches);
        let generation = lock(&engine.engine.state).generation;
        let waiter = {
            let (progress, copy) = (progress.clone(), copy.clone());
            std::thread::spawn(move || {
                let mut seen = 0;
                loop {
                    let (count, changes) = progress.changed_since(seen);
                    copy();
                    if count.ended {
                        break;
                    }
                    seen = changes;
                }
            })
        };
        let RunOutcome::Published(model) = engine
            .engine
            .run(&document, generation, &progress, Reads::Kept)
            .unwrap()
        else {
            panic!("not published");
        };
        // As the recompute's own thread ends it.
        progress.ended(true);
        waiter.join().unwrap();
        copy();
        assert!(progress.rounds() > 1, "{} rounds", progress.rounds());
        use StepState::{Blocked, Built, Failed, Queued};
        let want = [Built, Failed, Blocked, Blocked, Blocked, Blocked];
        let states = |counter: &StepCounter| -> Vec<StepState> {
            counter.now().features.iter().map(|(_, s)| s).collect()
        };
        assert_eq!(states(&progress), want);
        let told = StepCounter::default();
        told.listing(&document);
        told.concluded(&model);
        assert_eq!(states(&told), want);
        let copies = lock(&copies).clone();
        // Three solves and the box's step at least, each copied, and the end.
        assert!(copies.len() >= 5, "{copies:#?}");
        never_back(&copies);
        // A sketch on a face is queued until the round that places it says what it came to:
        // never running, nor built, before then (its solve isn't what it comes to).
        for copy in &copies {
            for (feature, state) in copy.features.iter() {
                if feature.as_str().starts_with('s') {
                    assert!(
                        matches!(state, Queued | Failed | Blocked),
                        "{feature} read {state:?}"
                    );
                }
            }
        }
        // The swept sketches' solves came before any plan; then the box's step; each
        // copied with every sketch queued.
        let first = FeatureId::new("s0000001").unwrap();
        assert!(
            copies
                .iter()
                .any(|c| c.steps == 0 && c.features.get(&first) == Some(Queued)),
            "{copies:#?}"
        );
    }

    #[test]
    fn a_sketch_on_a_planar_face_reads_queued_through_its_solve_then_built_in_its_round() {
        // A box; a sketch on its top, padded onto it; and another on its top that nothing
        // sweeps. The fake made to describe every face as the plane z = 10, so both faces are
        // found planar and placed once the box is built: the first round builds the box, and
        // places the padded sketch ahead of its end, once the box is built and described,
        // and builds the pad beside the rest of the round (M5's milestone review, A13-M1);
        // the second places both sketches. Each sketch on a face reads queued until its face
        // is placed, its solve included (the padded one solved before any plan, the other
        // beside the box's step, so it reads queued until the round that plans it with its
        // solve), then built; never running, never back. Built as it's placed, not only at
        // the end: whenever the pad reads running (copied as each of its requests is made) or
        // built, its sketch reads built.
        let features = vec![
            r#"{"id": "b0000001", "type": "box", "v": 1, "name": "B", "position": [0, 0, 0], "length": 10, "width": 10, "height": 10}"#
                .to_owned(),
            face_sketch("s0000001", "b0000001.box.Face6", 1.0),
            face_sketch("s0000003", "b0000001.box.Face6", 3.0),
            face_pad("p0000001", "b0000001", "s0000001"),
        ];
        let document = Arc::new(checked_of(&features));
        let progress = StepCounter::default();
        progress.listing(&document);
        // Each copy with whether a solve was running as it was taken.
        let copies: Arc<Mutex<Vec<(bool, StepCount)>>> = Arc::default();
        let copy = {
            let (copies, progress) = (Arc::clone(&copies), progress.clone());
            move |solving: bool| {
                let mut copies = lock(&copies);
                copies.push((solving, progress.now()));
            }
        };
        let kernel = crate::fake::FakeKernel::new(2).unwrap();
        let on_request = copy.clone();
        kernel.refuse(move |_| {
            on_request(false);
            None
        });
        kernel.answer_instead(|op| {
            let crate::kernel::Op::DescribeAll { shape } = op else {
                return None;
            };
            let mut description = crate::fake::FakeKernel::described(shape)?;
            for face in &mut description.faces {
                face.surface = silico_protocol::Surface::Plane {
                    normal: [0.0, 0.0, 1.0],
                    location: [0.0, 0.0, 10.0],
                };
            }
            Some(silico_protocol::Reply::DescribedAll(description))
        });
        let sketches = crate::fake::FakeSketches::new();
        let on_solve = copy.clone();
        sketches.answer(move |system| {
            on_solve(true);
            Ok(crate::fake::FakeSketches::as_sent(system))
        });
        let engine = Recompute::new(kernel).with_sketches(sketches);
        let generation = lock(&engine.engine.state).generation;
        let waiter = {
            let (progress, copy) = (progress.clone(), copy.clone());
            std::thread::spawn(move || {
                let mut seen = 0;
                loop {
                    let (count, changes) = progress.changed_since(seen);
                    copy(false);
                    if count.ended {
                        break;
                    }
                    seen = changes;
                }
            })
        };
        let RunOutcome::Published(model) = engine
            .engine
            .run(&document, generation, &progress, Reads::Kept)
            .unwrap()
        else {
            panic!("not published");
        };
        progress.ended(true);
        waiter.join().unwrap();
        copy(false);
        assert_eq!(progress.rounds(), 2);
        use StepState::{Built, Queued, Running};
        let states = |counter: &StepCounter| -> Vec<StepState> {
            counter.now().features.iter().map(|(_, s)| s).collect()
        };
        assert_eq!(states(&progress), [Built; 4]);
        let told = StepCounter::default();
        told.listing(&document);
        told.concluded(&model);
        assert_eq!(states(&told), [Built; 4]);
        let copies = lock(&copies).clone();
        never_back(&copies.iter().map(|(_, c)| c.clone()).collect::<Vec<_>>());
        let (s1, s3, pad) = (
            FeatureId::new("s0000001").unwrap(),
            FeatureId::new("s0000003").unwrap(),
            FeatureId::new("p0000001").unwrap(),
        );
        // The solves in order: s1's, before any plan, with both queued; then s3's, beside
        // the box's step, with s3 queued (s1 may be placed ahead by then).
        let solves: Vec<&StepCount> = copies
            .iter()
            .filter(|(solving, _)| *solving)
            .map(|(_, copy)| copy)
            .collect();
        assert_eq!(solves.len(), 2, "{copies:#?}");
        for sketch in [&s1, &s3] {
            assert_eq!(
                solves[0].features.get(sketch),
                Some(Queued),
                "{sketch} while s1's solve ran"
            );
        }
        assert_eq!(
            solves[1].features.get(&s3),
            Some(Queued),
            "s3 while its solve ran"
        );
        for (_, copy) in &copies {
            for sketch in [&s1, &s3] {
                assert_ne!(
                    copy.features.get(sketch),
                    Some(Running),
                    "{sketch}: {copies:#?}"
                );
            }
            if matches!(copy.features.get(&pad), Some(Running | Built)) {
                assert_eq!(copy.features.get(&s1), Some(Built), "s1 with the pad begun");
            }
            // The pad runs in the first round, ahead of its end; s3, solved in that round,
            // reads queued until the second plans it with its solve.
            if copy.features.get(&pad) == Some(Running) {
                assert_eq!(copy.features.get(&s3), Some(Queued), "s3 while the pad ran");
            }
        }
        assert!(
            copies
                .iter()
                .any(|(_, c)| !c.ended && c.features.get(&pad) == Some(Running)),
            "{copies:#?}"
        );
    }

    /// Two unit boxes apart, `a0000001` and `a0000002`, fused (`f0000001`), and a pad
    /// (`p0000001`) onto the fuse of a segment (`s0000001`), which makes no profile: the pad
    /// is refused by its plan, before any step.
    fn refused_pad_on_a_fuse() -> Vec<String> {
        vec![
            r#"{"id": "a0000001", "type": "box", "v": 1, "name": "A", "position": [0, 0, 0], "length": 1, "width": 1, "height": 1}"#.to_owned(),
            r#"{"id": "a0000002", "type": "box", "v": 1, "name": "B", "position": [5, 0, 0], "length": 1, "width": 1, "height": 1}"#.to_owned(),
            r#"{"id": "f0000001", "type": "fuse", "v": 1, "name": "F", "base": "a0000001", "tool": "a0000002"}"#.to_owned(),
            r#"{"id": "s0000001", "type": "sketch", "v": 1, "name": "Segment", "plane": "xy", "points": [{"id": "pa000001", "x": 0, "y": 0, "construction": false}, {"id": "pa000002", "x": 10, "y": 0, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}], "circles": [], "arcs": [], "constraints": []}"#.to_owned(),
            r#"{"id": "p0000001", "type": "pad", "v": 1, "name": "P", "base": "f0000001", "sketch": "s0000001", "extent": {"type": "one_side", "length": 1, "reversed": false}}"#.to_owned(),
        ]
    }

    /// A fuse's reply of two solids, as a fuse of two boxes apart is: each box's elements
    /// kept, the second's numbered after the first's.
    fn split_fuse() -> impl Fn(&crate::kernel::Op) -> Option<silico_protocol::Reply> {
        use crate::kernel::{ElementCounts, ElementFate, History, InputHistory, Topology};
        let fates = |first: u32, n: u32| -> Vec<ElementFate> {
            (first..first + n)
                .map(|k| ElementFate {
                    kept: Some(k),
                    ..ElementFate::default()
                })
                .collect()
        };
        let split = History {
            inputs: vec![
                InputHistory {
                    faces: fates(1, 6),
                    edges: fates(1, 12),
                    vertices: fates(1, 8),
                },
                InputHistory {
                    faces: fates(7, 6),
                    edges: fates(13, 12),
                    vertices: fates(9, 8),
                },
            ],
            result: ElementCounts {
                faces: 12,
                edges: 24,
                vertices: 16,
                solids: 2,
            },
            ends: Default::default(),
            topology: Topology {
                face_edges: vec![vec![]; 12],
                outer_edges: vec![vec![]; 12],
                edge_vertices: vec![vec![]; 24],
                solid_faces: vec![(1..=6).collect(), (7..=12).collect()],
            },
            cells: Vec::new(),
        };
        move |op| match op {
            crate::kernel::Op::Boolean {
                op: BooleanOp::Fuse,
                base,
                ..
            } => Some(silico_protocol::Reply::Built(crate::kernel::BuiltData {
                shape: base.clone(),
                history: split.clone(),
            })),
            _ => None,
        }
    }

    #[test]
    fn a_pad_refused_by_its_plan_on_a_base_whose_check_then_fails_is_queued_then_blocked() {
        // Round 2's major: the fuse of two boxes apart makes two solids, which its check
        // refuses; the pad on it, of a segment, is refused by its plan. The model says the
        // pad is blocked on the fuse. The fuse's step settles built before its check is
        // judged (two changes of the count), and the pad read failed in between, then could
        // never be blocked. Driven by hand, as the recompute's threads drive the count, on
        // the plan of this document: the pad reads queued until the fuse's check is decided,
        // then blocked, its model's outcome; nothing goes back.
        let document = Arc::new(checked_of(&refused_pad_on_a_fuse()));
        let engine = Recompute::new(crate::fake::FakeKernel::new(2).unwrap())
            .with_sketches(crate::fake::FakeSketches::new());
        engine.kernel().answer_instead(split_fuse());
        let generation = lock(&engine.engine.state).generation;
        let RunOutcome::Published(model) = engine
            .engine
            .run(&document, generation, &StepCounter::default(), Reads::Kept)
            .unwrap()
        else {
            panic!("not published");
        };
        let (fuse, pad) = (
            FeatureId::new("f0000001").unwrap(),
            FeatureId::new("p0000001").unwrap(),
        );
        assert!(
            matches!(model.outcome(&pad), Some(FeatureOutcome::Blocked { on }) if *on == fuse),
            "{:?}",
            model.outcome(&pad)
        );
        let first = engine
            .engine
            .solve_swept(&document, generation, Reads::Kept, &StepCounter::default())
            .unwrap()
            .unwrap();
        let plan = Plan::of(&document, &first.swept, &BTreeMap::new());
        let at = |id: &FeatureId| document.place(id).unwrap();
        let fuse_key = plan.features[at(&fuse)].key().unwrap();
        let counter = StepCounter::default();
        counter.listing(&document);
        let found = plan.states(
            &BTreeMap::new(),
            &BTreeSet::new(),
            &first.solutions,
            &Refusals::default(),
            &BTreeMap::new(),
        );
        counter.planned(plan.order.len(), [], plan.labels(&document), &found);
        let mut copies = vec![counter.now()];
        for &key in &plan.order {
            counter.started(key, &plan);
            copies.push(counter.now());
            counter.settled(key, Settled::Made, &plan);
            copies.push(counter.now());
            if key == fuse_key {
                // Built, its check not yet judged: the pad waits on it.
                assert_eq!(counter.now().features.get(&pad), Some(StepState::Queued));
                counter.judged(&[], &[(at(&fuse), StepState::Failed)], &plan);
                copies.push(counter.now());
            }
        }
        never_back(&copies);
        let want = StepState::of_outcome(model.outcome(&pad).unwrap());
        assert_eq!(counter.now().features.get(&pad), want);
        assert_eq!(want, Some(StepState::Blocked));
        assert_eq!(counter.now().features.get(&fuse), Some(StepState::Failed));
        // Its check passed instead, the pad says its own refusal at once.
        let passing = StepCounter::default();
        passing.listing(&document);
        passing.planned(plan.order.len(), [], plan.labels(&document), &found);
        for &key in &plan.order {
            passing.started(key, &plan);
            passing.settled(key, Settled::Made, &plan);
        }
        assert_eq!(passing.now().features.get(&pad), Some(StepState::Queued));
        passing.judged(&[at(&fuse)], &[], &plan);
        assert_eq!(passing.now().features.get(&pad), Some(StepState::Failed));
    }

    #[test]
    fn a_pad_refused_by_its_plan_on_a_fillet_not_yet_built_is_queued_then_blocked() {
        // Round 3's low: a box, a fillet of one of its edges, and a pad onto the fillet of a
        // segment, which makes no profile: the pad is refused by its plan, before any step.
        // The kernel refuses the fillet, so the model says the pad is blocked on it. The
        // fillet has no check, so once the box is built and firm, nothing but the fillet's
        // own step is left to decide the pad: a fillet taken as firm before it built would
        // say the pad's refusal (failed) as soon as the box's step settled, and the fillet's
        // failure then could never block it. Driven by hand, as the recompute's threads drive
        // the count: the pad reads queued until the fillet's step settles, then blocked, its
        // model's outcome; nothing goes back.
        let features = [
            r#"{"id": "b0000001", "type": "box", "v": 1, "name": "B", "position": [0, 0, 0], "length": 10, "width": 10, "height": 10}"#.to_owned(),
            r#"{"id": "f0000001", "type": "fillet", "v": 1, "name": "Round", "base": "b0000001", "edges": ["b0000001.box.Edge1"], "radius": 1}"#.to_owned(),
            r#"{"id": "s0000001", "type": "sketch", "v": 1, "name": "Segment", "plane": "xy", "points": [{"id": "pa000001", "x": 0, "y": 0, "construction": false}, {"id": "pa000002", "x": 10, "y": 0, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}], "circles": [], "arcs": [], "constraints": []}"#.to_owned(),
            r#"{"id": "p0000001", "type": "pad", "v": 1, "name": "P", "base": "f0000001", "sketch": "s0000001", "extent": {"type": "one_side", "length": 1, "reversed": false}}"#.to_owned(),
        ];
        let document = Arc::new(checked_of(&features));
        let engine = Recompute::new(crate::fake::FakeKernel::new(2).unwrap())
            .with_sketches(crate::fake::FakeSketches::new());
        engine.kernel().refuse(|op| {
            matches!(op, silico_protocol::Op::Fillet { .. })
                .then(|| Error::new(ErrorCode::KernelFailed, "Fillet failed"))
        });
        let generation = lock(&engine.engine.state).generation;
        let RunOutcome::Published(model) = engine
            .engine
            .run(&document, generation, &StepCounter::default(), Reads::Kept)
            .unwrap()
        else {
            panic!("not published");
        };
        let (boxed, fillet, pad) = (
            FeatureId::new("b0000001").unwrap(),
            FeatureId::new("f0000001").unwrap(),
            FeatureId::new("p0000001").unwrap(),
        );
        assert!(
            matches!(model.outcome(&pad), Some(FeatureOutcome::Blocked { on }) if *on == fillet),
            "{:?}",
            model.outcome(&pad)
        );
        let first = engine
            .engine
            .solve_swept(&document, generation, Reads::Kept, &StepCounter::default())
            .unwrap()
            .unwrap();
        let plan = Plan::of(&document, &first.swept, &BTreeMap::new());
        let at = |id: &FeatureId| document.place(id).unwrap();
        let (box_key, fillet_key) = (
            plan.features[at(&boxed)].key().unwrap(),
            plan.features[at(&fillet)].key().unwrap(),
        );
        assert_eq!(plan.order, [box_key, fillet_key]);
        let counter = StepCounter::default();
        counter.listing(&document);
        let found = plan.states(
            &BTreeMap::new(),
            &BTreeSet::new(),
            &first.solutions,
            &Refusals::default(),
            &BTreeMap::new(),
        );
        counter.planned(plan.order.len(), [], plan.labels(&document), &found);
        let mut copies = vec![counter.now()];
        counter.started(box_key, &plan);
        copies.push(counter.now());
        counter.settled(box_key, Settled::Made, &plan);
        copies.push(counter.now());
        // The box built and firm, the fillet's step not yet started: the pad waits on it.
        assert_eq!(counter.now().features.get(&boxed), Some(StepState::Built));
        assert_eq!(counter.now().features.get(&fillet), Some(StepState::Queued));
        assert_eq!(counter.now().features.get(&pad), Some(StepState::Queued));
        counter.started(fillet_key, &plan);
        copies.push(counter.now());
        assert_eq!(counter.now().features.get(&pad), Some(StepState::Queued));
        counter.settled(fillet_key, Settled::Failed(StepState::Failed), &plan);
        copies.push(counter.now());
        assert_eq!(counter.now().features.get(&pad), Some(StepState::Blocked));
        assert_eq!(counter.now().features.get(&fillet), Some(StepState::Failed));
        never_back(&copies);
        let want = StepState::of_outcome(model.outcome(&pad).unwrap());
        assert_eq!(counter.now().features.get(&pad), want);
    }

    #[test]
    fn a_feature_whose_check_passes_before_its_bases_isnt_firm_so_what_it_decides_waits() {
        // Two boxes fused (F), F fused with a third box (G), and a pad onto G of a segment,
        // which makes no profile: refused by its plan. The model says the pad is blocked if
        // F or G fails its check (one solid), failed if both pass. Driven by hand, as the
        // recompute's threads drive the count: every step made, then G's check passed while
        // F's isn't decided. G isn't firm, since F isn't, so the pad stays queued: a G taken
        // as firm would say the pad's refusal now, and F's failure then could never block
        // it. Then F's check passed: F firm, so G, and the pad's refusal is said, its
        // model's outcome. Nothing goes back.
        // `refused_pad_on_a_fuse`'s document, with C and G before the pad, and the pad on G.
        let mut features = refused_pad_on_a_fuse();
        let pad = features
            .pop()
            .unwrap()
            .replace(r#""base": "f0000001""#, r#""base": "g0000001""#);
        assert!(pad.contains(r#""base": "g0000001""#), "{pad}");
        let sketch = features.pop().unwrap();
        features.extend([
            r#"{"id": "a0000003", "type": "box", "v": 1, "name": "C", "position": [10, 0, 0], "length": 1, "width": 1, "height": 1}"#.to_owned(),
            r#"{"id": "g0000001", "type": "fuse", "v": 1, "name": "G", "base": "f0000001", "tool": "a0000003"}"#.to_owned(),
            sketch,
            pad,
        ]);
        let document = Arc::new(checked_of(&features));
        let engine = Recompute::new(crate::fake::FakeKernel::new(2).unwrap())
            .with_sketches(crate::fake::FakeSketches::new());
        let generation = lock(&engine.engine.state).generation;
        let RunOutcome::Published(model) = engine
            .engine
            .run(&document, generation, &StepCounter::default(), Reads::Kept)
            .unwrap()
        else {
            panic!("not published");
        };
        let pad = FeatureId::new("p0000001").unwrap();
        assert!(
            matches!(model.outcome(&pad), Some(FeatureOutcome::Failed(_))),
            "{:?}",
            model.outcome(&pad)
        );
        let first = engine
            .engine
            .solve_swept(&document, generation, Reads::Kept, &StepCounter::default())
            .unwrap()
            .unwrap();
        let plan = Plan::of(&document, &first.swept, &BTreeMap::new());
        let at = |text: &str| document.place(&FeatureId::new(text).unwrap()).unwrap();
        let counter = StepCounter::default();
        counter.listing(&document);
        let found = plan.states(
            &BTreeMap::new(),
            &BTreeSet::new(),
            &first.solutions,
            &Refusals::default(),
            &BTreeMap::new(),
        );
        counter.planned(plan.order.len(), [], plan.labels(&document), &found);
        let mut copies = vec![counter.now()];
        for &key in &plan.order {
            counter.started(key, &plan);
            copies.push(counter.now());
            counter.settled(key, Settled::Made, &plan);
            copies.push(counter.now());
        }
        assert_eq!(counter.now().features.get(&pad), Some(StepState::Queued));
        counter.judged(&[at("g0000001")], &[], &plan);
        copies.push(counter.now());
        assert_eq!(counter.now().features.get(&pad), Some(StepState::Queued));
        counter.judged(&[at("f0000001")], &[], &plan);
        copies.push(counter.now());
        assert_eq!(counter.now().features.get(&pad), Some(StepState::Failed));
        never_back(&copies);
        let want = StepState::of_outcome(model.outcome(&pad).unwrap());
        assert_eq!(counter.now().features.get(&pad), want);
    }

    #[test]
    fn many_sketches_on_one_face_of_a_chain_cost_each_round_a_walk_linear_in_the_timeline() {
        // The robustness review: a box B, then K times a sketch S_k on B's top and a pad P_k
        // of it onto P_{k−1} (P_1 onto B). S_k's face is looked for in P_{k−1}, the last of
        // B's chain of consumers before it, so the rounds are K (each places one), and a
        // last that finds nothing waiting. Each round walked, for each sketch waiting, every
        // feature before it (what's made from B, then which of those are live): K² a round,
        // K³ in all. Now each round reads each feature's inputs once, walks B's chain once
        // (to its first link that waits), looks at each sketch once, and passes each feature
        // once to keep what's live: at most 4 F steps a round, F = 2K + 1 the features. For
        // K = 50, F = 101: at most 404 a round, where the walk per sketch made about 2 · 2k
        // for each sketch k waiting, some 3,300 a round on average.
        let k = 50;
        let mut features = vec![
            r#"{"id": "b0000001", "type": "box", "v": 1, "name": "B", "position": [0, 0, 0], "length": 10, "width": 10, "height": 10}"#
                .to_owned(),
        ];
        for n in 1..=k {
            let sketch = format!("s{n:07}");
            let base = if n == 1 {
                "b0000001".to_owned()
            } else {
                format!("p{:07}", n - 1)
            };
            features.push(face_sketch(&sketch, "b0000001.box.Face6", (n % 8) as f64));
            features.push(face_pad(&format!("p{n:07}"), &base, &sketch));
        }
        let f = features.len() as u64;
        let (walks, rounds, model) = walked_rebuilding(checked_of(&features));
        // The fake types no face a plane: S1 is refused, and the rest blocked on it.
        assert!(matches!(
            model.outcome(&FeatureId::new("s0000001").unwrap()),
            Some(FeatureOutcome::Broken { .. })
        ));
        assert_eq!(
            model.outcome(&FeatureId::new("p0000050").unwrap()),
            Some(&FeatureOutcome::Blocked {
                on: FeatureId::new("s0000001").unwrap()
            })
        );
        assert_eq!(rounds, k + 1);
        assert!(
            walks <= 4 * f * rounds as u64,
            "{walks} steps in {rounds} rounds, past 4 F = {} a round",
            4 * f
        );
        // And at least F for each round but the last: each round with a sketch waiting
        // passes each feature once to keep what's live, and the last finds none waiting and
        // walks nothing. A count that missed the walk (or a walk that skipped features)
        // reads under it.
        assert!(
            walks >= f * (rounds as u64 - 1),
            "{walks} steps in {rounds} rounds, under F = {f} for each but the last"
        );
    }

    #[test]
    fn four_hundred_sketches_on_one_boxs_faces_are_looked_for_in_one_walk_of_the_timeline() {
        // Each sketch is on the box, live before every one: all placed (refused, on the fake)
        // in the first round, and a second finds none waiting. The first's walk reads each
        // feature's inputs once, walks the box's chain (itself) once, and passes each feature
        // once: at most 4 F steps, F = 401. Each walking the features before it made
        // 400 · 401 of them.
        let mut features = vec![
            r#"{"id": "b0000001", "type": "box", "v": 1, "name": "B", "position": [0, 0, 0], "length": 10, "width": 10, "height": 10}"#
                .to_owned(),
        ];
        for n in 1..=400usize {
            features.push(face_sketch(
                &format!("s{n:07}"),
                &format!("b0000001.box.Face{}", n % 6 + 1),
                1.0,
            ));
        }
        let f = features.len() as u64;
        let (walks, rounds, model) = walked_rebuilding(checked_of(&features));
        assert_eq!(rounds, 2);
        assert!(walks <= 4 * f, "{walks} steps, past 4 F = {}", 4 * f);
        // And at least F: the first round passes each feature once; the second finds none
        // waiting and walks nothing.
        assert!(
            walks >= f * (rounds as u64 - 1),
            "{walks} steps in {rounds} rounds, under F = {f} for each but the last"
        );
        for n in 1..=400usize {
            let id = FeatureId::new(&format!("s{n:07}")).unwrap();
            let Some(FeatureOutcome::Broken { errors, .. }) = model.outcome(&id) else {
                panic!("{id}: {:?}", model.outcome(&id));
            };
            assert!(errors[0].message().contains("isn't planar"), "{errors:?}");
        }
    }

    #[test]
    fn a_describe_timed_out_before_its_worker_started_is_asked_again_and_one_after_is_kept() {
        // A box's description refused as a timeout, twice recomputed on one engine: one whose
        // worker hadn't started (advised to try again) says nothing about the solid, so the
        // second recompute asks again; one whose worker had (advised to simplify or wait) is
        // kept, so the second asks nothing.
        use crate::worker::Advice;
        let not_started = || Advice::TryAgain {
            once_more: true,
            why: "the worker was slow to start".to_owned(),
        };
        for (advice, asked) in [(not_started(), 2), (Advice::SimplifyOrWait, 1)] {
            let kernel = crate::fake::FakeKernel::new(2).unwrap();
            let given = advice.clone();
            kernel.refuse(move |op| {
                matches!(op, silico_protocol::Op::DescribeAll { .. }).then(|| {
                    Error::new(ErrorCode::WorkerTimeout, "the kernel worker timed out")
                        .with_advice(given.clone())
                })
            });
            let engine = Recompute::new(kernel);
            let document = Arc::new(boxes(1, |_| false));
            for _ in 0..2 {
                published(engine.start(Arc::clone(&document)));
            }
            let described = engine
                .kernel()
                .asked()
                .iter()
                .filter(|call| matches!(call.op, silico_protocol::Op::DescribeAll { .. }))
                .count();
            assert_eq!(described, asked, "{advice:?}");
        }
    }

    #[test]
    fn only_a_hang_of_a_worker_that_had_started_is_kept() {
        use crate::worker::Advice;
        let timeout = || Error::new(ErrorCode::WorkerTimeout, "the kernel worker timed out");
        // Started: its advice to simplify or wait, or none.
        assert!(hung(&timeout().with_advice(Advice::SimplifyOrWait)));
        assert!(hung(&timeout()));
        // Not started: try again, said of the launch, not the solid.
        assert!(!hung(&timeout().with_advice(Advice::TryAgain {
            once_more: true,
            why: "the worker was slow to start".to_owned(),
        })));
        // Not a hang.
        assert!(!hung(
            &Error::new(ErrorCode::KernelFailed, "no").with_advice(Advice::SimplifyOrWait)
        ));
    }

    #[test]
    fn a_recompute_runs_with_the_threads_that_start_and_fails_only_with_none() {
        let short = || std::io::Error::from_raw_os_error(libc::EAGAIN);
        // Every thread starts: all of them.
        assert_eq!(start_threads(3, |_| Ok(())).unwrap(), 3);
        // The first doesn't: the shortage, said as a recompute's.
        let err = start_threads(3, |_| Err(short())).unwrap_err();
        assert_eq!(err.code(), ErrorCode::ResourceExhausted, "{err}");
        assert_eq!(err.message(), "couldn't start a recompute thread");
        // The third of four doesn't: the two before it, and none tried after it.
        let mut tried = Vec::new();
        let started = start_threads(4, |n| {
            tried.push(n);
            if n == 2 { Err(short()) } else { Ok(()) }
        });
        assert_eq!(started.unwrap(), 2);
        assert_eq!(tried, [0, 1, 2]);
    }

    /// A sketch of a 4 by 2 rectangle on xy, its pad, 10 long, and a box: what a fresh
    /// recompute makes again, each part of it.
    const PADDED: &str = r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 5, "features": [{"id": "s0000001", "type": "sketch", "v": 1, "name": "Outline", "plane": "xy", "points": [{"id": "pa000001", "x": 0, "y": 0, "construction": false}, {"id": "pa000002", "x": 4, "y": 0, "construction": false}, {"id": "pa000003", "x": 4, "y": 2, "construction": false}, {"id": "pa000004", "x": 0, "y": 2, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false}, {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false}, {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false}], "circles": [], "arcs": [], "constraints": []}, {"id": "p0000001", "type": "pad", "v": 1, "name": "Pad", "sketch": "s0000001", "extent": {"type": "one_side", "length": 10, "reversed": false}}, {"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10}]}"#;

    fn published(run: Run) -> Arc<Model> {
        match run.wait_timeout(Duration::from_secs(60)) {
            Ok(Ok(RunOutcome::Published(model))) => model,
            _ => panic!("not published"),
        }
    }

    /// A document of `n` boxes, `b0000000` on: each its own body, 1 mm high, or 2 mm
    /// where `tall` says.
    fn boxes(n: usize, tall: impl Fn(usize) -> bool) -> Checked {
        boxes_with(n, |i| format!("b{i:07}"), tall)
    }

    /// [`boxes`], the box at place i given the ID `id(i)`.
    fn boxes_with(n: usize, id: impl Fn(usize) -> String, tall: impl Fn(usize) -> bool) -> Checked {
        let features: Vec<String> = (0..n)
            .map(|i| {
                let height = if tall(i) { 2 } else { 1 };
                let id = id(i);
                format!(
                    r#"{{"id": "{id}", "type": "box", "v": 1, "name": "Block", "position": [{i}, 0, 0], "length": 1, "width": 1, "height": {height}}}"#
                )
            })
            .collect();
        let text = format!(
            r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "features": [{}]}}"#,
            features.join(", ")
        );
        Checked::new(crate::document::read(text.as_bytes()).unwrap()).unwrap()
    }

    /// This thread's comparisons of IDs and lookups in indexes so far.
    fn counted() -> (u64, u64) {
        (crate::document::compared(), crate::document::looked_up())
    }

    /// ⌈log₂ n⌉, for n ≥ 1.
    fn ceil_log2(n: usize) -> u64 {
        u64::from(n.next_power_of_two().trailing_zeros())
    }

    #[test]
    fn reading_every_feature_by_id_compares_n_log_n_ids_not_n_squared() {
        // #182's review: each lookup by ID scanned the timeline from its start, so a read
        // that looks up each feature compared N(N + 1) / 2 IDs (20,000 features, 1.45 s).
        // Counted, not timed, and counted where two IDs are compared (`FeatureId`'s `eq`
        // and `cmp`), so a scan put back is counted as the search is.
        //
        // Each feature is read 9 ways, which look it up by ID 11 times: `outcome`,
        // `feature`, `records`, `fingerprint`, `description` (the last three through its
        // outcome), `named_element_map`, `element_map`, and `unmeasured` once each, and
        // `entries` three times (its `description`'s outcome, its slot's place, and its
        // `element_map`, the slot built here, the first time it's read). All but
        // `unmeasured`'s search the document's index of N IDs: a binary search halves
        // what's left with each comparison, so ⌈log₂ N⌉ comparisons leave one ID and one
        // more decides it, ⌈log₂ N⌉ + 1 each. `unmeasured`'s searches the index of the
        // unmeasured solids, of which there are none, and compares nothing. The maps are
        // named before the reads are counted (naming is no lookup's work, and the
        // background's naming would race the count), and nothing else read compares two
        // IDs. So exactly 11 N lookups, and at most 10 N (⌈log₂ N⌉ + 1) comparisons, at
        // least 10 N: for N = 1,000, 110,000; for N = 4,000, 520,000. With `outcome`'s
        // and `place`'s scans put back, 9 of the lookups (all but `feature`'s and
        // `unmeasured`'s) compare the feature's place + 1 IDs, 9 N(N + 1) / 2 in all, and
        // `feature`'s searches 11 N: 4,515,500 for N = 1,000.
        for n in [1000usize, 4000] {
            let document = Arc::new(boxes(n, |_| false));
            let engine = Recompute::new(crate::fake::FakeKernel::new(2).unwrap());
            let model = published(engine.start(Arc::clone(&document)));
            assert_eq!(model.features().len(), n);
            assert_eq!(model.bodies().len(), n);
            model.name_all(|| true);
            let (compared, looked_up) = counted();
            for (place, (id, outcome)) in model.features().iter().enumerate() {
                // The feature at its place, as the scan found it.
                assert!(std::ptr::eq(model.outcome(id).unwrap(), outcome), "{place}");
                assert!(std::ptr::eq(
                    model.feature(id).unwrap(),
                    &model.document().features[place]
                ));
                assert!(model.records(id), "{place}");
                assert!(model.fingerprint(id).is_some(), "{place}");
                assert!(model.description(id).is_some(), "{place}");
                assert!(model.named_element_map(id).is_some(), "{place}");
                assert!(model.element_map(id).is_some(), "{place}");
                assert!(matches!(model.entries(id), Some(Ok(_))), "{place}");
                assert!(model.unmeasured(id).is_none(), "{place}");
            }
            let (compared, looked_up) = (counted().0 - compared, counted().1 - looked_up);
            let log2 = ceil_log2(n);
            let n = n as u64;
            assert!(
                (10 * n..=10 * n * (log2 + 1)).contains(&compared),
                "{n} features: {compared} comparisons, not from 10 N to 10 N (⌈log₂ N⌉ + 1) = {}",
                10 * n * (log2 + 1)
            );
            assert_eq!(looked_up, 11 * n, "{n} features");
            // An ID the document hasn't: none, in as few.
            let missing = FeatureId::new("zzzzzzzz").unwrap();
            let (before, _) = counted();
            assert!(model.outcome(&missing).is_none());
            assert!(model.feature(&missing).is_none());
            assert!(counted().0 - before <= 2 * (log2 + 1));
        }
    }

    #[test]
    fn each_unmeasured_solid_is_found_by_id_in_log_u_comparisons() {
        // Every third of 1,000 boxes (`b0000000`, `b0000003`, ...) can't be measured: 334
        // unmeasured, each said for its own feature, and no other. A lookup is a binary
        // search of their index, so at most ⌈log₂ 334⌉ + 1 = 10 comparisons whether it's
        // there or not, and at least 1: from 1,000 to 10,000 for the 1,000, one lookup
        // each. A scan compared about 280,000 (each of the 666 measured ones all 334, each
        // unmeasured one up to its place: 666 · 334 + 334 · 335 / 2 = 278,389).
        let n = 1000;
        let tall = |i: usize| i.is_multiple_of(3);
        let document = Arc::new(boxes(n, tall));
        let kernel = crate::fake::FakeKernel::new(2).unwrap();
        kernel.refuse(|op| match op {
            silico_protocol::Op::Summarize { shape } => crate::fake::FakeKernel::describe(shape)
                .filter(|made| made.contains("box(1, 1, 2)"))
                .map(|_| Error::new(ErrorCode::KernelFailed, "Summarize failed")),
            _ => None,
        });
        let model = published(Recompute::new(kernel).start(document));
        let (compared, looked_up) = counted();
        let said: Vec<Option<Error>> = model
            .features()
            .iter()
            .map(|(id, _)| model.unmeasured(id).cloned())
            .collect();
        let (compared, looked_up) = (counted().0 - compared, counted().1 - looked_up);
        for (i, ((id, outcome), said)) in model.features().iter().zip(&said).enumerate() {
            assert!(matches!(outcome, FeatureOutcome::Built { .. }), "{id}");
            match said {
                Some(error) => {
                    assert!(tall(i), "{id}: {error:?}");
                    assert_eq!(error.code(), ErrorCode::KernelFailed, "{id}");
                    assert_eq!(error.feature(), Some(id.as_str()));
                }
                None => assert!(!tall(i), "{id}"),
            }
        }
        assert!(
            (n as u64..=10 * n as u64).contains(&compared),
            "{compared} comparisons"
        );
        assert_eq!(looked_up, n as u64);
    }

    /// A box (`b0000000`) and `n` fillets, `f0000001` on, each of the one before, of one
    /// of the box's edges.
    fn fillets(n: usize) -> Checked {
        let mut features = vec![
            r#"{"id": "b0000000", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10}"#.to_owned(),
        ];
        for i in 1..=n {
            let base = if i == 1 {
                "b0000000".to_owned()
            } else {
                format!("f{:07}", i - 1)
            };
            features.push(format!(
                r#"{{"id": "f{i:07}", "type": "fillet", "v": 1, "name": "Round", "base": "{base}", "edges": ["b0000000.box.Edge{}"], "radius": 1}}"#,
                i % 12 + 1
            ));
        }
        let text = format!(
            r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "features": [{}]}}"#,
            features.join(", ")
        );
        Checked::new(crate::document::read(text.as_bytes()).unwrap()).unwrap()
    }

    #[test]
    fn reading_a_named_chains_maps_walks_one_feature_a_read_not_the_chain() {
        // #187's architecture review: `element_map` walked down every feature a feature is
        // made from, on every read, named or not, so on a chain of fillets each read cost
        // its depth. It goes no further than a feature named already, whose map needs
        // nothing it's made from. Once every map is named, a read finds its own feature
        // named and returns its map: one feature visited a read (`WALKED`, counted as each
        // is popped, or as the read returns early). A box and 500 fillets, each of the one
        // before: 501 reads, 501 visits.
        // The full walk visited each feature's depth + 1, 1 + 2 + ... + 501 = 125,751.
        let n = 500;
        let model = published(
            Recompute::new(crate::fake::FakeKernel::new(2).unwrap()).start(Arc::new(fillets(n))),
        );
        assert_eq!(model.features().len(), n + 1);
        assert!(model.errors().next().is_none());
        // The last fillet is made from every feature before it: reading its map names them
        // all, if the background hasn't yet.
        let (last, _) = model.features().last().unwrap();
        assert!(model.element_map(last).is_some());
        assert!(model.maps.iter().all(|slot| slot.get().is_some()));
        let before = walked();
        let maps: Vec<&ElementMap> = model
            .features()
            .iter()
            .map(|(id, _)| model.element_map(id).unwrap())
            .collect();
        assert_eq!(walked() - before, n as u64 + 1);
        // Each the map named for it.
        for ((id, _), map) in model.features().iter().zip(maps) {
            assert!(std::ptr::eq(map, model.named_element_map(id).unwrap()));
        }
    }

    #[test]
    fn labelling_each_step_finds_its_feature_in_log_n_comparisons() {
        // Recompute's progress labels: each step's is its first feature's ID and type, the
        // type found by the document's index, one lookup a step. N boxes, each a 1 mm cube
        // at x = its place: one Make step for them all (one box, one key), and a Translate
        // step for each but the first, at the origin, which isn't moved: N steps, N
        // lookups, from N to N (⌈log₂ N⌉ + 1) comparisons, 11,000 for N = 1,000. The
        // document's scan (`Document::feature`, as the labels found their features before)
        // compares every ID each, N²: 1,000,000.
        let n = 1000;
        let document = Arc::new(boxes(n, |_| false));
        let plan = Plan::of(&document, &BTreeMap::new(), &BTreeMap::new());
        assert_eq!(plan.first_feature.len(), n);
        let (compared, looked_up) = counted();
        let labels = plan.labels(&document);
        let (compared, looked_up) = (counted().0 - compared, counted().1 - looked_up);
        let most = n as u64 * (ceil_log2(n) + 1);
        assert!(
            (n as u64..=most).contains(&compared),
            "{compared} comparisons, past {most}"
        );
        assert_eq!(looked_up, n as u64);
        assert_eq!(labels.len(), n);
        for (key, id) in &plan.first_feature {
            assert_eq!(labels[key], format!("{id} box"));
        }
    }

    #[test]
    fn planning_reads_no_features_maker_until_a_name_asks_for_one() {
        // From M4's review: each plan built a map of every feature's maker, a copy of each
        // feature's ID and a read of its operation, though only a fillet's or a chamfer's
        // names are read with it. The planned document's index finds a maker when a name
        // asks: planning 1,000 boxes reads none, and asking for one reads one.
        let n = 1000;
        let document = Arc::new(boxes(n, |_| false));
        let (read, copied) = (crate::naming::makers_read(), crate::document::cloned());
        let plan = Plan::of(&document, &BTreeMap::new(), &BTreeMap::new());
        assert_eq!(crate::naming::makers_read() - read, 0);
        let copies = crate::document::cloned() - copied;
        // Each asked for by the document's index: one lookup, of at most ⌈log₂ N⌉ + 1
        // comparisons (11 for N = 1,000), found or not. A scan of the timeline compares
        // up to all N.
        let most = ceil_log2(n) + 1;
        let last = &document.document().features[n - 1].id;
        let before = counted();
        let found = plan.maker(last);
        let (compared, looked_up) = (counted().0 - before.0, counted().1 - before.1);
        assert_eq!(
            found,
            Some(Maker::Itself(crate::naming::PrimitiveKind::Box))
        );
        assert_eq!(looked_up, 1);
        assert!((1..=most).contains(&compared), "{compared} comparisons");
        assert_eq!(crate::naming::makers_read() - read, 1);
        let missing = FeatureId::new("zzzzzzzz").unwrap();
        let before = counted();
        assert_eq!(plan.maker(&missing), None);
        let (compared, looked_up) = (counted().0 - before.0, counted().1 - before.1);
        assert_eq!(looked_up, 1);
        assert!((1..=most).contains(&compared), "{compared} comparisons");
        // The plan copies each box's ID twice: for the box's own entry (`Planned`), and for
        // its step's first feature (N steps: one Make step for them all, first used by the
        // first box, and a Translate step for each of the others). A map of makers copied
        // each a third time.
        assert_eq!(copies, 2 * n as u64, "{copies} IDs copied");
    }

    #[test]
    fn parsing_a_name_of_each_feature_finds_its_maker_in_log_n_comparisons() {
        // `lookup` and `elements` read a name with `Model::maker` saying what each feature
        // it mentions is: found by the document's index. A name of each of N boxes
        // (`b0000000.box.Face1`, ...) mentions one feature: N lookups, from N to
        // N (⌈log₂ N⌉ + 1) comparisons, 11,000 for N = 1,000. A scan from the start
        // compares each feature's place + 1: N(N + 1) / 2, 500,500. A feature the document
        // hasn't is one lookup too, of at most ⌈log₂ N⌉ + 1 comparisons (11), and refused;
        // a scan compares all N.
        let n = 1000;
        let model = published(
            Recompute::new(crate::fake::FakeKernel::new(2).unwrap())
                .start(Arc::new(boxes(n, |_| false))),
        );
        let texts: Vec<String> = (0..n)
            .map(|i| format!("b{i:07}.box.Face{}", i % 6 + 1))
            .collect();
        let makers = |id: &FeatureId| model.maker(id);
        let (compared, looked_up) = counted();
        let names: Vec<crate::naming::Name> = texts
            .iter()
            .map(|text| crate::naming::Name::parse(text, &makers).unwrap())
            .collect();
        let (compared, looked_up) = (counted().0 - compared, counted().1 - looked_up);
        let most = n as u64 * (ceil_log2(n) + 1);
        assert!(
            (n as u64..=most).contains(&compared),
            "{compared} comparisons, past {most}"
        );
        assert_eq!(looked_up, n as u64);
        for (name, text) in names.iter().zip(&texts) {
            assert_eq!(name.to_string(), *text);
        }
        let (compared, looked_up) = counted();
        assert!(crate::naming::Name::parse("zzzzzzzz.box.Face1", &makers).is_err());
        let (compared, looked_up) = (counted().0 - compared, counted().1 - looked_up);
        assert!(
            (1..=ceil_log2(n) + 1).contains(&compared),
            "{compared} comparisons"
        );
        assert_eq!(looked_up, 1);
    }

    #[test]
    fn a_rebound_model_finds_each_feature_where_it_did() {
        // A model rebound to its saved document finds its features by the new document's
        // index: the same IDs in the same order, so each at its place, as before. The IDs
        // descend through the timeline, so a model or a save that sorted its features by ID
        // would put each elsewhere.
        let document = Arc::new(boxes_with(40, |i| format!("b{:07}", 39 - i), |_| false));
        let ids: Vec<&FeatureId> = document.document().features.iter().map(|f| &f.id).collect();
        assert!(ids.windows(2).all(|pair| pair[0] > pair[1]));
        let model = published(
            Recompute::new(crate::fake::FakeKernel::new(2).unwrap()).start(Arc::clone(&document)),
        );
        let saved = Arc::new(Checked::new(model.saved()).unwrap());
        assert_ne!(saved.document(), document.document());
        let rebound = model.rebound(Arc::clone(&saved));
        for (place, (id, outcome)) in rebound.features().iter().enumerate() {
            assert!(std::ptr::eq(rebound.outcome(id).unwrap(), outcome), "{id}");
            assert_eq!(rebound.outcome(id), model.outcome(id), "{id}");
            assert!(std::ptr::eq(
                rebound.feature(id).unwrap(),
                &saved.document().features[place]
            ));
            assert_eq!(rebound.element_map(id), model.element_map(id), "{id}");
        }
    }

    #[test]
    fn a_models_saved_copy_made_before_it_was_named_is_named_by_the_background_with_it() {
        // An edit's save publishes the model rebound to its saved document: a copy made as
        // the model is published, before the background has named any of its elements. The
        // background names the model the engine published, never the copy; a copy that
        // kept slots of its own read "not named yet" for good, and a pick on it by name
        // stayed pending (the app's, of a face, then dropped by the next rebuild as an
        // element gone). The copy is read only as a client that mustn't wait reads it,
        // never naming anything itself.
        let engine = Recompute::new(crate::fake::FakeKernel::new(2).unwrap());
        engine.hold_naming();
        let model = published(engine.start(Arc::new(boxes(2, |_| false))));
        let saved = Arc::new(Checked::new(model.saved()).unwrap());
        let copy = model.rebound(saved);
        let ids: Vec<FeatureId> = copy.features().iter().map(|(id, _)| id.clone()).collect();
        assert_eq!(ids.len(), 2);
        let pick = ["b0000001.box.Face1"];
        // Held: nothing named yet, of the model or its copy, and the pick pending.
        for id in &ids {
            assert!(model.named_so_far(id).is_none(), "{id}");
            assert!(copy.named_so_far(id).is_none(), "{id}");
            assert!(copy.named_element_map(id).is_none(), "{id}");
        }
        let resolved = crate::selection::resolve(&copy, &pick, "selection").unwrap();
        assert!(resolved.kept.is_empty(), "{resolved:?}");
        assert_eq!(resolved.pending.len(), 1, "{resolved:?}");
        // Released, the background names the model it published; the copy reads the same
        // maps, the very ones, without naming them itself.
        engine.release_naming();
        assert!(engine.wait_naming_ended(&model, Duration::from_secs(60)));
        for id in &ids {
            let named = model.named_element_map(id).unwrap();
            let read = copy.named_element_map(id).unwrap();
            assert!(std::ptr::eq(named, read), "{id}");
            assert!(std::ptr::eq(copy.named_so_far(id).unwrap().unwrap(), named));
        }
        // And the pick finds the face: the second box's own Face1.
        let resolved = crate::selection::resolve(&copy, &pick, "selection").unwrap();
        assert!(resolved.pending.is_empty(), "{resolved:?}");
        assert!(resolved.gone.is_empty(), "{resolved:?}");
        assert_eq!(resolved.kept.len(), 1, "{resolved:?}");
        let kept = &resolved.kept[0];
        assert_eq!(kept.feature, FeatureId::new("b0000001").unwrap());
        assert_eq!(kept.element, silico_protocol::ElementRef::face(1));
        assert_eq!(kept.kind(), silico_protocol::ElementKind::Face);
        assert_eq!(kept.name.to_string(), pick[0]);
    }

    #[test]
    fn a_models_unnamed_copy_shares_nothing_named_with_it() {
        // `unnamed` (and the test models made from it) gives a copy slots of its own: the
        // model named, the copy still has nothing named, and naming the copy names nothing
        // of a fresh copy of the model's; nor is its live bodies' index the model's.
        let engine = Recompute::new(crate::fake::FakeKernel::new(2).unwrap());
        let model = published(engine.start(Arc::new(boxes(2, |_| false))));
        model.name_all(|| true);
        for (id, _) in model.features() {
            model.live_body(id);
        }
        assert!(model.live.get().is_some());
        let unnamed = model.unnamed();
        let other = model.unnamed();
        assert!(unnamed.live.get().is_none());
        for (id, _) in model.features() {
            assert!(model.named_element_map(id).is_some(), "{id}");
            assert!(unnamed.named_so_far(id).is_none(), "{id}");
        }
        unnamed.name_all(|| true);
        for (id, _) in model.features() {
            assert!(unnamed.named_element_map(id).is_some(), "{id}");
            assert!(other.named_so_far(id).is_none(), "{id}");
        }
    }

    #[test]
    fn a_models_unnamed_copy_lists_its_elements_from_its_own_names_not_the_models_list() {
        // The model's elements listed, its copy's are listed anew: a read of them names the
        // copy's elements, as a client's first read of a model just published does, and
        // names nothing of another copy's.
        let engine = Recompute::new(crate::fake::FakeKernel::new(2).unwrap());
        let model = published(engine.start(Arc::new(boxes(2, |_| false))));
        let ids: Vec<FeatureId> = model.features().iter().map(|(id, _)| id.clone()).collect();
        assert_eq!(ids.len(), 2);
        for id in &ids {
            assert!(!model.entries(id).unwrap().unwrap().is_empty(), "{id}");
        }
        let unnamed = model.unnamed();
        let other = model.unnamed();
        for id in &ids {
            assert!(unnamed.named_so_far(id).is_none(), "{id}");
            assert_eq!(
                unnamed.entries(id).unwrap().unwrap(),
                model.entries(id).unwrap().unwrap()
            );
            assert!(unnamed.named_element_map(id).is_some(), "{id}");
            assert!(other.named_so_far(id).is_none(), "{id}");
        }
    }

    #[test]
    fn a_models_unnamable_copy_lists_none_of_that_features_elements_whatever_the_model_listed() {
        // `unnamable` settles one feature's names as never made: its elements can't be
        // listed, the fault saying why, though the model it's copied from listed them
        // already; every other feature's are listed as the model's are.
        let engine = Recompute::new(crate::fake::FakeKernel::new(2).unwrap());
        let model = published(engine.start(Arc::new(boxes(2, |_| false))));
        let ids: Vec<FeatureId> = model.features().iter().map(|(id, _)| id.clone()).collect();
        assert_eq!(ids.len(), 2);
        for id in &ids {
            assert!(!model.entries(id).unwrap().unwrap().is_empty(), "{id}");
        }
        let unnamable = model.unnamable(&ids[0]);
        assert_eq!(unnamable.named_so_far(&ids[0]), Some(None));
        let Some(Err(fault)) = unnamable.entries(&ids[0]) else {
            panic!("{:?}", unnamable.entries(&ids[0]))
        };
        assert_eq!(fault.code(), ErrorCode::Internal);
        assert_eq!(fault.message(), "b0000000's elements couldn't be listed");
        assert_eq!(
            fault.cause(),
            Some("its solid built, but its elements couldn't be named")
        );
        assert_eq!(
            unnamable.entries(&ids[1]).unwrap().unwrap(),
            model.entries(&ids[1]).unwrap().unwrap()
        );
        // The model's own are as they were.
        assert!(!model.entries(&ids[0]).unwrap().unwrap().is_empty());
    }

    #[test]
    fn a_fresh_recompute_makes_its_profiles_and_names_anew_and_they_are_the_engines_after() {
        // `start_fresh` reads nothing kept: not the engine's profiles (made again from the
        // sketch solved again), nor the maps it has named (named again from the histories
        // it built again); once published, its own are the engine's, so the next recompute
        // takes them.
        let document =
            Arc::new(Checked::new(crate::document::read(PADDED.as_bytes()).unwrap()).unwrap());
        let engine = Recompute::new(crate::fake::FakeKernel::new(2).unwrap())
            .with_sketches(crate::fake::FakeSketches::new());
        let pad = FeatureId::new("p0000001").unwrap();
        let block = FeatureId::new("k7f2qx3m").unwrap();
        let profiles = |engine: &Recompute<crate::fake::FakeKernel>| {
            let state = lock(&engine.engine.state);
            let profiles: Vec<Arc<Profile>> = state
                .profiles
                .values()
                .map(|profile| Arc::clone(profile.as_ref().unwrap()))
                .collect();
            profiles
        };
        let first = published(engine.start(Arc::clone(&document)));
        let (pad_map, block_map) = (
            first.element_map(&pad).unwrap() as *const ElementMap,
            first.element_map(&block).unwrap() as *const ElementMap,
        );
        let made = profiles(&engine);
        assert_eq!(made.len(), 1);
        // Read again: the same profile, the same maps.
        let again = published(engine.start(Arc::clone(&document)));
        assert!(Arc::ptr_eq(&again.known, &first.known));
        assert!(std::ptr::eq(again.element_map(&pad).unwrap(), pad_map));
        assert!(Arc::ptr_eq(&profiles(&engine)[0], &made[0]));
        // Fresh: another profile, other maps, the same names.
        let fresh = published(engine.start_fresh(Arc::clone(&document)));
        assert!(!Arc::ptr_eq(&fresh.known, &first.known));
        let fresh_profiles = profiles(&engine);
        assert_eq!(fresh_profiles.len(), 1);
        assert!(!Arc::ptr_eq(&fresh_profiles[0], &made[0]));
        for (id, before) in [(&pad, pad_map), (&block, block_map)] {
            let named = fresh.element_map(id).unwrap();
            assert!(!std::ptr::eq(named, before), "{id}");
            assert_eq!(named, first.element_map(id).unwrap(), "{id}");
        }
        // The engine's from here: the next recompute names with them.
        assert!(Arc::ptr_eq(&lock(&engine.engine.state).known, &fresh.known));
        let next = published(engine.start(Arc::clone(&document)));
        assert!(Arc::ptr_eq(&next.known, &fresh.known));
        assert!(std::ptr::eq(
            next.element_map(&pad).unwrap(),
            fresh.element_map(&pad).unwrap()
        ));
    }

    #[test]
    fn a_fresh_recompute_of_another_document_leaves_the_profiles_kept_for_the_one_before() {
        // Reading nothing kept isn't clearing it: the padded document's profile, made by a
        // recompute that reads what's kept, is the engine's still after a fresh recompute of
        // a box (the two published models' plans are kept), and the next recompute of the
        // padded document takes it, the same profile, not one made again.
        let padded =
            Arc::new(Checked::new(crate::document::read(PADDED.as_bytes()).unwrap()).unwrap());
        let block = Arc::new(
            Checked::new(
                crate::document::read(
                    br#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 5, "features": [{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10}]}"#,
                )
                .unwrap(),
            )
            .unwrap(),
        );
        let engine = Recompute::new(crate::fake::FakeKernel::new(2).unwrap())
            .with_sketches(crate::fake::FakeSketches::new());
        let profile = |engine: &Recompute<crate::fake::FakeKernel>| {
            let state = lock(&engine.engine.state);
            let profiles: Vec<Arc<Profile>> = state
                .profiles
                .values()
                .map(|profile| Arc::clone(profile.as_ref().unwrap()))
                .collect();
            assert_eq!(profiles.len(), 1);
            Arc::clone(&profiles[0])
        };
        published(engine.start(Arc::clone(&padded)));
        let made = profile(&engine);
        published(engine.start_fresh(Arc::clone(&block)));
        assert!(Arc::ptr_eq(&profile(&engine), &made));
        published(engine.start(Arc::clone(&padded)));
        assert!(Arc::ptr_eq(&profile(&engine), &made));
    }

    #[test]
    fn a_superseded_solve_is_left_only_what_remains_of_its_grace() {
        // Started 1 ms ago, superseded now: it may run on for at most the 9 ms left of
        // SKETCH_STOP_AFTER's 10, not stopped yet. (Had this thread stalled past the
        // grace, it's stopped now instead.)
        let engine = Recompute::new(crate::fake::FakeKernel::new(1).unwrap());
        let stopped = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut state = crate::worker::lock(&engine.engine.state);
        state.solving = Some(Solving {
            generation: Generation(1),
            number: 7,
            started: std::time::Instant::now()
                .checked_sub(Duration::from_millis(1))
                .unwrap(),
            stopper: SolveStopper::new({
                let stopped = Arc::clone(&stopped);
                move || stopped.store(true, std::sync::atomic::Ordering::SeqCst)
            }),
        });
        match state.stop_older_solve(Generation(2)) {
            Some((left, number)) => {
                assert_eq!(number, 7);
                assert!(left <= Duration::from_millis(9), "{left:?} left");
                assert!(!stopped.load(std::sync::atomic::Ordering::SeqCst));
            }
            None => {
                assert!(stopped.load(std::sync::atomic::Ordering::SeqCst));
                assert!(state.solving.is_none());
            }
        }
    }

    /// A solver that reads, during each solve, the number the engine gave it.
    struct Numbered {
        engine: Arc<std::sync::OnceLock<std::sync::Weak<Engine<crate::fake::FakeKernel>>>>,
        seen: Arc<Mutex<Vec<Option<u64>>>>,
    }

    impl SketchSolver for Numbered {
        fn solve(
            &mut self,
            system: silico_protocol::SketchSystem,
        ) -> Result<silico_protocol::Solved, Error> {
            let engine = self.engine.get().and_then(std::sync::Weak::upgrade);
            let number = engine.and_then(|e| lock(&e.state).solving.as_ref().map(|s| s.number));
            lock(&self.seen).push(number);
            Ok(crate::fake::FakeSketches::as_sent(&system))
        }

        fn stopper(&mut self) -> Result<Option<SolveStopper>, Error> {
            Ok(Some(SolveStopper::new(|| {})))
        }
    }

    #[test]
    fn each_solve_is_numbered_after_the_last() {
        // A late stop finds its solve by number (`stop_later`), so no two solves may share
        // one: the first solve is 1, the next 2 (M3's milestone mutants: `solves *= 1`
        // numbered every solve 0, which stored_coordinates.rs's late-stop race caught only
        // when the newer solve began within the older's grace).
        let seen = Arc::new(Mutex::new(Vec::new()));
        let handle = Arc::new(std::sync::OnceLock::new());
        let engine =
            Recompute::new(crate::fake::FakeKernel::new(1).unwrap()).with_sketches(Numbered {
                engine: Arc::clone(&handle),
                seen: Arc::clone(&seen),
            });
        assert!(handle.set(Arc::downgrade(&engine.engine)).is_ok());
        for x in ["10", "11"] {
            let text = format!(
                r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "features": [{{"id": "k7f2qx3m", "type": "sketch", "v": 1, "name": "S", "plane": "xy", "points": [{{"id": "pa000000", "x": 0, "y": 0, "construction": false}}, {{"id": "pb000000", "x": {x}, "y": 0, "construction": false}}], "lines": [{{"id": "na000000", "from": "pa000000", "to": "pb000000", "construction": false}}], "circles": [], "arcs": [], "constraints": [{{"id": "k0000001", "type": "horizontal", "line": "na000000"}}]}}]}}"#
            );
            let document = crate::document::read(text.as_bytes()).unwrap();
            let run = engine.start(crate::document::Checked::new(document).unwrap());
            assert!(matches!(
                run.wait_timeout(Duration::from_secs(20)),
                Ok(Ok(RunOutcome::Published(_)))
            ));
        }
        assert_eq!(*lock(&seen), [Some(1), Some(2)]);
    }

    #[test]
    fn a_naming_key_debugs_as_its_hex() {
        let key = NamingKey(core::array::from_fn(|i| i as u8));
        assert_eq!(
            format!("{key:?}"),
            "NamingKey(000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f)"
        );
    }

    #[test]
    fn a_result_kept_is_replaced_only_by_one_that_knows_as_much_of_its_measure() {
        use crate::kernel::Blob;
        // Found by review: a superseded recompute finishing last put back an unmeasured copy
        // over a newer run's measure, or its session refusal over a newer run's summary.
        let shape = || ShapeData::checked(Blob::inline(b"a shape".to_vec()), true);
        let summary = ShapeSummary {
            volume: 1.0,
            area: 6.0,
            center: [0.5; 3],
            faces: 6,
            edges: 12,
            vertices: 8,
            bounds: Some([[0.0; 3], [1.0; 3]]),
            valid: true,
        };
        let refusal = Error::new(ErrorCode::KernelFailed, "Summarize failed");
        let measured: StepResult = Ok(Arc::new(Built::new(shape(), None, Some(summary.clone()))));
        let refused: StepResult = Ok(Arc::new(Built::refused_measure(shape(), None, refusal)));
        let unmeasured: StepResult = Ok(Arc::new(Built::new(shape(), None, None)));
        let failed = |code| -> StepResult { Err(Error::new(code, "the step failed")) };
        // And with what became of its description: a summarized result that knows its
        // description, or why it was refused, knows more than one whose describe failed or
        // wasn't asked, which knows as much as a summary alone.
        {
            let summarized = Built::new(shape(), None, Some(summary.clone()));
            let description = Description {
                faces: Vec::new(),
                edges: Vec::new(),
                vertices: Vec::new(),
            };
            let whole: StepResult = Ok(Arc::new(
                summarized.with_described(Described::Whole(description)),
            ));
            let kept: StepResult = Ok(Arc::new(summarized.with_described(Described::Refused(
                Error::new(ErrorCode::InvalidResult, "Describe failed"),
            ))));
            let lost: StepResult = Ok(Arc::new(summarized.with_described(Described::Failed(
                Error::new(ErrorCode::WorkerCrashed, "the kernel worker crashed"),
            ))));
            let hung: StepResult = Ok(Arc::new(summarized.with_described(Described::Refused(
                Error::new(ErrorCode::WorkerTimeout, "the kernel worker took too long"),
            ))));
            // By hand: what each knows, most first; a refusal or a hang kept never replaces
            // a description had (a superseded recompute's whole one, say).
            let ranked = [
                (&whole, 4),
                (&kept, 3),
                (&hung, 3),
                (&lost, 2),
                (&measured, 2),
                (&refused, 1),
                (&unmeasured, 0),
            ];
            for (old, knows) in ranked {
                for (new, coming) in ranked {
                    assert_eq!(
                        replaces(Some(old), new),
                        coming >= knows,
                        "{old:?} by {new:?}"
                    );
                }
            }
        }
        // [kept now][coming], as measured, refused, unmeasured: a result replaces one that
        // knows as much or less.
        let results = [&measured, &refused, &unmeasured];
        let replaced = [
            [true, false, false],
            [true, true, false],
            [true, true, true],
        ];
        for (old, row) in results.iter().zip(replaced) {
            for (new, expected) in results.iter().zip(row) {
                assert_eq!(replaces(Some(old), new), expected, "{old:?} by {new:?}");
            }
        }
        // Nothing kept: any result is.
        for new in results {
            assert!(replaces(None, new));
        }
        // A failure is kept if it follows from the step's values, and only in place of
        // nothing, or of a failure: never of a result, which shows the failure passed.
        let kept_failure = failed(ErrorCode::KernelFailed);
        for old in [None, Some(&kept_failure)] {
            assert!(replaces(old, &failed(ErrorCode::InvalidInput)));
            assert!(!replaces(old, &failed(ErrorCode::WorkerCrashed)));
        }
        for old in results {
            assert!(
                !replaces(Some(old), &failed(ErrorCode::KernelFailed)),
                "{old:?}"
            );
        }
        // And a result replaces a kept failure.
        for new in results {
            assert!(replaces(Some(&kept_failure), new), "{new:?}");
        }
    }

    /// A naming key holds the naming scheme, so a change to how elements are named makes a
    /// fillet's step another step: pinned, computed by hand with Python's hashlib from the
    /// scheme's line (`silico naming 11`, the sweep's), the step's key, the ID, how it names (0 a
    /// primitive, 1 + the op code: a shell's, 13, so 14), and the inputs' naming keys.
    #[test]
    fn naming_keys_are_the_sha256_of_the_scheme_the_step_the_id_and_the_inputs() {
        let made = Step::Make(Primitive::Box {
            dx: 10.0,
            dy: 20.0,
            dz: 30.0,
        })
        .key();
        let id = |text: &str| FeatureId::new(text).unwrap();
        let block = naming_key(
            made,
            &id("aaaaaaaa"),
            &Naming::Primitive(Primitive::Box {
                dx: 10.0,
                dy: 20.0,
                dz: 30.0,
            }),
            &[],
        );
        assert_eq!(
            crate::hex(&block.0),
            "236906ba85bc07fc26b5c8cce4d51509c1a49bbf736d23c05fb0d576d09ec9da"
        );
        let cut = naming_key(
            made,
            &id("bbbbbbbb"),
            &Naming::Operation(OpCode::Cut),
            &[block],
        );
        assert_eq!(
            crate::hex(&cut.0),
            "6aba0d285abcd065fae8f54c4a3d37ff41e5bf94220480ea608e3199273893fd"
        );
        let shell = naming_key(
            made,
            &id("hhhhhhhh"),
            &Naming::Operation(OpCode::Shell),
            &[block],
        );
        assert_eq!(
            crate::hex(&shell.0),
            "b5a4aa6894f4a0937e67b275fd85b0d595296616596e14b0bf72f52fd5693f47"
        );
    }

    /// A shell's step key (docs/ports/shell.md, §7), pinned, computed by hand with Python's
    /// hashlib from the line its doc describes: `shell`, its base's key, the digest of its
    /// names, its signed thickness's bits, and its join's word. So the side and the join
    /// each make another step.
    #[test]
    fn a_shells_step_key_holds_its_base_its_names_its_signed_thickness_and_its_join() {
        let shell = |thickness: f64, join: ShellJoin| {
            Step::Shell {
                base: Key([1; 32]),
                names: [2; 32],
                thickness,
                join,
            }
            .key()
        };
        assert_eq!(
            shell(-2.0, ShellJoin::Arc).to_string(),
            "4a42ea6fe65821e433ab0e4aac56f5998186000cd6a9f776bbec99dea00a24fd"
        );
        assert_eq!(
            shell(2.0, ShellJoin::Intersection).to_string(),
            "80be9f33bb545349dc532ab6d84cef2be7914e05c076b1a4a5eb3ad3af824a10"
        );
        assert_ne!(shell(2.0, ShellJoin::Arc), shell(-2.0, ShellJoin::Arc));
        assert_ne!(
            shell(2.0, ShellJoin::Arc),
            shell(2.0, ShellJoin::Intersection)
        );
    }

    /// A dress-up's digest of what it names, pinned (D7): its base's naming key, then each
    /// name, its length first; a draft's neutral plane after 0xff, its length first; and a
    /// plane feature's n and d as placed, by their bits. A fillet's (no neutral), an origin
    /// plane's draft, and a face's are the digests they were before a plane could be
    /// neutral. Computed by hand with Python's hashlib from bytes chosen here, not from any
    /// digest the code makes.
    #[test]
    fn a_dress_ups_digest_holds_its_names_its_neutral_and_a_planes_place_by_its_bits() {
        let name = |text: &str| ElementName::new(text).unwrap();
        let names = [name("00000000.box.Face1")];
        let digest = |neutral: Option<&PlannedNeutral>| {
            crate::hex(&dress_digest(NamingKey([1; 32]), &names, neutral))
        };
        assert_eq!(
            digest(None),
            "07f55c83d6b2c2ef8e8b295970353d15184f16f8f1e5cad1cc1a9ae7f5d2eb90"
        );
        let xy = PlannedNeutral::Origin(crate::document::OriginPlane::Xy);
        assert_eq!(
            digest(Some(&xy)),
            "efdcd815dc115cc4a64769c684a32525e87f4db717a0bc5a12abf34086bd843c"
        );
        let face = PlannedNeutral::Face(name("00000000.box.Face5"));
        assert_eq!(
            digest(Some(&face)),
            "8f7413c5b5d9bb23911404e1f0919f98e9375e213caf51e0d5a5daa6323c011d"
        );
        let plane = FeatureId::new("w0000001").unwrap();
        let down = crate::plane::PlaneAt {
            normal: [0.0, 0.0, -1.0],
            offset: -5.0,
        };
        let up = crate::plane::PlaneAt {
            normal: [0.0, 0.0, 1.0],
            offset: 5.0,
        };
        assert_eq!(
            digest(Some(&PlannedNeutral::Plane(plane.clone(), down))),
            "94f7512cd1d4938b2906ad7899e9a15866310fcccfc9dd77bafdf5b3736e776b"
        );
        assert_eq!(
            digest(Some(&PlannedNeutral::Plane(plane, up))),
            "267aeac434c3417b952bb9427b38c9a85d5e658623e330eb0b4bd13a1ad07743"
        );
    }

    /// A sketch feature's naming key, pinned as the others are (the milestone's mutants:
    /// no test held its arm, so its op code's byte could be anything): the scheme's line,
    /// the step's key, the ID, 1 + the sweep's op code (a pad's, 5, so 6), its faces' naming
    /// key, then the inputs'. Computed by hand with Python's hashlib from bytes chosen here
    /// (each key a byte repeated), not from any key the code makes.
    #[test]
    fn a_sweeps_naming_key_holds_its_op_code_and_its_faces_key() {
        let id = |text: &str| FeatureId::new(text).unwrap();
        let pad = Naming::SketchFeature(Arc::new(SketchFeatureNaming {
            operation: OpCode::Pad,
            sketch: id("ssssssss"),
            curves: Vec::new(),
            points: Vec::new(),
            regions: Vec::new(),
            faces: NamingKey([2; 32]),
            path: None,
        }));
        let key = naming_key(Key([1; 32]), &id("cccccccc"), &pad, &[NamingKey([3; 32])]);
        assert_eq!(
            crate::hex(&key.0),
            "a76bd08389bf0ad5782f90974d7547c9ce01b730d2478eb33e3bec374154b523"
        );
        // A helix's and a helix cut's, 15 and 16, so 16 and 17 (docs/ports/helix.md, 7.5).
        for (operation, want) in [
            (
                OpCode::Helix,
                "591c99d8457a29803b6ba95b7239ab1c1f56529342204c7db6d13b8665139b85",
            ),
            (
                OpCode::HelixCut,
                "ad50c106fe09768f379752448591be2b19b5aee63af2274fad6ea50d9473b286",
            ),
        ] {
            let helix = Naming::SketchFeature(Arc::new(SketchFeatureNaming {
                operation,
                sketch: id("ssssssss"),
                curves: Vec::new(),
                points: Vec::new(),
                regions: Vec::new(),
                faces: NamingKey([2; 32]),
                path: None,
            }));
            let key = naming_key(Key([1; 32]), &id("cccccccc"), &helix, &[NamingKey([3; 32])]);
            assert_eq!(crate::hex(&key.0), want, "{operation:?}");
        }
        // A loft's and a loft cut's, 18 and 19 (after the draft's 17), so 19 and 20, then the
        // digest of its names (docs/ports/loft.md, section 3): the scheme's line, `loft` and a
        // newline, ruled and closed as bytes (1, 0), and its sections' count, 0 here, a u64
        // big-endian.
        for (operation, want) in [
            (
                OpCode::Loft,
                "fe1279ca3c848bf7806ebf9687ce7c5caff17ad27fa9eddbf333097cde284faf",
            ),
            (
                OpCode::LoftCut,
                "5d7414acb5e2db4c130a02ece9afec57a721612ab1fa4dd4c2a4a8d31fce6516",
            ),
        ] {
            let loft = Naming::Loft(Arc::new(LoftNaming::of(operation, Vec::new(), true, false)));
            let key = naming_key(Key([1; 32]), &id("cccccccc"), &loft, &[NamingKey([3; 32])]);
            assert_eq!(crate::hex(&key.0), want, "{operation:?}");
        }
        // A path sweep's and a path sweep cut's, 20 and 21 (after the loft cut's 19), so 21
        // and 22, its faces' key, then its path (docs/ports/sweep.md, section 3): `path` and
        // a newline, its sketch's ID (its length first), its curves' and its points' IDs
        // (each list's count first), and whether it's closed, a byte.
        let element = |text: &str| ElementId::new(text).unwrap();
        for (operation, want) in [
            (
                OpCode::Sweep,
                "f8b078d850ce45602e1766e468f141b60234cb26e2d485aea6ddd2a7f33d1bc7",
            ),
            (
                OpCode::SweepCut,
                "8203bd2b20290018a71871aa4e70633b503bbe97630a020414d5d9603a5b2ddc",
            ),
        ] {
            let sweep = Naming::SketchFeature(Arc::new(SketchFeatureNaming {
                operation,
                sketch: id("ssssssss"),
                curves: Vec::new(),
                points: Vec::new(),
                regions: Vec::new(),
                faces: NamingKey([2; 32]),
                path: Some(PathNaming {
                    sketch: id("pppppppp"),
                    curves: vec![element("na000001"), element("aa000001")],
                    points: vec![
                        element("pa000001"),
                        element("pa000002"),
                        element("pa000003"),
                    ],
                    closed: false,
                }),
            }));
            let key = naming_key(Key([1; 32]), &id("cccccccc"), &sweep, &[NamingKey([3; 32])]);
            assert_eq!(crate::hex(&key.0), want, "{operation:?}");
        }
    }

    /// A path's points for its names, as the kernel's history numbers them, the protocol's
    /// own rule (`SweepPath::points`): each curve's start, and an open path's last end, but
    /// not a closed path's, which is its first start again (M6.S4's mutants: no test held
    /// the open path's end, which names nothing but its naming key).
    #[test]
    fn a_paths_naming_points_are_each_curves_start_and_an_open_paths_last_end() {
        use crate::profile::{CurveKind, Edge};
        use silico_protocol::{Curve, SketchPlane, SweepPath};
        let element = |text: &str| ElementId::new(text).unwrap();
        let line = |curve: &str, from: &str, to: &str, start: [f64; 2], end: [f64; 2]| Edge {
            curve: element(curve),
            kind: CurveKind::Line,
            center: None,
            ends: Some([element(from), element(to)]),
            reversed: false,
            sent: Curve::Line { start, end },
        };
        let placed = |edges: Vec<Edge>| crate::path::Placed {
            path: SweepPath {
                plane: SketchPlane::Xz,
                curves: edges.iter().map(|e| e.sent).collect(),
            },
            placement: 0.0,
            edges,
        };
        let sketch = FeatureId::new("pppppppp").unwrap();
        // Open: (0, 0) to (0, 10) to (10, 10), three points, the last its end.
        let open = placed(vec![
            line("na000001", "pa000001", "pa000002", [0.0, 0.0], [0.0, 10.0]),
            line(
                "na000002",
                "pa000002",
                "pa000003",
                [0.0, 10.0],
                [10.0, 10.0],
            ),
        ]);
        // Closed: the triangle (0, 0), (10, 0), (0, 10), three points, none twice.
        let closed = placed(vec![
            line("na000001", "pa000001", "pa000002", [0.0, 0.0], [10.0, 0.0]),
            line("na000002", "pa000002", "pa000003", [10.0, 0.0], [0.0, 10.0]),
            line("na000003", "pa000003", "pa000001", [0.0, 10.0], [0.0, 0.0]),
        ]);
        for (placed, is_closed) in [(open, false), (closed, true)] {
            let naming = PathNaming::of(&sketch, &placed);
            assert_eq!(naming.sketch, sketch);
            assert_eq!(naming.closed, is_closed);
            let want: Vec<ElementId> = ["pa000001", "pa000002", "pa000003"]
                .into_iter()
                .map(element)
                .collect();
            assert_eq!(naming.points, want, "closed {is_closed}");
            assert_eq!(naming.points.len(), placed.path.points().len());
            let curves: Vec<ElementId> = placed.edges.iter().map(|e| e.curve.clone()).collect();
            assert_eq!(naming.curves, curves);
        }
    }

    /// A pattern's naming key, pinned as a sweep's is (M6.3's mutants: no test held its
    /// arm's op code byte): the scheme's line, the step's key, the ID, 1 + its op code (a
    /// linear pattern's, 10, so 11; a mirror's, 12, so 13), its steps' count, and each step's
    /// letter, its original's ID (its length first) and faces' naming key if a tool's, and
    /// its instances (their count, then each one's offsets, their count first), then the
    /// inputs'. Computed by hand with Python's hashlib from bytes chosen here.
    #[test]
    fn a_patterns_naming_key_holds_its_op_code_its_originals_and_its_instances() {
        let id = |text: &str| FeatureId::new(text).unwrap();
        let instance = |offsets: &[u32]| Instance::new(offsets).unwrap();
        let mirror = Naming::Pattern(Arc::new(PatternNaming {
            operation: OpCode::Mirror,
            steps: vec![CopyNaming {
                copied: Copied::Solid,
                original: None,
                instances: vec![instance(&[1])].into(),
            }],
        }));
        let key = naming_key(
            Key([1; 32]),
            &id("mmmmmmmm"),
            &mirror,
            &[NamingKey([3; 32])],
        );
        assert_eq!(
            crate::hex(&key.0),
            "c3c22357ebc7b2ba223af7fc1e58573b7edb1a1160c34c1b2a14fe5f70f60213"
        );
        let linear = Naming::Pattern(Arc::new(PatternNaming {
            operation: OpCode::LinearPattern,
            steps: vec![CopyNaming {
                copied: Copied::Tool,
                original: Some((
                    id("p0000002"),
                    OriginalNaming::SketchFeature(Arc::new(SketchFeatureNaming {
                        operation: OpCode::Pad,
                        sketch: id("ssssssss"),
                        curves: Vec::new(),
                        points: Vec::new(),
                        regions: Vec::new(),
                        faces: NamingKey([2; 32]),
                        path: None,
                    })),
                )),
                instances: vec![instance(&[1]), instance(&[0, 1])].into(),
            }],
        }));
        let key = naming_key(
            Key([1; 32]),
            &id("tttttttt"),
            &linear,
            &[NamingKey([3; 32])],
        );
        assert_eq!(
            crate::hex(&key.0),
            "15ec2183329a816b3efa3a8d37d4e19e028a9d487ab199adf7528f22a6e68811"
        );
    }

    /// A hole's naming key, pinned as a sweep's is: the scheme's line, the step's key, the
    /// ID, 1 + its op code (a hole's, 14, so 15), its sketch's ID (its length first), its
    /// curves' and its points' roles (each list's count, then each word, its length first),
    /// its points' IDs (their count first), then the inputs'. Computed by hand with Python's
    /// hashlib from bytes chosen here (docs/ports/hole.md, 7.4).
    #[test]
    fn a_holes_naming_key_holds_its_sketch_its_roles_and_its_points() {
        let id = |text: &str| FeatureId::new(text).unwrap();
        let point = |text: &str| ElementId::new(text).unwrap();
        let hole = |points: Vec<ElementId>| {
            Naming::Hole(Arc::new(HoleNaming {
                sketch: id("ssssssss"),
                points,
                curves: vec![Role::Top, Role::Wall, Role::Floor],
                vertices: vec![Role::Rim, Role::Shoulder],
            }))
        };
        let key = |naming: &Naming| {
            naming_key(Key([1; 32]), &id("hhhhhhhh"), naming, &[NamingKey([3; 32])])
        };
        let two = hole(vec![point("pa000001"), point("pa000002")]);
        assert_eq!(
            crate::hex(&key(&two).0),
            "76885a138892a45f3590361b00652ec799452d46fb4b6502fe90b840989f822f"
        );
        // Another point's ID is another key: its names say its points.
        let other = hole(vec![point("pa000001"), point("pa000003")]);
        assert_ne!(crate::hex(&key(&two).0), crate::hex(&key(&other).0));
    }

    /// M3.6's step kinds' keys (design S3), pinned, computed by hand with Python's hashlib
    /// from the lines their doc describes: a faces step's plane, its regions and loops
    /// marked, each curve by its kind and its values' bits; a prism's faces key, start, and
    /// vector; a through-all prism's faces and base keys and direction; a revolution's faces
    /// key, axis, start, and angle.
    #[test]
    fn a_sweeps_keys_are_the_sha256_of_the_lines_their_doc_describes() {
        use silico_protocol::{Curve, Region, SketchPlane};
        let regions = FaceRegions {
            plane: SketchPlane::Xz,
            regions: vec![Region {
                outer: vec![
                    Curve::Line {
                        start: [0.0, 0.0],
                        end: [2.0, 0.0],
                    },
                    Curve::Arc {
                        center: [1.0, 0.0],
                        start: [2.0, 0.0],
                        end: [0.0, 0.0],
                        radius: 1.0,
                        start_angle: 0.0,
                        end_angle: std::f64::consts::PI,
                    },
                ],
                holes: vec![vec![Curve::Circle {
                    center: [1.0, 0.5],
                    radius: 0.25,
                }]],
            }],
        };
        let faces = Step::Faces(Arc::new(regions.clone())).key();
        assert_eq!(
            faces.to_string(),
            "30cb738ebdb757b3da923e9d2070c3994472dacd4310635157a6eb5f3fce59e1"
        );
        let prism = Step::Prism {
            faces,
            start: [0.0, 0.0, -1.5],
            vector: [0.0, 0.0, 3.0],
        };
        assert_eq!(
            prism.key().to_string(),
            "c0951601a3fb50cd77220b21c7d3861e869aa6431eec4afa38d232c0c8bb6875"
        );
        let made = Step::Make(Primitive::Box {
            dx: 10.0,
            dy: 20.0,
            dz: 30.0,
        })
        .key();
        let through = Step::PrismThroughAll {
            faces,
            base: made,
            direction: [0.0, 0.0, -1.0],
        };
        assert_eq!(
            through.key().to_string(),
            "12c919661abe58ba096937fc445b89fe7b6749843be15897d478b8bff743f41c"
        );
        let revolution = Step::Revolution {
            faces,
            origin: [1.0, 0.0, 0.0],
            direction: [0.0, 0.0, 1.0],
            start: -std::f64::consts::FRAC_PI_4,
            angle: std::f64::consts::FRAC_PI_2,
        };
        assert_eq!(
            revolution.key().to_string(),
            "4194e7ed4f32a2955a5b4314e5c4c5dd36fc2410941529b21a91e5b06775e751"
        );
        // Their inputs, and the histories they make.
        assert_eq!(Step::Faces(Arc::new(regions)).inputs(), []);
        assert_eq!(through.inputs(), [faces, made]);
        assert_eq!(through.history_inputs(), 1);
        assert_eq!(prism.history_inputs(), 1);
    }

    /// A path sweep's key holds its path's plane (a face frame's nine numbers, each zero as
    /// +0), its orientation, its placement, and every curve, each by its bits: the digests
    /// worked independently (SHA-256 of the domain line and the line, written out by hand),
    /// so the same curves on another plane, or swept the other way, are another step.
    #[test]
    fn a_path_sweeps_key_is_the_sha256_of_its_plane_orientation_placement_and_curves() {
        use silico_protocol::{Curve, FaceFrame, SketchPlane, SweepOrientation, SweepPath};
        let key = |plane: SketchPlane, orientation: SweepOrientation| {
            Step::Sweep {
                faces: Key([7; 32]),
                path: Arc::new(SweepPath {
                    plane,
                    curves: vec![
                        Curve::Line {
                            start: [0.0, 0.0],
                            end: [0.0, 20.0],
                        },
                        Curve::Arc {
                            center: [-10.0, 20.0],
                            start: [0.0, 20.0],
                            end: [-10.0, 30.0],
                            radius: 10.0,
                            start_angle: 0.0,
                            end_angle: std::f64::consts::FRAC_PI_2,
                        },
                        Curve::Line {
                            start: [-10.0, 30.0],
                            end: [-40.0, 30.0],
                        },
                    ],
                }),
                orientation,
                placement: 2.5,
            }
            .key()
            .to_string()
        };
        // "path-sweep 0707…07 follow 4004000000000000 path xz line 0…0 0…0 0…0
        // 4034000000000000 arc c024000000000000 … line …".
        assert_eq!(
            key(SketchPlane::Xz, SweepOrientation::Follow),
            "913ba54601ed0ada9ec3379a3e8285a6d51e4ce9a3016b4f99bc9b537a9c0273"
        );
        assert_eq!(
            key(SketchPlane::Yz, SweepOrientation::Follow),
            "1ccdf464fcd600da75653e39f432fcbb17e749638d3f34dcc32e9aff8ec13f32"
        );
        assert_eq!(
            key(SketchPlane::Xz, SweepOrientation::Fixed),
            "863aa5386759b28eaa91f935aa9f4466b1759ed6c098aa79bd13bcd1cf7a9bf1"
        );
        // "… path frame 0000000000000000 0000000000000000 4014000000000000 3ff0… …": the
        // frame at (0, 0, 5), its x along +x and y along +z, its −0s written as +0.
        for zero in [0.0, -0.0] {
            let frame = FaceFrame {
                origin: [zero, zero, 5.0],
                x: [1.0, zero, zero],
                y: [zero, zero, 1.0],
            };
            assert_eq!(
                key(SketchPlane::Face(frame), SweepOrientation::Follow),
                "3c32dd0b31d2939473652bab94d9253d47be71aa7148720d49c520cd55a37f0c"
            );
        }
    }

    /// A −0 in a faces step is another request than +0 (an arc's angle from atan2(±0, −1)
    /// is ±π), so another key (design S3): nothing is normalized. And a region with a hole
    /// is another line than two regions of the same curves.
    #[test]
    fn a_faces_key_tells_minus_zero_and_regions_apart() {
        use silico_protocol::{Curve, Region, SketchPlane};
        let square = |x0: f64| {
            vec![
                Curve::Line {
                    start: [x0, 0.0],
                    end: [1.0, 0.0],
                },
                Curve::Line {
                    start: [1.0, 0.0],
                    end: [1.0, 1.0],
                },
                Curve::Line {
                    start: [1.0, 1.0],
                    end: [x0, 1.0],
                },
                Curve::Line {
                    start: [x0, 1.0],
                    end: [x0, 0.0],
                },
            ]
        };
        let key = |regions: Vec<Region>| {
            Step::Faces(Arc::new(FaceRegions {
                plane: SketchPlane::Xy,
                regions,
            }))
            .key()
        };
        let one = |outer| Region {
            outer,
            holes: Vec::new(),
        };
        assert_ne!(key(vec![one(square(0.0))]), key(vec![one(square(-0.0))]));
        let circle = vec![Curve::Circle {
            center: [0.5, 0.5],
            radius: 0.25,
        }];
        let holed = Region {
            outer: square(0.0),
            holes: vec![circle.clone()],
        };
        assert_ne!(key(vec![holed]), key(vec![one(square(0.0)), one(circle)]));
    }

    /// An origin plane's faces line is its word, as before face frames, so no step's key
    /// moves (the cache's format bump re-keys every cache entry once); a face frame's is
    /// `frame` and its nine numbers' bits, origin, x, y, so two frames a bit apart are two
    /// steps, and a frame's −0 is its +0. Spelled out by hand from the doc.
    #[test]
    fn a_revolves_axis_on_a_face_frame_square_only_to_its_check_is_made_a_unit() {
        // A frame whose x and y are 3e-15 from square (inside the check's 16ε, 3.6e-15): x =
        // +X, y = (3e-15, 1, 0) to rounding. A line at 45° in the sketch, (√½, √½): x·l₀ +
        // y·l₁ = (√½(1 + 3e-15), √½, 0), whose length is √(1 + 3e-15 + …) ≈ 1 + 1.5e-15,
        // past 4ε (8.9e-16) from a unit, which the revolution's check refuses. Normalized,
        // it's within it, and the request is made.
        let y = silico_protocol::vec3::normalize([3e-15, 1.0, 0.0]);
        let frame = silico_protocol::FaceFrame {
            origin: [0.0, 0.0, 10.0],
            x: [1.0, 0.0, 0.0],
            y,
        };
        frame.check().unwrap();
        let plane = silico_protocol::SketchPlane::Face(frame);
        let half = std::f64::consts::FRAC_1_SQRT_2;
        let raw = [0, 1, 2].map(|k| frame.x[k] * half + y[k] * half);
        let raw_length = silico_protocol::vec3::norm(raw);
        assert!(
            (raw_length - 1.0).abs() > 4.0 * f64::EPSILON,
            "{raw_length}"
        );
        let text = r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "features": [{"id": "s0000001", "type": "sketch", "v": 1, "name": "S", "plane": "xy", "points": [], "lines": [], "circles": [], "arcs": [], "constraints": []}, {"id": "r0000001", "type": "revolve", "v": 1, "name": "R", "sketch": "s0000001", "axis": "x_axis", "extent": {"type": "one_side", "angle": 90, "reversed": false}}]}"#;
        let document = crate::document::read(text.as_bytes()).unwrap();
        let step = prism_or_revolution_step(
            &document.features[1],
            plane,
            Some(([0.0, 0.0], [half, half])),
            Key([0; 32]),
            None,
        )
        .unwrap();
        let Step::Revolution {
            origin,
            direction,
            start,
            angle,
            ..
        } = step
        else {
            panic!("{step:?}");
        };
        let length = silico_protocol::vec3::norm(direction);
        assert!((length - 1.0).abs() <= 4.0 * f64::EPSILON, "{length}");
        silico_protocol::check_revolution(origin, direction, start, angle).unwrap();
        assert!(silico_protocol::check_revolution(origin, raw, start, angle).is_err());
        // On an origin plane, the direction is the line's own, exactly.
        let Step::Revolution { direction, .. } = prism_or_revolution_step(
            &document.features[1],
            silico_protocol::SketchPlane::Xy,
            Some(([0.0, 0.0], [half, half])),
            Key([0; 32]),
            None,
        )
        .unwrap() else {
            panic!();
        };
        assert_eq!(direction, [half, half, 0.0]);
    }

    #[test]
    fn a_faces_line_holds_its_plane_s_word_or_its_frame_s_bits() {
        use silico_protocol::{Curve, FaceFrame, Region, SketchPlane};
        let on = |plane| FaceRegions {
            plane,
            regions: vec![Region {
                outer: vec![Curve::Circle {
                    center: [0.0, -2.0],
                    radius: 1.0,
                }],
                holes: Vec::new(),
            }],
        };
        assert_eq!(
            faces_line(&on(SketchPlane::Xz)),
            "faces xz region loop circle 0000000000000000 c000000000000000 3ff0000000000000"
        );
        let top = FaceFrame {
            origin: [0.0, 0.0, 10.0],
            x: [1.0, 0.0, 0.0],
            y: [0.0, 1.0, 0.0],
        };
        let line = "faces frame \
             0000000000000000 0000000000000000 4024000000000000 \
             3ff0000000000000 0000000000000000 0000000000000000 \
             0000000000000000 3ff0000000000000 0000000000000000 \
             region loop circle 0000000000000000 c000000000000000 3ff0000000000000";
        assert_eq!(faces_line(&on(SketchPlane::Face(top))), line);
        // Each of the nine a bit off: another line, another key.
        let key = |frame| Step::Faces(Arc::new(on(SketchPlane::Face(frame)))).key();
        for k in 0..9 {
            let mut off = top;
            let v = match k / 3 {
                0 => &mut off.origin,
                1 => &mut off.x,
                _ => &mut off.y,
            };
            v[k % 3] = f64::from_bits(v[k % 3].to_bits() + 1);
            assert_ne!(faces_line(&on(SketchPlane::Face(off))), line, "{k}");
            assert_ne!(key(off), key(top), "{k}");
        }
        // Each zero of the frame written −0 (8000000000000000 as sent): the same line, the
        // same key.
        for k in 0..9 {
            let mut negative = top;
            let v = match k / 3 {
                0 => &mut negative.origin,
                1 => &mut negative.x,
                _ => &mut negative.y,
            };
            if v[k % 3] != 0.0 {
                continue;
            }
            v[k % 3] = -0.0;
            assert_eq!(faces_line(&on(SketchPlane::Face(negative))), line, "{k}");
            assert_eq!(key(negative), key(top), "{k}");
        }
        let all = FaceFrame {
            origin: [-0.0, -0.0, 10.0],
            x: [1.0, -0.0, -0.0],
            y: [-0.0, 1.0, -0.0],
        };
        assert_eq!(faces_line(&on(SketchPlane::Face(all))), line);
        // A reversed top's x, −X: its sign in the bits (bff0…), another key than +X's.
        let reversed = FaceFrame {
            x: [-1.0, 0.0, 0.0],
            ..top
        };
        assert_eq!(
            faces_line(&on(SketchPlane::Face(reversed))),
            "faces frame \
             0000000000000000 0000000000000000 4024000000000000 \
             bff0000000000000 0000000000000000 0000000000000000 \
             0000000000000000 3ff0000000000000 0000000000000000 \
             region loop circle 0000000000000000 c000000000000000 3ff0000000000000"
        );
        assert_ne!(key(reversed), key(top));
    }

    /// Keys outlive a run, so their spelling is pinned: computed by hand with Python's
    /// hashlib from the lines the key doc describes (`make box`, then each value's bits).
    #[test]
    fn keys_are_the_sha256_of_the_lines_their_doc_describes() {
        let made = Step::Make(Primitive::Box {
            dx: 10.0,
            dy: 20.0,
            dz: 30.0,
        })
        .key();
        assert_eq!(
            made.to_string(),
            "2edae721daaca5b7e817c5038272f1e7a5a452e44971016e6c8946955742ab50"
        );
        let moved = Step::Translate {
            input: made,
            offset: [1.0, 0.0, 0.0],
        }
        .key();
        assert_eq!(
            moved.to_string(),
            "c703a0763043020655e2a22aac0d718ef001700d1ffa6a95c99d755c5212ecfd"
        );
        let cut = Step::Boolean {
            op: BooleanOp::Cut,
            base: made,
            tool: moved,
        }
        .key();
        assert_eq!(
            cut.to_string(),
            "d863527bc7862614802a5ffd30e2e8823da09e1791712803fac2111dd8048fe8"
        );
        // Every other primitive's and boolean's spelling, and its values' order.
        let pinned = [
            (
                Step::Make(Primitive::Cylinder {
                    radius: 2.5,
                    height: 12.0,
                }),
                "f0450ad96cbae6a87593abd22d4c343eb1d47883872603dc74ffcd68988908e6",
            ),
            (
                Step::Make(Primitive::Sphere { radius: 4.0 }),
                "8b714bde158cd45fc304d69ae5d95bdb193d9fbb0d1e61285e3d927facee4c9f",
            ),
            (
                Step::Make(Primitive::Cone {
                    radius1: 3.0,
                    radius2: 1.0,
                    height: 5.0,
                }),
                "accae08c48878692d0b897ce82088d897b9cb5d14991512161887b084faf3a47",
            ),
            (
                Step::Make(Primitive::Torus {
                    major_radius: 10.0,
                    minor_radius: 2.0,
                }),
                "b86b95e8bc83a6aa81808375a9e4b38519ed5d40e1fba42225b0dfef34b77d86",
            ),
            (
                Step::Boolean {
                    op: BooleanOp::Fuse,
                    base: made,
                    tool: made,
                },
                "49ea5738883c5cf746ad01391d1d996f9bc6c8cf5c4ff74288c4e6b6a83d4e12",
            ),
            (
                Step::Boolean {
                    op: BooleanOp::Common,
                    base: made,
                    tool: made,
                },
                "647ea820758b11dd1e81e732956d1af7490ffdb8cff3fd96f554327488614069",
            ),
        ];
        for (step, key) in pinned {
            assert_eq!(step.key().to_string(), key, "{step:?}");
        }
    }

    #[test]
    fn a_broken_outcome_is_marked_in_the_timeline_as_the_check_counts_it() {
        // From #265's robustness review: an outcome's errors that are kernel faults (Silico's
        // own bug) are no problems of the document, as the check sets them aside; one that's
        // all faults is unknown.
        use crate::timeline::{Excepted, Health, timeline};
        let engine = Recompute::new(crate::fake::FakeKernel::new(2).unwrap());
        let model = published(engine.start(Arc::new(boxes(2, |_| false))));
        let first = FeatureId::new("b0000000").unwrap();
        let bug = || Error::new(ErrorCode::Internal, "a base's elements couldn't be named");
        let broken = || Error::new(ErrorCode::ReferenceBroken, "Edge90 isn't there");
        for (errors, total, want) in [
            (vec![bug()], 1, (Health::Unknown, 0)),
            // One fault, one listed of the document's, and one unlisted.
            (vec![bug(), broken()], 3, (Health::Error, 2)),
        ] {
            let marked = model.with_outcome(&first, FeatureOutcome::Broken { errors, total });
            let got = timeline(marked.document(), Some(&marked), &Excepted::default());
            let e = &got.features[0];
            assert_eq!((e.health, e.problems), want);
            assert_eq!(
                got.features.iter().map(|e| e.problems).sum::<u64>(),
                crate::command::check(&marked).total()
            );
        }
    }

    /// Solvers whose starts are counted, each run by `start` with its number from 0, and
    /// wait while `gate` is shut.
    fn counted_starts(
        start: impl Fn(usize) -> Result<Box<dyn SketchSolver>, Error> + Send + 'static,
    ) -> (
        SketchSolvers,
        Arc<std::sync::atomic::AtomicUsize>,
        Arc<Gate>,
    ) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let starts = Arc::new(AtomicUsize::new(0));
        let gate = Arc::new((Mutex::new(true), Condvar::new()));
        let (count, shut) = (Arc::clone(&starts), Arc::clone(&gate));
        let solvers = SketchSolvers::starting(move || {
            let n = count.fetch_add(1, Ordering::SeqCst);
            let mut closed = lock(&shut.0);
            while *closed {
                closed = shut.1.wait(closed).unwrap();
            }
            drop(closed);
            start(n)
        });
        (solvers, starts, gate)
    }

    /// Shut while its flag is set; opened once.
    type Gate = (Mutex<bool>, Condvar);

    fn open(gate: &Gate) {
        *lock(&gate.0) = false;
        gate.1.notify_all();
    }

    fn fake() -> Result<Box<dyn SketchSolver>, Error> {
        Ok(Box::new(crate::fake::FakeSketches::new()))
    }

    /// `solvers.take()` on a thread of its own, within ten seconds.
    fn taken(solvers: &SketchSolvers) -> Result<Box<dyn SketchSolver>, Error> {
        let solvers = solvers.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(solvers.take().map(|_| ()));
        });
        rx.recv_timeout(Duration::from_secs(10))
            .expect("a take waited past ten seconds")
            .map(|()| -> Box<dyn SketchSolver> { Box::new(crate::fake::FakeSketches::new()) })
    }

    #[test]
    fn a_solve_while_a_warm_start_runs_takes_the_warmed_solver_and_starts_no_other() {
        use std::sync::atomic::Ordering;
        let (solvers, starts, gate) = counted_starts(|_| fake());
        // The warm start, on a thread of its own as an app runs it, held mid-start; a take
        // now waits for it, rather than starting its own (which the shut gate would hold
        // too, and count).
        let warmed = {
            let solvers = solvers.clone();
            std::thread::spawn(move || solvers.warm(1))
        };
        while starts.load(Ordering::SeqCst) == 0 {
            std::thread::sleep(Duration::from_millis(2));
        }
        let waiting = {
            let solvers = solvers.clone();
            std::thread::spawn(move || solvers.take().is_ok())
        };
        std::thread::sleep(Duration::from_millis(50));
        open(&gate);
        assert_eq!(warmed.join().unwrap(), 1);
        assert!(waiting.join().unwrap());
        assert_eq!(starts.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_warm_start_counts_the_solvers_idle_and_starting() {
        use std::sync::atomic::Ordering;
        let (solvers, starts, gate) = counted_starts(|_| fake());
        open(&gate);
        solvers.give_back(fake().unwrap());
        // One idle: one more makes two (on a machine of two cores or more).
        assert_eq!(solvers.warm(2), 1);
        // Two idle or starting: none more for two, nor for one.
        assert_eq!(solvers.warm(2), 0);
        assert_eq!(solvers.warm(1), 0);
        assert_eq!(solvers.warm(0), 0);
        // Both taken without a start of their own.
        taken(&solvers).unwrap();
        taken(&solvers).unwrap();
        assert_eq!(starts.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_warm_start_starts_at_most_as_many_solvers_as_the_machine_has_cores() {
        // From the tests review: asked for three more than there are cores, it starts one
        // a core, and says so.
        use std::sync::atomic::Ordering;
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let (solvers, starts, gate) = counted_starts(|_| fake());
        open(&gate);
        assert_eq!(solvers.warm(cores + 3), cores);
        assert_eq!(starts.load(Ordering::SeqCst), cores);
    }

    #[test]
    fn a_warm_start_that_fails_or_panics_leaves_the_solve_to_start_its_own() {
        use std::sync::atomic::Ordering;
        for panics in [false, true] {
            let (solvers, starts, gate) = counted_starts(move |n| {
                if n == 0 {
                    if panics {
                        panic!("the warm start's starter panicked");
                    }
                    return Err(Error::new(ErrorCode::WorkerCrashed, "no sketch worker"));
                }
                fake()
            });
            open(&gate);
            // Started none: failed, or its panic its caller's.
            let warmed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| solvers.warm(1)));
            assert_eq!(warmed.ok(), (!panics).then_some(0), "panics: {panics}");
            taken(&solvers).unwrap();
            assert_eq!(starts.load(Ordering::SeqCst), 2, "panics: {panics}");
        }
    }

    /// A box, a pad and a pocket on it of one circle each, and a linear pattern of both, on
    /// the pocket: two copies steps, the pad's (a fuse) then the pocket's (a cut).
    fn two_originals_patterned() -> Checked {
        let circle = |id: &str, x: u32| {
            format!(
                r#"{{"id": "{id}", "type": "sketch", "v": 1, "name": "Circle", "plane": "xy", "points": [{{"id": "pc000001", "x": {x}, "y": 2, "construction": false}}], "lines": [], "circles": [{{"id": "ca000001", "center": "pc000001", "radius": 1, "construction": false}}], "arcs": [], "constraints": []}}"#
            )
        };
        let features = [
            r#"{"id": "a0000001", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 10, "width": 10, "height": 10}"#.to_owned(),
            circle("s0000001", 2),
            r#"{"id": "p0000001", "type": "pad", "v": 1, "name": "Boss", "base": "a0000001", "sketch": "s0000001", "extent": {"type": "one_side", "length": 12, "reversed": false}}"#.to_owned(),
            circle("s0000002", 6),
            r#"{"id": "q0000001", "type": "pocket", "v": 1, "name": "Hole", "base": "p0000001", "sketch": "s0000002", "extent": {"type": "through_all", "reversed": true}}"#.to_owned(),
            r#"{"id": "t0000001", "type": "linear_pattern", "v": 1, "name": "Pattern", "base": "q0000001", "copies": {"type": "features", "features": ["q0000001", "p0000001"]}, "directions": [{"along": "y", "reversed": false, "distribution": {"type": "spacing", "length": 4}, "count": 2}], "skip": []}"#.to_owned(),
        ];
        let text = format!(
            r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, "features": [{}]}}"#,
            features.join(", ")
        );
        Checked::new(crate::document::read(text.as_bytes()).unwrap()).unwrap()
    }

    /// [`two_originals_patterned`]'s plan, its sketches solved by the fake: the plan, the
    /// pattern's place, its base's key, and its steps' keys.
    fn two_originals_plan() -> (Plan, usize, Key, Vec<Key>) {
        let document = Arc::new(two_originals_patterned());
        let engine = Recompute::new(crate::fake::FakeKernel::new(1).unwrap())
            .with_sketches(crate::fake::FakeSketches::new());
        let generation = lock(&engine.engine.state).generation;
        let first = engine
            .engine
            .solve_swept(&document, generation, Reads::Kept, &StepCounter::default())
            .unwrap()
            .unwrap();
        let plan = Plan::of(&document, &first.swept, &BTreeMap::new());
        let at = |id: &str| document.place(&FeatureId::new(id).unwrap()).unwrap();
        let (pattern, pocket) = (at("t0000001"), at("q0000001"));
        let base = plan.features[pocket].key().unwrap();
        let steps = plan.features[pattern].steps.clone();
        (plan, pattern, base, steps)
    }

    /// A built solid of `volume`, measured (6 faces, 12 edges, 8 vertices) or not, its last
    /// step's history counting `solids` (none: a primitive's, one).
    fn solid_of(volume: Option<f64>, solids: Option<u32>) -> StepResult {
        let shape = ShapeData::checked(crate::kernel::Blob::inline(b"a solid".to_vec()), true);
        let history = solids.map(|solids| History {
            result: crate::kernel::ElementCounts {
                faces: 6,
                edges: 12,
                vertices: 8,
                solids,
            },
            ..History::default()
        });
        let summary = volume.map(|volume| ShapeSummary {
            volume,
            area: 600.0,
            center: [5.0; 3],
            faces: 6,
            edges: 12,
            vertices: 8,
            bounds: Some([[0.0; 3], [10.0; 3]]),
            valid: true,
        });
        Ok(Arc::new(Built::new(shape, history, summary)))
    }

    #[test]
    fn every_step_of_a_pattern_and_its_base_judge_it() {
        // Section 4.2: each step is judged on the one before, so a pattern of two originals
        // is judged when either step settles (and its base), not its last alone.
        let (plan, pattern, base, steps) = two_originals_plan();
        assert_eq!(steps.len(), 2);
        assert_ne!(steps[0], steps[1]);
        for key in steps.iter().chain([&base]) {
            assert!(
                plan.judged_by
                    .get(key)
                    .is_some_and(|f| f.contains(&pattern)),
                "{key:?}: {:?}",
                plan.judged_by.get(key)
            );
        }
    }

    #[test]
    fn a_patterns_verdict_reads_its_base_and_every_step_in_turn() {
        // Section 4.2, by hand: the base 1000 mm³; the pad's copies fuse to 1010 (they add),
        // the hole's cut it to 1005 (they take away): it holds. The cut to 1010 changes
        // nothing: it doesn't. A step whose history counts three solids is refused before its
        // measure, which may never come. A step not built yet, or failed: not yet known.
        let (plan, pattern, base, steps) = two_originals_plan();
        let done = |results: [StepResult; 3]| -> BTreeMap<Key, StepResult> {
            [base, steps[0], steps[1]]
                .into_iter()
                .zip(results)
                .collect()
        };
        let verdict = |results| plan.verdict(pattern, &done(results));
        assert_eq!(
            verdict([
                solid_of(Some(1000.0), None),
                solid_of(Some(1010.0), Some(1)),
                solid_of(Some(1005.0), Some(1)),
            ]),
            Some(true)
        );
        assert_eq!(
            verdict([
                solid_of(Some(1000.0), None),
                solid_of(Some(1010.0), Some(1)),
                solid_of(Some(1010.0), Some(1)),
            ]),
            Some(false)
        );
        assert_eq!(
            verdict([
                solid_of(Some(1000.0), None),
                solid_of(None, Some(3)),
                solid_of(None, Some(1)),
            ]),
            Some(false)
        );
        assert_eq!(
            verdict([
                solid_of(Some(1000.0), None),
                solid_of(Some(1010.0), Some(1)),
                solid_of(None, Some(1)),
            ]),
            None
        );
        let failed = || Err(Error::new(ErrorCode::KernelFailed, "Copies failed"));
        assert_eq!(
            verdict([
                solid_of(Some(1000.0), None),
                solid_of(Some(1010.0), Some(1)),
                failed(),
            ]),
            None
        );
        let mut unbuilt = done([
            solid_of(Some(1000.0), None),
            solid_of(Some(1010.0), Some(1)),
            solid_of(Some(1005.0), Some(1)),
        ]);
        unbuilt.remove(&steps[1]);
        assert_eq!(plan.verdict(pattern, &unbuilt), None);
    }

    #[test]
    fn a_patterns_step_the_kernel_refused_is_said_with_that_steps_own_advice() {
        // The boss's copies are fused, then the hole's are cut. Whichever comes out empty is
        // the pattern's to say, never the request's name; but only a cut's copies can have
        // taken all of the base, so only it is told to try that.
        use silico_protocol::{BooleanOp, Failure, Refusal};
        let (plan, pattern, base, steps) = two_originals_plan();
        for (n, op, first) in [
            (0, BooleanOp::Fuse, "two nearly level faces can do this"),
            (
                1,
                BooleanOp::Cut,
                "if the copies take all of the base, move or shrink them. Two nearly level faces",
            ),
        ] {
            let empty = Failure::new(Refusal::BooleanResultEmpty { op });
            let mut done: BTreeMap<Key, StepResult> = [
                (base, solid_of(Some(1000.0), None)),
                (steps[0], solid_of(Some(1010.0), Some(1))),
            ]
            .into();
            done.insert(
                steps[n],
                Err(crate::worker::failure_error("CutCopies", empty)),
            );
            let outcome = feature_outcome(&plan.features[pattern], &done, &BTreeMap::new());
            let FeatureOutcome::Failed(error) = &outcome else {
                panic!("{op:?}: {outcome:?}");
            };
            assert_eq!(error.code(), ErrorCode::KernelFailed);
            assert_eq!(error.feature(), Some("t0000001"));
            assert_eq!(
                error.message(),
                "linear_pattern t0000001 leaves nothing of its base q0000001: the result is no solid"
            );
            let advice = error.suggestion().unwrap();
            assert!(advice.starts_with(first), "{op:?}: {advice}");
        }
    }

    #[test]
    fn a_pattern_fails_for_want_of_a_measure_only_of_a_step_built() {
        // A measure refused of any of its steps, once built, or of its base, fails it; a
        // refusal kept for a step not built (or failed) is no one's yet.
        let (plan, pattern, base, steps) = two_originals_plan();
        let refused = Error::new(ErrorCode::KernelFailed, "Summarize failed");
        let unmeasured: BTreeMap<Key, Error> = [(steps[0], refused.clone())].into();
        let mut done: BTreeMap<Key, StepResult> = [
            (base, solid_of(Some(1000.0), None)),
            (steps[0], solid_of(None, Some(1))),
        ]
        .into();
        assert_eq!(
            plan.unmeasured_failure(pattern, &done, &unmeasured),
            Some(&refused)
        );
        done.insert(
            steps[0],
            Err(Error::new(ErrorCode::KernelFailed, "Copies failed")),
        );
        assert_eq!(plan.unmeasured_failure(pattern, &done, &unmeasured), None);
        done.remove(&steps[0]);
        assert_eq!(plan.unmeasured_failure(pattern, &done, &unmeasured), None);
    }

    #[test]
    fn only_a_hang_of_a_step_that_keeps_one_is_kept_and_said_so() {
        use crate::worker::Advice;
        // Section 4.2, *A hang kept*: a copies request that hung is kept for the session,
        // its advice and suggestion saying so; a hole's cut, the same request
        // (docs/ports/hole.md, 7.4), a shell's thick solid (docs/ports/shell.md, §2), a
        // draft's, and a helix's sweep (docs/ports/helix.md, 7.3) by the same rule, each
        // suggestion saying what to try. Any other failure,
        // or a worker slow to start (try again, said of the launch), is as it was, never
        // kept.
        let timeout = || Error::new(ErrorCode::WorkerTimeout, "the kernel worker timed out");
        for (what, suggestion) in [
            (
                Hang::Copies,
                "check with fresh (silico check --fresh) to ask the kernel again; if the copies hang again, lower a count",
            ),
            (
                Hang::Hole,
                "check with fresh (silico check --fresh) to ask the kernel again; if the hole hangs again, change its diameter or head, or drill fewer points at once",
            ),
            (
                Hang::Shell,
                "check with fresh (silico check --fresh) to ask the kernel again; if the shell hangs again, try the arc join, or a thickness other than a fillet's radius",
            ),
            (
                Hang::Draft,
                "check with fresh (silico check --fresh) to ask the kernel again; if the draft hangs again, draft fewer faces at once, or make the angle smaller",
            ),
            (
                Hang::Helix,
                "check with fresh (silico check --fresh) to ask the kernel again; if the helix hangs again, give it fewer turns or a smaller pitch",
            ),
        ] {
            let hang = kept_if_hung(timeout(), what);
            assert!(kept_hang(&hang), "{what:?}");
            assert_eq!(hang.suggestion(), Some(suggestion));
            assert!(
                matches!(hang.advice(), Some(Advice::TryAgain { once_more: false, why }) if why == what.why()),
                "{what:?}"
            );
            for other in [
                Error::new(ErrorCode::KernelFailed, "Copies failed")
                    .with_advice(Advice::SimplifyOrWait),
                timeout().with_advice(Advice::TryAgain {
                    once_more: true,
                    why: "the worker was slow to start".to_owned(),
                }),
            ] {
                let kept = kept_if_hung(other.clone(), what);
                assert_eq!(kept, other);
                assert!(!kept_hang(&kept));
            }
        }
        // Each is its own: every hang's words differ, and a timeout said for any other reason
        // isn't kept.
        let words: std::collections::BTreeSet<&str> = Hang::ALL.iter().map(|h| h.why()).collect();
        assert_eq!(words.len(), Hang::ALL.len());
        // Each says what hung, in its own words.
        let busy = "which a busy machine can cause as well as the shapes; the session keeps that \
             rather than wait on it at every rebuild";
        for (what, hung) in [
            (
                Hang::Copies,
                "making this pattern's copies, or describing what it references, hung",
            ),
            (Hang::Hole, "cutting this hole's holes hung"),
            (Hang::Shell, "shelling this solid hung"),
            (
                Hang::Draft,
                "drafting this solid, or describing its neutral face, hung",
            ),
            (Hang::Helix, "sweeping this helix hung"),
        ] {
            assert_eq!(what.why(), format!("{hung}, {busy}"), "{what:?}");
        }
        let said = timeout().with_advice(Advice::TryAgain {
            once_more: false,
            why: "something else hung".to_owned(),
        });
        assert!(!kept_hang(&said));
    }

    /// A sketch `s0000001`, a triangle (0, 0), (`x`, 0), (0, 10) with no constraint: a
    /// text of its own for each `x`; and, `padded`, a pad of it, so it's solved before the
    /// plan.
    fn triangle(x: u32, padded: bool) -> Arc<Checked> {
        let sketch = format!(
            r#"{{"id": "s0000001", "type": "sketch", "v": 1, "name": "T", "plane": "xy", "points": [{{"id": "pa000001", "x": 0, "y": 0, "construction": false}}, {{"id": "pa000002", "x": {x}, "y": 0, "construction": false}}, {{"id": "pa000003", "x": 0, "y": 10, "construction": false}}], "lines": [{{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}}, {{"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false}}, {{"id": "na000003", "from": "pa000003", "to": "pa000001", "construction": false}}], "circles": [], "arcs": [], "constraints": []}}"#
        );
        let pad = r#"{"id": "p0000001", "type": "pad", "v": 1, "name": "Pad", "sketch": "s0000001", "extent": {"type": "one_side", "length": 5, "reversed": false}}"#;
        let mut features = vec![sketch];
        if padded {
            features.push(pad.to_owned());
        }
        Arc::new(checked_of(&features))
    }

    fn s1() -> FeatureId {
        FeatureId::new("s0000001").unwrap()
    }

    /// `document`'s sketch `s0000001` solved on `solver`, as a sketch edit solves it.
    fn edit_solve(document: &Checked, solver: &mut dyn SketchSolver) -> Answer {
        let Operation::Sketch(sketch) = &document.feature(&s1()).unwrap().operation else {
            panic!("not a sketch");
        };
        Translation::new(sketch).unwrap().solve(solver).unwrap()
    }

    /// `run`'s model, which it published.
    fn published_by(run: Run) -> Arc<Model> {
        match run.wait().unwrap() {
            RunOutcome::Published(model) => model,
            _ => panic!("not published"),
        }
    }

    /// The sketch `s0000001`'s diagnosis as `model` has it, written out: the solve's
    /// outcome, its solution, and its diagnosis.
    fn diagnosed_text(model: &Model) -> String {
        format!("{:?}", model.diagnosed(&s1()))
    }

    #[test]
    fn a_solve_offered_is_taken_for_its_own_text_on_the_engines_solvers_and_nothing_else() {
        // Review A13-M2: a sketch edit's solve of the text it wrote, offered to the engine,
        // is the next recompute's solve of that text, sent to no solver again; the model it
        // publishes holds what a fresh solve of the text gives. Not for another text, not
        // offered from other solvers, not for a recompute that reads nothing kept. Counted by
        // the requests the fake was sent, one a solve.
        for padded in [false, true] {
            let sketches = crate::fake::FakeSketches::new();
            let solvers = SketchSolvers::holding(Box::new(sketches.clone()));
            let engine = Recompute::new(crate::fake::FakeKernel::new(2).unwrap())
                .with_solvers(solvers.clone());
            let sent = || sketches.requests().len();
            let offer = |document: &Arc<Checked>, on: &SketchSolvers| {
                let answer = edit_solve(document, &mut sketches.clone());
                engine.offer_solve(on, SolveOffer::of(document, &s1(), &answer).unwrap());
            };
            // Its own text: taken, the edit's solve the only one sent.
            let a = triangle(10, padded);
            offer(&a, &solvers);
            assert_eq!(sent(), 1, "padded: {padded}");
            let model = published_by(engine.start(Arc::clone(&a)));
            assert_eq!(sent(), 1, "padded: {padded}");
            let fresh = published_by(
                Recompute::new(crate::fake::FakeKernel::new(2).unwrap())
                    .with_sketches(crate::fake::FakeSketches::new())
                    .start(Arc::clone(&a)),
            );
            assert!(model.diagnosed(&s1()).is_some_and(|d| d.is_ok()));
            assert_eq!(diagnosed_text(&model), diagnosed_text(&fresh));
            let pad = FeatureId::new("p0000001").unwrap();
            for id in [s1(), pad] {
                assert_eq!(
                    format!("{:?}", model.outcome(&id)),
                    format!("{:?}", fresh.outcome(&id)),
                    "{id}, padded: {padded}"
                );
            }
            // Another text: solved, the offer not its.
            published_by(engine.start(triangle(11, padded)));
            assert_eq!(sent(), 2, "padded: {padded}");
            // Offered from other solvers: not taken.
            let other = SketchSolvers::holding(Box::new(crate::fake::FakeSketches::new()));
            let c = triangle(12, padded);
            offer(&c, &other);
            assert_eq!(sent(), 3);
            published_by(engine.start(Arc::clone(&c)));
            assert_eq!(sent(), 4, "padded: {padded}");
            // A fresh recompute reads nothing kept, an offer neither.
            let d = triangle(13, padded);
            offer(&d, &solvers);
            published_by(engine.start_fresh(Arc::clone(&d)));
            assert_eq!(sent(), 6, "padded: {padded}");
        }
    }

    #[test]
    fn a_solve_a_recompute_wouldnt_keep_or_of_no_such_sketch_is_no_offer() {
        // A reply the core can't read (a solution called unbuildable, every piece of which
        // can be built): a recompute keeps no such solve of its own, as the worker may
        // answer otherwise next time, so it's no offer. A feature that isn't a sketch (the
        // pad), or isn't there: no offer. A solve a recompute keeps: an offer.
        let sketches = crate::fake::FakeSketches::new();
        let a = triangle(10, true);
        let good = edit_solve(&a, &mut sketches.clone());
        assert!(SolveOffer::of(&a, &s1(), &good).is_some());
        for other in ["p0000001", "s0000002"] {
            let other = FeatureId::new(other).unwrap();
            assert!(SolveOffer::of(&a, &other, &good).is_none(), "{other}");
        }
        sketches.answer(|system| {
            let mut solved = crate::fake::FakeSketches::as_sent(system);
            solved.status = silico_protocol::SolveStatus::SolvedInvalid;
            Ok(solved)
        });
        let unread = edit_solve(&a, &mut sketches.clone());
        assert!(unread.diagnosed().is_err());
        assert!(SolveOffer::of(&a, &s1(), &unread).is_none());
    }

    #[test]
    fn offers_past_their_bound_go_oldest_first_and_one_taken_is_kept_as_the_recomputes_own() {
        // OFFERED_KEPT (8) offers of texts 1 to 8, then a ninth: text 1's is let go, so its
        // recompute solves it; text 2's is kept, so its recompute doesn't. The same text
        // offered again is one offer, not two: offered 2 to 9, then 9 again, then 10 and
        // 11, 2 and 3 go, and 4 is kept. One taken (text 4) is kept as the recompute's own
        // solve, as long as a published plan uses it, though its offer is let go after.
        for padded in [false, true] {
            let sketches = crate::fake::FakeSketches::new();
            let solvers = SketchSolvers::holding(Box::new(sketches.clone()));
            let engine = Recompute::new(crate::fake::FakeKernel::new(2).unwrap())
                .with_solvers(solvers.clone());
            let sent = || sketches.requests().len();
            let offer = |x: u32| {
                let document = triangle(x, padded);
                let answer = edit_solve(&document, &mut sketches.clone());
                engine.offer_solve(&solvers, SolveOffer::of(&document, &s1(), &answer).unwrap());
            };
            for x in 1..=9 {
                offer(x);
            }
            assert_eq!(sent(), 9);
            published_by(engine.start(triangle(1, padded)));
            assert_eq!(sent(), 10, "text 1's offer let go, padded: {padded}");
            published_by(engine.start(triangle(2, padded)));
            assert_eq!(sent(), 10, "text 2's offer kept, padded: {padded}");
            for x in [9, 10, 11] {
                offer(x);
            }
            assert_eq!(sent(), 13);
            published_by(engine.start(triangle(3, padded)));
            assert_eq!(sent(), 14, "text 3's offer let go, padded: {padded}");
            published_by(engine.start(triangle(4, padded)));
            assert_eq!(sent(), 14, "text 4's offer kept, padded: {padded}");
            // Text 4's offer let go: eight more.
            for x in 20..28 {
                offer(x);
            }
            assert_eq!(sent(), 22);
            published_by(engine.start(triangle(4, padded)));
            assert_eq!(sent(), 22, "text 4 kept as a solve, padded: {padded}");
        }
    }
}

#[cfg(test)]
mod checked_tests {
    use super::*;
    use crate::sketch_feature::Sketched;
    use silico_protocol::{
        ElementCounts, ElementFate, ElementKind, ElementRef, InputHistory, Reported,
    };

    /// A solid of two faces made of `inputs`, each an input of one face, and what became of
    /// it. The first is its base's, kept as the first.
    fn made_of(inputs: &[ElementFate]) -> Built {
        let of = |face: &ElementFate| InputHistory {
            faces: vec![face.clone()],
            ..InputHistory::default()
        };
        let history = History {
            inputs: inputs.iter().map(of).collect(),
            result: ElementCounts {
                faces: 2,
                solids: 1,
                ..ElementCounts::default()
            },
            ..History::default()
        };
        let shape = ShapeData::unchecked(silico_protocol::Blob::inline(vec![0]));
        Built::new(shape, Some(history), None)
    }

    #[test]
    fn a_cut_of_one_tool_and_no_other_feature_is_told_when_no_face_of_its_tool_is_left() {
        let (id, base) = (
            FeatureId::new("kkkkkkkk").unwrap(),
            FeatureId::new("bbbbbbbb").unwrap(),
        );
        let kept = |n| ElementFate {
            kept: Some(n),
            ..ElementFate::default()
        };
        let modified = |index| ElementFate {
            modified: vec![Reported {
                element: ElementRef {
                    kind: ElementKind::Face,
                    index,
                },
                position: 1,
            }],
            ..ElementFate::default()
        };
        let gone = ElementFate::default;
        let boolean = |op| Check::Boolean {
            op,
            base: base.clone(),
            tool: FeatureId::new("tttttttt").unwrap(),
        };
        let swept = |kind| {
            Check::SketchFeature(SketchFeatureCheck {
                feature: id.clone(),
                kind,
                base: base.clone(),
            })
        };
        let mut cuts = vec![(boolean(BooleanOp::Cut), "cut")];
        let mut others = vec![
            boolean(BooleanOp::Fuse),
            boolean(BooleanOp::Common),
            swept(Sketched::Loft { adds: true }),
            Check::Hole(HoleCheck {
                feature: id.clone(),
                base: base.clone(),
            }),
            Check::Pattern(Arc::new(PatternCheck {
                kind: PatternFeature::Linear,
                feature: id.clone(),
                base: base.clone(),
                steps: Vec::new(),
            })),
        ];
        cuts.push((swept(Sketched::Loft { adds: false }), "loft_cut"));
        for kind in SketchFeature::ALL {
            match kind {
                SketchFeature::Pocket => cuts.push((swept(kind.into()), "pocket")),
                SketchFeature::Groove => cuts.push((swept(kind.into()), "groove")),
                SketchFeature::HelixCut => cuts.push((swept(kind.into()), "helix_cut")),
                SketchFeature::SweepCut => cuts.push((swept(kind.into()), "sweep_cut")),
                _ => others.push(swept(kind.into())),
            }
        }
        assert_eq!((cuts.len(), others.len()), (6, 9));
        for (cut, word) in &cuts {
            // The tool's one face gone from the result: told, by its word and its base.
            let bare = made_of(&[kept(1), gone()]);
            assert_eq!(left_no_face(cut, &bare), Some((*word, &base)));
            // And refused so, its volume half its base's 1 mm³, in its own words.
            let (mut planned, outcome, inputs) = self::cut(true);
            planned.check = Some(cut.clone());
            let FeatureOutcome::Built { key, built } = outcome else {
                panic!("{outcome:?}");
            };
            let mut measured = Built::clone(&built);
            measured.history = bare.history;
            let built = Arc::new(measured);
            let outcome = FeatureOutcome::Built { key, built };
            let none = BTreeMap::new();
            let decided = checked(&planned, outcome, &inputs, &BTreeMap::new(), &none);
            let FeatureOutcome::Failed(error) = decided else {
                panic!("{word}: {decided:?}");
            };
            assert_eq!(error.code(), ErrorCode::KernelFailed);
            assert_eq!(error.feature(), Some("kkkkkkkk"));
            assert_eq!(
                error.message(),
                format!(
                    "{word} kkkkkkkk takes 0.5 mm³ from its base bbbbbbbb, and none of the result's faces is the {word}'s"
                )
            );
            let advice = error.suggestion().unwrap();
            assert!(
                advice.starts_with(&format!(
                    "if the {word} should take nothing, remove or suppress it. Two nearly level"
                )),
                "{advice}"
            );
            // There, as it was or a piece of it; or there as the base's own face too, as a
            // right cut level with its base leaves it: not.
            for face in [kept(2), modified(2), kept(1), modified(1)] {
                let built = made_of(&[kept(1), face.clone()]);
                assert_eq!(left_no_face(cut, &built), None, "{word}: {face:?}");
            }
            // No tool to have a face, or no history: nothing to read it from.
            assert_eq!(left_no_face(cut, &made_of(&[kept(1)])), None, "{word}");
            let mut unread = made_of(&[]);
            unread.history = None;
            assert_eq!(left_no_face(cut, &unread), None, "{word}");
        }
        for other in &others {
            let told = left_no_face(other, &made_of(&[kept(1), gone()]));
            assert_eq!(told, None, "{other:?}");
        }
        // An M2 cut that couldn't be measured, and says why, is built all the same.
        let (planned, _, inputs) = cut(false);
        let key = Key([2; 32]);
        let built = Arc::new(made_of(&[kept(1), gone()]));
        let why = Error::new(ErrorCode::KernelFailed, "the cut couldn't be measured");
        let decided = checked(
            &planned,
            FeatureOutcome::Built { key, built },
            &inputs,
            &BTreeMap::new(),
            &BTreeMap::from([(key, why)]),
        );
        let built = matches!(decided, FeatureOutcome::Built { .. });
        assert!(built, "{decided:?}");
    }

    /// An M2 cut `kkkkkkkk` of feature 0 (1 mm³) by feature 1, built, its solid `measured`
    /// at `volume` or not.
    fn cut_to(
        volume: f64,
        measured: bool,
    ) -> (Planned, FeatureOutcome, Vec<(FeatureId, FeatureOutcome)>) {
        let fid = |text: &str| FeatureId::new(text).unwrap();
        let summary = ShapeSummary {
            volume: 1.0,
            area: 6.0,
            center: [0.5; 3],
            faces: 6,
            edges: 12,
            vertices: 8,
            bounds: Some([[0.0; 3], [1.0; 3]]),
            valid: true,
        };
        let solid = |volume: f64, measured: bool| {
            Built::new(
                ShapeData::unchecked(silico_protocol::Blob::inline(vec![0])),
                None,
                measured.then(|| ShapeSummary {
                    volume,
                    ..summary.clone()
                }),
            )
        };
        let planned = Planned {
            id: fid("kkkkkkkk"),
            tools: Vec::new(),
            steps: vec![Key([2; 32])],
            uses: vec![0, 1],
            naming: None,
            naming_key: None,
            sketch: None,
            sweeps: Vec::new(),
            planes: Vec::new(),
            on_face: OnFace::No,
            refused: None,
            check: Some(Check::Boolean {
                op: BooleanOp::Cut,
                base: fid("bbbbbbbb"),
                tool: fid("tttttttt"),
            }),
            suppressed: false,
        };
        let outcome = FeatureOutcome::Built {
            key: Key([2; 32]),
            built: Arc::new(solid(volume, measured)),
        };
        let inputs = vec![
            (
                fid("bbbbbbbb"),
                FeatureOutcome::Built {
                    key: Key([0; 32]),
                    built: Arc::new(solid(1.0, true)),
                },
            ),
            (
                fid("tttttttt"),
                FeatureOutcome::Built {
                    key: Key([1; 32]),
                    built: Arc::new(solid(1.0, true)),
                },
            ),
        ];
        (planned, outcome, inputs)
    }

    /// [`cut_to`] at half its base's volume.
    fn cut(measured: bool) -> (Planned, FeatureOutcome, Vec<(FeatureId, FeatureOutcome)>) {
        cut_to(0.5, measured)
    }

    #[test]
    fn an_m2_boolean_whose_measure_failed_saying_why_is_built() {
        let (planned, outcome, inputs) = cut(false);
        let mut unmeasured = BTreeMap::new();
        unmeasured.insert(
            Key([2; 32]),
            Error::new(ErrorCode::KernelFailed, "the cut couldn't be measured"),
        );
        let decided = checked(&planned, outcome, &inputs, &BTreeMap::new(), &unmeasured);
        assert!(
            matches!(decided, FeatureOutcome::Built { .. }),
            "{decided:?}"
        );
    }

    #[test]
    fn an_m2_boolean_with_no_measure_and_no_word_why_fails_as_silicos_fault() {
        let (planned, outcome, inputs) = cut(false);
        let decided = checked(
            &planned,
            outcome,
            &inputs,
            &BTreeMap::new(),
            &BTreeMap::new(),
        );
        let FeatureOutcome::Failed(error) = decided else {
            panic!("{decided:?}");
        };
        assert_eq!(error.code(), ErrorCode::Internal, "{error:?}");
        assert_eq!(error.feature(), Some("kkkkkkkk"));
        assert_eq!(
            error.message(),
            "a feature's solid or its base's wasn't measured"
        );
    }

    #[test]
    fn an_m2_boolean_measured_is_judged_by_s7s_rule() {
        // Measured, its volume half its base's: it removes something, and is built.
        let (planned, outcome, inputs) = cut(true);
        let decided = checked(
            &planned,
            outcome,
            &inputs,
            &BTreeMap::new(),
            &BTreeMap::new(),
        );
        assert!(
            matches!(decided, FeatureOutcome::Built { .. }),
            "{decided:?}"
        );
        // Measured, its volume its base's: it removes nothing, and is refused, naming it.
        let (planned, outcome, inputs) = cut_to(1.0, true);
        let decided = checked(
            &planned,
            outcome,
            &inputs,
            &BTreeMap::new(),
            &BTreeMap::new(),
        );
        let FeatureOutcome::Failed(error) = decided else {
            panic!("{decided:?}");
        };
        assert_eq!(error.code(), ErrorCode::KernelFailed, "{error:?}");
        assert_eq!(error.feature(), Some("kkkkkkkk"));
        assert!(
            error
                .message()
                .starts_with("cut kkkkkkkk leaves its base bbbbbbbb no smaller"),
            "{error:?}"
        );
    }
}

#[cfg(test)]
mod expression_key_tests {
    use super::*;

    /// A sketch whose line `na000001` has the driving length `value` (as written), `w` 40.
    fn checked(value: &str) -> Checked {
        let text = format!(
            r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": {}, "parameters": [{{"name": "w", "kind": "length", "value": 40}}], "features": [{{"id": "s0000001", "type": "sketch", "v": 1, "name": "S", "plane": "xy", "points": [{{"id": "pa000001", "x": 0, "y": 0, "construction": false}}, {{"id": "pa000002", "x": 20, "y": 0, "construction": false}}], "lines": [{{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}}], "circles": [], "arcs": [], "constraints": [{{"id": "kb000001", "type": "length", "line": "na000001", "value": {value}, "driving": true}}]}}]}}"#,
            crate::document::NamingScheme::NUMBER,
        );
        let document = crate::document::read(text.as_bytes()).unwrap();
        Checked::new(document).unwrap_or_else(|e| panic!("{:#?}", e.errors()))
    }

    #[test]
    fn a_dimensions_solve_key_is_its_rounded_value_not_its_expressions_text() {
        // Section 5.3: `=w / 2` at w 40 is 20 mm, the plain 20's key; `=w / 2 + 0 mm`, another
        // text of the same value, shares it; 21 doesn't.
        let key = |value: &str| Plan::sketches_of(&checked(value)).0;
        let twenty = key("20");
        assert_eq!(twenty.len(), 1);
        assert_eq!(key(r#""=w / 2""#), twenty);
        assert_eq!(key(r#""=w / 2 + 0 mm""#), twenty);
        assert_ne!(key("21"), twenty);
        assert_ne!(key(r#""=w / 2 + 1 mm""#), twenty);
    }
}
