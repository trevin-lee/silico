//! An in-memory kernel for tests: the [`Kernel`] that core tests run on, so they need no
//! OCCT and can see what was asked of the kernel. It runs requests on threads as the pool
//! runs them on workers, keeps generations for each of its clients, and keeps a record of
//! every call. Its own client behaves as the pool's own client ([`ClientId::KERNEL`])
//! does.
//!
//! Its shapes are symbolic, and their bytes say all there is to them, as a B-rep's do: any
//! fake kernel reads a shape any other made. A shape is the steps that made it, one to a
//! line, each operation naming its inputs by their lines (a primitive's values, a move's
//! offset, a boolean's two inputs), written in one canonical way, so the same request makes
//! the same bytes on any kernel, on any thread, in any run, and a shape has one spelling.
//! [`FakeKernel::describe`] writes a shape out as an expression: `cut(box(40, 20, 10),
//! translate(cylinder(2.5, 12), 20, 10, -1))`.
//!
//! As the real kernel: a primitive has the faces, edges, and vertices OCCT gives it, and a
//! zero of either sign is the same value; a move reports its elements as the kernel does
//! (each modified into its own number, or kept by a move of nothing), and composes as the
//! kernel's locations do (a moved shape moved again is the original moved by the sum, keeping
//! the sign of a zero; a move by nothing, or back to where it was, is the shape itself). A
//! boolean is the fake's own: it has both inputs' elements, as if they didn't touch, and
//! keeps them all. A summary is exact for a primitive (its volume, area, center, and box by
//! formula, where it sits as the kernel makes it) and a move; a boolean's, its own model's
//! again, is its inputs' together, as if they didn't touch: their volumes and areas added,
//! their centers weighed by volume, and the box around both. A boolean is one solid (a
//! fuse's) or its base's (a cut's and a common's), as if they met; a cut's volume, area, and
//! moment are its base's less the share of its tool inside the base's box
//! (`Measured::less`), and a common's that share of its tool (`Measured::within`), so a pad
//! adds, a pocket and a cut remove, and a cut or common whose tool lies outside its base's
//! box changes nothing, as the real kernel's booleans of shapes apart do (and S7's rule
//! refuses them, M2's too). The model's limits: a fuse still adds both inputs' volumes,
//! however they overlap (so it never adds nothing); a share of a box is exact only for
//! boxes (a sphere is spread through its box as if it filled it); a cut takes at most all of
//! its base, leaving no volume, never less; and an M2 cut's and common's box is still both
//! inputs' together (a pocket's its base's). Faces made from a profile's
//! regions are numbered and kept as the kernel keeps them (each curve its edge, each point
//! its vertex), with their area by formula and the box around their curves. A sweep of
//! faces (a prism, through all or not, or a revolution) reports each element as the kernel
//! does (its start `modified`, its end `generated` of its own kind, its sides `generated`),
//! with its own numbering, as if no element were on a revolution's axis, and, for a whole
//! turn, as if no edge were square to it (each edge's start and end its face's seam, each
//! vertex's itself, as the worker reports a whole turn raw, which the core pairs,
//! `History::paired_sweep`; the face reported nothing); its measures are its own model's
//! too (below). A helix reports the worker's raw form (OCCT's answers and each vertex's start), which the
//! core pairs by turn from the topology the fake gives (`History::paired_helix`). It
//! answers making primitives and faces, moving shapes, booleans, sweeps of faces,
//! summaries, descriptions (symbolic: each element stands for its number, `described`), an
//! edge's sides (`edge_sides`, as symbolic), and echoes; anything else is refused as an
//! internal error.
//!
//! The real kernel writes some primitives (a cylinder, a torus) differently when it makes
//! them than once it has read them back, so their bytes change once, on the first operation
//! they pass through, even a move by nothing; the fake's never do.
//!
//! It doesn't refuse what OCCT can't build from values the protocol's check accepts: a torus
//! whose tube is wider than its ring (by no more than OCCT's tolerance, which the check
//! allows) is one OCCT may refuse, by the floating point of its revolve, and the fake builds
//! it. A test of such a refusal gives it with [`FakeKernel::refuse`].
//!
//! Tests can hold requests until they're released ([`FakeKernel::hold`]), to see what runs
//! at once or to supersede a request while it runs, have requests refused, and have them
//! answered as a worker at fault would ([`FakeKernel::answer_instead`]).
//!
//! It has clients ([`Clients`]): the kernel's own ([`ClientId::KERNEL`]), and each
//! [`FakeClient`] it gives, each with its own generations, its waiting requests served in
//! turn with the other clients'.

use std::collections::{BTreeSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use silico_protocol::vec3::{cross, dot, sub};
use silico_protocol::{
    Algorithm, DESCRIBE_BATCH, Description, DragBegin, EdgeCurve, EdgeDescription, FaceDescription,
    FaceFrame, Moved, PointPlace, Reply, ShapeSummary, SketchSystem, SolveStatus, Solved, Surface,
    Tag, area_and_perimeter, helix_turns, loop_area,
};

use crate::kernel::{
    Axis, Blob, BooleanOp, BuiltData, ClientId, Clients, CopiesOp, Curve, ElementCounts,
    ElementFate, ElementKind, ElementRef, Ends, FaceRegions, Generation, Hand, History,
    InputHistory, Kernel, KernelRequest, Op, Placement, Primitive, Region, Reported, ShapeData,
    SketchPlane, SweepKind, SweepOrientation, SweepPath, ThickJoin, Topology, cone_caps,
    primitive_counts,
};
use crate::pool::{ClientQueues, ClientTask, MAX_WORKERS, Outcome, Pending, deliver};
use crate::sketch::{DragStarted, SketchSolver, SolveStopper};
use crate::worker::lock;
use crate::worker::thread_error;
use crate::{Error, ErrorCode};

mod loft;

/// What the fake calls itself in its errors: a [`Pending`] stopped early, a thread that
/// couldn't start.
pub(crate) const KERNEL: &str = "fake kernel";

/// What the fake is, for the cache's keys: the same for the kernel and each of its clients,
/// so they share the results kept on disk.
const IDENTITY: &str = "silico fake kernel 1";

/// A request the fake kernel started: the client that submitted it, the generation of that
/// client's it was for, and its operation.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub client: ClientId,
    pub generation: Generation,
    pub op: Op,
}

/// The in-memory kernel. Dropping it ends requests still waiting or held without a
/// result, and joins its threads.
pub struct FakeKernel {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

/// A client of a [`FakeKernel`] ([`Clients::client`]): a handle with generations of its own,
/// whose advances supersede only the requests it submitted. Dropping it retires the client:
/// its requests waiting or held come to [`Outcome::Superseded`], as do those running when
/// they end. It may outlive its kernel: its requests then end without a result, as the
/// kernel's do once it's dropped.
pub struct FakeClient {
    shared: Arc<Shared>,
    id: ClientId,
}

/// Holds requests a predicate picks, from when they start until it's released or dropped,
/// or, for a [`hold`](FakeKernel::hold), until they're superseded, by a newer generation of
/// their client's or its retirement (which stops them, as the pool stops a superseded
/// request); a [`hold_past_supersede`](FakeKernel::hold_past_supersede) holds on through
/// the supersede.
#[must_use = "dropping a hold releases it"]
pub struct Hold {
    shared: Arc<Shared>,
    id: usize,
}

/// Holds each new client asked for on a thread a predicate picks, until it's released or
/// dropped ([`hold_clients`](FakeKernel::hold_clients)).
#[must_use = "dropping a hold releases it"]
pub struct ClientHold {
    shared: Arc<Shared>,
    id: usize,
}

type Picks = dyn Fn(&Op) -> bool + Send + Sync;
type PicksThread = dyn Fn(&std::thread::Thread) -> bool + Send + Sync;
type Refuses = dyn Fn(&Op) -> Option<Error> + Send + Sync;
type Answers = dyn Fn(&Op) -> Option<Reply> + Send + Sync;

struct Shared {
    state: Mutex<State>,
    /// How many requests it runs at once: its threads.
    size: usize,
    /// A queue changed, or the kernel is stopping.
    work: Condvar,
    /// A request started or ended, or a hold was released.
    changed: Condvar,
}

struct State {
    /// The kernel's clients, and their requests waiting, kept as the pool keeps its own.
    clients: ClientQueues<dyn Task>,
    stopping: bool,
    calls: Vec<Call>,
    /// Every request submitted, in order, whether or not it started.
    asked: Vec<Call>,
    running: usize,
    most_running: usize,
    holds: Vec<HoldRule>,
    client_holds: Vec<ClientHoldRule>,
    refusals: Vec<Arc<Refuses>>,
    answers: Vec<Arc<Answers>>,
}

struct ClientHoldRule {
    picks: Arc<PicksThread>,
    released: bool,
}

struct HoldRule {
    picks: Arc<Picks>,
    released: bool,
    /// Whether a request it holds is held on past its supersede, until it's released
    /// ([`FakeKernel::hold_past_supersede`]).
    past_supersede: bool,
}

impl FakeKernel {
    /// A fake kernel running up to `size` requests at once: at least one, and at most the
    /// pool's [`MAX_WORKERS`]. Fails as the pool does if the system can't start its threads.
    pub fn new(size: usize) -> Result<Self, Error> {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                clients: ClientQueues::new(),
                stopping: false,
                calls: Vec::new(),
                asked: Vec::new(),
                running: 0,
                most_running: 0,
                holds: Vec::new(),
                client_holds: Vec::new(),
                refusals: Vec::new(),
                answers: Vec::new(),
            }),
            size: size.clamp(1, MAX_WORKERS),
            work: Condvar::new(),
            changed: Condvar::new(),
        });
        let mut kernel = Self {
            shared,
            threads: Vec::new(),
        };
        for n in 0..size.clamp(1, MAX_WORKERS) {
            let shared = Arc::clone(&kernel.shared);
            let thread = std::thread::Builder::new()
                .name(format!("fake-kernel-{n}"))
                .spawn(move || serve(&shared))
                // Dropping the kernel stops and joins the threads already started.
                .map_err(|e| thread_error(KERNEL, &e))?;
            kernel.threads.push(thread);
        }
        Ok(kernel)
    }

    /// Every request started so far, in the order they started.
    pub fn calls(&self) -> Vec<Call> {
        lock(&self.shared.state).calls.clone()
    }

    /// Every request submitted so far, in the order they were, whether or not it started. A
    /// request its caller dropped (a render that stops at the first body holding its eye) is
    /// asked at once, but only starts, and is only in [`calls`](Self::calls), once a thread
    /// takes it, which may be later: dropping it takes nothing from the queue.
    pub fn asked(&self) -> Vec<Call> {
        lock(&self.shared.state).asked.clone()
    }

    /// How many requests waiting their callers gave up (dropped their [`Pending`]), each to be
    /// dropped unrun when its turn comes: what a test waits on to know a caller cancelled
    /// them before a thread took them.
    pub fn cancelled_waiting(&self) -> usize {
        lock(&self.shared.state).clients.cancelled_waiting()
    }

    /// The most requests that have run at once.
    pub fn most_running(&self) -> usize {
        lock(&self.shared.state).most_running
    }

    /// Waits up to `timeout` until at least `count` requests are running at once: whether
    /// they were. A request has stopped running once its outcome is sent.
    pub fn wait_running(&self, count: usize, timeout: Duration) -> bool {
        self.wait_until(|running| running >= count, timeout)
    }

    /// Waits up to `timeout` until no request is running: whether none was. A request a
    /// [`hold`](Self::hold) holds stops running once it's superseded, its hold still in
    /// place; one a [`hold_past_supersede`](Self::hold_past_supersede) holds, only once it's
    /// released.
    pub fn wait_idle(&self, timeout: Duration) -> bool {
        self.wait_until(|running| running == 0, timeout)
    }

    /// Waits up to `timeout` until `done` holds of how many requests are running: whether
    /// it did.
    fn wait_until(&self, done: impl Fn(usize) -> bool, timeout: Duration) -> bool {
        // No deadline: a timeout too long to add to now is forever.
        let deadline = Instant::now().checked_add(timeout);
        let mut state = lock(&self.shared.state);
        while !done(state.running) {
            state = match deadline {
                Some(deadline) => {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return false;
                    }
                    self.shared
                        .changed
                        .wait_timeout(state, left)
                        .map_or_else(|e| e.into_inner().0, |(state, _)| state)
                }
                None => self
                    .shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner),
            };
        }
        true
    }

    /// Holds every request `picks` (called once for each request as it starts, with the
    /// kernel's state locked, so it mustn't call the kernel) until the hold is released, or
    /// until the request is superseded.
    pub fn hold(&self, picks: impl Fn(&Op) -> bool + Send + Sync + 'static) -> Hold {
        self.holding(picks, false)
    }

    /// Holds as [`hold`](Self::hold) does, but a request it holds is held on past its
    /// supersede, until the hold is released (or dropped, or the kernel stops); then, if it
    /// was superseded meanwhile, it comes to [`Outcome::Superseded`], and otherwise it runs.
    /// It models a superseded request still inside the pool's grace (counted from its start,
    /// at most `pool::STOP_AFTER`), with no limit of its own, so its caller is still waiting
    /// on it after the supersede. Release or drop it before sessions waiting on what it
    /// holds are dropped (their drop joins their rebuilds' watchers, which wait for the
    /// runs, which wait for it); an engine dropped first leaves its run's thread waiting on
    /// it until it's released.
    pub fn hold_past_supersede(&self, picks: impl Fn(&Op) -> bool + Send + Sync + 'static) -> Hold {
        self.holding(picks, true)
    }

    fn holding(
        &self,
        picks: impl Fn(&Op) -> bool + Send + Sync + 'static,
        past_supersede: bool,
    ) -> Hold {
        let mut state = lock(&self.shared.state);
        state.holds.push(HoldRule {
            picks: Arc::new(picks),
            released: false,
            past_supersede,
        });
        Hold {
            shared: Arc::clone(&self.shared),
            id: state.holds.len() - 1,
        }
    }

    /// Holds each new client asked for ([`Clients::client`]) on a thread `picks` takes
    /// (called on that thread, with the kernel's state not locked), until the hold is
    /// released or dropped. A session's open gives its engine a client on the session's
    /// thread (named `session-N`) before it answers, so a hold on those threads holds an
    /// open's answer, as a slow disk would; a read's client, made on its caller's thread,
    /// isn't held by it. Release or drop it before the sessions whose opens it holds are
    /// dropped: their drop joins the opening thread, which waits for it.
    pub fn hold_clients(
        &self,
        picks: impl Fn(&std::thread::Thread) -> bool + Send + Sync + 'static,
    ) -> ClientHold {
        let mut state = lock(&self.shared.state);
        state.client_holds.push(ClientHoldRule {
            picks: Arc::new(picks),
            released: false,
        });
        ClientHold {
            shared: Arc::clone(&self.shared),
            id: state.client_holds.len() - 1,
        }
    }

    /// Refuses every request `refuses` returns an error for (called with the kernel's state
    /// locked, so it mustn't call the kernel), with that error, after it starts.
    pub fn refuse(&self, refuses: impl Fn(&Op) -> Option<Error> + Send + Sync + 'static) {
        lock(&self.shared.state).refusals.push(Arc::new(refuses));
    }

    /// Answers every request `answers` returns a reply for (called with the kernel's state
    /// locked, so it mustn't call the kernel) with that reply instead of the fake's own,
    /// after it starts, unless a rule of [`FakeKernel::refuse`]'s refuses it: read as a
    /// worker's reply is, so a test can send what a worker at fault would (a description
    /// whose total isn't its summary's, say). The first rule given that answers is taken.
    pub fn answer_instead(&self, answers: impl Fn(&Op) -> Option<Reply> + Send + Sync + 'static) {
        lock(&self.shared.state).answers.push(Arc::new(answers));
    }

    /// Refuses each request from now on that `refuses` gives a failure for, as a kernel
    /// worker would: the failure, as data, worded as the worker client words a worker's.
    pub fn refuse_as_worker(
        &self,
        refuses: impl Fn(&Op) -> Option<silico_protocol::Failure> + Send + Sync + 'static,
    ) {
        self.refuse(move |op| {
            refuses(op).map(|failure| crate::worker::failure_error(op.name(), failure))
        });
    }

    /// How a fake kernel made `shape`, written out (`cut(box(40, 20, 10), sphere(5))`), if
    /// it's a fake kernel's shape.
    pub fn describe(shape: &ShapeData) -> Option<String> {
        Symbolic::read(shape).ok().map(|made| made.describe())
    }

    /// A box the fake makes whose volume is `shape`'s and `change` more (less, below 0), if
    /// `shape` is a fake kernel's and that's above 0: a boolean's result for a test that
    /// answers a boolean itself (its history forged) with a box's elements, adding to its
    /// base or taking from it as a boolean that changes it does, so S7's rule, which refuses
    /// one whose result is its base, lets it through.
    pub fn resized(shape: &ShapeData, change: f64) -> Option<ShapeData> {
        let volume = Symbolic::read(shape).ok()?.summary().volume + change;
        if volume.is_nan() || volume <= 0.0 {
            return None;
        }
        let resized = Primitive::Box {
            dx: volume,
            dy: 1.0,
            dz: 1.0,
        };
        Some(Symbolic::primitive(resized).shape())
    }

    /// The faces, edges, vertices, and solids of `shape`, if it's a fake kernel's shape.
    pub fn counts(shape: &ShapeData) -> Option<ElementCounts> {
        Symbolic::read(shape).ok().map(|made| made.counts())
    }

    /// Every face, edge, and vertex of `shape` as the fake describes them, if it's a fake
    /// kernel's shape: what its [`Op::DescribeAll`] answers, for a test that answers part of
    /// a description itself and leaves the rest the fake's.
    pub fn described(shape: &ShapeData) -> Option<Description> {
        let counts = Symbolic::read(shape).ok()?.counts();
        match described_all_any_size(&counts) {
            Ok(Reply::DescribedAll(description)) => Some(description),
            _ => None,
        }
    }
}

impl Kernel for FakeKernel {
    fn identity(&self) -> &str {
        IDENTITY
    }

    fn generation(&self) -> Generation {
        self.shared.generation(ClientId::KERNEL)
    }

    fn advance(&self, generation: Generation) {
        self.shared.advance(ClientId::KERNEL, generation);
    }

    fn submit<T: Send + 'static>(
        &self,
        generation: Generation,
        request: KernelRequest<T>,
    ) -> Pending<T> {
        self.shared.submit(ClientId::KERNEL, generation, request)
    }

    fn capacity(&self) -> usize {
        self.shared.size
    }
}

impl Clients for FakeKernel {
    type Client = FakeClient;

    fn client(&self) -> FakeClient {
        // The holds whose rules pick this thread, asked with the state let go, then waited
        // on until each is released.
        let rules: Vec<(usize, Arc<PicksThread>)> = lock(&self.shared.state)
            .client_holds
            .iter()
            .enumerate()
            .filter(|(_, rule)| !rule.released)
            .map(|(at, rule)| (at, Arc::clone(&rule.picks)))
            .collect();
        let thread = std::thread::current();
        let held: Vec<usize> = rules
            .into_iter()
            .filter(|(_, picks)| picks(&thread))
            .map(|(at, _)| at)
            .collect();
        let mut state = lock(&self.shared.state);
        while held.iter().any(|&at| {
            state
                .client_holds
                .get(at)
                .is_some_and(|rule| !rule.released)
        }) {
            state = self
                .shared
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        let id = state.clients.add_client();
        drop(state);
        tracing::debug!(client = id.number(), "fake kernel client started");
        FakeClient {
            shared: Arc::clone(&self.shared),
            id,
        }
    }
}

impl Drop for FakeKernel {
    fn drop(&mut self) {
        let waiting: Vec<Box<dyn Task>> = {
            let mut state = lock(&self.shared.state);
            state.stopping = true;
            state.clients.take_all()
        };
        drop(waiting);
        self.shared.work.notify_all();
        self.shared.changed.notify_all();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

impl FakeClient {
    /// The client it is: what its requests' [`Call`]s say.
    pub fn id(&self) -> ClientId {
        self.id
    }
}

impl Kernel for FakeClient {
    fn identity(&self) -> &str {
        IDENTITY
    }

    fn generation(&self) -> Generation {
        self.shared.generation(self.id)
    }

    fn advance(&self, generation: Generation) {
        self.shared.advance(self.id, generation);
    }

    fn submit<T: Send + 'static>(
        &self,
        generation: Generation,
        request: KernelRequest<T>,
    ) -> Pending<T> {
        self.shared.submit(self.id, generation, request)
    }

    fn capacity(&self) -> usize {
        self.shared.size
    }
}

impl Drop for FakeClient {
    fn drop(&mut self) {
        let _span = tracing::debug_span!("retire_client", client = self.id.number()).entered();
        let mut state = lock(&self.shared.state);
        let stale = state.clients.retire(self.id);
        self.shared.supersede(state, stale);
    }
}

impl Shared {
    /// `client`'s generation: the newest it started.
    fn generation(&self, client: ClientId) -> Generation {
        lock(&self.state).clients.generation(client)
    }

    /// Starts `generation` for `client`, superseding its older requests waiting and held.
    fn advance(&self, client: ClientId, generation: Generation) {
        let mut state = lock(&self.state);
        if let Some(stale) = state.clients.advance(client, generation) {
            self.supersede(state, stale);
        }
    }

    /// Ends the requests a client's generation, or its retirement, just changed in `state`
    /// has superseded: `stale`, taken from its queue, are told outside the lock, and its held
    /// ones are woken to stop themselves.
    fn supersede(&self, state: MutexGuard<'_, State>, stale: VecDeque<Box<dyn Task>>) {
        drop(state);
        self.changed.notify_all();
        for task in stale {
            task.supersede();
        }
    }

    /// Queues `request`, `client`'s, for `generation`.
    fn submit<T: Send + 'static>(
        &self,
        client: ClientId,
        generation: Generation,
        request: KernelRequest<T>,
    ) -> Pending<T> {
        let (reply, outcome) = mpsc::sync_channel(1);
        let pending = Pending::new(request.name(), KERNEL, client, outcome);
        let task = Box::new(Submitted {
            client,
            generation,
            cancelled: pending.cancelled(),
            request,
            reply,
            span: tracing::Span::current(),
        });
        let mut state = lock(&self.state);
        state.asked.push(Call {
            client,
            generation,
            op: task.op().clone(),
        });
        if state.stopping {
            // Dropping the task tells the caller the kernel stopped.
            return pending;
        }
        if state.clients.superseded(client, generation) {
            drop(state);
            task.supersede();
            return pending;
        }
        state.clients.push(task);
        drop(state);
        self.work.notify_one();
        pending
    }
}

impl Hold {
    /// Lets the requests it holds, and any it would have held, run.
    pub fn release(&self) {
        let mut state = lock(&self.shared.state);
        if let Some(rule) = state.holds.get_mut(self.id) {
            rule.released = true;
        }
        drop(state);
        self.shared.changed.notify_all();
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.release();
    }
}

impl ClientHold {
    /// Lets the clients it holds, and any it would have held, be given.
    pub fn release(&self) {
        let mut state = lock(&self.shared.state);
        if let Some(rule) = state.client_holds.get_mut(self.id) {
            rule.released = true;
        }
        drop(state);
        self.shared.changed.notify_all();
    }
}

impl Drop for ClientHold {
    fn drop(&mut self) {
        self.release();
    }
}

/// A queued request, its result's type hidden.
trait Task: ClientTask + Send {
    fn op(&self) -> &Op;
    /// Answers the request (with `given`, if a rule gave a refusal or a reply), reads the
    /// answer as a worker's is read, in the span it was submitted in, and ends it: under the
    /// lock `advance` takes, as the pool does, it stops counting as running and its outcome
    /// is sent, superseded if its client has started a newer generation or is retired. Once
    /// `advance` returns, no result of the client's older generations can still arrive.
    fn run(self: Box<Self>, given: Option<Result<Reply, Error>>, shared: &Shared);
    /// Ends a request that started without running it, under the lock, as `run` does.
    fn stop(self: Box<Self>, shared: &Shared);
    /// Sends [`Outcome::Superseded`] for a request that never started.
    fn supersede(self: Box<Self>);
}

struct Submitted<T> {
    client: ClientId,
    generation: Generation,
    /// Set once its caller gives it up ([`Pending`]).
    cancelled: Arc<AtomicBool>,
    request: KernelRequest<T>,
    reply: SyncSender<Outcome<T>>,
    /// The span current where the request was submitted.
    span: tracing::Span,
}

impl<T> ClientTask for Submitted<T> {
    fn client(&self) -> ClientId {
        self.client
    }

    fn generation(&self) -> Generation {
        self.generation
    }

    fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}

impl<T: Send + 'static> Task for Submitted<T> {
    fn op(&self) -> &Op {
        self.request.op()
    }

    fn run(self: Box<Self>, given: Option<Result<Reply, Error>>, shared: &Shared) {
        let Submitted {
            client,
            generation,
            cancelled: _,
            request,
            reply,
            span,
        } = *self;
        let result = span.in_scope(|| {
            let _request = tracing::debug_span!(
                "fake_kernel_request",
                client = client.number(),
                generation = generation.0
            )
            .entered();
            let reply = given.unwrap_or_else(|| answer(request.op()));
            request.answer(reply)
        });
        let mut state = lock(&shared.state);
        state.running -= 1;
        let outcome = if state.clients.superseded(client, generation) {
            Outcome::Superseded
        } else {
            Outcome::Done(result)
        };
        deliver(state, &reply, outcome);
        shared.changed.notify_all();
    }

    fn stop(self: Box<Self>, shared: &Shared) {
        let mut state = lock(&shared.state);
        state.running -= 1;
        if state.stopping {
            // The kernel stopped: no outcome, which tells the caller so.
            drop(state);
            drop(self);
        } else {
            deliver(state, &self.reply, Outcome::Superseded);
        }
        shared.changed.notify_all();
    }

    fn supersede(self: Box<Self>) {
        let _ = self.reply.send(Outcome::Superseded);
    }
}

/// One of the kernel's threads: runs queued requests, the clients' in turn, until the
/// kernel stops.
fn serve(shared: &Shared) {
    loop {
        // Declared before the lock's guard, so dropped after it.
        let mut given_up = Vec::new();
        let mut state = lock(&shared.state);
        let task = loop {
            if state.stopping {
                return;
            }
            if let Some(task) = state.clients.next(&mut given_up) {
                break task;
            }
            state = shared
                .work
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        };
        state.running += 1;
        state.most_running = state.most_running.max(state.running);
        state.calls.push(Call {
            client: task.client(),
            generation: task.generation(),
            op: task.op().clone(),
        });
        shared.changed.notify_all();
        // The rules are a test's code: one that panics fails its request, naming it, and
        // leaves the kernel running.
        let mut holding = Vec::new();
        let mut broken = None;
        for (index, rule) in state.holds.iter().enumerate() {
            match caught(|| (rule.picks)(task.op())) {
                Some(true) => holding.push(index),
                Some(false) => {}
                None => broken = Some(rule_panicked("hold", task.op())),
            }
        }
        // Held while a rule holding it isn't released: one that holds past a supersede,
        // whatever its generation; the others, until it's superseded.
        let held_by = |state: &State, rule_holds: &dyn Fn(&HoldRule) -> bool| {
            holding.iter().any(|&index| {
                state
                    .holds
                    .get(index)
                    .is_some_and(|rule| !rule.released && rule_holds(rule))
            })
        };
        let held_through_supersede = |state: &State| held_by(state, &|rule| rule.past_supersede);
        let held_until_supersede = |state: &State| held_by(state, &|_| true);
        while broken.is_none()
            && !state.stopping
            && (held_through_supersede(&state)
                || (!state.clients.superseded(task.client(), task.generation())
                    && held_until_supersede(&state)))
        {
            state = shared
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        if state.stopping || state.clients.superseded(task.client(), task.generation()) {
            drop(state);
            task.stop(shared);
            continue;
        }
        let refusal = broken.or_else(|| {
            state.refusals.iter().find_map(|refuses| {
                caught(|| refuses(task.op()))
                    .unwrap_or_else(|| Some(rule_panicked("refusal", task.op())))
            })
        });
        let given = match refusal {
            Some(error) => Some(Err(error)),
            None => state.answers.iter().find_map(|answers| {
                caught(|| answers(task.op())).map_or_else(
                    || Some(Err(rule_panicked("answer", task.op()))),
                    |reply| reply.map(Ok),
                )
            }),
        };
        drop(state);
        task.run(given, shared);
    }
}

/// `rule`'s answer, or `None` if it panicked.
fn caught<T>(rule: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(rule)).ok()
}

fn rule_panicked(kind: &str, op: &Op) -> Error {
    Error::new(
        ErrorCode::Internal,
        format!("the fake kernel's {kind} rule panicked on {}", op.name()),
    )
    .with_suggestion("fix the test's rule")
}

/// The fake writes STEP as it answers `Op::ExportStep` (a text saying what was asked, or a
/// test's rule's reply), as the STEP worker would, on its own client's generation.
impl crate::step_worker::StepExporter for FakeKernel {
    fn export_step(
        &self,
        export: silico_protocol::ExportStep,
        started: &dyn Fn(crate::step_worker::StepStop),
    ) -> Result<(silico_protocol::StepFile, String), Error> {
        let request = crate::kernel::KernelRequest::export_step(export)?;
        let generation = self.generation();
        let pending = self.submit(generation, request);
        // Stopped, as the STEP worker is killed: its request superseded.
        let shared = Arc::clone(&self.shared);
        started(crate::step_worker::StepStop::new(move || {
            shared.advance(ClientId::KERNEL, Generation(generation.0 + 1));
        }));
        match pending.wait() {
            Outcome::Done(file) => Ok((file?, "fake STEP worker".to_owned())),
            Outcome::Superseded => Err(Error::new(
                ErrorCode::WorkerCrashed,
                "the fake STEP worker was stopped",
            )
            .with_suggestion("the export was stopped: run it again")),
        }
    }
}

/// The fake's reply to `op`.
fn answer(op: &Op) -> Result<Reply, Error> {
    match op {
        Op::MakePrimitive(primitive) => Ok(Reply::Shape(Symbolic::primitive(*primitive).shape())),
        Op::Translate { shape, offset } => {
            let made = Symbolic::read(shape)?;
            let counts = made.counts();
            // As the kernel reports a move: each element modified into its own number (a
            // moved element isn't the same sub-shape), or kept by a move of nothing.
            let fates = if nothing(offset) {
                kept(counts, ElementCounts::default())
            } else {
                moved(counts)
            };
            let history = History {
                inputs: vec![fates],
                result: counts,
                ends: Ends::default(),
                topology: made.topology(),
                cells: Vec::new(),
            };
            let shape = made.moved(*offset).shape();
            Ok(Reply::Built(BuiltData { shape, history }))
        }
        Op::Boolean { op, base, tool } => {
            let (base, tool) = (Symbolic::read(base)?, Symbolic::read(tool)?);
            let (a, b) = (base.counts(), tool.counts());
            let made = Symbolic::boolean(*op, base, tool);
            let history = History {
                inputs: vec![kept(a, ElementCounts::default()), kept(b, a)],
                result: boolean_counts(*op, a, b),
                ends: Ends::default(),
                topology: made.topology(),
                cells: Vec::new(),
            };
            let shape = made.shape();
            Ok(Reply::Built(BuiltData { shape, history }))
        }
        Op::Copies {
            base,
            tool,
            op,
            placements,
            with_tool,
        } => copies(*op, base, tool, placements, *with_tool),
        Op::Fillet {
            shape,
            edges,
            radius,
        } => dressed(shape, edges, *radius, false),
        Op::ThickSolid {
            shape,
            faces,
            thickness,
            join,
        } => thick(shape, faces, *thickness, *join),
        Op::Loft {
            sections,
            ruled,
            closed,
        } => lofted(sections, *ruled, *closed),
        Op::Draft {
            shape,
            faces,
            angle,
            point,
            normal,
            pull,
        } => draft(shape, faces, *angle, *point, *normal, *pull),
        Op::Chamfer {
            shape, edges, size, ..
        } => match size {
            silico_protocol::ChamferSize::Equal { distance } => {
                dressed(shape, edges, *distance, true)
            }
            _ => Err(Error::new(
                ErrorCode::Internal,
                "the fake kernel chamfers by one distance only",
            )
            .with_suggestion("run this test on a real kernel worker")),
        },
        Op::MakeFaces(regions) => {
            // The request was checked when it was made; checked again, as the worker does.
            if let Err(invalid) = regions.check() {
                return Err(crate::kernel::faces_refused(invalid));
            }
            let layout = FacesLayout::of(regions);
            let kept_as = |numbers: &[u32]| -> Vec<ElementFate> {
                numbers
                    .iter()
                    .map(|&n| ElementFate {
                        kept: Some(n),
                        ..ElementFate::default()
                    })
                    .collect()
            };
            let curves: Vec<u32> = (1..=layout.counts.edges).collect();
            let history = History {
                inputs: vec![InputHistory {
                    faces: Vec::new(),
                    edges: kept_as(&curves),
                    vertices: kept_as(&layout.points),
                }],
                result: layout.counts,
                ends: Ends::default(),
                topology: layout.topology,
                cells: Vec::new(),
            };
            let shape = Symbolic::faces(regions).shape();
            Ok(Reply::Built(BuiltData { shape, history }))
        }
        Op::Prism {
            faces,
            start,
            vector,
        } => swept(
            faces,
            Sweep::Prism {
                start: *start,
                vector: *vector,
            },
        ),
        Op::PrismThroughAll {
            faces,
            base,
            direction,
        } => {
            // As the kernel: the faces, and the direction out of their plane, first; then
            // sized by the protocol's rule from the fake's boxes of the base and the faces,
            // and a length that makes no prism the rules admit is the base's doing.
            let regions = swept_faces(faces)?;
            flat_check(
                "PrismThroughAll",
                silico_protocol::check_leaves_plane(
                    "direction",
                    regions.plane.normal(),
                    *direction,
                ),
                "direction",
            )?;
            let [low, high] = Symbolic::read(base)?.summary().bounds.unwrap_or_default();
            let [f_low, f_high] = Symbolic::read(faces)?.summary().bounds.unwrap_or_default();
            let around = [
                [0, 1, 2].map(|k| low[k].min(f_low[k])),
                [0, 1, 2].map(|k| high[k].max(f_high[k])),
            ];
            let length = silico_protocol::through_all_length(around)
                .map_err(|invalid| crate::kernel::refused("through-all prism", None, invalid))?;
            let vector = direction.map(|c| c * length);
            silico_protocol::check_prism([0.0; 3], vector).map_err(|invalid| {
                crate::kernel::refused(
                    "through-all prism",
                    None,
                    silico_protocol::InvalidParameter {
                        parameter: "base",
                        message: invalid.message,
                    },
                )
            })?;
            swept(
                faces,
                Sweep::Prism {
                    start: [0.0; 3],
                    vector,
                },
            )
        }
        Op::Sweep {
            faces,
            path,
            orientation,
            placement,
        } => along(faces, path, *orientation, *placement),
        Op::Revolution {
            faces,
            axis,
            start,
            angle,
        } => swept(
            faces,
            Sweep::Revolution {
                axis: *axis,
                start: *start,
                angle: *angle,
            },
        ),
        Op::HelixSweep {
            faces,
            axis,
            pitch,
            whole,
            part,
            hand,
            reversed,
        } => {
            // The values checked again, as the worker does.
            silico_protocol::check_helix(axis.origin, axis.direction, *pitch, *whole, *part)
                .map_err(|invalid| crate::kernel::refused("helix", None, invalid))?;
            swept(
                faces,
                Sweep::Helix {
                    axis: *axis,
                    pitch: *pitch,
                    whole: *whole,
                    part: *part,
                    hand: *hand,
                    reversed: *reversed,
                },
            )
        }
        Op::Summarize { shape } => Ok(Reply::Summary(Symbolic::read(shape)?.summary())),
        Op::Tessellate {
            shape,
            deflection,
            at_least_the_floor,
        } => fake_mesh(&Symbolic::read(shape)?, *deflection, *at_least_the_floor),
        // The fake's solids are their boxes: a point is inside one if it's strictly within
        // its box, on it if it's on the box's boundary.
        Op::Classify { shape, point } => {
            if let Err(invalid) = silico_protocol::check_classify_point(*point) {
                return Err(Error::new(ErrorCode::InvalidInput, invalid.message)
                    .with_parameter(invalid.parameter)
                    .with_suggestion("change the value the message names"));
            }
            let place = match Symbolic::read(shape)?.summary().bounds {
                Some([low, high]) if (0..3).all(|k| low[k] < point[k] && point[k] < high[k]) => {
                    PointPlace::Inside
                }
                Some([low, high]) if (0..3).all(|k| low[k] <= point[k] && point[k] <= high[k]) => {
                    PointPlace::OnBoundary
                }
                _ => PointPlace::Outside,
            };
            Ok(Reply::Classified { place })
        }
        Op::Describe {
            shape,
            kind,
            first,
            count,
        } => described(&Symbolic::read(shape)?.counts(), *kind, *first, *count),
        Op::DescribeAll { shape } => described_all(&Symbolic::read(shape)?.counts()),
        Op::Distance {
            shape,
            first,
            other,
            second,
        } => {
            let first_counts = Symbolic::read(shape)?.counts();
            let second_counts = match other {
                Some(other) => Symbolic::read(other)?.counts(),
                None => first_counts,
            };
            distance(&first_counts, *first, &second_counts, *second)
        }
        Op::PointDistance {
            shape,
            element,
            point,
        } => point_distance(&Symbolic::read(shape)?.counts(), *element, *point),
        Op::EdgeSides { shape, edge, point } => {
            let made = Symbolic::read(shape)?;
            let faces = made.topology().face_edges;
            edge_sides(&faces, made.counts().edges, *edge, *point)
        }
        Op::Echo { data } => Ok(Reply::Echo { data: data.clone() }),
        Op::ExportStep(export) => step_file(export),
        other => Err(Error::new(
            ErrorCode::Internal,
            format!("the fake kernel doesn't do {}", other.name()),
        )
        .with_suggestion("run this test on a real kernel worker")),
    }
}

/// The fake's STEP file of `export`: a text saying what was asked, line by line (the
/// header's file name; the assembly, if there are two or more parts; each part's product id,
/// name, and how the fake made its shape), so a test reads what the core sent; no face
/// left out, nothing dropped (neither faces nor their bounds counted).
fn step_file(export: &silico_protocol::ExportStep) -> Result<Reply, Error> {
    let mut text = format!("FAKE STEP\nFILE_NAME('{}')\n", export.file_name);
    if export.parts.len() > 1 {
        text.push_str(&format!("ASSEMBLY('{}')\n", export.assembly));
    }
    for part in &export.parts {
        let made = Symbolic::read(&part.shape)?;
        text.push_str(&format!(
            "PRODUCT('{}','{}') {}\n",
            part.id,
            part.name,
            made.describe()
        ));
    }
    Ok(Reply::StepFile(Box::new(silico_protocol::StepFile {
        step: Blob::inline(text.into_bytes()),
        left_out: vec![Vec::new(); export.parts.len()],
        unwritten: Vec::new(),
        faces: silico_protocol::StepCount {
            expected: 0,
            written: 0,
        },
        bounds: silico_protocol::StepCount {
            expected: 0,
            written: 0,
        },
    })))
}

/// The fake's display mesh of `made`, as the kernel's is checked: a triangle for each face,
/// a two-point polyline for each edge, and a point for each vertex, all on its box's corners (a mesh that holds
/// together, for the core's render, not one of the shape), at `deflection`. Its floor is
/// the kernel's rule, `mesh_floor`, on the fake's box.
/// Under it, refused as the kernel refuses, or with `at_least_the_floor` meshed at it and
/// said.
fn fake_mesh(made: &Symbolic, deflection: f64, at_least_the_floor: bool) -> Result<Reply, Error> {
    if !(deflection.is_finite() && deflection > 0.0) {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!("deflection {deflection} must be finite and positive"),
        )
        .with_parameter("deflection")
        .with_suggestion("change the value the message names"));
    }
    let summary = made.summary();
    let [low, high] = summary.bounds.unwrap_or([[0.0; 3]; 2]);
    let diagonal = (0..3)
        .map(|k| (high[k] - low[k]) * (high[k] - low[k]))
        .sum::<f64>()
        .sqrt();
    let floor = silico_protocol::mesh_floor(diagonal);
    let used = if deflection >= floor {
        deflection
    } else if at_least_the_floor {
        floor
    } else {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!("deflection {deflection} is finer than the shape's floor, {floor}"),
        )
        .with_parameter("deflection")
        .with_suggestion("ask for a coarser deflection"));
    };
    let corners = [low, [high[0], low[1], low[2]], [low[0], high[1], high[2]]];
    let faces = usize::try_from(summary.faces).unwrap_or(0);
    let edges = usize::try_from(summary.edges).unwrap_or(0);
    let vertices = usize::try_from(summary.vertices).unwrap_or(0);
    let mesh = silico_protocol::Mesh {
        positions: corners.to_vec(),
        normals: vec![[0.0, 0.0, 1.0]; 3],
        triangles: vec![[0, 1, 2]; faces],
        face_triangles: vec![1; faces],
        edge_points: (0..edges).flat_map(|_| [low, high]).collect(),
        edge_point_counts: vec![2; edges],
        vertex_points: vec![high; vertices],
        valid: None,
    };
    Ok(match at_least_the_floor {
        true => Reply::MeshAt(silico_protocol::MeshAt {
            mesh,
            deflection: used,
        }),
        false => Reply::Mesh(mesh),
    })
}

/// The fake's distance between `first`, of a shape whose counts are `first_counts`, and
/// `second`, of one whose counts are `second_counts`: each element at (n, 0, 0), its number
/// `n`, as its description has a face's centre and a vertex (`described`), so the distance
/// is how far apart the numbers are, met there, once. An element the shape hasn't is
/// refused, naming `first` or `second`, as a worker refuses it, in the same words.
fn distance(
    first_counts: &ElementCounts,
    first: ElementRef,
    second_counts: &ElementCounts,
    second: ElementRef,
) -> Result<Reply, Error> {
    // As a worker refuses them, worded as the worker client words a worker's refusal.
    let refused = |refusal| {
        Err(crate::worker::failure_error(
            "Distance",
            silico_protocol::Failure::new(refusal),
        ))
    };
    if let Err(refusal) = silico_protocol::check_distance(first, second) {
        return refused(refusal);
    }
    for (element, counts, parameter) in [
        (first, first_counts, "first"),
        (second, second_counts, "second"),
    ] {
        let count = counts.of(element.kind);
        if element.index > count {
            return refused(silico_protocol::Refusal::ElementMissing {
                parameter: parameter.to_owned(),
                element,
                count,
            });
        }
    }
    let at = |element: ElementRef| [f64::from(element.index), 0.0, 0.0];
    Ok(Reply::Distance(silico_protocol::Distance {
        distance: (f64::from(first.index) - f64::from(second.index)).abs(),
        from: at(first),
        to: at(second),
        solutions: 1,
    }))
}

/// The fake's distance from `point` to `element`, of a shape whose counts are `counts`: the
/// element at (n, 0, 0), its number `n`, as [`distance`] places it, so the distance is the
/// point's from there, met there, once. Refused as a worker refuses it, in the same words.
fn point_distance(
    counts: &ElementCounts,
    element: ElementRef,
    point: [f64; 3],
) -> Result<Reply, Error> {
    let refused = |refusal| {
        Err(crate::worker::failure_error(
            "PointDistance",
            silico_protocol::Failure::new(refusal),
        ))
    };
    if let Err(refusal) = silico_protocol::check_point_distance(element, point) {
        return refused(refusal);
    }
    let count = counts.of(element.kind);
    if element.index > count {
        return refused(silico_protocol::Refusal::ElementMissing {
            parameter: "element".to_owned(),
            element,
            count,
        });
    }
    let at = [f64::from(element.index), 0.0, 0.0];
    let d = sub(point, at);
    Ok(Reply::Distance(silico_protocol::Distance {
        distance: dot(d, d).sqrt(),
        from: point,
        to: at,
        solutions: 1,
    }))
}

/// The fake's sides of the edge numbered `edge` at `point`, of a shape of `count` edges whose
/// faces have the edges `faces` lists: the edge runs from (n, 0, 0) to (n, 1, 0), its number
/// `n`, as its description has it (`described`). An edge two faces have is a box's outer
/// edge, the first face up its top and the second its side, 90° inside; one that's one face's
/// alone is taken for a seam in a flat face (a sphere's pole too, which the fake doesn't tell
/// apart). An edge on no face or on more than two, one the shape hasn't, and a point off the
/// edge are refused as a worker refuses them, in the same words.
fn edge_sides(faces: &[Vec<u32>], count: u32, edge: u32, point: [f64; 3]) -> Result<Reply, Error> {
    use silico_protocol::{EdgeSide, EdgeSides, LENGTH_TOLERANCE, Refusal, SidesTrouble};
    let refused = |refusal| {
        Err(crate::worker::failure_error(
            "EdgeSides",
            silico_protocol::Failure::new(refusal),
        ))
    };
    if let Err(refusal) = silico_protocol::check_edge_sides(edge, point) {
        return refused(refusal);
    }
    if edge > count {
        return refused(Refusal::ElementMissing {
            parameter: "edge".to_owned(),
            element: ElementRef::edge(edge),
            count,
        });
    }
    let at = [f64::from(edge), point[1].clamp(0.0, 1.0), 0.0];
    let off = sub(point, at);
    let distance = dot(off, off).sqrt();
    if distance > LENGTH_TOLERANCE {
        return refused(Refusal::EdgeSidesRefused {
            edge,
            trouble: SidesTrouble::Off {
                distance,
                tolerance: LENGTH_TOLERANCE,
                vertex_tolerance: LENGTH_TOLERANCE,
            },
        });
    }
    let on: Vec<u32> = (1u32..)
        .zip(faces)
        .filter(|(_, edges)| edges.contains(&edge))
        .map(|(face, _)| face)
        .collect();
    let (x, up) = ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let (back, down) = ([-1.0, 0.0, 0.0], [0.0, 0.0, -1.0]);
    let side = |face, normal, into| EdgeSide { face, normal, into };
    let sides = match on[..] {
        [face] => [side(face, up, back), side(face, up, x)],
        [top, beside] => [side(top, up, back), side(beside, x, down)],
        _ => {
            let sides = u32::try_from(on.len()).unwrap_or(u32::MAX);
            return refused(Refusal::EdgeSidesRefused {
                edge,
                trouble: SidesTrouble::NotTwo { sides },
            });
        }
    };
    Ok(Reply::EdgeSides(EdgeSides { at, sides }))
}

/// Every element of a shape of `counts` described ([`Op::DescribeAll`]), each as
/// [`described`] describes it; refused past a batch in all, as a worker refuses it: as its
/// fault (`internal`).
fn described_all(counts: &ElementCounts) -> Result<Reply, Error> {
    let all = u64::from(counts.faces) + u64::from(counts.edges) + u64::from(counts.vertices);
    if all > u64::from(DESCRIBE_BATCH) {
        return Err(Error::new(
            ErrorCode::Internal,
            format!(
                "the fake kernel describes at most {DESCRIBE_BATCH} elements at once, not {all}"
            ),
        ));
    }
    described_all_any_size(counts)
}

/// [`described_all`] of a shape of any size.
fn described_all_any_size(counts: &ElementCounts) -> Result<Reply, Error> {
    let of = |kind, count| match described(counts, kind, 1, count)? {
        Reply::Described { description, .. } => Ok(description),
        other => Err(Error::new(
            ErrorCode::Internal,
            format!("the fake kernel described with a {} reply", other.kind()),
        )),
    };
    Ok(Reply::DescribedAll(Description {
        faces: of(ElementKind::Face, counts.faces)?.faces,
        edges: of(ElementKind::Edge, counts.edges)?.edges,
        vertices: of(ElementKind::Vertex, counts.vertices)?.vertices,
    }))
}

/// The fake's description of a shape whose counts are `counts`: its `kind`'s elements from
/// `first`, `count` of them or as many as there are, each standing for its number `n` alone
/// (a face of type other, area 1, centred at (n, 0, 0); an edge of type other from (n, 0,
/// 0) to (n, 1, 0), 1 long; a vertex at (n, 0, 0)), and the kind's total. Enough for a
/// test of what's done with a description; a real worker's geometry is tested on a real
/// worker.
fn described(
    counts: &ElementCounts,
    kind: ElementKind,
    first: u32,
    count: u32,
) -> Result<Reply, Error> {
    let total = match kind {
        ElementKind::Face => counts.faces,
        ElementKind::Edge => counts.edges,
        ElementKind::Vertex => counts.vertices,
        ElementKind::Solid => {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                "the fake kernel describes faces, edges, and vertices, not solids",
            ));
        }
    };
    let numbers = first..=total.min(first.saturating_add(count).saturating_sub(1));
    let at = |n: u32, y: f64| [f64::from(n), y, 0.0];
    let mut description = Description {
        faces: Vec::new(),
        edges: Vec::new(),
        vertices: Vec::new(),
    };
    for n in numbers {
        match kind {
            ElementKind::Face => description.faces.push(FaceDescription {
                surface: Surface::Other,
                area: 1.0,
                centroid: at(n, 0.0),
                orientation: silico_protocol::FaceOrientation::Forward,
            }),
            ElementKind::Edge => description.edges.push(EdgeDescription {
                curve: EdgeCurve::Other,
                length: 1.0,
                start: at(n, 0.0),
                end: at(n, 1.0),
                middle: at(n, 0.5),
            }),
            ElementKind::Vertex | ElementKind::Solid => description.vertices.push(at(n, 0.0)),
        }
    }
    Ok(Reply::Described { total, description })
}

/// The fake's sweep of `faces`, which must be faces a fake kernel made from regions, as the
/// kernel refuses a shape that isn't faces.
fn swept(faces: &ShapeData, sweep: Sweep) -> Result<Reply, Error> {
    let regions = swept_faces(faces)?;
    let normal = regions.plane.normal();
    match sweep {
        Sweep::Prism { vector, .. } => flat_check(
            "Prism",
            silico_protocol::check_leaves_plane("vector", normal, vector),
            "vector",
        )?,
        Sweep::Revolution { axis, .. } => flat_check(
            "Revolution",
            silico_protocol::check_axis_in_plane(normal, axis.direction),
            "axis",
        )?,
        // The kernel refuses a helix it can't build (several faces, too many edges or side
        // faces, an axis out of their plane, too steep) as a value it can't take.
        Sweep::Helix { .. } => {
            if let Some(invalid) = helix_refused(&regions, &sweep) {
                return Err(crate::worker::failure_error(
                    "HelixSweep",
                    silico_protocol::Failure::new(silico_protocol::Refusal::InvalidParameter {
                        parameter: invalid.parameter.to_owned(),
                        message: invalid.message,
                    }),
                ));
            }
        }
    }
    let made = Symbolic::read(faces)?;
    let layout = FacesLayout::of(&regions);
    let numbers = sweep.numbering(&layout);
    let history = History {
        inputs: vec![numbers.fates()],
        result: numbers.counts(),
        ends: Ends::default(),
        topology: numbers.topology(&layout),
        cells: Vec::new(),
    };
    let Symbolic(mut steps) = made;
    steps.push(Step::Sweep { input: 0, sweep });
    Ok(Reply::Built(BuiltData {
        shape: Symbolic(steps).shape(),
        history,
    }))
}

/// The regions of `faces`, if they're faces a fake kernel made from regions, as the kernel
/// refuses a shape that isn't faces.
fn swept_faces(faces: &ShapeData) -> Result<FaceRegions, Error> {
    let made = Symbolic::read(faces)?;
    match made.0.as_slice() {
        [Step::Faces(regions)] => Ok(regions.as_ref().clone()),
        _ => Err(Error::new(
            ErrorCode::InvalidInput,
            format!("a sweep takes a profile's faces, got {}", made.describe()),
        )
        .with_parameter("faces")
        .with_suggestion("sweep the faces the kernel made of a profile")),
    }
}

/// A sweep the plane checks refuse, as the kernel refuses it: its `Refusal::SweepFlat`,
/// worded by the same path a worker's reply takes (`worker::failure_error`), so the two
/// can't drift.
fn flat_check(
    op: &str,
    checked: Result<(), silico_protocol::InvalidParameter>,
    parameter: &str,
) -> Result<(), Error> {
    checked.map_err(|invalid| {
        crate::worker::failure_error(
            op,
            silico_protocol::Failure::new(silico_protocol::Refusal::SweepFlat {
                parameter: parameter.to_owned(),
                message: invalid.message,
            }),
        )
    })
}

/// What the kernel refuses of `sweep`, if it's a helix, of `regions`' faces, as the kernel
/// checks it before OCCT: one face, at most `MAX_HELIX_PROFILE_EDGES` edges and
/// `MAX_HELIX_SIDES` side faces, an axis in their plane, and no steeper than
/// `MAX_HELIX_STEEPNESS`, the radius measured from the faces' box centre along the direction
/// the helix starts in, as the kernel measures it.
fn helix_refused(
    regions: &FaceRegions,
    sweep: &Sweep,
) -> Option<silico_protocol::InvalidParameter> {
    let Sweep::Helix {
        axis,
        pitch,
        whole,
        part,
        ..
    } = *sweep
    else {
        return None;
    };
    if regions.regions.len() != 1 {
        return Some(silico_protocol::InvalidParameter {
            parameter: "faces",
            message: format!("a helix sweeps one face, got {}", regions.regions.len()),
        });
    }
    let normal = regions.plane.normal();
    let edges = FacesLayout::of(regions).counts.edges;
    let [low, high] = Measured::faces(regions).bounds;
    let from = [0, 1, 2].map(|k| (low[k] + high[k]) / 2.0 - axis.origin[k]);
    let d = axis.direction;
    let start = cross(d, normal);
    let plane = regions.plane.origin();
    let off_plane = dot(sub(axis.origin, plane), normal).abs();
    silico_protocol::check_helix_sides(edges, helix_turns(whole, part))
        .and_then(|()| silico_protocol::check_helix_axis_in_plane(normal, d))
        .and_then(|()| silico_protocol::check_helix_axis_point(off_plane))
        .and_then(|()| silico_protocol::check_helix_steepness(pitch, dot(from, start).abs()))
        .err()
}

/// A sweep of faces, as the fake keeps it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Sweep {
    Prism {
        start: [f64; 3],
        vector: [f64; 3],
    },
    Revolution {
        axis: Axis,
        start: f64,
        angle: f64,
    },
    Helix {
        axis: Axis,
        pitch: f64,
        whole: u32,
        part: f64,
        hand: Hand,
        reversed: bool,
    },
}

impl Sweep {
    /// How it numbers its result, from its faces' layout.
    fn numbering(&self, layout: &FacesLayout) -> Numbering {
        match *self {
            Sweep::Prism { .. } => Numbering::Sweep(SweepNumbers::of(layout, SweepKind::Prism)),
            Sweep::Revolution { angle, .. } => {
                Numbering::Sweep(SweepNumbers::of(layout, SweepKind::of_turn(angle)))
            }
            Sweep::Helix { whole, part, .. } => {
                Numbering::Helix(HelixNumbers::of(layout, helix_turns(whole, part)))
            }
        }
    }

    /// Whether the kernel's rules accept its values.
    fn checked(&self) -> bool {
        match *self {
            Sweep::Prism { start, vector } => silico_protocol::check_prism(start, vector).is_ok(),
            Sweep::Revolution { axis, start, angle } => {
                silico_protocol::check_revolution(axis.origin, axis.direction, start, angle).is_ok()
            }
            Sweep::Helix {
                axis,
                pitch,
                whole,
                part,
                ..
            } => silico_protocol::check_helix(axis.origin, axis.direction, pitch, whole, part)
                .is_ok(),
        }
    }

    /// Whether it sweeps faces whose plane's normal is `normal` into something with a
    /// volume, by the kernel's plane checks: a prism out of the plane, a turn about an axis
    /// in it.
    fn leaves(&self, normal: [f64; 3]) -> bool {
        match *self {
            Sweep::Prism { vector, .. } => {
                silico_protocol::check_leaves_plane("vector", normal, vector).is_ok()
            }
            Sweep::Revolution { axis, .. } => {
                silico_protocol::check_axis_in_plane(normal, axis.direction).is_ok()
            }
            Sweep::Helix { axis, .. } => {
                silico_protocol::check_helix_axis_in_plane(normal, axis.direction).is_ok()
            }
        }
    }

    /// Whether it sweeps `regions`' faces, as the kernel's checks have it: out of their plane
    /// ([`Sweep::leaves`]), and a helix one face only.
    fn sweeps(&self, regions: &FaceRegions) -> bool {
        self.leaves(regions.plane.normal()) && helix_refused(regions, self).is_none()
    }

    /// Its values, in the order a shape's bytes write them.
    fn values(&self) -> Vec<f64> {
        match *self {
            Sweep::Prism { start, vector } => start.into_iter().chain(vector).collect(),
            Sweep::Revolution { axis, start, angle } => axis
                .origin
                .into_iter()
                .chain(axis.direction)
                .chain([start, angle])
                .collect(),
            Sweep::Helix {
                axis,
                pitch,
                whole,
                part,
                hand,
                reversed,
            } => axis
                .origin
                .into_iter()
                .chain(axis.direction)
                .chain([
                    pitch,
                    f64::from(whole),
                    // A part of −0 is no part, as the kernel builds it: the same bytes as 0.
                    part + 0.0,
                    f64::from(u8::from(hand == Hand::Left)),
                    f64::from(u8::from(reversed)),
                ])
                .collect(),
        }
    }

    fn word(&self) -> &'static str {
        match self {
            Sweep::Prism { .. } => "prism",
            Sweep::Revolution { .. } => "revolution",
            Sweep::Helix { .. } => "helix",
        }
    }

    fn parse(word: &str, v: &[f64]) -> Option<Self> {
        let sweep = match (word, v) {
            ("prism", &[sx, sy, sz, vx, vy, vz]) => Sweep::Prism {
                start: [sx, sy, sz],
                vector: [vx, vy, vz],
            },
            ("revolution", &[ox, oy, oz, dx, dy, dz, start, angle]) => Sweep::Revolution {
                axis: Axis {
                    origin: [ox, oy, oz],
                    direction: [dx, dy, dz],
                },
                start,
                angle,
            },
            ("helix", &[ox, oy, oz, dx, dy, dz, pitch, whole, part, left, reversed]) => {
                Sweep::Helix {
                    axis: Axis {
                        origin: [ox, oy, oz],
                        direction: [dx, dy, dz],
                    },
                    pitch,
                    whole: exact_u32(whole)?,
                    part,
                    hand: if flag(left)? { Hand::Left } else { Hand::Right },
                    reversed: flag(reversed)?,
                }
            }
            _ => return None,
        };
        sweep.checked().then_some(sweep)
    }
}

/// A whole number written as a shape's value, as a `u32`: none for one that isn't exactly
/// one.
fn exact_u32(value: f64) -> Option<u32> {
    let whole = value as u32;
    (f64::from(whole) == value).then_some(whole)
}

/// A flag written as a shape's value, 0 or 1.
fn flag(value: f64) -> Option<bool> {
    if value == 0.0 {
        Some(false)
    } else if value == 1.0 {
        Some(true)
    } else {
        None
    }
}

/// How a sweep's result is numbered: a prism's or a revolution's, or a helix's.
enum Numbering {
    Sweep(SweepNumbers),
    Helix(HelixNumbers),
}

impl Numbering {
    fn counts(&self) -> ElementCounts {
        match self {
            Numbering::Sweep(numbers) => numbers.counts,
            Numbering::Helix(numbers) => numbers.counts(),
        }
    }

    fn fates(&self) -> InputHistory {
        match self {
            Numbering::Sweep(numbers) => numbers.fates(),
            Numbering::Helix(numbers) => numbers.fates(),
        }
    }

    fn topology(&self, layout: &FacesLayout) -> Topology {
        match self {
            Numbering::Sweep(numbers) => numbers.topology(layout),
            Numbering::Helix(numbers) => numbers.topology(layout),
        }
    }
}

/// How the fake numbers a helix's result, of T turns, from its one face's E edges and V
/// vertices, as `History::helix_fault` has its history once paired: the worker's raw form
/// ([`HelixNumbers::fates`]) is what the fake replies, and its pairs ([`HelixNumbers::paired`])
/// are the tests' own account of what the core's pairing must give. Edge i's side face in turn t is face
/// (t − 1)·E + i, then the start face E·T + 1 and the end face E·T + 2; edge i where turn b
/// ends (b from 0, the start) is edge b·E + i, and vertex j's side edge in turn t is edge
/// E·(T + 1) + (t − 1)·V + j; vertex j where turn b ends is vertex b·V + j; the one solid 1.
struct HelixNumbers {
    turns: u32,
    edges: u32,
    vertices: u32,
}

impl HelixNumbers {
    fn of(layout: &FacesLayout, turns: u32) -> Self {
        Self {
            turns,
            edges: layout.counts.edges,
            vertices: layout.counts.vertices,
        }
    }

    fn counts(&self) -> ElementCounts {
        let (e, v, t) = (self.edges, self.vertices, self.turns);
        ElementCounts {
            faces: e.saturating_mul(t).saturating_add(2),
            edges: e
                .saturating_mul(t.saturating_add(1))
                .saturating_add(v.saturating_mul(t)),
            vertices: v.saturating_mul(t.saturating_add(1)),
            solids: 1,
        }
    }

    /// Edge i where turn b ends (b 0 the start).
    fn bound(&self, b: u32, i: u32) -> u32 {
        b * self.edges + i
    }

    /// Vertex j's side edge in turn t.
    fn side_edge(&self, t: u32, j: u32) -> u32 {
        self.edges * (self.turns + 1) + (t - 1) * self.vertices + j
    }

    /// Vertex j where turn b ends (b 0 the start).
    fn vertex(&self, b: u32, j: u32) -> u32 {
        b * self.vertices + j
    }

    /// The history the worker reports, its raw form (`History::paired_helix`): the face's
    /// first and last faces and its solid, each edge's side face in each turn, and each
    /// vertex's start; the rest the core pairs from the topology.
    fn fates(&self) -> InputHistory {
        let mut raw = self.paired();
        for fate in &mut raw.edges {
            fate.modified.clear();
            fate.generated
                .retain(|r| r.element.kind == ElementKind::Face);
        }
        for fate in &mut raw.vertices {
            fate.generated.clear();
        }
        raw
    }

    /// The history paired, by the numbering above.
    fn paired(&self) -> InputHistory {
        let (e, t) = (self.edges, self.turns);
        let r = |kind, index, position| Reported {
            element: ElementRef { kind, index },
            position,
        };
        let fate = |start: Reported, mut generated: Vec<Reported>| {
            generated.sort();
            ElementFate {
                kept: None,
                modified: vec![start],
                generated,
            }
        };
        use ElementKind::{Edge, Face, Solid, Vertex};
        InputHistory {
            faces: vec![fate(
                r(Face, e * t + 1, 1),
                vec![r(Face, e * t + 2, t), r(Solid, 1, 1)],
            )],
            edges: (1..=e)
                .map(|i| {
                    fate(
                        r(Edge, i, 1),
                        (1..=t)
                            .flat_map(|turn| {
                                [
                                    r(Edge, self.bound(turn, i), turn),
                                    r(Face, (turn - 1) * e + i, turn),
                                ]
                            })
                            .collect(),
                    )
                })
                .collect(),
            vertices: (1..=self.vertices)
                .map(|j| {
                    fate(
                        r(Vertex, j, 1),
                        (1..=t)
                            .flat_map(|turn| {
                                [
                                    r(Vertex, self.vertex(turn, j), turn),
                                    r(Edge, self.side_edge(turn, j), turn),
                                ]
                            })
                            .collect(),
                    )
                })
                .collect(),
        }
    }

    /// How the result's elements bound each other, by the numbering above, from the face's.
    fn topology(&self, layout: &FacesLayout) -> Topology {
        let (e, t) = (self.edges, self.turns);
        let sorted = |mut list: Vec<u32>| {
            list.sort_unstable();
            list
        };
        let input = &layout.topology;
        let mut topology = Topology::default();
        // Edge i's side face in turn t: its edge where the turn before ends and where this
        // one does, and its vertices' side edges in the turn.
        for turn in 1..=t {
            for (i, ends) in (1u32..).zip(&input.edge_vertices) {
                let edges: Vec<u32> = [self.bound(turn - 1, i), self.bound(turn, i)]
                    .into_iter()
                    .chain(ends.iter().map(|&j| self.side_edge(turn, j)))
                    .collect();
                topology.outer_edges.push(sorted(edges.clone()));
                topology.face_edges.push(edges);
            }
        }
        // The start face and the end face: the face's own edges where the helix starts and
        // where it ends.
        for b in [0, t] {
            for (all, outer) in input.face_edges.iter().zip(&input.outer_edges) {
                topology
                    .face_edges
                    .push(all.iter().map(|&i| self.bound(b, i)).collect());
                topology
                    .outer_edges
                    .push(sorted(outer.iter().map(|&i| self.bound(b, i)).collect()));
            }
        }
        for b in 0..=t {
            topology.edge_vertices.extend(
                input
                    .edge_vertices
                    .iter()
                    .map(|ends| ends.iter().map(|&j| self.vertex(b, j)).collect()),
            );
        }
        for turn in 1..=t {
            topology.edge_vertices.extend(
                (1..=self.vertices).map(|j| vec![self.vertex(turn - 1, j), self.vertex(turn, j)]),
            );
        }
        topology.solid_faces = vec![(1..=e * t + 2).collect()];
        topology
    }
}

/// How the fake numbers a sweep's result, from its faces' F faces, E edges, and V vertices.
/// A prism or a turn: side faces 1..=E (edge i's is face i), then the start faces, then the
/// end faces; start edges 1..=E, end edges E+1..=2E, side edges after them (vertex j's is
/// 2E + j); start vertices 1..=V, end vertices V+1..=2V; face k's solid k. A whole turn:
/// faces 1..=E (edge i's), seams 1..=E (edge i's start and end), circles E+1..=E+V (vertex
/// j's side), vertices 1..=V (each vertex its own start and end).
struct SweepNumbers {
    whole: bool,
    faces: u32,
    edges: u32,
    vertices: u32,
    counts: ElementCounts,
}

impl SweepNumbers {
    fn of(layout: &FacesLayout, kind: SweepKind) -> Self {
        let ElementCounts {
            faces: f,
            edges: e,
            vertices: v,
            ..
        } = layout.counts;
        let whole = kind == SweepKind::WholeTurn;
        let counts = if whole {
            ElementCounts {
                faces: e,
                edges: e.saturating_add(v),
                vertices: v,
                solids: f,
            }
        } else {
            ElementCounts {
                faces: f.saturating_mul(2).saturating_add(e),
                edges: e.saturating_mul(2).saturating_add(v),
                vertices: v.saturating_mul(2),
                solids: f,
            }
        };
        Self {
            whole,
            faces: f,
            edges: e,
            vertices: v,
            counts,
        }
    }

    fn fates(&self) -> InputHistory {
        let (f, e, v) = (self.faces, self.edges, self.vertices);
        let r = |kind, index| Reported {
            element: ElementRef { kind, index },
            position: 1,
        };
        let fate = |start: Option<Reported>, mut generated: Vec<Reported>| {
            generated.sort();
            ElementFate {
                kept: None,
                modified: start.into_iter().collect(),
                generated,
            }
        };
        use ElementKind::{Edge, Face, Solid, Vertex};
        if self.whole {
            return InputHistory {
                faces: (1..=f).map(|_| ElementFate::default()).collect(),
                edges: (1..=e)
                    .map(|i| fate(Some(r(Edge, i)), vec![r(Edge, i), r(Face, i)]))
                    .collect(),
                vertices: (1..=v)
                    .map(|j| fate(Some(r(Vertex, j)), vec![r(Vertex, j), r(Edge, e + j)]))
                    .collect(),
            };
        }
        InputHistory {
            faces: (1..=f)
                .map(|k| fate(Some(r(Face, e + k)), vec![r(Face, e + f + k), r(Solid, k)]))
                .collect(),
            edges: (1..=e)
                .map(|i| fate(Some(r(Edge, i)), vec![r(Edge, e + i), r(Face, i)]))
                .collect(),
            vertices: (1..=v)
                .map(|j| {
                    fate(
                        Some(r(Vertex, j)),
                        vec![r(Vertex, v + j), r(Edge, 2 * e + j)],
                    )
                })
                .collect(),
        }
    }

    /// How the result's elements bound each other, by the numbering above, from the faces'.
    fn topology(&self, layout: &FacesLayout) -> Topology {
        let (e, v) = (self.edges, self.vertices);
        let sorted = |mut list: Vec<u32>| {
            list.sort_unstable();
            list
        };
        let input = &layout.topology;
        let mut topology = Topology::default();
        // Each edge's face: its start and end (or its seam), and its vertices' sides.
        for (i, ends) in (1u32..).zip(&input.edge_vertices) {
            let sides = ends
                .iter()
                .map(|&j| if self.whole { e + j } else { 2 * e + j });
            let edges: Vec<u32> = if self.whole {
                std::iter::once(i).chain(sides).collect()
            } else {
                [i, e + i].into_iter().chain(sides).collect()
            };
            topology.outer_edges.push(sorted(edges.clone()));
            topology.face_edges.push(edges);
        }
        if !self.whole {
            for shift in [0, e] {
                for (all, outer) in input.face_edges.iter().zip(&input.outer_edges) {
                    topology
                        .face_edges
                        .push(all.iter().map(|&i| i + shift).collect());
                    topology
                        .outer_edges
                        .push(sorted(outer.iter().map(|&i| i + shift).collect()));
                }
            }
        }
        let shifted = |ends: &Vec<u32>, by: u32| ends.iter().map(|&j| j + by).collect();
        topology
            .edge_vertices
            .extend(input.edge_vertices.iter().map(|ends| shifted(ends, 0)));
        if !self.whole {
            topology
                .edge_vertices
                .extend(input.edge_vertices.iter().map(|ends| shifted(ends, v)));
        }
        let circle = |j: u32| if self.whole { vec![j] } else { vec![j, v + j] };
        topology.edge_vertices.extend((1..=v).map(circle));
        // Face k's solid: its edges' side faces, and its start and end faces (a whole turn's
        // none).
        let f = self.faces;
        for (k, edges) in (1u32..).zip(&input.face_edges) {
            let mut faces = edges.clone();
            if !self.whole {
                faces.extend([e + k, e + f + k]);
            }
            topology.solid_faces.push(sorted(faces));
        }
        topology
    }
}

/// The fake's sweep of `faces`, one face a fake kernel made from a region, along `path`,
/// refused as the kernel refuses it (its `Refusal`s, worded by the path a worker's reply
/// takes): values [`silico_protocol::check_sweep`] refuses, faces that aren't one face, a
/// profile of more edges or more side faces than the kernel builds
/// ([`silico_protocol::check_sweep_sides`]), and a result with no volume (the fake's
/// measures, [`Measured::along`]). The fake has no OCCT to ask where a loop goes, so it
/// places each at `placement`. Numbered as [`AlongNumbers`] says.
fn along(
    faces: &ShapeData,
    path: &SweepPath,
    orientation: SweepOrientation,
    placement: f64,
) -> Result<Reply, Error> {
    use silico_protocol::Refusal;
    let refused =
        |refusal| crate::worker::failure_error("Sweep", silico_protocol::Failure::new(refusal));
    if let Err(invalid) = silico_protocol::check_sweep(path, placement) {
        return Err(refused(Refusal::InvalidParameter {
            parameter: invalid.name(None),
            message: invalid.message,
        }));
    }
    let regions = swept_faces(faces)?;
    let [_] = regions.regions.as_slice() else {
        return Err(refused(Refusal::InvalidParameter {
            parameter: "faces".to_owned(),
            message: format!(
                "a sweep along a path takes one face, a profile's region, got {}",
                regions.regions.len()
            ),
        }));
    };
    let layout = FacesLayout::of(&regions);
    if let Err(invalid) = silico_protocol::check_sweep_sides(layout.counts.edges, path.curves.len())
    {
        return Err(refused(Refusal::InvalidParameter {
            parameter: invalid.name(None),
            message: invalid.message,
        }));
    }
    if Measured::along(&regions, path, orientation).volume == 0.0 {
        return Err(refused(Refusal::ResultInvalid {
            operation: silico_protocol::Operation::Sweep,
            edges: Vec::new(),
        }));
    }
    let numbers = AlongNumbers::of(&layout, path);
    let (inputs, ends) = numbers.raw();
    let history = History {
        inputs,
        result: numbers.counts(),
        ends,
        topology: numbers.topology(&layout),
        cells: Vec::new(),
    };
    let made = Symbolic(vec![
        Step::Faces(Box::new(regions)),
        Step::Along {
            input: 0,
            path: Box::new(path.clone()),
            orientation,
            placement,
        },
    ]);
    Ok(Reply::Built(BuiltData {
        shape: made.shape(),
        history,
    }))
}

/// How the fake numbers a sweep along a path's result, from its face's E edges and V
/// vertices and its path's C curves and P points (an open path's C + 1, a closed one's C; a
/// circle's one). Along curve c (from 1): the wall of edge e is face (c − 1)E + e, the rail of
/// vertex v edge (c − 1)V + v. At point k (from 0): the section of edge e is edge CV + kE + e,
/// and vertex v's is vertex kV + v. An open path's start face is CE + 1 and its end CE + 2;
/// its start and end are its points 0 and P − 1. The one solid is 1. Reported as the
/// kernel's worker reports them, OCCT's history alone ([`AlongNumbers::raw`]), which the
/// core pairs ([`History::paired_path_sweep`]) into what [`AlongNumbers::fates`] has, with
/// OCCT's positions: a profile element's along the path by curve, at a joint by the joint's
/// number along the path (a closed path's point k its k + 1), and at the ends 1; a path
/// element's by the profile element's number.
struct AlongNumbers {
    curves: u32,
    edges: u32,
    vertices: u32,
    closed: bool,
}

impl AlongNumbers {
    fn of(layout: &FacesLayout, path: &SweepPath) -> Self {
        Self {
            curves: u32::try_from(path.curves.len()).unwrap_or(u32::MAX),
            edges: layout.counts.edges,
            vertices: layout.counts.vertices,
            closed: path.is_closed(),
        }
    }

    fn points(&self) -> u32 {
        if self.closed {
            self.curves
        } else {
            self.curves.saturating_add(1)
        }
    }

    fn counts(&self) -> ElementCounts {
        let (c, e, v, p) = (self.curves, self.edges, self.vertices, self.points());
        let ends = if self.closed { 0 } else { 2 };
        ElementCounts {
            faces: c.saturating_mul(e).saturating_add(ends),
            edges: c.saturating_mul(v).saturating_add(p.saturating_mul(e)),
            vertices: p.saturating_mul(v),
            solids: 1,
        }
    }

    fn wall(&self, edge: u32, curve: u32) -> u32 {
        (curve - 1) * self.edges + edge
    }

    fn rail(&self, vertex: u32, curve: u32) -> u32 {
        (curve - 1) * self.vertices + vertex
    }

    fn section(&self, point: u32, edge: u32) -> u32 {
        self.curves * self.vertices + point * self.edges + edge
    }

    fn vertex(&self, point: u32, vertex: u32) -> u32 {
        point * self.vertices + vertex
    }

    /// The point curve c (from 1) ends at.
    fn end_of(&self, curve: u32) -> u32 {
        curve % self.points()
    }

    /// Whether point k is one of an open path's two ends.
    #[cfg(test)]
    fn is_end(&self, point: u32) -> bool {
        !self.closed && (point == 0 || point + 1 == self.points())
    }

    /// The position the core's pairing gives what lies at point k: an end's 1, a joint's its number
    /// along the path.
    #[cfg(test)]
    fn at(&self, point: u32) -> u32 {
        match (self.closed, self.is_end(point)) {
            (true, _) => point + 1,
            (false, true) => 1,
            (false, false) => point,
        }
    }

    /// The history as the kernel's worker reports it, OCCT's alone (its raw form,
    /// [`History::paired_path_sweep`]): the profile's face (input 0) reporting nothing, each
    /// profile edge generating its walls along curves 1 to C at positions 1 to C, each
    /// profile vertex its rails so, each path curve the walls along it at the positions of
    /// their edges, and each path point (an open path's ends too) its section edges at the
    /// positions of their edges; and an open path's start and end faces as the ends.
    fn raw(&self) -> (Vec<InputHistory>, Ends) {
        use ElementKind::{Edge, Face};
        let (c, e, v, p) = (self.curves, self.edges, self.vertices, self.points());
        let r = |kind, index, position| Reported {
            element: ElementRef { kind, index },
            position,
        };
        let fate = |mut generated: Vec<Reported>| {
            generated.sort();
            ElementFate {
                kept: None,
                modified: Vec::new(),
                generated,
            }
        };
        let profile = InputHistory {
            faces: vec![ElementFate::default()],
            edges: (1..=e)
                .map(|i| fate((1..=c).map(|k| r(Face, self.wall(i, k), k)).collect()))
                .collect(),
            vertices: (1..=v)
                .map(|j| fate((1..=c).map(|k| r(Edge, self.rail(j, k), k)).collect()))
                .collect(),
        };
        let path = InputHistory {
            faces: Vec::new(),
            edges: (1..=c)
                .map(|k| fate((1..=e).map(|i| r(Face, self.wall(i, k), i)).collect()))
                .collect(),
            vertices: (0..p)
                .map(|k| fate((1..=e).map(|i| r(Edge, self.section(k, i), i)).collect()))
                .collect(),
        };
        let ends = if self.closed {
            Ends::default()
        } else {
            Ends {
                start: vec![c * e + 1],
                end: vec![c * e + 2],
            }
        };
        (vec![profile, path], ends)
    }

    /// The profile's face's history (input 0) and the path's (input 1), paired as the core
    /// pairs the kernel's: by the numbering alone, so a test can hold the core's pairing of
    /// [`AlongNumbers::raw`] to it.
    #[cfg(test)]
    fn fates(&self) -> Vec<InputHistory> {
        use ElementKind::{Edge, Face, Solid, Vertex};
        let (c, e, v, p) = (self.curves, self.edges, self.vertices, self.points());
        let r = |kind, index, position| Reported {
            element: ElementRef { kind, index },
            position,
        };
        let fate = |modified: Vec<Reported>, mut generated: Vec<Reported>| {
            generated.sort();
            ElementFate {
                kept: None,
                modified,
                generated,
            }
        };
        let open = !self.closed;
        let last = p - 1;
        let joints: Vec<u32> = (0..p).filter(|&k| !self.is_end(k)).collect();
        let face = {
            let mut generated = vec![r(Solid, 1, 1)];
            if open {
                generated.push(r(Face, c * e + 2, 1));
            }
            let modified = if open {
                vec![r(Face, c * e + 1, 1)]
            } else {
                Vec::new()
            };
            fate(modified, generated)
        };
        let edges = (1..=e)
            .map(|i| {
                let mut generated: Vec<Reported> =
                    (1..=c).map(|k| r(Face, self.wall(i, k), k)).collect();
                generated.extend(
                    joints
                        .iter()
                        .map(|&k| r(Edge, self.section(k, i), self.at(k))),
                );
                let mut modified = Vec::new();
                if open {
                    modified.push(r(Edge, self.section(0, i), 1));
                    generated.push(r(Edge, self.section(last, i), 1));
                }
                fate(modified, generated)
            })
            .collect();
        let vertices = (1..=v)
            .map(|j| {
                let mut generated: Vec<Reported> =
                    (1..=c).map(|k| r(Edge, self.rail(j, k), k)).collect();
                generated.extend(
                    joints
                        .iter()
                        .map(|&k| r(Vertex, self.vertex(k, j), self.at(k))),
                );
                let mut modified = Vec::new();
                if open {
                    modified.push(r(Vertex, self.vertex(0, j), 1));
                    generated.push(r(Vertex, self.vertex(last, j), 1));
                }
                fate(modified, generated)
            })
            .collect();
        let profile = InputHistory {
            faces: vec![face],
            edges,
            vertices,
        };
        let path = InputHistory {
            faces: Vec::new(),
            edges: (1..=c)
                .map(|k| {
                    let walls = (1..=e).map(|i| r(Face, self.wall(i, k), i));
                    let rails = (1..=v).map(|j| r(Edge, self.rail(j, k), j));
                    fate(Vec::new(), walls.chain(rails).collect())
                })
                .collect(),
            vertices: (0..p)
                .map(|k| {
                    if self.is_end(k) {
                        return ElementFate::default();
                    }
                    let sections = (1..=e).map(|i| r(Edge, self.section(k, i), i));
                    let at = (1..=v).map(|j| r(Vertex, self.vertex(k, j), j));
                    fate(Vec::new(), sections.chain(at).collect())
                })
                .collect(),
        };
        vec![profile, path]
    }

    /// How the result's elements bound each other, by the numbering above, from the face's.
    fn topology(&self, layout: &FacesLayout) -> Topology {
        let (c, p) = (self.curves, self.points());
        let input = &layout.topology;
        let sorted = |mut list: Vec<u32>| {
            list.sort_unstable();
            list.dedup();
            list
        };
        let ends_of = |i: u32| -> &[u32] {
            input
                .edge_vertices
                .get(i as usize - 1)
                .map_or(&[], Vec::as_slice)
        };
        let mut topology = Topology::default();
        // Each wall: its edge's sections where its curve starts and ends, and its edge's
        // vertices' rails along its curve.
        for k in 1..=c {
            for i in 1..=self.edges {
                let mut edges = vec![self.section(k - 1, i), self.section(self.end_of(k), i)];
                edges.extend(ends_of(i).iter().map(|&j| self.rail(j, k)));
                let edges = sorted(edges);
                topology.face_edges.push(edges.clone());
                topology.outer_edges.push(edges);
            }
        }
        // An open path's start and end: the face's own, at its first and last points.
        if !self.closed {
            for point in [0, p - 1] {
                for (all, outer) in input.face_edges.iter().zip(&input.outer_edges) {
                    let at = |list: &Vec<u32>| {
                        sorted(list.iter().map(|&i| self.section(point, i)).collect())
                    };
                    topology.face_edges.push(at(all));
                    topology.outer_edges.push(at(outer));
                }
            }
        }
        for k in 1..=c {
            for j in 1..=self.vertices {
                topology.edge_vertices.push(sorted(vec![
                    self.vertex(k - 1, j),
                    self.vertex(self.end_of(k), j),
                ]));
            }
        }
        for point in 0..p {
            for i in 1..=self.edges {
                topology.edge_vertices.push(sorted(
                    ends_of(i).iter().map(|&j| self.vertex(point, j)).collect(),
                ));
            }
        }
        topology.solid_faces = vec![(1..=self.counts().faces).collect()];
        topology
    }
}

/// The fake's copies of `tool` at `placements`, with `base`: every element of the base and
/// of each copy kept, the base's numbered first, then each copy's after the copy before it,
/// as the fake's boolean keeps its inputs'; with `with_tool`, the tool where it is first, as
/// a copy that doesn't move. Placements the protocol's rules refuse are refused, as the
/// kernel refuses them.
fn copies(
    op: CopiesOp,
    base: &ShapeData,
    tool: &ShapeData,
    placements: &[Placement],
    with_tool: bool,
) -> Result<Reply, Error> {
    if let Err(refused) = silico_protocol::check_copies(placements, with_tool) {
        return Err(Error::new(ErrorCode::InvalidInput, refused.message)
            .with_parameter(refused.parameter)
            .with_suggestion("change the value the message names"));
    }
    let (base, tool) = (Symbolic::read(base)?, Symbolic::read(tool)?);
    let (a, b) = (base.counts(), tool.counts());
    let mut inputs = vec![kept(a, ElementCounts::default())];
    let mut before = a;
    for _ in 0..usize::from(with_tool) + placements.len() {
        inputs.push(kept(b, before));
        before = sum(before, b);
    }
    let made = Symbolic::copies(op, base, tool, placements, with_tool);
    // Every copy kept whole, each its own cell: a cut's each a piece of the base it alone
    // holds, a fuse's each beside the base; and the base's own.
    let copies = 1..u32::try_from(inputs.len()).unwrap_or(u32::MAX);
    let mut cells: Vec<Vec<u32>> = vec![vec![0]];
    cells.extend(copies.map(|k| match op {
        CopiesOp::Cut => vec![0, k],
        CopiesOp::Fuse => vec![k],
    }));
    cells.sort();
    let history = History {
        inputs,
        result: made.counts(),
        ends: Ends::default(),
        topology: made.topology(),
        cells,
    };
    Ok(Reply::Built(BuiltData {
        shape: made.shape(),
        history,
    }))
}

/// The fake's fillet or chamfer of `edges` of `shape`: every element kept, as numbered;
/// edges the shape doesn't have refused, as the kernel refuses them.
fn dressed(shape: &ShapeData, edges: &[u32], size: f64, chamfer: bool) -> Result<Reply, Error> {
    let made = Symbolic::read(shape)?;
    let counts = made.counts();
    if edges.is_empty() || edges.iter().any(|&e| e == 0 || e > counts.edges) {
        return Err(Error::new(
            ErrorCode::KernelFailed,
            format!(
                "the fake kernel can't dress edges {edges:?} of a shape with {} edges",
                counts.edges
            ),
        )
        .with_parameter("edges"));
    }
    let history = History {
        inputs: vec![kept(counts, ElementCounts::default())],
        result: counts,
        ends: Ends::default(),
        topology: made.topology(),
        cells: Vec::new(),
    };
    let Symbolic(mut steps) = made;
    let input = steps.len() - 1;
    steps.push(Step::Dress {
        chamfer,
        input,
        size,
        edges: edges.to_vec(),
    });
    Ok(Reply::Built(BuiltData {
        shape: Symbolic(steps).shape(),
        history,
    }))
}

/// The fake's thick solid of `shape`, `faces` removed, every other face offset by
/// `thickness` (docs/ports/shell.md, §7): each removed face modified into the rim the
/// result numbers as it, each other face kept and generating its offset, numbered after
/// the input's faces in the order of the faces offset; every edge and vertex kept, and an
/// offset face has none of its own. Its measures are its input's. The faces are a set, as
/// the kernel takes them: written in increasing order. What the kernel refuses before OCCT
/// (the values, a shape that isn't one solid and nothing else, a face it hasn't, every face)
/// is refused with the kernel's refusal, worded as the core words a worker's.
fn thick(
    shape: &ShapeData,
    faces: &[u32],
    thickness: f64,
    join: ThickJoin,
) -> Result<Reply, Error> {
    let refused = |refusal: silico_protocol::Refusal| {
        crate::worker::failure_error("ThickSolid", silico_protocol::Failure::new(refusal))
    };
    if let Err(invalid) = silico_protocol::check_thick_solid(faces, thickness) {
        return Err(refused(silico_protocol::Refusal::InvalidParameter {
            parameter: invalid.name(None),
            message: invalid.message,
        }));
    }
    let made = Symbolic::read(shape)?;
    let counts = made.counts();
    let faces =
        silico_protocol::thick_solid_faces(counts, &made.topology(), faces).map_err(refused)?;
    let Symbolic(mut steps) = made;
    let input = steps.len() - 1;
    steps.push(Step::Thick {
        input,
        faces: faces.clone(),
        thickness,
        join,
    });
    let made = Symbolic(steps);
    let history = History {
        inputs: vec![thickened(counts, &faces)],
        result: made.counts(),
        ends: Ends::default(),
        topology: made.topology(),
        cells: Vec::new(),
    };
    Ok(Reply::Built(BuiltData {
        shape: made.shape(),
        history,
    }))
}

/// Whether the request's rules accept a loft of `sections` (values, then what the bridge would
/// measure of each section's faces).
fn loft_accepted(sections: &[loft::Section], ruled: bool, closed: bool) -> bool {
    let points: Vec<Option<[f64; 3]>> = sections
        .iter()
        .map(|s| match s {
            loft::Section::Point(p) => Some(*p),
            loft::Section::Face(_) => None,
        })
        .collect();
    let facts: Vec<Option<silico_protocol::FaceFacts>> = sections
        .iter()
        .map(|s| match s {
            loft::Section::Face(regions) => Some(loft::facts(regions)),
            loft::Section::Point(_) => None,
        })
        .collect();
    silico_protocol::check_loft_points(&points, ruled, closed).is_ok()
        && silico_protocol::loft_sections_refusal(&facts).is_none()
}

/// The fake's loft of `sections` ([`loft`]): refused as the kernel refuses one before OCCT
/// (values the request's check refuses, sections its rules refuse by what the bridge
/// measures), worded as the core words a worker's refusal. The fake lofts faces only as
/// `make_faces` makes them, unmoved: any other shape is no one face to it.
fn lofted(
    sections: &[silico_protocol::LoftSection],
    ruled: bool,
    closed: bool,
) -> Result<Reply, Error> {
    let refused = |invalid: silico_protocol::InvalidParameter| {
        crate::worker::failure_error(
            "Loft",
            silico_protocol::Failure::new(silico_protocol::Refusal::InvalidParameter {
                parameter: invalid.name(None),
                message: invalid.message,
            }),
        )
    };
    silico_protocol::check_loft(sections, ruled, closed).map_err(refused)?;
    let mut made = Vec::with_capacity(sections.len());
    let mut facts = Vec::with_capacity(sections.len());
    for section in sections {
        match section {
            silico_protocol::LoftSection::Face(shape) => {
                let read = Symbolic::read(shape)?;
                facts.push(Some(match read.0.as_slice() {
                    [Step::Faces(regions)] => loft::facts(regions),
                    _ => silico_protocol::FaceFacts {
                        faces: read.counts().faces,
                        other: true,
                        loops: Vec::new(),
                    },
                }));
                made.extend(read.0);
            }
            silico_protocol::LoftSection::Point(p) => {
                facts.push(None);
                made.push(Step::Point(*p));
            }
        }
    }
    if let Some(invalid) = silico_protocol::loft_sections_refusal(&facts) {
        return Err(refused(invalid));
    }
    made.push(Step::Loft {
        first: 0,
        count: sections.len(),
        ruled,
        closed,
    });
    let made = Symbolic(made);
    let result = made.sections(0, sections.len());
    let lofted = loft::lofted(&result, ruled, closed);
    let history = History {
        inputs: lofted.inputs,
        result: lofted.counts,
        ends: Ends::default(),
        topology: lofted.topology,
        cells: Vec::new(),
    };
    Ok(Reply::Built(BuiltData {
        shape: made.shape(),
        history,
    }))
}

/// The fake's draft of `shape`'s `faces` by `angle` about the plane through `point` square to
/// `normal`, pulled along `pull` (docs/ports/draft.md, §7.1): every element kept, as
/// numbered, but the listed faces, each modified into the face of its own number, and
/// `drafted` those faces alone (the fake has no tangency). Its measures are
/// its input's. The faces are a set, as the kernel takes them: written in increasing order.
/// What the kernel refuses before OCCT (the values, a shape that isn't one solid and nothing
/// else, a face it hasn't) is refused with the kernel's refusal, worded as the core words a
/// worker's.
fn draft(
    shape: &ShapeData,
    faces: &[u32],
    angle: f64,
    point: [f64; 3],
    normal: [f64; 3],
    pull: [f64; 3],
) -> Result<Reply, Error> {
    let refused = |refusal: silico_protocol::Refusal| {
        crate::worker::failure_error("Draft", silico_protocol::Failure::new(refusal))
    };
    if let Err(invalid) = silico_protocol::check_draft(faces, angle, point, normal, pull) {
        return Err(refused(silico_protocol::Refusal::InvalidParameter {
            parameter: invalid.name(None),
            message: invalid.message,
        }));
    }
    let made = Symbolic::read(shape)?;
    let counts = made.counts();
    let faces = silico_protocol::draft_faces(counts, &made.topology(), faces).map_err(refused)?;
    let Symbolic(mut steps) = made;
    let input = steps.len() - 1;
    steps.push(Step::Draft {
        input,
        faces: faces.clone(),
        angle,
        point,
        normal,
        pull,
    });
    let made = Symbolic(steps);
    let history = History {
        inputs: vec![modifying(counts, &faces)],
        result: made.counts(),
        ends: Ends::default(),
        topology: made.topology(),
        cells: Vec::new(),
    };
    Ok(Reply::Drafted(silico_protocol::DraftedData {
        built: BuiltData {
            shape: made.shape(),
            history,
        },
        drafted: faces,
    }))
}

/// A thick solid's input history (the fake's, [`thick`]): each removed face modified into
/// the result's face of its own number, each other face kept as itself and generating its
/// offset, numbered after the input's faces in turn; every edge and vertex kept.
fn thickened(counts: ElementCounts, removed: &[u32]) -> InputHistory {
    let mut history = modifying(counts, removed);
    let mut next = counts.faces;
    for (number, fate) in (1u32..).zip(history.faces.iter_mut()) {
        if !removed.contains(&number) {
            next += 1;
            fate.generated = vec![Reported {
                element: ElementRef::face(next),
                position: 1,
            }];
        }
    }
    history
}

/// An input history of a shape of `counts` with every element kept as itself, but `faces`,
/// each modified into the result's face of its own number: a thick solid's removed faces
/// (the rim each becomes), a draft's drafted ones (each a new face, on its new surface).
fn modifying(counts: ElementCounts, faces: &[u32]) -> InputHistory {
    let mut history = kept(counts, ElementCounts::default());
    for (number, fate) in (1u32..).zip(history.faces.iter_mut()) {
        if faces.contains(&number) {
            *fate = ElementFate {
                modified: vec![Reported {
                    element: ElementRef::face(number),
                    position: 1,
                }],
                ..ElementFate::default()
            };
        }
    }
    history
}

/// Whether a move by `offset` is a move by nothing: every component zero, of either sign.
fn nothing(offset: &[f64; 3]) -> bool {
    offset.iter().all(|&d| d == 0.0)
}

fn sum(a: ElementCounts, b: ElementCounts) -> ElementCounts {
    ElementCounts {
        faces: a.faces.saturating_add(b.faces),
        edges: a.edges.saturating_add(b.edges),
        vertices: a.vertices.saturating_add(b.vertices),
        solids: a.solids.saturating_add(b.solids),
    }
}

/// A boolean's counts, as the fake models it: both inputs' faces, edges, and vertices, and
/// the solids of one that met: a fuse's one (none of none), a cut's and a common's its
/// base's. So a boolean of the fake is one solid, as D2 holds them (`sketch_feature`'s checks): the
/// fake can't model a split, which tests of that rule build on the real kernel or write by
/// hand.
fn boolean_counts(op: BooleanOp, a: ElementCounts, b: ElementCounts) -> ElementCounts {
    ElementCounts {
        solids: match op {
            BooleanOp::Fuse => u32::from(a.solids > 0 || b.solids > 0),
            BooleanOp::Cut | BooleanOp::Common => a.solids,
        },
        ..sum(a, b)
    }
}

/// The counts of `n` copies of a tool of `b` with a base of `a`, as the fake models them: all
/// their faces, edges, and vertices, and the solids of a boolean of them that met, as
/// [`boolean_counts`] has them.
fn copies_counts(op: CopiesOp, a: ElementCounts, b: ElementCounts, n: usize) -> ElementCounts {
    let n = u32::try_from(n).unwrap_or(u32::MAX);
    let copies = ElementCounts {
        faces: b.faces.saturating_mul(n),
        edges: b.edges.saturating_mul(n),
        vertices: b.vertices.saturating_mul(n),
        solids: b.solids.saturating_mul(n),
    };
    boolean_counts(op.boolean(), a, copies)
}

/// Each solid's faces in a shape of `counts` whose faces are all one solid's, if it has one
/// solid: every face. Otherwise none, or, for several, `several`.
fn one_solid(counts: ElementCounts, several: Vec<Vec<u32>>) -> Vec<Vec<u32>> {
    match counts.solids {
        0 => Vec::new(),
        1 => vec![(1..=counts.faces).collect()],
        _ => several,
    }
}

/// How OCCT's primitive's elements bound each other, as the kernel reports it: each face's
/// edges in OCCT's order, its outer wire's (sorted), each edge's vertices, and its one
/// solid's faces.
fn primitive_topology(primitive: &Primitive) -> Topology {
    let lists = |lists: &[&[u32]]| lists.iter().map(|l| l.to_vec()).collect::<Vec<_>>();
    type Lists = &'static [&'static [u32]];
    let (faces, outer, vertices): (Lists, Lists, Lists) = match *primitive {
        Primitive::Box { .. } => (
            &[
                &[1, 2, 3, 4],
                &[5, 6, 7, 8],
                &[9, 5, 10, 1],
                &[11, 7, 12, 3],
                &[4, 11, 8, 9],
                &[2, 12, 6, 10],
            ],
            &[
                &[1, 2, 3, 4],
                &[5, 6, 7, 8],
                &[1, 5, 9, 10],
                &[3, 7, 11, 12],
                &[4, 8, 9, 11],
                &[2, 6, 10, 12],
            ],
            &[
                &[1, 2],
                &[3, 1],
                &[3, 4],
                &[4, 2],
                &[5, 6],
                &[7, 5],
                &[7, 8],
                &[8, 6],
                &[6, 2],
                &[5, 1],
                &[8, 4],
                &[7, 3],
            ],
        ),
        Primitive::Cylinder { .. } => (
            &[&[1, 2, 3], &[2], &[3]],
            &[&[1, 2, 3], &[2], &[3]],
            &[&[1, 2], &[1], &[2]],
        ),
        Primitive::Sphere { .. } => (&[&[1, 2, 3]], &[&[1, 2, 3]], &[&[1], &[1, 2], &[2]]),
        Primitive::Cone {
            radius1,
            radius2,
            height,
        } => {
            let faces: Lists = match cone_caps(radius1, radius2, height) {
                (true, true) => &[&[1, 2, 3], &[1], &[3]],
                (true, false) => &[&[1, 2, 3], &[3]],
                _ => &[&[1, 2, 3], &[1]],
            };
            (faces, faces, &[&[1], &[1, 2], &[2]])
        }
        Primitive::Torus { .. } => (&[&[1, 2]], &[&[1, 2]], &[&[1], &[1]]),
    };
    let face_count = u32::try_from(faces.len()).unwrap_or(u32::MAX);
    Topology {
        face_edges: lists(faces),
        outer_edges: lists(outer),
        edge_vertices: lists(vertices),
        solid_faces: vec![(1..=face_count).collect()],
    }
}

/// `topology` with every element numbered after `before`'s.
fn shifted(topology: &Topology, before: ElementCounts) -> Topology {
    let shift = |lists: &[Vec<u32>], by: u32| -> Vec<Vec<u32>> {
        lists
            .iter()
            .map(|l| l.iter().map(|e| e.saturating_add(by)).collect())
            .collect()
    };
    Topology {
        face_edges: shift(&topology.face_edges, before.edges),
        outer_edges: shift(&topology.outer_edges, before.edges),
        edge_vertices: shift(&topology.edge_vertices, before.vertices),
        solid_faces: shift(&topology.solid_faces, before.faces),
    }
}

/// An input's history where it's kept whole, its elements numbered after `before`'s.
fn kept(counts: ElementCounts, before: ElementCounts) -> InputHistory {
    let fates = |count: u32, after: u32| -> Vec<ElementFate> {
        (1..=count)
            .map(|n| ElementFate {
                kept: Some(after.saturating_add(n)),
                ..ElementFate::default()
            })
            .collect()
    };
    InputHistory {
        faces: fates(counts.faces, before.faces),
        edges: fates(counts.edges, before.edges),
        vertices: fates(counts.vertices, before.vertices),
    }
}

/// An input's history where each element is modified into the result's element with its
/// own number, first and only in OCCT's list.
fn moved(counts: ElementCounts) -> InputHistory {
    let fates = |kind: ElementKind, count: u32| -> Vec<ElementFate> {
        (1..=count)
            .map(|index| ElementFate {
                modified: vec![Reported {
                    element: ElementRef { kind, index },
                    position: 1,
                }],
                ..ElementFate::default()
            })
            .collect()
    };
    InputHistory {
        faces: fates(ElementKind::Face, counts.faces),
        edges: fates(ElementKind::Edge, counts.edges),
        vertices: fates(ElementKind::Vertex, counts.vertices),
    }
}

/// The first line of a fake shape's bytes.
const HEADER: &str = "silico fake shape 1";

/// One step of making a shape: a primitive, faces from a profile's regions, or an operation
/// on earlier steps, by index.
#[derive(Debug, Clone, PartialEq)]
enum Step {
    Primitive(Primitive),
    Faces(Box<FaceRegions>),
    Translate {
        input: usize,
        offset: [f64; 3],
    },
    Boolean {
        op: BooleanOp,
        base: usize,
        tool: usize,
    },
    /// A sweep of the faces of the step before it: faces, and only faces, are swept.
    Sweep {
        input: usize,
        sweep: Sweep,
    },
    /// A sweep of the one face of the step before it along `path` ([`along`]).
    Along {
        input: usize,
        path: Box<SweepPath>,
        orientation: SweepOrientation,
        placement: f64,
    },
    /// Copies of `tool` at `placements`, fused into or cut from `base`, as a boolean's
    /// inputs are laid out: the base's steps, then the tool's, which end just before it.
    /// With `with_tool`, the tool where it is is combined too, before its copies.
    Copies {
        op: CopiesOp,
        base: usize,
        tool: usize,
        placements: Vec<Placement>,
        with_tool: bool,
    },
    /// The fake's fillet or chamfer of the step before it: of `edges`, by `size` (a
    /// fillet's radius, an equal chamfer's distance). Every element is kept, as numbered;
    /// its measures are its input's.
    Dress {
        chamfer: bool,
        input: usize,
        size: f64,
        edges: Vec<u32>,
    },
    /// The fake's thick solid of the step before it ([`thick`]): `faces` removed, every
    /// other face offset by `thickness`, joined by `join`. Its measures are its input's.
    Thick {
        input: usize,
        faces: Vec<u32>,
        thickness: f64,
        join: ThickJoin,
    },
    /// A point, as a loft's section is one: only ever one of a loft's sections.
    Point([f64; 3]),
    /// The fake's loft ([`loft`]) of the `count` steps from `first`, which come just before
    /// it, each faces of one region or a point, in order.
    Loft {
        first: usize,
        count: usize,
        ruled: bool,
        closed: bool,
    },
    /// The fake's draft of the step before it ([`draft`]): `faces` drafted by `angle` about
    /// the plane through `point` square to `normal`, pulled along `pull`. Every element is
    /// kept, as numbered; its measures are its input's.
    Draft {
        input: usize,
        faces: Vec<u32>,
        angle: f64,
        point: [f64; 3],
        normal: [f64; 3],
        pull: [f64; 3],
    },
}

/// A fake shape: the steps that made it, the shape the last, in canonical order. Each
/// step's inputs come just before it: a move's input is the step before it, and a boolean's
/// base's steps come before its tool's, which end just before it. A move's input is never a
/// move (moves compose), and no move is by nothing.
#[derive(Debug, Clone, PartialEq)]
struct Symbolic(Vec<Step>);

impl Symbolic {
    fn primitive(primitive: Primitive) -> Self {
        Symbolic(vec![Step::Primitive(primitive)])
    }

    fn faces(regions: &FaceRegions) -> Self {
        Symbolic(vec![Step::Faces(Box::new(regions.clone()))])
    }

    /// This shape moved by `offset`, as the kernel composes locations.
    fn moved(mut self, offset: [f64; 3]) -> Self {
        if nothing(&offset) {
            return self;
        }
        let last = self.0.len() - 1;
        match self.0.pop() {
            // A move of a move: one move, of what that moved, by the sum.
            Some(Step::Translate {
                input: moved,
                offset: before,
            }) => {
                let total = [0, 1, 2].map(|i| before[i] + offset[i]);
                if !nothing(&total) {
                    self.0.push(Step::Translate {
                        input: moved,
                        offset: total,
                    });
                }
            }
            Some(step) => {
                self.0.push(step);
                self.0.push(Step::Translate {
                    input: last,
                    offset,
                });
            }
            None => {}
        }
        self
    }

    fn boolean(op: BooleanOp, base: Symbolic, tool: Symbolic) -> Self {
        Self::joined(base, tool, |base, tool| Step::Boolean { op, base, tool })
    }

    fn copies(
        op: CopiesOp,
        base: Symbolic,
        tool: Symbolic,
        placements: &[Placement],
        with_tool: bool,
    ) -> Self {
        Self::joined(base, tool, |base, tool| Step::Copies {
            op,
            base,
            tool,
            placements: placements.to_vec(),
            with_tool,
        })
    }

    /// `base`'s steps, then `tool`'s, then the step `made` makes of the two (by their
    /// indices).
    fn joined(base: Symbolic, tool: Symbolic, made: impl FnOnce(usize, usize) -> Step) -> Self {
        let Symbolic(mut steps) = base;
        let shift = steps.len();
        steps.extend(tool.0.into_iter().map(|step| match step {
            Step::Primitive(_) | Step::Faces(_) | Step::Point(_) => step,
            Step::Loft {
                first,
                count,
                ruled,
                closed,
            } => Step::Loft {
                first: first + shift,
                count,
                ruled,
                closed,
            },
            Step::Translate { input, offset } => Step::Translate {
                input: input + shift,
                offset,
            },
            Step::Boolean { op, base, tool } => Step::Boolean {
                op,
                base: base + shift,
                tool: tool + shift,
            },
            Step::Copies {
                op,
                base,
                tool,
                placements,
                with_tool,
            } => Step::Copies {
                op,
                base: base + shift,
                tool: tool + shift,
                placements,
                with_tool,
            },
            Step::Sweep { input, sweep } => Step::Sweep {
                input: input + shift,
                sweep,
            },
            Step::Along {
                input,
                path,
                orientation,
                placement,
            } => Step::Along {
                input: input + shift,
                path,
                orientation,
                placement,
            },
            Step::Dress {
                chamfer,
                input,
                size,
                edges,
            } => Step::Dress {
                chamfer,
                input: input + shift,
                size,
                edges,
            },
            Step::Thick {
                input,
                faces,
                thickness,
                join,
            } => Step::Thick {
                input: input + shift,
                faces,
                thickness,
                join,
            },
            Step::Draft {
                input,
                faces,
                angle,
                point,
                normal,
                pull,
            } => Step::Draft {
                input: input + shift,
                faces,
                angle,
                point,
                normal,
                pull,
            },
        }));
        let tool = steps.len() - 1;
        steps.push(made(shift - 1, tool));
        Symbolic(steps)
    }

    /// The shape's bytes: the header, then a line for each step.
    fn shape(&self) -> ShapeData {
        ShapeData::checked(Blob::inline(self.text().into_bytes()), true)
    }

    fn text(&self) -> String {
        let mut text = format!("{HEADER}\n");
        for step in &self.0 {
            match step {
                Step::Primitive(primitive) => text.push_str(&primitive_line(primitive)),
                Step::Faces(regions) => text.push_str(&faces_line(regions)),
                Step::Translate {
                    input,
                    offset: [x, y, z],
                } => text.push_str(&format!("translate {input} {x} {y} {z}")),
                Step::Boolean { op, base, tool } => {
                    text.push_str(&format!("{} {base} {tool}", op.word()));
                }
                Step::Copies {
                    op,
                    base,
                    tool,
                    placements,
                    with_tool,
                } => {
                    text.push_str(&format!("copies {} {base} {tool}", op.boolean().word()));
                    if *with_tool {
                        text.push_str(" tool");
                    }
                    for placement in placements {
                        text.push(' ');
                        text.push_str(&placement_word(placement));
                    }
                }
                Step::Sweep { input, sweep } => {
                    text.push_str(&format!("{} {input}", sweep.word()));
                    for value in sweep.values() {
                        text.push_str(&format!(" {value}"));
                    }
                }
                Step::Along {
                    input,
                    path,
                    orientation,
                    placement,
                } => text.push_str(&along_line(*input, path, *orientation, *placement)),
                Step::Dress {
                    chamfer,
                    input,
                    size,
                    edges,
                } => {
                    let edges: Vec<String> = edges.iter().map(u32::to_string).collect();
                    text.push_str(&format!(
                        "{} {input} {size} {}",
                        if *chamfer { "chamfer" } else { "fillet" },
                        edges.join(",")
                    ));
                }
                Step::Thick {
                    input,
                    faces,
                    thickness,
                    join,
                } => {
                    let faces: Vec<String> = faces.iter().map(u32::to_string).collect();
                    text.push_str(&format!(
                        "thick {input} {thickness} {} {}",
                        join.word(),
                        faces.join(",")
                    ));
                }
                Step::Point([x, y, z]) => text.push_str(&format!("point {x} {y} {z}")),
                Step::Loft {
                    first,
                    count,
                    ruled,
                    closed,
                } => text.push_str(&format!(
                    "loft {first} {count} {} {}",
                    if *ruled { "ruled" } else { "smooth" },
                    if *closed { "closed" } else { "open" }
                )),
                Step::Draft {
                    input,
                    faces,
                    angle,
                    point: [px, py, pz],
                    normal: [nx, ny, nz],
                    pull: [ux, uy, uz],
                } => {
                    let faces: Vec<String> = faces.iter().map(u32::to_string).collect();
                    text.push_str(&format!(
                        "draft {input} {angle} {px} {py} {pz} {nx} {ny} {nz} {ux} {uy} {uz} {}",
                        faces.join(",")
                    ));
                }
            }
            text.push('\n');
        }
        text
    }

    /// The shape `shape`'s bytes say, if they're a fake shape exactly as [`shape`] writes
    /// one.
    ///
    /// [`shape`]: Self::shape
    fn read(shape: &ShapeData) -> Result<Self, Error> {
        let refused = || {
            Error::new(
                ErrorCode::InvalidInput,
                "the fake kernel was given a shape that isn't a fake kernel's",
            )
            .with_suggestion("give the fake kernel only shapes a fake kernel made")
        };
        let bytes = shape.brep().as_bytes();
        let text = std::str::from_utf8(bytes).map_err(|_| refused())?;
        let mut lines = text.strip_suffix('\n').ok_or_else(refused)?.split('\n');
        if lines.next() != Some(HEADER) {
            return Err(refused());
        }
        let mut steps = Vec::new();
        // How many steps each step's shape is made of, to check the order is canonical.
        let mut sizes: Vec<usize> = Vec::new();
        for line in lines {
            let index = steps.len();
            let step = parse_step(line).ok_or_else(refused)?;
            let size = match &step {
                Step::Primitive(_) | Step::Faces(_) | Step::Point(_) => Some(1),
                // Its sections just before it, each faces or a point, a step of its own.
                Step::Loft { first, count, .. } => (first.checked_add(*count) == Some(index)
                    && steps[*first..index]
                        .iter()
                        .all(|s| matches!(s, Step::Faces(_) | Step::Point(_))))
                .then(|| count.checked_add(1))
                .flatten(),
                Step::Translate { input, offset } => (index > 0
                    && *input == index - 1
                    && !nothing(offset)
                    && !matches!(steps.get(*input), Some(Step::Translate { .. })))
                .then(|| sizes.get(*input).map(|s| s + 1))
                .flatten(),
                Step::Boolean { base, tool, .. } | Step::Copies { base, tool, .. } => (index > 0
                    && *tool == index - 1)
                    .then(|| {
                        let tool_size = *sizes.get(*tool)?;
                        let base_size = *sizes.get(*base)?;
                        (index.checked_sub(1 + tool_size) == Some(*base))
                            .then_some(base_size + tool_size + 1)
                    })
                    .flatten(),
                Step::Dress { input, .. }
                | Step::Thick { input, .. }
                | Step::Draft { input, .. } => (index > 0 && *input == index - 1)
                    .then(|| sizes.get(*input).map(|s| s + 1))
                    .flatten(),
                // One face, swept along a path: the step just before, made into something
                // with a volume.
                Step::Along {
                    input,
                    path,
                    orientation,
                    placement: _,
                } => (index > 0
                    && *input == index - 1
                    && matches!(
                        steps.get(*input),
                        Some(Step::Faces(regions)) if regions.regions.len() == 1
                            && Measured::along(regions, path, *orientation).volume != 0.0
                    ))
                .then_some(2),
                // Faces, and only faces, are swept: the step just before.
                Step::Sweep { input, sweep } => (index > 0
                    && *input == index - 1
                    && matches!(
                        steps.get(*input),
                        Some(Step::Faces(regions)) if sweep.sweeps(regions)
                    ))
                .then_some(2),
            };
            sizes.push(size.ok_or_else(refused)?);
            steps.push(step);
        }
        let made = Symbolic(steps);
        // A fillet or chamfer only as a request could have asked: a size the kernel's rules
        // accept, and each edge one of its input's, once.
        let mut counts: Vec<ElementCounts> = Vec::with_capacity(made.0.len());
        for step in &made.0 {
            let of = |i: usize| counts.get(i).copied().unwrap_or_default();
            if let Step::Dress {
                chamfer,
                input,
                size,
                edges,
            } = step
            {
                let sized = if *chamfer {
                    silico_protocol::ChamferSize::Equal { distance: *size }.check()
                } else {
                    silico_protocol::check_fillet_radius(*size)
                };
                let mut seen = BTreeSet::new();
                let edges_ok = !edges.is_empty()
                    && edges
                        .iter()
                        .all(|&e| e > 0 && e <= of(*input).edges && seen.insert(e));
                if sized.is_err() || !edges_ok {
                    return Err(refused());
                }
            }
            // A thick solid only as a request could have asked, of a shape the fake would
            // make one of.
            // A fake shape of one solid has every face in it (a boolean's, a sweep's), so a
            // step on one counts no loose face; the faces as the fake writes them, in order.
            if let Step::Thick {
                input,
                faces,
                thickness,
                ..
            } = step
                && (silico_protocol::check_thick_solid(faces, *thickness).is_err()
                    || !faces.windows(2).all(|w| w[0] < w[1])
                    || silico_protocol::thick_solid_refusal(
                        of(*input),
                        silico_protocol::LooseElements::default(),
                        faces,
                    )
                    .is_some())
            {
                return Err(refused());
            }
            // A loft only as a request could have asked: values and sections the request's
            // rules accept.
            if let Step::Loft {
                first,
                count,
                ruled,
                closed,
            } = step
            {
                let sections = made.sections(*first, *count);
                if !loft_accepted(&sections, *ruled, *closed) {
                    return Err(refused());
                }
            }
            // A draft only as a request could have asked, of a shape the fake would draft.
            if let Step::Draft {
                input,
                faces,
                angle,
                point,
                normal,
                pull,
            } = step
                && (silico_protocol::check_draft(faces, *angle, *point, *normal, *pull).is_err()
                    || !faces.windows(2).all(|w| w[0] < w[1])
                    || silico_protocol::draft_refusal(
                        of(*input),
                        silico_protocol::LooseElements::default(),
                        faces,
                    )
                    .is_some())
            {
                return Err(refused());
            }
            counts.push(step_counts(&made.0, step, of));
        }
        // A point only as one of a loft's sections.
        let mut sections = vec![false; made.0.len()];
        for step in &made.0 {
            if let Step::Loft { first, count, .. } = step {
                sections[*first..first + count].fill(true);
            }
        }
        let stray =
            (made.0.iter().zip(&sections)).any(|(s, &used)| matches!(s, Step::Point(_)) && !used);
        // One shape, every step part of it, and every number as `text` writes it.
        if stray || sizes.last() != Some(&made.0.len()) || made.text().as_bytes() != bytes {
            return Err(refused());
        }
        Ok(made)
    }

    /// A loft's `count` sections from step `first`, as [`loft::Section`]s.
    fn sections(&self, first: usize, count: usize) -> Vec<loft::Section<'_>> {
        loft_sections(&self.0, first, count)
    }

    fn counts(&self) -> ElementCounts {
        let mut counts: Vec<ElementCounts> = Vec::with_capacity(self.0.len());
        for step in &self.0 {
            let of = |i: usize| counts.get(i).copied().unwrap_or_default();
            counts.push(step_counts(&self.0, step, of));
        }
        counts.last().copied().unwrap_or_default()
    }

    /// How the shape's elements bound each other: a primitive's as OCCT has them, a move's
    /// its input's, and the fake's boolean its inputs' together, the tool's numbered after
    /// the base's, as its history keeps them.
    fn topology(&self) -> Topology {
        // Each step's shape is used by one later step at most (`read` checks the shape is
        // one tree), so it's moved into that step, never copied: a chain of booleans costs
        // its size, not its size times its length.
        let mut made: Vec<(Topology, ElementCounts)> = Vec::with_capacity(self.0.len());
        for step in &self.0 {
            let mut of = |i: usize| made.get_mut(i).map(std::mem::take).unwrap_or_default();
            let next = match step {
                Step::Primitive(primitive) => {
                    (primitive_topology(primitive), primitive_counts(primitive))
                }
                Step::Faces(regions) => {
                    let layout = FacesLayout::of(regions);
                    (layout.topology, layout.counts)
                }
                Step::Translate { input, .. }
                | Step::Dress { input, .. }
                | Step::Draft { input, .. } => of(*input),
                Step::Point(_) => (
                    Topology::default(),
                    ElementCounts {
                        vertices: 1,
                        ..ElementCounts::default()
                    },
                ),
                Step::Loft {
                    first,
                    count,
                    ruled,
                    closed,
                } => {
                    let lofted = loft::lofted(&self.sections(*first, *count), *ruled, *closed);
                    (lofted.topology, lofted.counts)
                }
                // Each offset face, numbered after the input's, has no edges of its own, and
                // every face is the one solid's.
                Step::Thick { input, faces, .. } => {
                    let (mut topology, before) = of(*input);
                    let counts = thick_counts(before, faces);
                    let offsets = (counts.faces - before.faces) as usize;
                    topology
                        .face_edges
                        .extend(std::iter::repeat_n(Vec::new(), offsets));
                    topology
                        .outer_edges
                        .extend(std::iter::repeat_n(Vec::new(), offsets));
                    topology.solid_faces = vec![(1..=counts.faces).collect()];
                    (topology, counts)
                }
                Step::Sweep { input, sweep } => match self.0.get(*input) {
                    Some(Step::Faces(regions)) => {
                        let layout = FacesLayout::of(regions);
                        let numbers = sweep.numbering(&layout);
                        (numbers.topology(&layout), numbers.counts())
                    }
                    _ => Default::default(),
                },
                Step::Along { input, path, .. } => match self.0.get(*input) {
                    Some(Step::Faces(regions)) => {
                        let layout = FacesLayout::of(regions);
                        let numbers = AlongNumbers::of(&layout, path);
                        (numbers.topology(&layout), numbers.counts())
                    }
                    _ => Default::default(),
                },
                Step::Boolean { op, base, tool } => {
                    let ((mut topology, a), (tool, b)) = (of(*base), of(*tool));
                    let counts = boolean_counts(*op, a, b);
                    let several = std::mem::take(&mut topology.solid_faces);
                    let tool = shifted(&tool, a);
                    topology.face_edges.extend(tool.face_edges);
                    topology.outer_edges.extend(tool.outer_edges);
                    topology.edge_vertices.extend(tool.edge_vertices);
                    // One solid's faces all the faces, as if they met; a cut's or a common's
                    // several solids its base's.
                    topology.solid_faces = one_solid(counts, several);
                    (topology, counts)
                }
                Step::Copies {
                    op,
                    base,
                    tool,
                    placements,
                    with_tool,
                } => {
                    let ((mut topology, a), (tool, b)) = (of(*base), of(*tool));
                    let n = usize::from(*with_tool) + placements.len();
                    let counts = copies_counts(*op, a, b, n);
                    let several = std::mem::take(&mut topology.solid_faces);
                    let mut before = a;
                    for _ in 0..n {
                        let copy = shifted(&tool, before);
                        topology.face_edges.extend(copy.face_edges);
                        topology.outer_edges.extend(copy.outer_edges);
                        topology.edge_vertices.extend(copy.edge_vertices);
                        before = sum(before, b);
                    }
                    topology.solid_faces = one_solid(counts, several);
                    (topology, counts)
                }
            };
            made.push(next);
        }
        made.pop().map(|(topology, _)| topology).unwrap_or_default()
    }

    /// The shape's summary: each step's measures in turn, by formula for a primitive.
    fn summary(&self) -> ShapeSummary {
        let mut measured: Vec<Measured> = Vec::with_capacity(self.0.len());
        for step in &self.0 {
            let of = |i: usize| measured.get(i).copied().unwrap_or_default();
            let made = match step {
                Step::Primitive(primitive) => Measured::primitive(primitive),
                Step::Faces(regions) => Measured::faces(regions),
                Step::Translate { input, offset } => of(*input).moved(*offset),
                Step::Boolean { op, base, tool } => {
                    let swept = matches!(
                        self.0.get(*tool),
                        Some(Step::Sweep { .. } | Step::Loft { .. } | Step::Along { .. })
                    );
                    // An M2 cut's and common's box is the two's together, as the fake has
                    // always given it: only their volume, area, and moment are the overlap's.
                    let together = of(*base).with(of(*tool)).bounds;
                    match op {
                        BooleanOp::Cut if swept => of(*base).less(of(*tool)),
                        BooleanOp::Cut => Measured {
                            bounds: together,
                            ..of(*base).less(of(*tool))
                        },
                        BooleanOp::Common => Measured {
                            bounds: together,
                            ..of(*base).within(of(*tool))
                        },
                        BooleanOp::Fuse => of(*base).with(of(*tool)),
                    }
                }
                // Each copy as the boolean of it with what came before would be.
                Step::Copies {
                    op,
                    base,
                    tool,
                    placements,
                    with_tool,
                } => {
                    let swept = matches!(
                        self.0.get(*tool),
                        Some(Step::Sweep { .. } | Step::Loft { .. } | Step::Along { .. })
                    );
                    let combine = |made: Measured, copy: Measured| match op {
                        CopiesOp::Cut if swept => made.less(copy),
                        _ => made.with(copy),
                    };
                    let made = if *with_tool {
                        combine(of(*base), of(*tool))
                    } else {
                        of(*base)
                    };
                    placements.iter().fold(made, |made, placement| {
                        combine(made, of(*tool).placed(placement))
                    })
                }
                Step::Dress { input, .. }
                | Step::Thick { input, .. }
                | Step::Draft { input, .. } => of(*input),
                Step::Point(p) => Measured {
                    bounds: [*p, *p],
                    ..Measured::default()
                },
                Step::Loft {
                    first,
                    count,
                    closed,
                    ..
                } => loft::measured(&self.sections(*first, *count), *closed),
                Step::Sweep { input, sweep } => match self.0.get(*input) {
                    Some(Step::Faces(regions)) => Measured::swept(regions, sweep),
                    _ => Measured::default(),
                },
                Step::Along {
                    input,
                    path,
                    orientation,
                    ..
                } => match self.0.get(*input) {
                    Some(Step::Faces(regions)) => Measured::along(regions, path, *orientation),
                    _ => Measured::default(),
                },
            };
            measured.push(made);
        }
        let m = measured.last().copied().unwrap_or_default();
        let counts = self.counts();
        ShapeSummary {
            volume: m.volume,
            area: m.area,
            center: if m.volume == 0.0 {
                [0.0; 3]
            } else {
                m.moment.map(|c| c / m.volume)
            },
            faces: counts.faces,
            edges: counts.edges,
            vertices: counts.vertices,
            bounds: Some(m.bounds),
            valid: true,
        }
    }

    /// The shape as an expression. Written from the last step down, with a stack, so a long
    /// chain of booleans can't overflow the thread's.
    fn describe(&self) -> String {
        enum Part {
            Step(usize),
            Text(String),
        }
        let mut out = String::new();
        let mut parts = vec![Part::Step(self.0.len().saturating_sub(1))];
        while let Some(part) = parts.pop() {
            match part {
                Part::Text(text) => out.push_str(&text),
                Part::Step(index) => match self.0.get(index) {
                    Some(Step::Primitive(primitive)) => out.push_str(&primitive_text(primitive)),
                    Some(Step::Faces(regions)) => out.push_str(&faces_text(regions)),
                    Some(Step::Translate {
                        input,
                        offset: [x, y, z],
                    }) => {
                        out.push_str("translate(");
                        parts.push(Part::Text(format!(", {x}, {y}, {z})")));
                        parts.push(Part::Step(*input));
                    }
                    Some(Step::Boolean { op, base, tool }) => {
                        out.push_str(op.word());
                        out.push('(');
                        parts.push(Part::Text(")".to_owned()));
                        parts.push(Part::Step(*tool));
                        parts.push(Part::Text(", ".to_owned()));
                        parts.push(Part::Step(*base));
                    }
                    Some(Step::Copies {
                        op,
                        base,
                        tool,
                        placements,
                        with_tool,
                    }) => {
                        out.push_str(&format!("copies_{}(", op.boolean().word()));
                        let placed: Vec<String> = with_tool
                            .then(|| "tool".to_owned())
                            .into_iter()
                            .chain(placements.iter().map(placement_word))
                            .collect();
                        parts.push(Part::Text(format!(", [{}])", placed.join(", "))));
                        parts.push(Part::Step(*tool));
                        parts.push(Part::Text(", ".to_owned()));
                        parts.push(Part::Step(*base));
                    }
                    Some(Step::Sweep { input, sweep }) => {
                        out.push_str(sweep.word());
                        out.push('(');
                        let values: Vec<String> =
                            sweep.values().iter().map(f64::to_string).collect();
                        parts.push(Part::Text(format!(", {})", values.join(", "))));
                        parts.push(Part::Step(*input));
                    }
                    Some(Step::Along {
                        input,
                        path,
                        orientation,
                        placement,
                    }) => {
                        out.push_str("along(");
                        parts.push(Part::Text(format!(
                            ", {}, {} {} curves, at {})",
                            orientation_word(*orientation),
                            path.plane.word(),
                            path.curves.len(),
                            placement + 0.0
                        )));
                        parts.push(Part::Step(*input));
                    }
                    Some(Step::Dress {
                        chamfer,
                        input,
                        size,
                        edges,
                    }) => {
                        out.push_str(if *chamfer { "chamfer(" } else { "fillet(" });
                        let edges: Vec<String> = edges.iter().map(u32::to_string).collect();
                        parts.push(Part::Text(format!(", {size}, [{}])", edges.join(", "))));
                        parts.push(Part::Step(*input));
                    }
                    Some(Step::Thick {
                        input,
                        faces,
                        thickness,
                        join,
                    }) => {
                        out.push_str("thick(");
                        let faces: Vec<String> = faces.iter().map(u32::to_string).collect();
                        parts.push(Part::Text(format!(
                            ", {thickness}, {}, [{}])",
                            join.word(),
                            faces.join(", ")
                        )));
                        parts.push(Part::Step(*input));
                    }
                    Some(Step::Point([x, y, z])) => out.push_str(&format!("point({x}, {y}, {z})")),
                    Some(Step::Loft {
                        first,
                        count,
                        ruled,
                        closed,
                    }) => {
                        out.push_str(&format!(
                            "loft({}, {}, [",
                            if *ruled { "ruled" } else { "smooth" },
                            if *closed { "closed" } else { "open" }
                        ));
                        parts.push(Part::Text("])".to_owned()));
                        for k in (0..*count).rev() {
                            parts.push(Part::Step(first + k));
                            if k > 0 {
                                parts.push(Part::Text(", ".to_owned()));
                            }
                        }
                    }
                    Some(Step::Draft {
                        input,
                        faces,
                        angle,
                        point,
                        normal,
                        pull,
                    }) => {
                        out.push_str("draft(");
                        let faces: Vec<String> = faces.iter().map(u32::to_string).collect();
                        let vector = |[x, y, z]: &[f64; 3]| format!("[{x}, {y}, {z}]");
                        parts.push(Part::Text(format!(
                            ", {angle}, {}, {}, {}, [{}])",
                            vector(point),
                            vector(normal),
                            vector(pull),
                            faces.join(", ")
                        )));
                        parts.push(Part::Step(*input));
                    }
                    None => {}
                },
            }
        }
        out
    }
}

/// The counts of the fake's thick solid of a shape of `before` removing `faces`: an offset
/// face for each face kept, its edges and vertices as they were.
fn thick_counts(before: ElementCounts, faces: &[u32]) -> ElementCounts {
    let offsets = before.faces.saturating_sub(faces.len() as u32);
    ElementCounts {
        faces: before.faces.saturating_add(offsets),
        ..before
    }
}

/// A loft's `count` sections from step `first` of `steps`, as [`loft::Section`]s.
fn loft_sections(steps: &[Step], first: usize, count: usize) -> Vec<loft::Section<'_>> {
    steps
        .iter()
        .skip(first)
        .take(count)
        .filter_map(|step| match step {
            Step::Faces(regions) => Some(loft::Section::Face(regions)),
            Step::Point(p) => Some(loft::Section::Point(*p)),
            _ => None,
        })
        .collect()
}

/// The counts of `step`'s shape, from those of the steps before it (`of`), in `steps`.
fn step_counts(steps: &[Step], step: &Step, of: impl Fn(usize) -> ElementCounts) -> ElementCounts {
    match step {
        Step::Primitive(primitive) => primitive_counts(primitive),
        Step::Faces(regions) => FacesLayout::of(regions).counts,
        Step::Translate { input, .. } | Step::Dress { input, .. } | Step::Draft { input, .. } => {
            of(*input)
        }
        Step::Thick { input, faces, .. } => thick_counts(of(*input), faces),
        Step::Point(_) => ElementCounts {
            vertices: 1,
            ..ElementCounts::default()
        },
        Step::Loft {
            first,
            count,
            ruled,
            closed,
        } => loft::lofted(&loft_sections(steps, *first, *count), *ruled, *closed).counts,
        Step::Boolean { op, base, tool } => boolean_counts(*op, of(*base), of(*tool)),
        Step::Copies {
            op,
            base,
            tool,
            placements,
            with_tool,
        } => copies_counts(
            *op,
            of(*base),
            of(*tool),
            usize::from(*with_tool) + placements.len(),
        ),
        Step::Sweep { input, sweep } => match steps.get(*input) {
            Some(Step::Faces(regions)) => sweep.numbering(&FacesLayout::of(regions)).counts(),
            _ => ElementCounts::default(),
        },
        Step::Along { input, path, .. } => match steps.get(*input) {
            Some(Step::Faces(regions)) => {
                AlongNumbers::of(&FacesLayout::of(regions), path).counts()
            }
            _ => ElementCounts::default(),
        },
    }
}

/// What the fake measures of a shape: its volume, area, first moment of volume (its center
/// times its volume), and box.
#[derive(Debug, Clone, Copy, Default)]
struct Measured {
    volume: f64,
    area: f64,
    moment: [f64; 3],
    bounds: [[f64; 3]; 2],
}

impl Measured {
    /// A primitive's measures, where the kernel makes it: a box from the origin, a cylinder
    /// and cone up z from a base centred on it, a sphere and torus centred on it.
    fn primitive(primitive: &Primitive) -> Self {
        use std::f64::consts::PI;
        let (volume, area, center, low, high) = match *primitive {
            Primitive::Box { dx, dy, dz } => (
                dx * dy * dz,
                2.0 * (dx * dy + dy * dz + dz * dx),
                [dx / 2.0, dy / 2.0, dz / 2.0],
                [0.0; 3],
                [dx, dy, dz],
            ),
            Primitive::Cylinder {
                radius: r,
                height: h,
            } => (
                PI * r * r * h,
                2.0 * PI * r * h + 2.0 * PI * r * r,
                [0.0, 0.0, h / 2.0],
                [-r, -r, 0.0],
                [r, r, h],
            ),
            Primitive::Sphere { radius: r } => (
                4.0 / 3.0 * PI * r * r * r,
                4.0 * PI * r * r,
                [0.0; 3],
                [-r; 3],
                [r; 3],
            ),
            Primitive::Cone {
                radius1: a,
                radius2: b,
                height: h,
            } => {
                let sum = a * a + a * b + b * b;
                let slant = ((a - b) * (a - b) + h * h).sqrt();
                let m = a.max(b);
                (
                    PI * h * sum / 3.0,
                    PI * (a + b) * slant + PI * a * a + PI * b * b,
                    [
                        0.0,
                        0.0,
                        h * (a * a + 2.0 * a * b + 3.0 * b * b) / (4.0 * sum),
                    ],
                    [-m, -m, 0.0],
                    [m, m, h],
                )
            }
            Primitive::Torus {
                major_radius: big,
                minor_radius: r,
            } => (
                2.0 * PI * PI * big * r * r,
                4.0 * PI * PI * big * r,
                [0.0; 3],
                [-(big + r), -(big + r), -r],
                [big + r, big + r, r],
            ),
        };
        Measured {
            volume,
            area,
            moment: center.map(|c| c * volume),
            bounds: [low, high],
        }
    }

    /// Faces' measures: no volume, their area by formula ([`loop_area`]: each outer loop's,
    /// less its holes'), and the box around their curves, on their plane.
    fn faces(regions: &FaceRegions) -> Self {
        let mut area = 0.0;
        for region in &regions.regions {
            for (contour, curves) in region.loops().enumerate() {
                area += loop_area(curves, contour == 0);
            }
        }
        Measured {
            volume: 0.0,
            area,
            moment: [0.0; 3],
            bounds: curves_bounds(regions),
        }
    }

    /// A sweep along a path's measures, the fake's own model, by formula from its face's
    /// area A and perimeter P and its path's length L. Following the path, by Pappus's
    /// theorems: A·L, and P·L (and 2A, an open path's ends). Fixed: A times how far the path
    /// rises out of the face's plane from its first point to its last (a closed path's
    /// none), and P·L (and 2A). A path in the face's own plane (its plane the face's) has
    /// none, as the kernel refuses it. Its box the face's and the path's curves' together, and its
    /// centre that box's.
    fn along(regions: &FaceRegions, path: &SweepPath, orientation: SweepOrientation) -> Self {
        let faces = Measured::faces(regions);
        let mut perimeter = 0.0;
        for region in &regions.regions {
            for curves in region.loops() {
                perimeter += area_and_perimeter(curves).1;
            }
        }
        // The path's length: its curves' lengths summed, as a loop's perimeter is.
        let length = area_and_perimeter(&path.curves).1;
        let closed = path.is_closed();
        let ends = if closed { 0.0 } else { 2.0 * faces.area };
        // A path in the face's own plane slides the face within it: no volume, either way.
        let normal = regions.plane.normal();
        let across = cross(normal, path.plane.normal());
        let apart = dot(
            normal,
            sub(
                path.plane.place([0.0, 0.0]),
                regions.plane.place([0.0, 0.0]),
            ),
        );
        let in_plane = dot(across, across) == 0.0 && apart == 0.0;
        let volume = match orientation {
            _ if in_plane => 0.0,
            SweepOrientation::Follow => faces.area * length,
            SweepOrientation::Fixed => {
                let points = path.points();
                match (points.first(), points.last()) {
                    (Some(&first), Some(&last)) if !closed => {
                        let rise = sub(path.plane.place(last), path.plane.place(first));
                        faces.area * dot(rise, regions.plane.normal()).abs()
                    }
                    _ => 0.0,
                }
            }
        };
        let route = FaceRegions {
            plane: path.plane,
            regions: vec![Region {
                outer: path.curves.clone(),
                holes: Vec::new(),
            }],
        };
        let [a_low, a_high] = faces.bounds;
        let [b_low, b_high] = curves_bounds(&route);
        let low = [0, 1, 2].map(|k| a_low[k].min(b_low[k]));
        let high = [0, 1, 2].map(|k| a_high[k].max(b_high[k]));
        Measured {
            volume,
            area: perimeter * length + ends,
            moment: [0, 1, 2].map(|k| (low[k] + high[k]) / 2.0 * volume),
            bounds: [low, high],
        }
    }

    /// A sweep's measures, the fake's own model, by formula from its faces' area A,
    /// perimeter P, and box. A prism: A times its height along the plane's normal, 2A plus P
    /// times its length, the box of the faces at its start and its end, and the centre of
    /// that box (exact for a rectangle swept square). A revolution, by Pappus's theorems with
    /// the faces' box centre at distance r̄ from the axis: A·r̄·θ, P·r̄·θ (and 2A, short of a
    /// whole turn), the centre where the axis's point is, and a cube about it reaching as far
    /// as the faces' box's farthest corner. A helix of T turns at pitch p, by the same
    /// theorems with the box centre at r̄ from the axis: A·2π·r̄·T, P·T·√((2π·r̄)² + p²) + 2A
    /// (which leaves out the profile's own rise along its outline, so it runs high by about
    /// p²/(4(4π²r̄² + p²)) of the sides for a disc or a square), the centre on the axis
    /// halfway along the helix's height p·T from the box centre's (back along the axis when
    /// reversed), and a cube about it reaching as far as the faces' box's farthest corner from
    /// the axis's point, and half the height further.
    fn swept(regions: &FaceRegions, sweep: &Sweep) -> Self {
        let faces = Measured::faces(regions);
        let mut perimeter = 0.0;
        for region in &regions.regions {
            for curves in region.loops() {
                perimeter += area_and_perimeter(curves).1;
            }
        }
        let [low, high] = faces.bounds;
        let middle = [0, 1, 2].map(|k| (low[k] + high[k]) / 2.0);
        let size = |a: [f64; 3]| dot(a, a).sqrt();
        let (volume, area, center, bounds) = match *sweep {
            Sweep::Prism { start, vector } => {
                let height = dot(vector, regions.plane.normal()).abs();
                let at = |p: [f64; 3], by: [f64; 3]| [0, 1, 2].map(|k| p[k] + by[k]);
                let end = at(start, vector);
                let lowest = [0, 1, 2].map(|k| (low[k] + start[k]).min(low[k] + end[k]));
                let highest = [0, 1, 2].map(|k| (high[k] + start[k]).max(high[k] + end[k]));
                (
                    faces.area * height,
                    2.0 * faces.area + perimeter * size(vector),
                    [0, 1, 2].map(|k| (lowest[k] + highest[k]) / 2.0),
                    [lowest, highest],
                )
            }
            Sweep::Revolution { axis, angle, .. } => {
                let from = |p: [f64; 3]| {
                    let w = [0, 1, 2].map(|k| p[k] - axis.origin[k]);
                    let along = dot(w, axis.direction);
                    size([0, 1, 2].map(|k| w[k] - along * axis.direction[k]))
                };
                let radius = from(middle);
                let reach = (0..8)
                    .map(|c: usize| {
                        let corner =
                            [0, 1, 2].map(|k| if c >> k & 1 == 1 { high[k] } else { low[k] });
                        size([0, 1, 2].map(|k| corner[k] - axis.origin[k]))
                    })
                    .fold(0.0, f64::max);
                let caps = if silico_protocol::is_whole_turn(angle) {
                    0.0
                } else {
                    2.0 * faces.area
                };
                (
                    faces.area * radius * angle,
                    perimeter * radius * angle + caps,
                    axis.origin,
                    [
                        axis.origin.map(|c| c - reach),
                        axis.origin.map(|c| c + reach),
                    ],
                )
            }
            Sweep::Helix {
                axis,
                pitch,
                whole,
                part,
                reversed,
                ..
            } => {
                let turns = f64::from(whole) + part;
                let w = [0, 1, 2].map(|k| middle[k] - axis.origin[k]);
                let along = dot(w, axis.direction);
                let radius = size([0, 1, 2].map(|k| w[k] - along * axis.direction[k]));
                let height = pitch * turns;
                let rise = if reversed { -height } else { height } / 2.0;
                let center = [0, 1, 2].map(|k| axis.origin[k] + (along + rise) * axis.direction[k]);
                let reach = (0..8)
                    .map(|c: usize| {
                        let corner =
                            [0, 1, 2].map(|k| if c >> k & 1 == 1 { high[k] } else { low[k] });
                        size([0, 1, 2].map(|k| corner[k] - axis.origin[k]))
                    })
                    .fold(0.0, f64::max)
                    + height / 2.0;
                let tau = std::f64::consts::TAU;
                (
                    faces.area * tau * radius * turns,
                    perimeter * turns * ((tau * radius) * (tau * radius) + pitch * pitch).sqrt()
                        + 2.0 * faces.area,
                    center,
                    [center.map(|c| c - reach), center.map(|c| c + reach)],
                )
            }
        };
        Measured {
            volume,
            area,
            moment: center.map(|c| c * volume),
            bounds,
        }
    }

    fn moved(self, offset: [f64; 3]) -> Self {
        let [low, high] = self.bounds;
        Measured {
            moment: [0, 1, 2].map(|i| self.moment[i] + self.volume * offset[i]),
            bounds: [
                [0, 1, 2].map(|i| low[i] + offset[i]),
                [0, 1, 2].map(|i| high[i] + offset[i]),
            ],
            ..self
        }
    }

    /// A shape's measures less what of `tool` lies in its box, as if the tool were spread
    /// evenly through its own box and the shape filled its: its volume and moment less the
    /// tool's in proportion to the share of the tool's box inside the shape's, its area
    /// more by that share of the tool's, its box its own. Exact for a prism of a rectangle
    /// cut square into a box (a pocket), and for a box in a box; the fake's own model
    /// otherwise, and never below no volume: a tool whose share outweighs the shape (a sphere
    /// cut by a box round it) leaves 0, as if it took all of it.
    fn less(self, tool: Measured) -> Self {
        let ([a_low, a_high], [b_low, b_high]) = (self.bounds, tool.bounds);
        let size = |low: [f64; 3], high: [f64; 3]| -> f64 {
            (0..3).map(|k| (high[k] - low[k]).max(0.0)).product()
        };
        let inside = size(
            [0, 1, 2].map(|k| a_low[k].max(b_low[k])),
            [0, 1, 2].map(|k| a_high[k].min(b_high[k])),
        );
        let whole = size(b_low, b_high);
        let share = if whole > 0.0 { inside / whole } else { 0.0 };
        Measured {
            volume: (self.volume - share * tool.volume).max(0.0),
            area: self.area + share * tool.area,
            moment: [0, 1, 2].map(|i| self.moment[i] - share * tool.moment[i]),
            bounds: self.bounds,
        }
    }

    /// What of `tool` lies in this shape's box, as [`less`](Self::less) takes it: the tool's
    /// volume, area, and moment in proportion to the share of the tool's box inside this
    /// shape's, its box the two boxes' overlap. Exact for a box inside another; the fake's
    /// own model otherwise.
    fn within(self, tool: Measured) -> Self {
        let ([a_low, a_high], [b_low, b_high]) = (self.bounds, tool.bounds);
        let low = [0, 1, 2].map(|k| a_low[k].max(b_low[k]));
        let high = [0, 1, 2].map(|k| a_high[k].min(b_high[k]).max(low[k]));
        let size = |low: [f64; 3], high: [f64; 3]| -> f64 {
            (0..3).map(|k| (high[k] - low[k]).max(0.0)).product()
        };
        let whole = size(b_low, b_high);
        let share = if whole > 0.0 {
            size(low, high) / whole
        } else {
            0.0
        };
        Measured {
            volume: share * tool.volume,
            area: share * tool.area,
            moment: tool.moment.map(|m| share * m),
            bounds: [low, high],
        }
    }

    /// Two shapes' measures together, as if they didn't touch.
    fn with(self, other: Measured) -> Self {
        let ([a_low, a_high], [b_low, b_high]) = (self.bounds, other.bounds);
        Measured {
            volume: self.volume + other.volume,
            area: self.area + other.area,
            moment: [0, 1, 2].map(|i| self.moment[i] + other.moment[i]),
            bounds: [
                [0, 1, 2].map(|i| a_low[i].min(b_low[i])),
                [0, 1, 2].map(|i| a_high[i].max(b_high[i])),
            ],
        }
    }
}

/// A placement as an affine map, `p ↦ a·(p − origin) + origin + offset`: its matrix (rows),
/// the point it turns or reflects about, and its move.
fn affine(placement: &Placement) -> ([[f64; 3]; 3], [f64; 3], [f64; 3]) {
    const IDENTITY: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    // Rodrigues's rotation about the unit `k`, right-handed.
    let turn = |k: [f64; 3], angle: f64| {
        let (sin, cos) = (libm::sin(angle), libm::cos(angle));
        let cross = [[0.0, -k[2], k[1]], [k[2], 0.0, -k[0]], [-k[1], k[0], 0.0]];
        [0, 1, 2].map(|i| {
            [0, 1, 2].map(|j| cos * IDENTITY[i][j] + sin * cross[i][j] + (1.0 - cos) * k[i] * k[j])
        })
    };
    match *placement {
        // `then` after the move: p ↦ a·(p + before − origin) + origin + offset.
        Placement::Moved { before, then } => {
            let (a, origin, offset) = affine(&Placement::from(then));
            let moved = [0, 1, 2].map(|i| offset[i] + dot(a[i], before));
            (a, origin, moved)
        }
        Placement::Translation { offset } => (IDENTITY, [0.0; 3], offset),
        Placement::Rotation { axis, angle } => (turn(axis.direction, angle), axis.origin, [0.0; 3]),
        Placement::Mirror { origin, normal: n } => (
            [0, 1, 2].map(|i| [0, 1, 2].map(|j| IDENTITY[i][j] - 2.0 * n[i] * n[j])),
            origin,
            [0.0; 3],
        ),
        Placement::TurnedAndMoved {
            axis,
            angle,
            offset,
        } => (turn(axis.direction, angle), axis.origin, offset),
    }
}

impl Measured {
    /// A shape's measures with the shape placed as `placement` says: its volume and area
    /// its own, its center placed, and its box the box around its own box's corners placed.
    fn placed(self, placement: &Placement) -> Self {
        let (a, origin, offset) = affine(placement);
        let place = |p: [f64; 3]| {
            let d = sub(p, origin);
            [0, 1, 2].map(|i| dot(a[i], d) + origin[i] + offset[i])
        };
        let [low, high] = self.bounds;
        let corners = (0..8)
            .map(|c| place([0, 1, 2].map(|k| if c >> k & 1 == 0 { low[k] } else { high[k] })));
        let mut bounds = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
        for corner in corners {
            for k in 0..3 {
                bounds[0][k] = bounds[0][k].min(corner[k]);
                bounds[1][k] = bounds[1][k].max(corner[k]);
            }
        }
        let moment = if self.volume == 0.0 {
            self.moment
        } else {
            place(self.moment.map(|m| m / self.volume)).map(|c| c * self.volume)
        };
        Measured {
            moment,
            bounds,
            ..self
        }
    }
}

/// A placement as one word of a shape's bytes, its values as Rust writes them, which read
/// back as the same numbers: `t:20,0,0` (a translation by its offset), `r:` (a rotation: the
/// axis's point, its direction, the angle), `m:` (a mirror: the plane's point, its normal),
/// `tm:` (a rotation's values, then the move's); a moved one `mv:` and its move before, then
/// `;` and its placement's word.
fn placement_word(placement: &Placement) -> String {
    let (tag, values): (&str, Vec<f64>) = match *placement {
        Placement::Moved { before, then } => {
            let before: Vec<String> = before.iter().map(f64::to_string).collect();
            return format!(
                "mv:{};{}",
                before.join(","),
                placement_word(&Placement::from(then))
            );
        }
        Placement::Translation { offset } => ("t", offset.to_vec()),
        Placement::Rotation { axis, angle } => (
            "r",
            axis.origin
                .into_iter()
                .chain(axis.direction)
                .chain([angle])
                .collect(),
        ),
        Placement::Mirror { origin, normal } => ("m", origin.into_iter().chain(normal).collect()),
        Placement::TurnedAndMoved {
            axis,
            angle,
            offset,
        } => (
            "tm",
            axis.origin
                .into_iter()
                .chain(axis.direction)
                .chain([angle])
                .chain(offset)
                .collect(),
        ),
    };
    let values: Vec<String> = values.iter().map(f64::to_string).collect();
    format!("{tag}:{}", values.join(","))
}

/// The placement a word of a shape's bytes says, if it's one ([`placement_word`]).
fn parse_placement(word: &str) -> Option<Placement> {
    if let Some(rest) = word.strip_prefix("mv:") {
        let (before, then) = rest.split_once(';')?;
        let b: Vec<f64> = before
            .split(',')
            .map(|w| w.parse::<f64>().ok().filter(|v| v.is_finite()))
            .collect::<Option<_>>()?;
        let then = parse_placement(then)?.rigid()?;
        return match *b.as_slice() {
            [x, y, z] => Some(Placement::Moved {
                before: [x, y, z],
                then,
            }),
            _ => None,
        };
    }
    let (tag, values) = word.split_once(':')?;
    let v: Vec<f64> = values
        .split(',')
        .map(|w| w.parse::<f64>().ok().filter(|v| v.is_finite()))
        .collect::<Option<_>>()?;
    let axis = |v: &[f64]| Axis {
        origin: [v[0], v[1], v[2]],
        direction: [v[3], v[4], v[5]],
    };
    Some(match (tag, v.as_slice()) {
        ("t", &[x, y, z]) => Placement::Translation { offset: [x, y, z] },
        ("r", &[.., angle]) if v.len() == 7 => Placement::Rotation {
            axis: axis(&v),
            angle,
        },
        ("m", &[ox, oy, oz, nx, ny, nz]) => Placement::Mirror {
            origin: [ox, oy, oz],
            normal: [nx, ny, nz],
        },
        ("tm", &[.., angle, x, y, z]) if v.len() == 10 => Placement::TurnedAndMoved {
            axis: axis(&v),
            angle,
            offset: [x, y, z],
        },
        _ => return None,
    })
}

/// `value`, with a zero of either sign as 0: the kernel makes a primitive the same whatever
/// the sign of a zero in its values.
fn zeroed(value: f64) -> f64 {
    if value == 0.0 { 0.0 } else { value }
}

/// A primitive's name and values, its zeros unsigned.
fn primitive_parts(primitive: &Primitive) -> (&'static str, Vec<f64>) {
    let values = primitive.values().into_iter().map(zeroed).collect();
    (primitive.name(), values)
}

/// A primitive as a line of a shape's bytes: `box 40 20 10`. Numbers are written as Rust
/// writes them, which reads back as the same number.
fn primitive_line(primitive: &Primitive) -> String {
    let (name, values) = primitive_parts(primitive);
    let mut line = name.to_owned();
    for value in values {
        line.push_str(&format!(" {value}"));
    }
    line
}

/// A primitive in an expression: `box(40, 20, 10)`.
fn primitive_text(primitive: &Primitive) -> String {
    let (name, values) = primitive_parts(primitive);
    let values: Vec<String> = values.iter().map(f64::to_string).collect();
    format!("{name}({})", values.join(", "))
}

/// The boolean `name` names.
fn parse_boolean(name: &str) -> Option<BooleanOp> {
    BooleanOp::ALL.into_iter().find(|op| op.word() == name)
}

/// The step a line of a shape's bytes says, if it's one. Whether it's written canonically
/// is [`Symbolic::read`]'s to check.
fn parse_step(line: &str) -> Option<Step> {
    let mut words = line.split(' ');
    let name = words.next()?;
    let words: Vec<&str> = words.collect();
    let number = |w: &str| w.parse::<f64>().ok().filter(|v| v.is_finite());
    let numbers = || -> Option<Vec<f64>> { words.iter().map(|w| number(w)).collect() };
    let index = |w: &str| w.parse::<usize>().ok();
    if name == "faces" {
        return parse_faces(&words).map(|regions| Step::Faces(Box::new(regions)));
    }
    if let ("along", [input, orientation, placement, rest @ ..]) = (name, words.as_slice()) {
        let orientation = [SweepOrientation::Follow, SweepOrientation::Fixed]
            .into_iter()
            .find(|o| orientation_word(*o) == *orientation)?;
        let placement = number(placement)?;
        let (plane, rest) = parse_plane(rest)?;
        let ("path", curves) = rest.split_first().map(|(w, r)| (*w, r))? else {
            return None;
        };
        let path = SweepPath {
            plane,
            curves: parse_curves(curves)?,
        };
        // Only what a request could have asked.
        silico_protocol::check_sweep(&path, placement).ok()?;
        return Some(Step::Along {
            input: index(input)?,
            path: Box::new(path),
            orientation,
            placement,
        });
    }
    if let ("copies", [op, base, tool, rest @ ..]) = (name, words.as_slice()) {
        let op = match parse_boolean(op)? {
            BooleanOp::Fuse => CopiesOp::Fuse,
            BooleanOp::Cut => CopiesOp::Cut,
            BooleanOp::Common => return None,
        };
        let (with_tool, placements) = match rest {
            ["tool", placements @ ..] => (true, placements),
            placements => (false, placements),
        };
        let placements: Vec<Placement> = placements
            .iter()
            .map(|w| parse_placement(w))
            .collect::<Option<_>>()?;
        // Only what a request could have asked.
        silico_protocol::check_copies(&placements, with_tool).ok()?;
        return Some(Step::Copies {
            op,
            base: index(base)?,
            tool: index(tool)?,
            placements,
            with_tool,
        });
    }
    if let (Some(op), [base, tool]) = (parse_boolean(name), words.as_slice()) {
        return Some(Step::Boolean {
            op,
            base: index(base)?,
            tool: index(tool)?,
        });
    }
    Some(match (name, words.as_slice()) {
        ("translate", [input, x, y, z]) => Step::Translate {
            input: index(input)?,
            offset: [number(x)?, number(y)?, number(z)?],
        },
        ("prism" | "revolution" | "helix", [input, values @ ..]) => Step::Sweep {
            input: index(input)?,
            sweep: Sweep::parse(
                name,
                &values
                    .iter()
                    .map(|w| number(w))
                    .collect::<Option<Vec<_>>>()?,
            )?,
        },
        ("point", [x, y, z]) => Step::Point([number(x)?, number(y)?, number(z)?]),
        ("loft", [first, count, ruled, closed]) => Step::Loft {
            first: index(first)?,
            count: index(count)?,
            ruled: match *ruled {
                "ruled" => true,
                "smooth" => false,
                _ => return None,
            },
            closed: match *closed {
                "closed" => true,
                "open" => false,
                _ => return None,
            },
        },
        ("thick", [input, thickness, join, faces]) => Step::Thick {
            input: index(input)?,
            thickness: number(thickness)?,
            join: match *join {
                "arc" => ThickJoin::Arc,
                "intersection" => ThickJoin::Intersection,
                _ => return None,
            },
            // Which are the input's, [`Symbolic::read`] checks.
            faces: faces
                .split(',')
                .map(|f| f.parse::<u32>().ok())
                .collect::<Option<_>>()?,
        },
        ("draft", [input, angle, px, py, pz, nx, ny, nz, ux, uy, uz, faces]) => Step::Draft {
            input: index(input)?,
            angle: number(angle)?,
            point: [number(px)?, number(py)?, number(pz)?],
            normal: [number(nx)?, number(ny)?, number(nz)?],
            pull: [number(ux)?, number(uy)?, number(uz)?],
            // Which are the input's, [`Symbolic::read`] checks.
            faces: faces
                .split(',')
                .map(|f| f.parse::<u32>().ok())
                .collect::<Option<_>>()?,
        },
        ("fillet" | "chamfer", [input, size, edges]) => Step::Dress {
            chamfer: name == "chamfer",
            input: index(input)?,
            size: number(size)?,
            // Which are the input's, [`Symbolic::read`] checks.
            edges: edges
                .split(',')
                .map(|e| e.parse::<u32>().ok())
                .collect::<Option<_>>()?,
        },
        _ => Step::Primitive(parse_primitive(name, &numbers()?)?),
    })
}

/// The primitive a line names with these values, if the protocol's check accepts it: the
/// fake reads only what a request could have made.
fn parse_primitive(name: &str, values: &[f64]) -> Option<Primitive> {
    let primitive = match (name, values) {
        ("box", &[dx, dy, dz]) => Primitive::Box { dx, dy, dz },
        ("cylinder", &[radius, height]) => Primitive::Cylinder { radius, height },
        ("sphere", &[radius]) => Primitive::Sphere { radius },
        ("cone", &[radius1, radius2, height]) => Primitive::Cone {
            radius1,
            radius2,
            height,
        },
        ("torus", &[major_radius, minor_radius]) => Primitive::Torus {
            major_radius,
            minor_radius,
        },
        _ => return None,
    };
    primitive.check().is_ok().then_some(primitive)
}

/// How faces made from regions number their elements, as the kernel makes them: a face
/// for each region in order, an edge for each curve in order, and a vertex for each point,
/// numbered as OCCT first meets them, loop by loop (a loop's points in order, or a circle's
/// one vertex).
struct FacesLayout {
    counts: ElementCounts,
    topology: Topology,
    /// The vertex of each point, in the order sent.
    points: Vec<u32>,
}

impl FacesLayout {
    fn of(regions: &FaceRegions) -> Self {
        let mut layout = FacesLayout {
            counts: ElementCounts::default(),
            topology: Topology::default(),
            points: Vec::new(),
        };
        let (mut edge, mut vertex) = (0u32, 0u32);
        for region in &regions.regions {
            let mut face_edges = Vec::new();
            for (contour, curves) in region.loops().enumerate() {
                let first_edge = edge + 1;
                let first_vertex = vertex + 1;
                let is_circle = matches!(curves, [Curve::Circle { .. }]);
                let n = u32::try_from(curves.len()).unwrap_or(u32::MAX);
                for i in 0..n {
                    edge += 1;
                    face_edges.push(edge);
                    layout.topology.edge_vertices.push(if is_circle {
                        vec![first_vertex]
                    } else {
                        vec![first_vertex + i, first_vertex + (i + 1) % n]
                    });
                }
                if is_circle {
                    vertex += 1;
                } else {
                    layout.points.extend(first_vertex..first_vertex + n);
                    vertex += n;
                }
                if contour == 0 {
                    layout
                        .topology
                        .outer_edges
                        .push((first_edge..=edge).collect());
                }
            }
            layout.topology.face_edges.push(face_edges);
        }
        layout.counts = ElementCounts {
            faces: u32::try_from(regions.regions.len()).unwrap_or(u32::MAX),
            edges: edge,
            vertices: vertex,
            solids: 0,
        };
        layout
    }
}

/// The box in model space around faces' curves: on an origin plane, whose axes point along
/// model space's, the box of the curves in the sketch's coordinates, its corners placed; on
/// a face frame, in model space.
fn curves_bounds(regions: &FaceRegions) -> [[f64; 3]; 2] {
    match regions.plane {
        SketchPlane::Face(frame) => frame_box(frame, regions),
        plane @ (SketchPlane::Xy | SketchPlane::Xz | SketchPlane::Yz) => {
            let [low, high] = sketch_box(regions);
            [plane.place(low), plane.place(high)]
        }
    }
}

/// The box around faces' curves in the sketch's own coordinates: each line's and arc's
/// ends, each circle's square, and each quarter turn an arc passes, where it reaches
/// furthest along an axis. On an origin plane, whose axes point along model space's, its
/// corners placed are the faces' box.
fn sketch_box(regions: &FaceRegions) -> [[f64; 2]; 2] {
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    let mut include = |p: [f64; 2]| {
        for k in 0..2 {
            low[k] = low[k].min(p[k]);
            high[k] = high[k].max(p[k]);
        }
    };
    for curve in regions.curves() {
        match *curve {
            Curve::Line { start, end } => {
                include(start);
                include(end);
            }
            Curve::Circle { center, radius } => {
                include([center[0] - radius, center[1] - radius]);
                include([center[0] + radius, center[1] + radius]);
            }
            Curve::Arc {
                center,
                start,
                end,
                radius,
                start_angle,
                end_angle,
            } => {
                include(start);
                include(end);
                // Each quarter turn the arc passes: where it reaches furthest along an
                // axis.
                let quarter = std::f64::consts::FRAC_PI_2;
                let (from, to) = (start_angle.min(end_angle), start_angle.max(end_angle));
                let mut k = libm::ceil(from / quarter);
                while k * quarter <= to {
                    let [x, y] = match k.rem_euclid(4.0) as u8 {
                        0 => [1.0, 0.0],
                        1 => [0.0, 1.0],
                        2 => [-1.0, 0.0],
                        _ => [0.0, -1.0],
                    };
                    include([center[0] + radius * x, center[1] + radius * y]);
                    k += 1.0;
                }
            }
        }
    }
    [low, high]
}

/// The box in model space around faces' curves on a face frame, whose axes may point any
/// way: each line's and arc's ends placed, and each circle's or arc's furthest reach along
/// each axis k. About its centre a placed, a round is a + r(x cos t + y sin t), whose k-th
/// coordinate reaches a_k ± r·√(x_k² + y_k²) at t = φ_k and φ_k + π, φ_k the angle of
/// (x_k, y_k): a circle reaches both, an arc those it passes.
fn frame_box(frame: FaceFrame, regions: &FaceRegions) -> [[f64; 3]; 2] {
    let plane = SketchPlane::Face(frame);
    let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let mut include = |k: usize, v: f64| {
        low[k] = low[k].min(v);
        high[k] = high[k].max(v);
    };
    // Whether `angle`, a turn on or back any number of times, is from `from` to `to`.
    let passes = |angle: f64, from: f64, to: f64| {
        let turns = libm::ceil((from - angle) / std::f64::consts::TAU);
        angle + turns * std::f64::consts::TAU <= to
    };
    for curve in regions.curves() {
        let (center, radius, sweep) = match *curve {
            Curve::Line { start, end } => {
                for p in [start, end] {
                    let p = plane.place(p);
                    (0..3).for_each(|k| include(k, p[k]));
                }
                continue;
            }
            Curve::Circle { center, radius } => (center, radius, None),
            Curve::Arc {
                center,
                start,
                end,
                radius,
                start_angle,
                end_angle,
            } => {
                for p in [start, end] {
                    let p = plane.place(p);
                    (0..3).for_each(|k| include(k, p[k]));
                }
                (
                    center,
                    radius,
                    Some((start_angle.min(end_angle), start_angle.max(end_angle))),
                )
            }
        };
        let a = plane.place(center);
        for (k, a_k) in a.into_iter().enumerate() {
            let reach = radius * libm::hypot(frame.x[k], frame.y[k]);
            let phase = libm::atan2(frame.y[k], frame.x[k]);
            for (angle, sign) in [(phase, 1.0), (phase + std::f64::consts::PI, -1.0)] {
                if sweep.is_none_or(|(from, to)| passes(angle, from, to)) {
                    include(k, a_k + sign * reach);
                }
            }
        }
    }
    [low, high]
}

/// A plane in a shape's bytes: its word ([`SketchPlane::word`]), and a face frame's nine
/// numbers after it, its origin, x, and y, each as Rust writes it (a zero of either sign as
/// 0, as a curve's numbers are).
fn plane_line(plane: SketchPlane) -> String {
    let mut line = plane.word().to_owned();
    if let SketchPlane::Face(frame) = plane {
        for value in [frame.origin, frame.x, frame.y].into_iter().flatten() {
            line.push_str(&format!(" {}", value + 0.0));
        }
    }
    line
}

/// Faces as a line of a shape's bytes: `faces xy region loop line 0 0 4 0 ... loop circle 2
/// 1.5 0.5`, every number as Rust writes it, which reads back as the same number (a zero of
/// either sign written as 0).
fn faces_line(regions: &FaceRegions) -> String {
    let mut line = format!("faces {}", plane_line(regions.plane));
    for region in &regions.regions {
        line.push_str(" region");
        for curves in region.loops() {
            line.push_str(" loop");
            line.push_str(&curves_words(curves));
        }
    }
    line
}

/// A sweep along a path as a line of a shape's bytes: `along 0 follow 2.5 xz path line 0 0
/// 0 10 arc ...`, every number as Rust writes it (a zero of either sign written as 0).
fn along_line(
    input: usize,
    path: &SweepPath,
    orientation: SweepOrientation,
    placement: f64,
) -> String {
    format!(
        "along {input} {} {} {} path{}",
        orientation_word(orientation),
        placement + 0.0,
        plane_line(path.plane),
        curves_words(&path.curves)
    )
}

fn orientation_word(orientation: SweepOrientation) -> &'static str {
    match orientation {
        SweepOrientation::Follow => "follow",
        SweepOrientation::Fixed => "fixed",
    }
}

/// Curves as words of a shape's bytes, each with a space before it: ` line 0 0 4 0`, ` arc
/// ...`, ` circle 2 1.5 0.5`.
fn curves_words(curves: &[Curve]) -> String {
    let mut line = String::new();
    for curve in curves {
        let (word, values): (&str, Vec<f64>) = match *curve {
            Curve::Line { start, end } => ("line", vec![start[0], start[1], end[0], end[1]]),
            Curve::Arc {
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
            Curve::Circle { center, radius } => ("circle", vec![center[0], center[1], radius]),
        };
        line.push(' ');
        line.push_str(word);
        // A zero of either sign as 0, as the kernel places points: one shape's bytes
        // whatever the sign of its zeros.
        for value in values {
            line.push_str(&format!(" {}", value + 0.0));
        }
    }
    line
}

/// Faces in an expression: `faces(xy, 2 regions, 9 curves)`.
fn faces_text(regions: &FaceRegions) -> String {
    format!(
        "faces({}, {} regions, {} curves)",
        regions.plane.word(),
        regions.regions.len(),
        regions.curves().count()
    )
}

/// The regions a `faces` line's words (after `faces`) say, if the protocol's check accepts
/// them: the fake reads only what a request could have made.
fn parse_faces(words: &[&str]) -> Option<FaceRegions> {
    let (plane, rest) = parse_plane(words)?;
    let mut regions = Vec::new();
    // Each region's words, after the "region" that starts it.
    let mut parts = rest.split(|w| *w == "region");
    if !parts.next()?.is_empty() {
        return None;
    }
    for region in parts {
        let mut loops = region.split(|w| *w == "loop");
        if !loops.next()?.is_empty() {
            return None;
        }
        let mut contours: Vec<Vec<Curve>> = Vec::new();
        for words in loops {
            contours.push(parse_curves(words)?);
        }
        let mut contours = contours.into_iter();
        regions.push(Region {
            outer: contours.next()?,
            holes: contours.collect(),
        });
    }
    let regions = FaceRegions { plane, regions };
    regions.check().is_ok().then_some(regions)
}

/// A plane, as [`plane_line`] writes it, at the start of `words`, and the words after it.
fn parse_plane<'a, 'b>(words: &'a [&'b str]) -> Option<(SketchPlane, &'a [&'b str])> {
    let number = |w: &str| w.parse::<f64>().ok().filter(|v| v.is_finite());
    Some(match words.split_first()? {
        (&"frame", rest) => {
            let (values, rest) = rest.split_first_chunk::<9>()?;
            let mut values = values.iter().map(|w| number(w));
            let mut next = || -> Option<[f64; 3]> {
                Some([values.next()??, values.next()??, values.next()??])
            };
            let frame = FaceFrame {
                origin: next()?,
                x: next()?,
                y: next()?,
            };
            (SketchPlane::Face(frame), rest)
        }
        (plane, rest) => (
            SketchPlane::ORIGIN_PLANES
                .into_iter()
                .find(|p| p.word() == *plane)?,
            rest,
        ),
    })
}

/// Curves, as [`curves_words`] writes them, filling `words`.
fn parse_curves(words: &[&str]) -> Option<Vec<Curve>> {
    let number = |w: &str| w.parse::<f64>().ok().filter(|v| v.is_finite());
    let point = |x: &str, y: &str| Some([number(x)?, number(y)?]);
    let mut curves = Vec::new();
    let mut rest = words;
    while let Some((&word, after)) = rest.split_first() {
        let (curve, used) = match (word, after) {
            ("line", [sx, sy, ex, ey, ..]) => (
                Curve::Line {
                    start: point(sx, sy)?,
                    end: point(ex, ey)?,
                },
                4,
            ),
            ("arc", [cx, cy, sx, sy, ex, ey, r, a0, a1, ..]) => (
                Curve::Arc {
                    center: point(cx, cy)?,
                    start: point(sx, sy)?,
                    end: point(ex, ey)?,
                    radius: number(r)?,
                    start_angle: number(a0)?,
                    end_angle: number(a1)?,
                },
                9,
            ),
            ("circle", [cx, cy, r, ..]) => (
                Curve::Circle {
                    center: point(cx, cy)?,
                    radius: number(r)?,
                },
                3,
            ),
            _ => return None,
        };
        curves.push(curve);
        rest = after.get(used..)?;
    }
    Some(curves)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edges_sides_are_a_corner_of_its_two_faces_or_a_seam_of_its_one() {
        use silico_protocol::{EdgeSide, EdgeSides};
        // Edge 1 on no face, 2 on one, 3 on two, and 4 on three.
        let faces = [vec![2, 4], vec![3, 4], vec![4, 3]];
        let asked = |edge, point| edge_sides(&faces, 4, edge, point);
        let sides = |edge, point| match asked(edge, point) {
            Ok(Reply::EdgeSides(sides)) => sides,
            other => panic!("{other:?}"),
        };
        let side = |face, normal, into| EdgeSide { face, normal, into };
        let up = [0.0, 0.0, 1.0];
        assert_eq!(
            sides(3, [3.0, 0.25, 0.0]),
            EdgeSides {
                at: [3.0, 0.25, 0.0],
                sides: [
                    side(2, up, [-1.0, 0.0, 0.0]),
                    side(3, [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
                ],
            }
        );
        assert_eq!(
            sides(2, [2.0, 1.0, 5e-8]),
            EdgeSides {
                at: [2.0, 1.0, 0.0],
                sides: [side(1, up, [-1.0, 0.0, 0.0]), side(1, up, [1.0, 0.0, 0.0])],
            }
        );
        // Each is sides an edge can have: a box's outer edge, and a smooth one.
        for (edge, angle) in [(3, 90.0), (2, 180.0)] {
            let sides = sides(edge, [f64::from(edge), 0.0, 0.0]);
            assert_eq!(sides.fault(), None);
            assert_eq!(crate::simulation::inside_angle(&sides), Some(angle));
        }
        // An edge on none or on three, one past the last, and a point off the edge past its
        // end, by 3-4-5 (off one that's on three too), are refused.
        for (edge, point, message) in [
            (
                1,
                [1.0, 0.0, 0.0],
                "Edge1 is on no face, so it has no sides",
            ),
            (
                4,
                [4.0, 0.0, 0.0],
                "faces lie on 3 sides of Edge4, not 2 (solids touch along it)",
            ),
            (
                5,
                [5.0, 0.0, 0.0],
                "edge, edge 5, doesn't exist: its shape has edges 1 to 4",
            ),
            (
                4,
                [4.0, 4.0, 4.0],
                "the point is 5 mm from Edge4, and a point is on it within 1e-7 mm",
            ),
            (
                0,
                [0.0; 3],
                "elements are numbered from 1, so edge can't be 0",
            ),
            (
                3,
                [3.0, -3.0, 4.0],
                "the point is 5 mm from Edge3, and a point is on it within 1e-7 mm",
            ),
            (
                3,
                [3.0, 4.0, 4.0],
                "the point is 5 mm from Edge3, and a point is on it within 1e-7 mm",
            ),
        ] {
            let e = asked(edge, point).unwrap_err();
            assert_eq!(e.message(), message);
            assert_eq!(e.code(), ErrorCode::InvalidInput);
        }
        // Just past its end, and just to the side of it, are on it.
        assert_eq!(sides(3, [3.0, -9e-8, 0.0]).at, [3.0, 0.0, 0.0]);
        assert_eq!(sides(3, [3.0, 0.5, 1e-7]).at, [3.0, 0.5, 0.0]);
    }

    #[test]
    fn a_moved_placement_moves_first_then_places_and_reads_back_from_its_word() {
        // A hole's copy: moved by (1, 0, 0), then turned a quarter about z through the
        // origin. The point (2, 0, 0) goes to (3, 0, 0) and turns to (0, 3, 0), by hand; a
        // turn first would put it at (1, 2, 0).
        let moved = Placement::Moved {
            before: [1.0, 0.0, 0.0],
            then: silico_protocol::Rigid::Rotation {
                axis: silico_protocol::Axis {
                    origin: [0.0; 3],
                    direction: [0.0, 0.0, 1.0],
                },
                angle: std::f64::consts::FRAC_PI_2,
            },
        };
        let (a, origin, offset) = affine(&moved);
        let p = sub([2.0, 0.0, 0.0], origin);
        let placed = [0, 1, 2].map(|i| dot(a[i], p) + origin[i] + offset[i]);
        for (got, want) in placed.iter().zip([0.0, 3.0, 0.0]) {
            assert!((got - want).abs() < 1e-12, "{placed:?}");
        }
        // Its word reads back as itself.
        let word = placement_word(&moved);
        assert!(word.starts_with("mv:1,0,0;r:"), "{word}");
        assert_eq!(parse_placement(&word), Some(moved));
    }

    #[test]
    fn a_client_held_is_given_once_its_hold_is_dropped_unreleased() {
        let kernel = Arc::new(FakeKernel::new(1).unwrap());
        let hold = kernel.hold_clients(|thread| thread.name() == Some("held"));
        let (given, told) = std::sync::mpsc::channel();
        let asking = Arc::clone(&kernel);
        let held = std::thread::Builder::new()
            .name("held".to_owned())
            .spawn(move || {
                let _client = asking.client();
                given.send(()).unwrap();
            })
            .unwrap();
        assert!(
            told.recv_timeout(std::time::Duration::from_millis(300))
                .is_err(),
            "given while held"
        );
        // Dropped, never released: the client asked for is given. (Bounded, so a hold its
        // drop doesn't release fails here rather than hanging; the thread is then left.)
        drop(hold);
        told.recv_timeout(std::time::Duration::from_secs(30))
            .expect("the client wasn't given once its hold was dropped");
        held.join().unwrap();
    }

    #[test]
    fn a_client_asked_for_on_a_held_thread_is_given_once_the_hold_is_released_and_others_at_once() {
        let kernel = Arc::new(FakeKernel::new(1).unwrap());
        let hold = kernel.hold_clients(|thread| thread.name() == Some("held"));
        // Asked on a thread the hold doesn't pick: given at once.
        let _given = kernel.client();
        let (given, told) = std::sync::mpsc::channel();
        let asking = Arc::clone(&kernel);
        let held = std::thread::Builder::new()
            .name("held".to_owned())
            .spawn(move || {
                let _client = asking.client();
                given.send(()).unwrap();
            })
            .unwrap();
        assert!(
            told.recv_timeout(std::time::Duration::from_millis(300))
                .is_err(),
            "given while held"
        );
        hold.release();
        told.recv_timeout(std::time::Duration::from_secs(30))
            .unwrap();
        held.join().unwrap();
        // Released, it holds no more.
        let again = Arc::clone(&kernel);
        std::thread::Builder::new()
            .name("held".to_owned())
            .spawn(move || drop(again.client()))
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn copies_the_protocol_refuses_are_refused_as_the_kernel_refuses_them() {
        // Sent by hand, past the request's own check: the fake checks again, as the worker
        // does, naming the placement.
        let b = Symbolic::primitive(Primitive::Box {
            dx: 2.0,
            dy: 3.0,
            dz: 4.0,
        })
        .shape();
        let op = Op::Copies {
            base: b.clone(),
            tool: b,
            op: CopiesOp::Fuse,
            placements: vec![
                Placement::Translation {
                    offset: [5.0, 0.0, 0.0],
                },
                Placement::Translation {
                    offset: [0.0, 1e-9, 0.0],
                },
            ],
            with_tool: false,
        };
        let e = answer(&op).unwrap_err();
        assert_eq!(e.code(), ErrorCode::InvalidInput);
        assert_eq!(e.parameter(), Some("placements.1.offset"));
    }

    #[test]
    fn a_copies_shape_reads_only_as_written_and_as_a_request_could_have_made_it() {
        let text = |placements: &str| {
            ShapeData::checked(
                Blob::inline(
                    format!("{HEADER}\nbox 2 3 4\nbox 1 1 1\ncopies fuse 0 1 {placements}\n")
                        .into_bytes(),
                ),
                true,
            )
        };
        let read = |placements: &str| Symbolic::read(&text(placements)).is_ok();
        assert!(read(
            "t:5,0,0 r:0,0,0,0,0,1,1 m:1,0,0,1,0,0 tm:0,0,0,0,0,1,-1,0,0,2"
        ));
        for refused in [
            "",
            "t:0,0,0",
            "t:5,0",
            "t:5.0,0,0",
            "r:0,0,0,0,0,2,1",
            "r:0,0,0,0,0,1,0",
            "m:0,0,0,0,0,0",
            "tm:0,0,0,0,0,1,1,0,0,0",
            "q:1,2,3",
            "t:NaN,0,0",
            // Too few values for the axis a turn reads first: refused, never read past
            // their end.
            "r:1",
            "r:0,0,0,0,1",
            "tm:0,0,0,1",
            "tm:0,0,0,0,1",
        ] {
            assert!(!read(refused), "{refused:?} was read");
        }
        // With the tool, first and once: no placements, or any it could have sent with them.
        assert!(read("tool"));
        assert!(read("tool t:5,0,0 m:1,0,0,1,0,0"));
        for refused in ["t:5,0,0 tool", "tool tool", "tool t:0,0,0", "tools", "Tool"] {
            assert!(!read(refused), "{refused:?} was read");
        }
        // A common of copies is no copies.
        let common = ShapeData::checked(
            Blob::inline(
                format!("{HEADER}\nbox 2 3 4\nbox 1 1 1\ncopies common 0 1 t:5,0,0\n").into_bytes(),
            ),
            true,
        );
        assert!(Symbolic::read(&common).is_err());
    }

    fn square(low: f64, high: f64) -> Vec<Curve> {
        let corners = [[low, low], [high, low], [high, high], [low, high]];
        (0..4)
            .map(|i| Curve::Line {
                start: corners[i],
                end: corners[(i + 1) % 4],
            })
            .collect()
    }

    fn profile(plane: SketchPlane, outer: Vec<Curve>, holes: Vec<Vec<Curve>>) -> ShapeData {
        Symbolic::faces(&FaceRegions {
            plane,
            regions: vec![Region { outer, holes }],
        })
        .shape()
    }

    fn arc(center: [f64; 2], radius: f64, from: f64, to: f64) -> Curve {
        let at = |angle: f64| {
            [
                center[0] + radius * libm::cos(angle),
                center[1] + radius * libm::sin(angle),
            ]
        };
        Curve::Arc {
            center,
            start: at(from),
            end: at(to),
            radius,
            start_angle: from,
            end_angle: to,
        }
    }

    /// The fake's sweep along `path`, checked as the core reads the kernel's (a history for
    /// the face and the path, its topology sound, and the sweep's rule kept), with its
    /// history paired: unlike the core's reader, which keeps the raw history, this returns
    /// the pairs, as whatever names a sweep's elements will read them.
    fn swept_along(
        faces: ShapeData,
        path: SweepPath,
        orientation: SweepOrientation,
        placement: f64,
    ) -> Result<(BuiltData, ShapeSummary), Error> {
        let closed = path.is_closed();
        let reply = answer(&Op::Sweep {
            faces,
            path: path.clone(),
            orientation,
            placement,
        })?;
        let Reply::Built(built) = reply else {
            panic!("not built: {reply:?}");
        };
        built.history.validate(2).unwrap();
        built
            .history
            .topology
            .validate(built.history.result)
            .unwrap();
        // The worker's raw history, paired as the core pairs it, is the fake's numbering's.
        let paired = built.history.checked_path_sweep(closed).unwrap();
        let Some(Step::Faces(regions)) = Symbolic::read(&built.shape).unwrap().0.first().cloned()
        else {
            panic!("not a sweep of faces");
        };
        let layout = FacesLayout::of(&regions);
        assert_eq!(paired.inputs, AlongNumbers::of(&layout, &path).fates());
        let built = BuiltData {
            shape: built.shape,
            history: paired,
        };
        let made = Symbolic::read(&built.shape).unwrap();
        assert_eq!(made.counts(), built.history.result);
        assert_eq!(made.topology(), built.history.topology);
        let summary = made.summary();
        Ok((built, summary))
    }

    /// #707: the fake replies with a helix's raw history, as the worker does, and the core's
    /// pairing of it by turn (`History::paired_helix`) is the fake's own numbering's pairs.
    #[test]
    fn the_cores_pairing_of_a_helixs_raw_history_is_the_fakes_own_numbering() {
        let line = |start: [f64; 2], end: [f64; 2]| Curve::Line { start, end };
        let square = vec![
            line([9.5, -0.5], [10.5, -0.5]),
            line([10.5, -0.5], [10.5, 0.5]),
            line([10.5, 0.5], [9.5, 0.5]),
            line([9.5, 0.5], [9.5, -0.5]),
        ];
        let disc = vec![Curve::Circle {
            center: [10.0, 0.0],
            radius: 1.0,
        }];
        let half = vec![
            arc(
                [10.0, 0.0],
                1.0,
                -std::f64::consts::FRAC_PI_2,
                std::f64::consts::FRAC_PI_2,
            ),
            line([10.0, 1.0], [10.0, -1.0]),
        ];
        let holed = (square.clone(), vec![disc.clone()]);
        for (what, outer, holes) in [
            ("square", square, Vec::new()),
            ("disc", disc, Vec::new()),
            ("half disc", half, Vec::new()),
            ("square with a hole", holed.0, holed.1),
        ] {
            for (whole, part) in [(1, 0.0), (4, 0.0), (2, 0.5), (0, 0.25)] {
                let faces = profile(SketchPlane::Xz, outer.clone(), holes.clone());
                let Reply::Built(built) = answer(&Op::HelixSweep {
                    faces: faces.clone(),
                    axis: Axis {
                        origin: [0.0; 3],
                        direction: [0.0, 0.0, 1.0],
                    },
                    pitch: 5.0,
                    whole,
                    part,
                    hand: Hand::Right,
                    reversed: false,
                })
                .unwrap() else {
                    panic!("{what}: not built");
                };
                let turns = helix_turns(whole, part);
                let Some(Step::Faces(regions)) = Symbolic::read(&faces).unwrap().0.first().cloned()
                else {
                    panic!("{what}: not faces");
                };
                let numbers = HelixNumbers::of(&FacesLayout::of(&regions), turns);
                assert_eq!(built.history.inputs, vec![numbers.fates()], "{what}");
                let paired = built.history.checked_helix(turns).unwrap();
                assert_eq!(
                    paired.inputs,
                    vec![numbers.paired()],
                    "{what}, {turns} turns"
                );
                assert_ne!(paired, built.history, "{what}: the raw form is its pairs");
            }
        }
    }

    fn counts(faces: u32, edges: u32, vertices: u32) -> ElementCounts {
        ElementCounts {
            faces,
            edges,
            vertices,
            solids: 1,
        }
    }

    /// A 2 mm square on XY swept along three lines on XZ (C = 3, E = V = 4): open, up,
    /// across, and up again; or closed, round a triangle. The worker's raw history, as the
    /// fake reports it.
    fn raw_sweep(closed: bool) -> (SweepPath, History) {
        let line = |start: [f64; 2], end: [f64; 2]| Curve::Line { start, end };
        let path = SweepPath {
            plane: SketchPlane::Xz,
            curves: if closed {
                vec![
                    line([0.0, 0.0], [0.0, 10.0]),
                    line([0.0, 10.0], [10.0, 0.0]),
                    line([10.0, 0.0], [0.0, 0.0]),
                ]
            } else {
                vec![
                    line([0.0, 0.0], [0.0, 10.0]),
                    line([0.0, 10.0], [5.0, 10.0]),
                    line([5.0, 10.0], [5.0, 20.0]),
                ]
            },
        };
        let Reply::Built(built) = answer(&Op::Sweep {
            faces: profile(SketchPlane::Xy, square(0.0, 2.0), Vec::new()),
            path: path.clone(),
            orientation: SweepOrientation::Follow,
            placement: 0.0,
        })
        .unwrap() else {
            panic!("not built");
        };
        (path, built.history)
    }

    /// `r` of `kind`, at `position`.
    fn at(kind: ElementKind, index: u32, position: u32) -> Reported {
        Reported {
            element: ElementRef { kind, index },
            position,
        }
    }

    /// Replaces `from` by `to` (at `from`'s position) in a sorted list.
    fn swap(list: &mut [Reported], from: u32, to: u32) {
        let r = list.iter_mut().find(|r| r.element.index == from).unwrap();
        r.element.index = to;
        list.sort();
    }

    #[test]
    fn the_core_pairs_only_what_occt_could_have_said() {
        for closed in [false, true] {
            let (_, raw) = raw_sweep(closed);
            assert!(raw.paired_path_sweep(closed).is_ok());
            let refused = |change: &dyn Fn(&mut History), fragment: &str| {
                let mut h = raw.clone();
                change(&mut h);
                let error = h.paired_path_sweep(closed).unwrap_err();
                assert!(error.contains(fragment), "{closed}: {error}");
            };
            refused(&|h| h.inputs.truncate(1), "isn't for a profile and a path");
            refused(
                &|h| h.inputs.push(InputHistory::default()),
                "isn't for a profile and a path",
            );
            refused(
                &|h| h.inputs[0].faces.push(ElementFate::default()),
                "has 2 faces, not one",
            );
            refused(
                &|h| {
                    h.inputs[1].vertices.pop();
                },
                "which isn't a",
            );
            refused(
                &|h| {
                    h.inputs[0].edges[0]
                        .modified
                        .push(at(ElementKind::Edge, 1, 1))
                },
                "the profile's Edge1 is modified",
            );
            refused(
                &|h| {
                    h.inputs[0].edges[1]
                        .generated
                        .insert(0, at(ElementKind::Edge, 1, 9))
                },
                "the profile's Edge2 generates Edge1, but OCCT's sweep gives it only faces",
            );
            refused(
                &|h| {
                    h.inputs[0].vertices[0]
                        .generated
                        .push(at(ElementKind::Face, 1, 9))
                },
                "the profile's Vertex1 generates Face1, but OCCT's sweep gives it only edges",
            );
            refused(
                &|h| {
                    h.inputs[1].edges[2]
                        .generated
                        .insert(0, at(ElementKind::Edge, 1, 9))
                },
                "the path's Edge3 generates Edge1",
            );
            refused(
                &|h| {
                    h.inputs[1].vertices[1]
                        .generated
                        .push(at(ElementKind::Face, 1, 9))
                },
                "the path's Vertex2 generates Face1",
            );
            refused(
                &|h| h.inputs[1].edges[0].kept = Some(1),
                "the path's Edge1 is kept",
            );
            refused(
                &|h| {
                    h.inputs[0].faces[0]
                        .generated
                        .push(at(ElementKind::Solid, 1, 1))
                },
                "the profile's face reports what it became",
            );
            refused(
                &|h| h.topology.face_edges.truncate(1),
                "isn't in the result's topology",
            );
            refused(
                &|h| h.topology.edge_vertices.truncate(1),
                "isn't in the result's topology",
            );
            if closed {
                refused(
                    &|h| h.ends.start.push(1),
                    "a sweep along a closed path reports a start or an end face",
                );
            }
        }
        // An open path's history read as a closed one's, and the other way: the points don't
        // fit.
        assert!(raw_sweep(false).1.paired_path_sweep(true).is_err());
        assert!(raw_sweep(true).1.paired_path_sweep(false).is_err());
    }

    #[test]
    fn a_raw_profile_element_kept_is_kept_through_the_pairing_and_refused() {
        // OCCT never keeps a profile's face, edge, or vertex in a sweep: the pairing carries
        // a raw `kept` through, and the rule refuses it (the tests review's probe: dropped in
        // the pairing, the reply was taken).
        for closed in [false, true] {
            let (_, raw) = raw_sweep(closed);
            for (which, kind) in ["Face1", "Edge1", "Vertex1"].into_iter().enumerate() {
                let mut h = raw.clone();
                match which {
                    0 => h.inputs[0].faces[0].kept = Some(1),
                    1 => h.inputs[0].edges[0].kept = Some(1),
                    _ => h.inputs[0].vertices[0].kept = Some(1),
                }
                let paired = h.paired_path_sweep(closed).unwrap();
                let fates = [
                    &paired.inputs[0].faces[0],
                    &paired.inputs[0].edges[0],
                    &paired.inputs[0].vertices[0],
                ];
                assert_eq!(fates[which].kept, Some(1), "{closed} {kind}");
                assert_eq!(
                    h.checked_path_sweep(closed),
                    Err(format!(
                        "the profile's {kind} is kept: a sweep's start is modified, never kept"
                    )),
                    "{closed} {kind}"
                );
            }
            // Nor a path's curve or point: the pairing refuses it, naming it, a point by
            // its own number after the curves.
            let mut h = raw.clone();
            h.inputs[1].vertices[0].kept = Some(1);
            assert_eq!(
                h.paired_path_sweep(closed),
                Err("the path's Vertex1 is kept".to_owned())
            );
            let mut h = raw.clone();
            h.inputs[1].edges[0].kept = Some(1);
            assert_eq!(
                h.paired_path_sweep(closed),
                Err("the path's Edge1 is kept".to_owned())
            );
        }
    }

    #[test]
    fn the_sweeps_rule_refuses_every_way_off_it() {
        use ElementKind::{Edge, Face, Vertex};
        // C = 3, E = V = 4. Open (points 0 to 3): wall (i, k) is face 4(k − 1) + i, rail
        // (j, k) edge 4(k − 1) + j, section (k, i) edge 12 + 4k + i, vertex (k, j) 4k + j.
        let (_, raw) = raw_sweep(false);
        let good = raw.paired_path_sweep(false).unwrap();
        assert_eq!(good.path_sweep_fault(false), None);
        let fault = |change: &dyn Fn(&mut History), fragment: &str| {
            let mut h = good.clone();
            change(&mut h);
            let fault = h.path_sweep_fault(false);
            assert!(
                fault.as_deref().is_some_and(|f| f.contains(fragment)),
                "{fragment}: {fault:?}"
            );
        };
        fault(&|h| h.inputs.truncate(1), "isn't for a profile and a path");
        fault(&|h| h.ends.start.push(1), "reports whole-shape ends");
        fault(
            &|h| h.inputs[0].faces.push(ElementFate::default()),
            "the sweep's profile has 2 faces, not one",
        );
        fault(
            &|h| {
                h.inputs[1].vertices.pop();
            },
            "the path's history has 3 curves and 3 points, which isn't an open path",
        );
        fault(
            &|h| h.inputs[1].edges[0].kept = Some(1),
            "the path's Edge1 is kept or modified",
        );
        fault(
            &|h| h.inputs[1].vertices[1].modified.push(at(Edge, 17, 1)),
            "the path's Vertex2 is kept or modified",
        );
        fault(
            &|h| {
                h.inputs[1].edges[0].generated.pop();
            },
            "the path's Edge1 generates 7 elements, not 4 faces and 4 edges",
        );
        // As many as it should, but a wall swapped for an edge.
        fault(
            &|h| {
                let wall = h.inputs[1].edges[0]
                    .generated
                    .iter_mut()
                    .find(|r| r.element.kind == Face);
                if let Some(wall) = wall {
                    wall.element.kind = Edge;
                }
            },
            "the path's Edge1 generates 8 elements, not 4 faces and 4 edges",
        );
        fault(
            &|h| {
                h.inputs[1].vertices[1]
                    .generated
                    .retain(|r| r.element.kind != Edge || r.element.index != 17);
            },
            "the path's Vertex2 generates 7 elements",
        );
        // An end reporting what lies there.
        fault(
            &|h| h.inputs[1].vertices[0].generated.push(at(Edge, 13, 1)),
            "the path's Vertex1 generates 1 elements, not 0 edges and 0 vertices",
        );
        // Curve 2 claiming curve 1's walls and rails.
        fault(
            &|h| h.inputs[1].edges[1].generated = h.inputs[1].edges[0].generated.clone(),
            "is reported for the path's Edge2 and for another of its elements",
        );
        fault(
            &|h| h.inputs[0].edges[0].kept = Some(1),
            "the profile's Edge1 is kept: a sweep's start is modified, never kept",
        );
        // A wall dropped: one fewer along the path than curves.
        fault(
            &|h| {
                h.inputs[0].edges[0]
                    .generated
                    .retain(|r| r != &at(Face, 1, 1));
            },
            "the profile's Edge1 has 1 start, 1 end, 2 along the path, 2 at its joints, and 0 solids, of 5 generated",
        );
        // No start for the face, or two solids.
        fault(
            &|h| h.inputs[0].faces[0].modified.clear(),
            "the profile's Face1 has 0 start",
        );
        fault(
            &|h| {
                h.inputs[0].faces[0]
                    .generated
                    .insert(0, at(ElementKind::Solid, 1, 2))
            },
            "the profile's Face1",
        );
        // A profile vertex: no start, a rail missing, a rail between the wrong vertices, and
        // its rail along curve 1 made a point where it has a vertex of its own.
        fault(
            &|h| h.inputs[0].vertices[0].modified.clear(),
            "the profile's Vertex1 has no vertex where the path starts",
        );
        fault(
            &|h| {
                h.inputs[0].vertices[0]
                    .generated
                    .retain(|r| r != &at(Edge, 5, 2));
            },
            "the profile's Vertex1 has no rail along the path's Edge2",
        );
        fault(
            &|h| h.topology.edge_vertices[0] = vec![1, 9],
            "the profile's Vertex1 has its rail Edge1 not from Vertex1 to Vertex5",
        );
        fault(
            &|h| h.topology.edge_vertices[0] = vec![1],
            "the profile's Vertex1 has a vertex of its own at the path's point 2, though its rail there, Edge1, is a point",
        );
        fault(
            &|h| h.topology.edge_vertices.clear(),
            "the profile's Vertex1 has a rail, Edge1, the topology doesn't have",
        );
        fault(
            &|h| {
                h.inputs[0].vertices[0]
                    .generated
                    .retain(|r| r != &at(Vertex, 5, 1));
            },
            "the profile's Vertex1 has no vertex at the path's point 2 where its rail Edge1 ends",
        );
        // The start a joint's: the path's point 2 and the profile's edge 1 both take the
        // start's section, edge 13, for the joint's, edge 17, so every count holds.
        fault(
            &|h| {
                swap(&mut h.inputs[1].vertices[1].generated, 17, 13);
                swap(&mut h.inputs[0].edges[0].generated, 17, 13);
            },
            "the profile's Edge1 starts at Edge13, which the path reports too",
        );
        // Edge 2 taking edge 1's wall along curve 1 for its own.
        fault(
            &|h| swap(&mut h.inputs[0].edges[1].generated, 2, 1),
            "Face1 is reported for the profile's Edge2 and for another of its elements",
        );
        // Edge 1 and curve 1 the sources of two walls: edge 1 takes edge 2's wall along curve
        // 1 for its own along curve 2, edge 2 the other way.
        fault(
            &|h| {
                swap(&mut h.inputs[0].edges[0].generated, 5, 2);
                swap(&mut h.inputs[0].edges[1].generated, 2, 5);
            },
            "the profile's Edge1 and the path's Edge1 are both the sources of two elements",
        );
        fault(
            &|h| h.result.faces += 1,
            "the sweep has (15, 28, 16, 1) faces, edges, vertices, and solids, but its profile and path make (14, 28, 16, 1)",
        );
        // Closed: the profile's vertex's last rail must come back to its first vertex.
        let (_, raw) = raw_sweep(true);
        let mut closed = raw.paired_path_sweep(true).unwrap();
        assert_eq!(closed.path_sweep_fault(true), None);
        // Rail (1, 3), edge 9, from vertex (2, 1), 9, back to vertex (0, 1), 1.
        closed.topology.edge_vertices[8] = vec![5, 9];
        assert!(
            closed.path_sweep_fault(true).is_some_and(
                |f| f.contains("has its last rail, Edge9, not from Vertex9 back to Vertex1")
            ),
            "{:?}",
            closed.path_sweep_fault(true)
        );
        // An open history read as a closed one's.
        assert!(good.path_sweep_fault(true).is_some());
    }

    /// A raw history whose pairs keep the sweep's rule but which holds a cell by a third
    /// input, which a sweep of a profile and a path doesn't have: the pairing carries the
    /// cells through untouched and the rule doesn't read them, so only the two-input check
    /// of every history (`History::validate(2)`) refuses it, in its words.
    #[test]
    fn a_sweeps_history_with_a_cell_held_by_a_third_input_is_refused_by_the_two_input_check() {
        let (_, mut h) = raw_sweep(false);
        h.cells = vec![vec![2]];
        assert_eq!(
            h.paired_path_sweep(false).unwrap().path_sweep_fault(false),
            None
        );
        assert_eq!(
            h.checked_path_sweep(false).unwrap_err(),
            "cell 1 is held by input 3, but the operation had 2"
        );
    }

    /// A rail listing a third end besides its two right ones: refused, as a rail is one
    /// edge between two vertices.
    #[test]
    fn a_rail_with_a_third_end_is_refused() {
        let (_, raw) = raw_sweep(false);
        let mut h = raw.clone();
        h.topology.edge_vertices[4] = vec![5, 9, 1];
        assert_eq!(
            h.checked_path_sweep(false).unwrap_err(),
            "the profile's Vertex1 has its rail Edge5 not from Vertex5 to Vertex9"
        );
    }

    /// A square swept round one circle, paired: its first vertex's one rail, which starts and
    /// ends at that vertex (its one end, v), and another of the result's vertices, w.
    fn ring_rail() -> (History, usize, u32, u32) {
        let ring = SweepPath {
            plane: SketchPlane::Xy,
            curves: vec![Curve::Circle {
                center: [0.0, 0.0],
                radius: 20.0,
            }],
        };
        let square = square(-1.0, 1.0)
            .into_iter()
            .map(|c| match c {
                Curve::Line { start, end } => Curve::Line {
                    start: [start[0] + 20.0, start[1]],
                    end: [end[0] + 20.0, end[1]],
                },
                other => other,
            })
            .collect();
        let Reply::Built(built) = answer(&Op::Sweep {
            faces: profile(SketchPlane::Xz, square, Vec::new()),
            path: ring,
            orientation: SweepOrientation::Follow,
            placement: 0.0,
        })
        .unwrap() else {
            panic!("not built")
        };
        let paired = built.history.checked_path_sweep(true).unwrap();
        let rail = paired.inputs[0].vertices[0]
            .generated
            .iter()
            .find(|r| r.element.kind == ElementKind::Edge)
            .unwrap()
            .element
            .index as usize;
        let ends = paired.topology.edge_vertices[rail - 1].clone();
        assert_eq!(ends.len(), 1, "{ends:?}");
        let (v, w) = (ends[0], ends[0] % paired.result.vertices + 1);
        assert_ne!(v, w);
        (paired, rail, v, w)
    }

    /// The one-curve ring's rail given these ends: refused as not coming back to its vertex.
    fn ring_rail_refused(ends: Vec<u32>) {
        let (mut h, rail, v, _) = ring_rail();
        h.topology.edge_vertices[rail - 1] = ends.clone();
        assert_eq!(
            h.path_sweep_fault(true),
            Some(format!(
                "the profile's Vertex1 has its last rail, Edge{rail}, not from Vertex{v} back to Vertex{v}"
            )),
            "{ends:?}"
        );
    }

    /// A square swept round one circle: its vertex's one rail starts and ends at that vertex
    /// (one end); a rail with that end and another, either way round, is refused as not
    /// coming back.
    #[test]
    fn a_one_curve_rings_rail_with_two_ends_is_refused() {
        let (_, _, v, w) = ring_rail();
        ring_rail_refused(vec![v, w]);
        ring_rail_refused(vec![w, v]);
    }

    /// The ring's rail a point at another of the result's vertices: one end, but not its
    /// vertex's, so refused (a check of one end alone, not which, would take it); and the
    /// rail with no ends at all, refused too (a check that no end is another vertex would
    /// take it).
    #[test]
    fn a_one_curve_rings_rail_a_point_at_another_vertex_is_refused() {
        let (_, _, _, w) = ring_rail();
        ring_rail_refused(vec![w]);
        ring_rail_refused(vec![]);
    }

    /// A rail with the right end but the wrong start, on an open path and on a closed one's
    /// last rail: each refused, through the reader's whole check too. (Rail (1, 2), edge 5,
    /// runs from vertex 5 to 9; a closed path's rail (1, 3), edge 9, from 9 back to 1.)
    #[test]
    fn a_rail_from_the_wrong_vertex_to_the_right_one_is_refused() {
        let (_, raw) = raw_sweep(false);
        let mut h = raw.clone();
        h.topology.edge_vertices[4] = vec![1, 9];
        assert_eq!(
            h.checked_path_sweep(false).unwrap_err(),
            "the profile's Vertex1 has its rail Edge5 not from Vertex5 to Vertex9"
        );
        let (_, raw) = raw_sweep(true);
        let mut h = raw.clone();
        h.topology.edge_vertices[8] = vec![1, 5];
        assert_eq!(
            h.checked_path_sweep(true).unwrap_err(),
            "the profile's Vertex1 has its last rail, Edge9, not from Vertex9 back to Vertex1"
        );
    }

    #[test]
    fn the_cores_reader_takes_a_sweeps_history_only_if_it_pairs_and_keeps_the_rule() {
        // The core's request for a sweep along a path reads the worker's raw reply, pairs it,
        // and checks the pairs by the path sweep's rule, open or closed as the path is: the
        // fake's history is read; one the core can't pair, or whose pairs break the rule, or
        // a closed path's read as an open one's, is the worker's fault.
        let faces = profile(SketchPlane::Xy, square(0.0, 2.0), Vec::new());
        let read = |path: &SweepPath, history: History| {
            crate::kernel::KernelRequest::sweep_along(&faces, path, SweepOrientation::Follow, 0.0)
                .unwrap()
                .answer(Ok(Reply::Built(BuiltData {
                    shape: ShapeData::checked(Blob::inline(vec![]), true),
                    history,
                })))
        };
        let (open, raw) = raw_sweep(false);
        // Read, the worker's raw history kept as it came (so the cache holds the worker's
        // alone, and naming pairs it as the running core does).
        let read_back = read(&open, raw.clone()).unwrap();
        assert_eq!(read_back.history, raw);
        let broken = |error: Error| {
            assert_eq!(error.code(), ErrorCode::ProtocolError);
            assert_eq!(
                error.message(),
                "the kernel worker sent a history that breaks a sweep along a path's rule for Sweep"
            );
            assert!(error.cause().is_some_and(|cause| !cause.is_empty()));
            assert_eq!(error.suggestion(), Some("start a new kernel worker"));
        };
        // Can't be paired: the path's curve 1 generating an edge.
        let mut unpaired = raw.clone();
        unpaired.inputs[1].edges[0].generated.insert(
            0,
            Reported {
                element: ElementRef {
                    kind: ElementKind::Edge,
                    index: 1,
                },
                position: 9,
            },
        );
        broken(read(&open, unpaired).unwrap_err());
        // Paired, but off the rule: a profile edge's wall along curve 1 missing.
        let mut short = raw.clone();
        short.inputs[0].edges[0].generated.remove(0);
        broken(read(&open, short).unwrap_err());
        // A closed path's history, read as the open path's request reads it.
        let (ring, closed) = raw_sweep(true);
        assert!(read(&ring, closed.clone()).is_ok());
        broken(read(&open, closed).unwrap_err());
    }

    #[test]
    fn a_sweep_along_a_path_is_numbered_by_the_kernels_rule_and_measured_by_pappus() {
        use std::f64::consts::{FRAC_PI_2, PI};
        // A 2 mm square along a line, a quarter arc of radius 5, and a line: C = 3, E = V =
        // 4, so by the rule CE + 2 faces, CV + (J + 2)E edges, (J + 2)V vertices, J = 2.
        let path = SweepPath {
            plane: SketchPlane::Xz,
            curves: vec![
                Curve::Line {
                    start: [1.0, 0.0],
                    end: [1.0, 10.0],
                },
                arc([6.0, 10.0], 5.0, PI, FRAC_PI_2),
                Curve::Line {
                    start: [6.0, 15.0],
                    end: [16.0, 15.0],
                },
            ],
        };
        // The arc's ends as its angles put them, the lines' meeting them exactly.
        let Curve::Arc { start, end, .. } = path.curves[1] else {
            unreachable!()
        };
        let mut path = path;
        path.curves[0] = Curve::Line {
            start: [1.0, 0.0],
            end: start,
        };
        path.curves[2] = Curve::Line {
            start: end,
            end: [end[0] + 10.0, end[1]],
        };
        let (built, summary) = swept_along(
            profile(SketchPlane::Xy, square(0.0, 2.0), Vec::new()),
            path.clone(),
            SweepOrientation::Follow,
            0.0,
        )
        .unwrap();
        assert_eq!(built.history.result, counts(14, 28, 16));
        // A = 4, P = 8, L = start[1] + 5π/2 + 10 (the first line's length its arc's start).
        let length = start[1] + 2.5 * PI + 10.0;
        assert!((summary.volume - 4.0 * length).abs() < 1e-9);
        assert!((summary.area - (8.0 * length + 8.0)).abs() < 1e-9);
        // The fake's centre is its box's: the face's, (0, 0, 0) to (2, 2, 0), with the
        // path's on XZ, x from 1 to 16 and z from 0 to 15 (the quarter arc's extremes its
        // ends, (1, 10) and (6, 15)): (8, 1, 7.5).
        assert_eq!(summary.bounds, Some([[0.0, 0.0, 0.0], [16.0, 2.0, 15.0]]));
        for (k, want) in [8.0, 1.0, 7.5].into_iter().enumerate() {
            assert!(
                (summary.center[k] - want).abs() < 1e-9,
                "{:?}",
                summary.center
            );
        }
        // Wall (e, c) is face (c − 1)·4 + e, reported by edge e at position c and by curve c
        // at position e: the arc's wall of edge 3 is face 7.
        let wall = ElementRef {
            kind: ElementKind::Face,
            index: 7,
        };
        let by = |input: usize, kind, n: usize| -> Vec<(ElementRef, u32)> {
            let fates = &built.history.inputs[input];
            let fate = match kind {
                ElementKind::Edge => &fates.edges[n - 1],
                _ => &fates.vertices[n - 1],
            };
            fate.generated
                .iter()
                .map(|r| (r.element, r.position))
                .collect()
        };
        assert!(by(0, ElementKind::Edge, 3).contains(&(wall, 2)));
        assert!(by(1, ElementKind::Edge, 2).contains(&(wall, 3)));
        // The second joint (point 2, between the arc and the last line): edge 1's section
        // is edge CV + 2E + 1 = 21, at position 2; the path's point 3 reports it at 1.
        let section = ElementRef {
            kind: ElementKind::Edge,
            index: 21,
        };
        assert!(by(0, ElementKind::Edge, 1).contains(&(section, 2)));
        assert!(by(1, ElementKind::Vertex, 3).contains(&(section, 1)));
        // The path's two ends report nothing.
        assert!(by(1, ElementKind::Vertex, 1).is_empty());
        assert!(by(1, ElementKind::Vertex, 4).is_empty());
        // Fixed, the face rises out of its plane as far as the path does along z: 15.
        let (_, fixed) = swept_along(
            profile(SketchPlane::Xy, square(0.0, 2.0), Vec::new()),
            path,
            SweepOrientation::Fixed,
            0.0,
        )
        .unwrap();
        assert!((fixed.volume - 4.0 * end[1]).abs() < 1e-9);
    }

    #[test]
    fn a_holed_face_and_closed_paths_are_numbered_by_the_rule() {
        use std::f64::consts::PI;
        let line = SweepPath {
            plane: SketchPlane::Xz,
            curves: vec![Curve::Line {
                start: [0.0, 0.0],
                end: [0.0, 10.0],
            }],
        };
        // A square with a square hole along a line: E = V = 8, C = 1: 10, 24, 16. The hole
        // runs clockwise.
        let hole: Vec<Curve> = square(-1.0, 1.0)
            .into_iter()
            .rev()
            .map(|c| match c {
                Curve::Line { start, end } => Curve::Line {
                    start: end,
                    end: start,
                },
                other => other,
            })
            .collect();
        let (built, summary) = swept_along(
            profile(SketchPlane::Xy, square(-2.0, 2.0), vec![hole]),
            line,
            SweepOrientation::Follow,
            0.0,
        )
        .unwrap();
        assert_eq!(built.history.result, counts(10, 24, 16));
        assert!((summary.volume - 12.0 * 10.0).abs() < 1e-9);
        // A disc round a circle: E = V = C = 1, closed: 1, 2, 1, no ends.
        let ring = SweepPath {
            plane: SketchPlane::Xy,
            curves: vec![Curve::Circle {
                center: [0.0, 0.0],
                radius: 20.0,
            }],
        };
        let disc = vec![Curve::Circle {
            center: [20.0, 0.0],
            radius: 2.0,
        }];
        let (built, summary) = swept_along(
            profile(SketchPlane::Xz, disc, Vec::new()),
            ring,
            SweepOrientation::Follow,
            0.0,
        )
        .unwrap();
        assert_eq!(built.history.result, counts(1, 2, 1));
        assert!((summary.volume - 4.0 * PI * 40.0 * PI).abs() < 1e-9);
        assert!((summary.area - 4.0 * PI * 40.0 * PI).abs() < 1e-9);
        // A square round two half circles: C = 2, closed: CE, CV + CE, CV: 8, 16, 8.
        let first = arc([0.0, 0.0], 20.0, 0.0, PI);
        let Curve::Arc { start, end, .. } = first else {
            unreachable!()
        };
        let second = Curve::Arc {
            center: [0.0, 0.0],
            start: end,
            end: start,
            radius: 20.0,
            start_angle: PI,
            end_angle: 2.0 * PI,
        };
        let halves = SweepPath {
            plane: SketchPlane::Xy,
            curves: vec![first, second],
        };
        let (built, _) = swept_along(
            profile(
                SketchPlane::Xz,
                square(-1.0, 1.0)
                    .into_iter()
                    .map(|c| match c {
                        Curve::Line { start, end } => Curve::Line {
                            start: [start[0] + 20.0, start[1]],
                            end: [end[0] + 20.0, end[1]],
                        },
                        other => other,
                    })
                    .collect(),
                Vec::new(),
            ),
            halves.clone(),
            SweepOrientation::Follow,
            20.0 * PI,
        )
        .unwrap();
        assert_eq!(built.history.result, counts(8, 16, 8));
        // Fixed round a closed path, the face comes back where it started: no volume, the
        // kernel's refusal.
        let e = swept_along(
            profile(SketchPlane::Xz, square(-1.0, 1.0), Vec::new()),
            halves,
            SweepOrientation::Fixed,
            0.0,
        )
        .unwrap_err();
        assert_eq!(e.code(), ErrorCode::InvalidResult);
    }

    #[test]
    fn a_sweep_the_kernel_refuses_is_refused_as_it_refuses_it() {
        let line = SweepPath {
            plane: SketchPlane::Xz,
            curves: vec![Curve::Line {
                start: [0.0, 0.0],
                end: [0.0, 10.0],
            }],
        };
        let one = profile(SketchPlane::Xy, square(0.0, 2.0), Vec::new());
        let refused = |faces: ShapeData, path: SweepPath, placement: f64| {
            answer(&Op::Sweep {
                faces,
                path,
                orientation: SweepOrientation::Follow,
                placement,
            })
            .unwrap_err()
        };
        // A placement not a distance along the path.
        let e = refused(one.clone(), line.clone(), -1.0);
        assert_eq!(e.code(), ErrorCode::InvalidInput);
        assert_eq!(e.parameter(), Some("placement"));
        let e = refused(one.clone(), line.clone(), f64::NAN);
        assert_eq!(e.parameter(), Some("placement"));
        let mut gap = line.clone();
        gap.curves.push(Curve::Line {
            start: [0.0, 10.5],
            end: [5.0, 10.5],
        });
        let e = refused(one, gap, 0.0);
        assert_eq!(e.parameter(), Some("path"));
        // Two faces: a sweep along a path takes one.
        let two = Symbolic::faces(&FaceRegions {
            plane: SketchPlane::Xy,
            regions: vec![
                Region {
                    outer: square(0.0, 1.0),
                    holes: Vec::new(),
                },
                Region {
                    outer: square(2.0, 3.0),
                    holes: Vec::new(),
                },
            ],
        })
        .shape();
        let e = refused(two, line, 0.0);
        assert_eq!(e.parameter(), Some("faces"));
        // Along a line in the face's own plane, following it: the face slides within its
        // plane and sweeps no volume, which the kernel refuses as an invalid result.
        let in_plane = SweepPath {
            plane: SketchPlane::Xy,
            curves: vec![Curve::Line {
                start: [0.0, 0.0],
                end: [10.0, 0.0],
            }],
        };
        let e = refused(
            profile(SketchPlane::Xy, square(0.0, 2.0), Vec::new()),
            in_plane,
            0.0,
        );
        assert_eq!(e.code(), ErrorCode::InvalidResult, "{}", e.message());
    }

    #[test]
    fn a_sweep_fused_into_another_shape_reads_back_with_its_face_found() {
        let path = SweepPath {
            plane: SketchPlane::Xz,
            curves: vec![Curve::Line {
                start: [1.0, 0.0],
                end: [1.0, 10.0],
            }],
        };
        let Reply::Built(swept) = answer(&Op::Sweep {
            faces: profile(SketchPlane::Xy, square(0.0, 2.0), Vec::new()),
            path,
            orientation: SweepOrientation::Follow,
            placement: 0.0,
        })
        .unwrap() else {
            panic!("not built");
        };
        let base = Symbolic::primitive(Primitive::Sphere { radius: 1.0 }).shape();
        let Reply::Built(fused) = answer(&Op::Boolean {
            op: BooleanOp::Fuse,
            base,
            tool: swept.shape,
        })
        .unwrap() else {
            panic!("not built");
        };
        // The sweep's steps follow the sphere's, its face now step 1 and the sweep along
        // it step 2.
        let read = Symbolic::read(&fused.shape).unwrap();
        assert!(matches!(read.0.get(2), Some(Step::Along { input: 1, .. })));
    }

    #[test]
    fn a_sweeps_shape_reads_only_as_written_and_as_a_request_could_have_made_it() {
        let text = |along: &str| {
            ShapeData::checked(
                Blob::inline(
                    format!(
                        "{HEADER}\nfaces xy region loop line 0 0 2 0 line 2 0 2 2 line 2 2 0 2 line 0 2 0 0\n{along}\n"
                    )
                    .into_bytes(),
                ),
                true,
            )
        };
        let read = |along: &str| Symbolic::read(&text(along)).is_ok();
        assert!(read("along 0 follow 0 xz path line 0 0 0 10"));
        assert!(read("along 0 fixed 2.5 xz path line 0 0 0 10"));
        for refused in [
            "along 0 sideways 0 xz path line 0 0 0 10",
            "along 0 follow 0,0 xz path line 0 0 0 10",
            "along 0 follow -1 xz path line 0 0 0 10",
            "along 0 follow -0 xz path line 0 0 0 10",
            "along 0 follow NaN xz path line 0 0 0 10",
            "along 0 follow 0 xz line 0 0 0 10",
            "along 0 follow 0 xz path",
            "along 0 follow 0 xz path line 0 0 0 10 line 0 11 0 12",
            "along 1 follow 0 xz path line 0 0 0 10",
            "along 0 follow 0 qq path line 0 0 0 10",
            // No volume: fixed along a line in the face's plane, or following it.
            "along 0 fixed 0 xy path line 0 0 10 0",
            "along 0 follow 0 xy path line 0 0 10 0",
        ] {
            assert!(!read(refused), "{refused:?} was read");
        }
        // A sweep with no step before it to sweep.
        let first = ShapeData::checked(
            Blob::inline(
                format!("{HEADER}\nalong 0 follow 0 xz path line 0 0 0 10\n").into_bytes(),
            ),
            true,
        );
        assert!(Symbolic::read(&first).is_err());
    }

    /// Measures with the box from `low` to `high`, worked by hand.
    fn measures(
        volume: f64,
        area: f64,
        moment: [f64; 3],
        low: [f64; 3],
        high: [f64; 3],
    ) -> Measured {
        Measured {
            volume,
            area,
            moment,
            bounds: [low, high],
        }
    }

    /// Each of a measure's parts, to compare whole.
    fn parts(m: Measured) -> (f64, f64, [f64; 3], [[f64; 3]; 2]) {
        (m.volume, m.area, m.moment, m.bounds)
    }

    #[test]
    fn within_takes_the_tools_measures_by_the_share_of_its_box_in_the_shapes() {
        // A 4 mm cube from the origin, and box tools of their own volume, area, and moment
        // (a box's moment is its volume times its centre), each share worked by hand.
        let shape = measures(64.0, 96.0, [128.0; 3], [0.0; 3], [4.0; 3]);
        // Half inside: the tool from (2, 0, 0) to (6, 4, 4), centre (4, 2, 2); the overlap,
        // from (2, 0, 0) to (4, 4, 4), is 32 of its 64 mm³, so half of each measure.
        let half = measures(
            64.0,
            96.0,
            [256.0, 128.0, 128.0],
            [2.0, 0.0, 0.0],
            [6.0, 4.0, 4.0],
        );
        assert_eq!(
            parts(shape.within(half)),
            parts(measures(
                32.0,
                48.0,
                [128.0, 64.0, 64.0],
                [2.0, 0.0, 0.0],
                [4.0; 3]
            ))
        );
        // Wholly inside: the 2 mm cube from (1, 1, 1), centre (2, 2, 2): all of it.
        let inside = measures(8.0, 24.0, [16.0; 3], [1.0; 3], [3.0; 3]);
        assert_eq!(
            parts(shape.within(inside)),
            parts(measures(8.0, 24.0, [16.0; 3], [1.0; 3], [3.0; 3]))
        );
        // Outside: the 1 mm cube from (5, 5, 5): none of it, its box shut at (5, 5, 5).
        let outside = measures(1.0, 6.0, [5.5; 3], [5.0; 3], [6.0; 3]);
        assert_eq!(
            parts(shape.within(outside)),
            parts(measures(0.0, 0.0, [0.0; 3], [5.0; 3], [5.0; 3]))
        );
        // Touching at the cube's face x = 4: a box of 64 mm³ with none of it inside.
        let touching = measures(
            64.0,
            96.0,
            [384.0, 128.0, 128.0],
            [4.0, 0.0, 0.0],
            [8.0, 4.0, 4.0],
        );
        assert_eq!(
            parts(shape.within(touching)),
            parts(measures(
                0.0,
                0.0,
                [0.0; 3],
                [4.0, 0.0, 0.0],
                [4.0, 4.0, 4.0]
            ))
        );
        // A flat tool, a 2 mm square of faces at z = 0 with no volume in its box: no share,
        // not 0 of 0, so none of its 4 mm² of area.
        let flat = measures(0.0, 4.0, [0.0; 3], [1.0, 1.0, 0.0], [3.0, 3.0, 0.0]);
        assert_eq!(
            parts(shape.within(flat)),
            parts(measures(
                0.0,
                0.0,
                [0.0; 3],
                [1.0, 1.0, 0.0],
                [3.0, 3.0, 0.0]
            ))
        );
    }

    #[test]
    fn a_placed_shapes_box_is_the_box_round_all_eight_of_its_corners_placed() {
        // A 2 × 3 × 4 box from the origin (volume 24, area 52, centre (1, 1.5, 2)) turned an
        // eighth backwards about X (−45°): (y, z) to ((y + z)·c, (z − y)·c), c = √2/2. Its
        // corners' y runs from 0, at y = z = 0, to 7c, at (3, 4); their z from −3c, at
        // (3, 0), to 4c, at (0, 4); x as it was. The low y is one corner's alone.
        let turned = measures(24.0, 52.0, [24.0, 36.0, 48.0], [0.0; 3], [2.0, 3.0, 4.0]).placed(
            &Placement::Rotation {
                axis: Axis {
                    origin: [0.0; 3],
                    direction: [1.0, 0.0, 0.0],
                },
                angle: -std::f64::consts::FRAC_PI_4,
            },
        );
        let c = std::f64::consts::FRAC_1_SQRT_2;
        let [low, high] = turned.bounds;
        for (got, want) in low
            .iter()
            .chain(&high)
            .zip([0.0, 0.0, -3.0 * c, 2.0, 7.0 * c, 4.0 * c])
        {
            assert!((got - want).abs() < 1e-12, "{low:?} {high:?}");
        }
    }

    #[test]
    fn a_fake_sketch_stopper_stops_the_one_request_after_it_a_drags_begin_and_end_included() {
        // The fake numbers each request it's sent, a solve and a drag's begin, move, and end
        // alike, and a stopper stops the request after it was given out, as a killed worker
        // ends the request it was killed under. Given before a drag's begin, it stops the
        // begin (which can't be held), never the move after; given before the end, the end,
        // never the solve after.
        let mut fake = FakeSketches::new();
        let point = silico_protocol::PointValues {
            x: silico_protocol::Value(0),
            y: silico_protocol::Value(1),
        };
        let system = SketchSystem {
            values: vec![4.0, 8.0],
            unknowns: vec![silico_protocol::Value(0), silico_protocol::Value(1)],
            geometry: vec![silico_protocol::SketchGeometry::Point(point)],
            constraints: vec![],
            algorithms: vec![Algorithm::DogLeg],
        };
        let begin = DragBegin {
            system: system.clone(),
            dragged: silico_protocol::Dragged::Point(silico_protocol::PointOf::Point(
                silico_protocol::Geometry(0),
            )),
        };
        let stopper = fake.stopper().unwrap().unwrap();
        fake.drag_begin(begin).unwrap();
        stopper.stop();
        assert!(fake.drag_move([1.0, 1.0], Duration::from_secs(1)).is_ok());
        let stopper = fake.stopper().unwrap().unwrap();
        fake.drag_end().unwrap();
        stopper.stop();
        assert!(fake.solve(system).is_ok());
        assert_eq!(fake.stops(), 0);
    }

    #[test]
    fn a_commons_summary_has_the_two_boxes_together_and_the_overlaps_volume() {
        // A 4 mm cube from the origin and one moved to (2, 2, 2): the box of both runs from
        // the origin to (6, 6, 6); the overlap is a 2 mm cube, 8 mm³ of the tool's 64.
        let cube = || {
            Symbolic::primitive(Primitive::Box {
                dx: 4.0,
                dy: 4.0,
                dz: 4.0,
            })
        };
        let common = Symbolic::boolean(BooleanOp::Common, cube(), cube().moved([2.0; 3]));
        let summary = common.summary();
        assert_eq!(summary.bounds, Some([[0.0; 3], [6.0; 3]]));
        assert_eq!(summary.volume, 8.0);
    }

    #[test]
    fn resized_is_a_box_of_the_new_volume_above_0_and_nothing_else() {
        // A 2 × 3 × 4 box is 24 mm³.
        let shape = Symbolic::primitive(Primitive::Box {
            dx: 2.0,
            dy: 3.0,
            dz: 4.0,
        })
        .shape();
        let volume = |shape: &ShapeData| Symbolic::read(shape).unwrap().summary().volume;
        assert_eq!(
            FakeKernel::resized(&shape, 6.0).as_ref().map(volume),
            Some(30.0)
        );
        assert_eq!(
            FakeKernel::resized(&shape, -23.0).as_ref().map(volume),
            Some(1.0)
        );
        for change in [-24.0, -30.0, f64::NAN] {
            assert!(
                FakeKernel::resized(&shape, change).is_none(),
                "24 mm³ by {change}"
            );
        }
    }

    #[test]
    fn a_deep_chain_of_booleans_is_read_and_described_without_overflowing_the_stack() {
        // Built directly: through the kernel, each boolean's history lists its base's
        // elements, so a chain this deep would take quadratic time to make.
        let unit = Symbolic::primitive(Primitive::Sphere { radius: 1.0 });
        let depth = 100_000;
        let mut steps = unit.0.clone();
        for _ in 0..depth {
            let base = steps.len() - 1;
            steps.push(Step::Primitive(Primitive::Sphere { radius: 1.0 }));
            steps.push(Step::Boolean {
                op: BooleanOp::Fuse,
                base,
                tool: base + 1,
            });
        }
        let made = Symbolic(steps);
        let read = Symbolic::read(&made.shape()).unwrap();
        assert_eq!(read, made);
        let text = read.describe();
        assert!(text.starts_with("fuse(fuse(fuse("));
        assert_eq!(text.matches("sphere(1)").count(), depth + 1);
    }

    /// A loft's result through the fake kernel, as a client gets it.
    fn lofted_shape(
        sections: Vec<silico_protocol::LoftSection>,
        ruled: bool,
        closed: bool,
    ) -> ShapeData {
        let Reply::Built(built) = answer(&Op::Loft {
            sections,
            ruled,
            closed,
        })
        .unwrap() else {
            panic!("not built");
        };
        built.shape
    }

    #[test]
    fn a_lofts_shape_reads_back_described_and_counted_by_hand() {
        use silico_protocol::LoftSection;
        // A square of side 10 about the loft's axis, on a frame at height z.
        let square_at = |z: f64| {
            LoftSection::Face(profile(
                SketchPlane::Face(FaceFrame {
                    origin: [0.0, 0.0, z],
                    x: [1.0, 0.0, 0.0],
                    y: [0.0, 1.0, 0.0],
                }),
                square(-5.0, 5.0),
                Vec::new(),
            ))
        };
        let square_text = "faces(frame, 1 regions, 4 curves)";
        let three = format!("[{square_text}, {square_text}, {square_text}]");
        // Each shape read back from its bytes (`describe` and `counts` read them), its
        // words "smooth" and "closed" among them, and described as the fake writes a loft:
        // `loft(ruled or smooth, open or closed, [its sections, in order])`. The counts by
        // hand, as the loft's own tests have them: three squares smoothed, the two ends
        // and four walls, the end loops' 8 edges and 4 side edges, 8 vertices; closed and
        // ruled, 12 walls and no ends, 3 loops' 12 edges and 12 side edges, 12 vertices.
        let smooth = lofted_shape(
            vec![square_at(0.0), square_at(10.0), square_at(20.0)],
            false,
            false,
        );
        assert_eq!(
            FakeKernel::describe(&smooth),
            Some(format!("loft(smooth, open, {three})"))
        );
        assert_eq!(FakeKernel::counts(&smooth), Some(counts(6, 12, 8)));
        let closed = lofted_shape(
            vec![square_at(0.0), square_at(10.0), square_at(20.0)],
            true,
            true,
        );
        assert_eq!(
            FakeKernel::describe(&closed),
            Some(format!("loft(ruled, closed, {three})"))
        );
        assert_eq!(FakeKernel::counts(&closed), Some(counts(12, 24, 12)));
        // A square to a point 30 above: a pyramid, its base and 4 walls, 4 base edges and
        // 4 side edges, 4 corners and the point; its sections in order, comma-separated.
        let pyramid = || {
            lofted_shape(
                vec![square_at(0.0), LoftSection::Point([0.0, 0.0, 30.0])],
                true,
                false,
            )
        };
        let pyramid_text = format!("loft(ruled, open, [{square_text}, point(0, 0, 30)])");
        assert_eq!(FakeKernel::describe(&pyramid()), Some(pyramid_text.clone()));
        assert_eq!(FakeKernel::counts(&pyramid()), Some(counts(5, 8, 5)));
        // Fused onto a box, the loft's steps follow the box's: still its own square and
        // point, and the fuse's counts the two's together (a box's 6, 12, and 8 and the
        // pyramid's), as the fake's booleans count.
        let Reply::Built(fused) = answer(&Op::Boolean {
            op: BooleanOp::Fuse,
            base: Symbolic::primitive(Primitive::Box {
                dx: 10.0,
                dy: 10.0,
                dz: 10.0,
            })
            .shape(),
            tool: pyramid(),
        })
        .unwrap() else {
            panic!("not built");
        };
        assert_eq!(
            FakeKernel::describe(&fused.shape),
            Some(format!("fuse(box(10, 10, 10), {pyramid_text})"))
        );
        assert_eq!(FakeKernel::counts(&fused.shape), Some(counts(11, 20, 13)));
    }
}

// --- A thread that never waits ----------------------------------------------------------

/// A thread marked as one that must never wait on a command (the app's UI thread, M5.0's
/// section 3, *How this is tested*): a [`Running::wait`](crate::command::Running::wait) or
/// [`wait_timeout`](crate::command::Running::wait_timeout) called on it is counted, however
/// short, so a test fails on the rule itself, not on a frame counter that a short wait
/// wouldn't stop.
pub mod never_waits {
    use std::cell::Cell;

    thread_local! {
        static MARKED: Cell<bool> = const { Cell::new(false) };
        /// Waits called on this thread while it was marked: each thread its own count, so
        /// tests in one process never see one another's.
        static WAITED: Cell<usize> = const { Cell::new(0) };
    }

    /// Marks the calling thread until the guard is dropped: a wait called on it meanwhile
    /// is counted.
    pub fn marked() -> Marked {
        MARKED.with(|marked| marked.set(true));
        Marked(std::marker::PhantomData)
    }

    /// The calling thread marked, until it's dropped ([`marked`]).
    #[must_use = "the thread is marked only while this is held"]
    pub struct Marked(std::marker::PhantomData<*const ()>);

    impl Drop for Marked {
        fn drop(&mut self) {
            MARKED.with(|marked| marked.set(false));
        }
    }

    /// How many waits the calling thread called while it was marked.
    pub fn waits() -> usize {
        WAITED.with(Cell::get)
    }

    /// A wait was called: counted, if on a marked thread.
    pub(crate) fn waited() {
        if MARKED.with(Cell::get) {
            WAITED.with(|waited| waited.set(waited.get() + 1));
        }
    }
}

// --- Renders ----------------------------------------------------------------------------

/// A renderer for the core's tests (docs/design/m4.6-render.md, Tests, the boundary rule):
/// every scene it's sent recorded, in order, each answered at once with a stand-in PNG that
/// says the scene's size (`PNG 40x30`, not an image), or with the error it's told to give.
#[derive(Default)]
pub struct FakeRenderer {
    sent: Mutex<Vec<silico_protocol::RenderScene>>,
    failing: Mutex<Option<Error>>,
    cancelling: std::sync::atomic::AtomicBool,
    holding: std::sync::atomic::AtomicBool,
}

impl FakeRenderer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every scene sent so far.
    pub fn sent(&self) -> Vec<silico_protocol::RenderScene> {
        lock(&self.sent).clone()
    }

    /// Answers every render from now on with `error`, as a worker that failed would.
    pub fn fail_with(&self, error: Error) {
        *lock(&self.failing) = Some(error);
    }

    /// Answers every render from now on cancelled, as one cancelled while it ran would.
    pub fn cancel_all(&self) {
        self.cancelling
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// Holds every render from now on, queued and never drawn, until it's cancelled (its
    /// read's stop), which answers it cancelled, as a render still queued is.
    pub fn hold_all(&self) {
        self.holding
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

impl crate::command::render::Renderer for FakeRenderer {
    fn render(&self, scene: silico_protocol::RenderScene) -> crate::render::RenderTicket {
        let png = format!("PNG {}x{}", scene.width, scene.height).into_bytes();
        lock(&self.sent).push(scene);
        if self.cancelling.load(std::sync::atomic::Ordering::SeqCst) {
            return crate::render::RenderTicket::answered(crate::render::RenderOutcome::Cancelled);
        }
        if self.holding.load(std::sync::atomic::Ordering::SeqCst) {
            return crate::render::RenderTicket::queued();
        }
        let outcome = match lock(&self.failing).clone() {
            Some(error) => Err(error),
            None => Ok(crate::render::Rendered { png, ids: None }),
        };
        crate::render::RenderTicket::answered(crate::render::RenderOutcome::Done(outcome))
    }
}

// --- Sketches ---------------------------------------------------------------------------

/// An in-memory sketch solver for tests: the [`SketchSolver`] core tests run recomputes
/// with, so they need no sketch worker and can see what was asked of it. Unless told how to
/// answer ([`FakeSketches::answer`]), it answers every sketch with the values it was sent,
/// as solved ([`FakeSketches::as_sent`]), whether they meet the constraints or not. Clones
/// share one record, so a test keeps one while a recompute owns another.
///
/// Solves can be held until released ([`FakeSketches::hold`]), to supersede a recompute
/// while it solves: a held solve that's stopped ([`SketchSolver::stopper`]) fails as a
/// worker that was killed does.
#[derive(Clone, Default)]
pub struct FakeSketches {
    shared: Arc<SketchShared>,
}

#[derive(Default)]
struct SketchShared {
    state: Mutex<SketchState>,
    changed: Condvar,
}

/// How the fake answers a sketch.
type SketchAnswer = Arc<dyn Fn(&SketchSystem) -> Result<Solved, Error> + Send + Sync>;

/// How the fake answers a drag's move, from the drag's begin and the cursor.
type MoveAnswer = Arc<dyn Fn(&DragBegin, [f64; 2]) -> Result<Moved, Error> + Send + Sync>;

/// A drag request the fake was sent ([`FakeSketches::drag_calls`]).
#[derive(Debug, Clone, PartialEq)]
pub enum DragCall {
    Begin(DragBegin),
    Move([f64; 2]),
    End,
}

#[derive(Default)]
struct SketchState {
    requests: Vec<SketchSystem>,
    /// Every drag request, in order, and the drag under way.
    drag_calls: Vec<DragCall>,
    drag: Option<DragBegin>,
    /// Constraints a drag's begin finds in conflict, so it starts none.
    drag_conflicting: Vec<Tag>,
    /// How a move is answered, if not by [`FakeSketches::dragged`].
    move_answer: Option<MoveAnswer>,
    /// The time each move was given, in order.
    move_timeouts: Vec<Duration>,
    answer: Option<SketchAnswer>,
    held: bool,
    /// Solves waiting in a hold now.
    waiting: usize,
    /// Each solve's number, from 1; and the newest stopped.
    solves: u64,
    stopped: u64,
    stops: usize,
    /// Each stop's wait: from when its stopper was given out to when it stopped.
    stop_waits: Vec<Duration>,
}

impl FakeSketches {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every sketch it was asked to solve, in order.
    pub fn requests(&self) -> Vec<SketchSystem> {
        lock(&self.shared.state).requests.clone()
    }

    /// Every drag request it was sent, in order.
    pub fn drag_calls(&self) -> Vec<DragCall> {
        lock(&self.shared.state).drag_calls.clone()
    }

    /// The time each drag move was given, in order.
    pub fn move_timeouts(&self) -> Vec<Duration> {
        lock(&self.shared.state).move_timeouts.clone()
    }

    /// Finds `tags` in conflict at each drag's begin from now on, so it starts none.
    pub fn conflicting_drags(&self, tags: Vec<Tag>) {
        lock(&self.shared.state).drag_conflicting = tags;
    }

    /// Answers each drag's move from now on with `answer`'s.
    pub fn answer_moves(
        &self,
        answer: impl Fn(&DragBegin, [f64; 2]) -> Result<Moved, Error> + Send + Sync + 'static,
    ) {
        lock(&self.shared.state).move_answer = Some(Arc::new(answer));
    }

    /// A move of `begin`'s drag to `to`, as the fake answers one: from the begin state
    /// alone, each point a pin holds to the cursor (the dragged point; a line's ends) at the
    /// cursor and its offset, nudged by a thousandth of where it began, so a drag begun again
    /// from a later frame answers otherwise; every other value as it began (a target on a
    /// curve moves nothing).
    pub fn dragged(begin: &DragBegin, to: [f64; 2]) -> Moved {
        let mut values = begin.system.values.clone();
        for pin in begin.pins() {
            let (silico_protocol::PinAt::Point(point), Some(follow)) = (pin.at, pin.follows) else {
                continue;
            };
            let Some(p) = begin.system.point_values(point) else {
                continue;
            };
            let (x, y) = (p.x.0 as usize, p.y.0 as usize);
            if let (Some(&bx), Some(&by)) = (begin.system.values.get(x), begin.system.values.get(y))
            {
                let [tx, ty] = follow.at(to);
                values[x] = tx + bx / 1000.0;
                values[y] = ty + by / 1000.0;
            }
        }
        Moved {
            status: SolveStatus::Success,
            values: Some(values),
        }
    }

    /// Waits as a held solve does: until released or stopped. Whether it was stopped.
    fn held_until<'a>(
        &'a self,
        mut state: std::sync::MutexGuard<'a, SketchState>,
        solve: u64,
    ) -> (std::sync::MutexGuard<'a, SketchState>, bool) {
        if state.held {
            state.waiting += 1;
            self.shared.changed.notify_all();
            while state.held && state.stopped < solve {
                state = self
                    .shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            state.waiting -= 1;
        }
        let stopped = state.stopped >= solve;
        if stopped {
            state.stops += 1;
        }
        (state, stopped)
    }

    /// Answers each sketch from now on with `answer`'s.
    pub fn answer(
        &self,
        answer: impl Fn(&SketchSystem) -> Result<Solved, Error> + Send + Sync + 'static,
    ) {
        lock(&self.shared.state).answer = Some(Arc::new(answer));
    }

    /// Holds every solve from now on until [`release`](Self::release) or a stop.
    pub fn hold(&self) {
        lock(&self.shared.state).held = true;
    }

    /// Lets held solves, and later ones, go.
    pub fn release(&self) {
        lock(&self.shared.state).held = false;
        self.shared.changed.notify_all();
    }

    /// Waits until a solve is held, up to `timeout`: whether one is.
    pub fn wait_held(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut state = lock(&self.shared.state);
        while state.waiting == 0 {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            state = self
                .shared
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        true
    }

    /// How many solves were stopped while they ran.
    pub fn stops(&self) -> usize {
        lock(&self.shared.state).stops
    }

    /// For each stop, in order, how long after its stopper was given out it came.
    pub fn stop_waits(&self) -> Vec<Duration> {
        lock(&self.shared.state).stop_waits.clone()
    }

    /// `system` solved where it was sent: every value as given, each constraint met.
    pub fn as_sent(system: &SketchSystem) -> Solved {
        let mut tags: Vec<Tag> = system.constraints.iter().filter_map(|c| c.tag()).collect();
        tags.sort_unstable();
        Solved {
            dofs: 0,
            conflicting: Vec::new(),
            redundant: Vec::new(),
            partially_redundant: Vec::new(),
            free: Vec::new(),
            no_equations: false,
            status: SolveStatus::Success,
            algorithm: Some(Algorithm::DogLeg),
            values: system.values.clone(),
            residuals: tags.into_iter().map(|t| (t, Some(0.0))).collect(),
        }
    }
}

impl SketchSolver for FakeSketches {
    fn drag_begin(&mut self, begin: DragBegin) -> Result<DragStarted, Error> {
        let mut state = lock(&self.shared.state);
        state.solves += 1;
        state.drag_calls.push(DragCall::Begin(begin.clone()));
        let conflicting = state.drag_conflicting.clone();
        state.drag = conflicting.is_empty().then_some(begin);
        Ok(DragStarted {
            dofs: 1,
            conflicting,
        })
    }

    fn drag_move(&mut self, to: [f64; 2], timeout: Duration) -> Result<Moved, Error> {
        let mut state = lock(&self.shared.state);
        state.solves += 1;
        let solve = state.solves;
        state.drag_calls.push(DragCall::Move(to));
        state.move_timeouts.push(timeout);
        let (mut state, stopped) = self.held_until(state, solve);
        if stopped {
            // Stopped as a worker is, its session with it.
            state.drag = None;
            return Err(Error::new(
                ErrorCode::WorkerCrashed,
                "the fake sketch solver was stopped mid-move",
            ));
        }
        let Some(begin) = state.drag.clone() else {
            return Err(Error::new(
                ErrorCode::InvalidInput,
                "the fake sketch solver has no drag under way",
            ));
        };
        let answer = state.move_answer.clone();
        drop(state);
        match answer {
            Some(answer) => answer(&begin, to),
            None => Ok(Self::dragged(&begin, to)),
        }
    }

    /// One move as the worker's `MoveOnce`: its begin, the move under no time but the
    /// solver's own (`Duration::MAX`), and its end, whatever the move did. One request, as
    /// the worker's is, so one solve to a stopper: a stopper given out before it stops its
    /// move, held or not, as a killed worker ends the request.
    fn move_once(
        &mut self,
        begin: DragBegin,
        to: [f64; 2],
    ) -> Result<crate::sketch::MovedOnce, Error> {
        let before = lock(&self.shared.state).solves;
        let started = self.drag_begin(begin)?;
        if !started.conflicting.is_empty() {
            return Ok(crate::sketch::MovedOnce::Conflicting(started.conflicting));
        }
        lock(&self.shared.state).solves = before;
        let moved = self.drag_move(to, Duration::MAX);
        let _ = self.drag_end();
        lock(&self.shared.state).solves = before + 1;
        Ok(crate::sketch::MovedOnce::Moved(moved?))
    }

    fn drag_end(&mut self) -> Result<(), Error> {
        let mut state = lock(&self.shared.state);
        state.solves += 1;
        state.drag_calls.push(DragCall::End);
        match state.drag.take() {
            Some(_) => Ok(()),
            None => Err(Error::new(
                ErrorCode::InvalidInput,
                "the fake sketch solver has no drag under way",
            )),
        }
    }

    fn stopper(&mut self) -> Result<Option<SolveStopper>, Error> {
        let shared = Arc::clone(&self.shared);
        let solve = lock(&self.shared.state).solves + 1;
        let given = Instant::now();
        Ok(Some(SolveStopper::new(move || {
            let mut state = lock(&shared.state);
            state.stopped = state.stopped.max(solve);
            state.stop_waits.push(given.elapsed());
            shared.changed.notify_all();
        })))
    }

    fn solve(&mut self, system: SketchSystem) -> Result<Solved, Error> {
        let mut state = lock(&self.shared.state);
        state.solves += 1;
        let solve = state.solves;
        state.requests.push(system.clone());
        // A solve ends any drag under way, as the worker's does.
        state.drag = None;
        let (state, stopped) = self.held_until(state, solve);
        if stopped {
            return Err(Error::new(
                ErrorCode::WorkerCrashed,
                "the fake sketch solver was stopped mid-solve",
            ));
        }
        let answer = state.answer.clone();
        drop(state);
        match answer {
            Some(answer) => answer(&system),
            None => Ok(Self::as_sent(&system)),
        }
    }
}
