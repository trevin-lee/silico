//! break-it: the kernel's helix (`Op::HelixSweep`, docs/ports/helix.md, section 7.3), end to
//! end through a kernel worker, so a crash or a hang is the worker's and the test sees it as
//! an error: an axis whose direction lies in the profile's plane but whose point doesn't (the
//! steepness guard reads the 3D distance, the build the in-plane one), a face frame's tilted
//! plane where the profile's box centre lies off the plane, profiles crossing the axis and
//! centred a hair off it, profiles at a kilometre's scale, profiles of many edges at the most
//! turns, and the fake kernel's symbolic helix: bytes no request could have made, and the
//! signs of zeros; and a profile with a hole. Every expected volume is Pappus's (2π r̄ A a turn, section 7.8); a refusal
//! is a pass only as structured data, and the worker must answer the next request.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;
use std::path::Path;
use std::time::{Duration, Instant};

use super::kernel::kernel;
use silico_core::fake::FakeKernel;
use silico_core::kernel::{
    Axis, Blob, BuiltData, Hand, Kernel, KernelRequest, KernelWorker, ShapeData, ShapeSummary,
};
use silico_core::pool::KernelPool;
use silico_core::{Error, ErrorCode};
use silico_kernel::{Curve, FaceRegions, Region, SketchPlane};
use silico_protocol::FaceFrame;

const Z: Axis = Axis {
    origin: [0.0; 3],
    direction: [0.0, 0.0, 1.0],
};

/// How long a helix may take before the test calls it a hang: half again the worker's
/// default, inside the test runner's 120 s.
const PATIENCE: Duration = Duration::from_secs(90);

fn line(start: [f64; 2], end: [f64; 2]) -> Curve {
    Curve::Line { start, end }
}

fn on(plane: SketchPlane, outer: Vec<Curve>, holes: Vec<Vec<Curve>>) -> FaceRegions {
    FaceRegions {
        plane,
        regions: vec![Region { outer, holes }],
    }
}

fn polygon(points: &[[f64; 2]]) -> Vec<Curve> {
    (0..points.len())
        .map(|i| line(points[i], points[(i + 1) % points.len()]))
        .collect()
}

fn rectangle(plane: SketchPlane, x0: f64, y0: f64, x1: f64, y1: f64) -> FaceRegions {
    on(
        plane,
        polygon(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]]),
        vec![],
    )
}

fn disc(plane: SketchPlane, x: f64, y: f64, r: f64) -> FaceRegions {
    on(
        plane,
        vec![Curve::Circle {
            center: [x, y],
            radius: r,
        }],
        vec![],
    )
}

/// A right-handed helix of `whole` turns through the worker, allowed [`PATIENCE`].
fn helix_on(
    k: &mut KernelWorker,
    faces: &ShapeData,
    axis: Axis,
    pitch: f64,
    whole: u32,
) -> Result<BuiltData, Error> {
    let request = KernelRequest::helix(faces, axis, pitch, whole, 0.0, Hand::Right, false)
        .unwrap_or_else(|e| panic!("the core refused to send it: {}", e.message()))
        .with_timeout(PATIENCE);
    k.run(request)
}

/// That `error` is a refusal the kernel meant, not a worker that crashed or hung, and that
/// the worker still builds the spring.
fn assert_structured(what: &str, k: &mut KernelWorker, error: &Error, took: Duration) {
    assert!(
        !matches!(
            error.code(),
            ErrorCode::WorkerCrashed | ErrorCode::WorkerTimeout | ErrorCode::ProtocolError
        ),
        "{what}: the worker broke ({:?} after {took:?}): {}; cause {:?}",
        error.code(),
        error.message(),
        error.cause()
    );
    let spring = k
        .make_faces(&disc(SketchPlane::Xz, 10.0, 0.0, 1.0))
        .unwrap();
    helix_on(k, &spring.shape, Z, 5.0, 4)
        .unwrap_or_else(|e| panic!("{what}: the next helix failed: {}", e.message()));
}

/// A built helix: valid, one solid, Pappus's volume to `tolerance`, relative.
fn assert_pappus(what: &str, summary: &ShapeSummary, volume: f64, tolerance: f64) {
    assert!(summary.valid, "{what}: not valid");
    let error = (summary.volume - volume).abs() / volume;
    assert!(
        error <= tolerance,
        "{what}: volume {}, by Pappus {volume}, apart by {error:e} relative",
        summary.volume
    );
}

// --- The axis's point --------------------------------------------------------------------

/// The 0.2 square 1 from the Z axis on the XZ plane, so the build's radius is 100; the axis
/// moved `off` along the plane's normal (y), its direction still Z, in the plane.
fn off_plane(off: f64) -> (FaceRegions, Axis) {
    (
        rectangle(SketchPlane::Xz, 0.9, -0.1, 1.1, 0.1),
        Axis {
            origin: [0.0, off, 0.0],
            direction: [0.0, 0.0, 1.0],
        },
    )
}

// BREAKS: the kernel checks only that the axis's direction lies in the profile's plane
// (`check_helix_axis_in_plane`), never its point. Moved 1000 off the plane along its normal,
// the profile's centre lies about 1000 from the axis by `helix_reach`, so the steepness
// guard admits a pitch of 1e5, but the build's path radius is 100 times the in-plane
// distance alone, 1: a pitch 1000 times the profile's distance in the path's own terms, the
// helix.md's "1e5 crashed in 3 turns". The axis is out of the profile's plane (decision 5),
// so this should be refused, naming `axis`, before OCCT.
#[test]
fn an_axis_point_off_the_profiles_plane_is_refused_not_swept_steep() {
    let mut k = kernel();
    let (regions, axis) = off_plane(1000.0);
    let faces = k.make_faces(&regions).unwrap();
    let began = Instant::now();
    let result = helix_on(&mut k, &faces.shape, axis, 1e5, 3);
    let took = began.elapsed();
    match result {
        Ok(_) => panic!("built a helix about an axis 1000 off its profile's plane"),
        Err(error) => {
            assert_structured("1000 off the plane, pitch 1e5", &mut k, &error, took);
            assert_eq!(error.code(), ErrorCode::InvalidInput, "{}", error.message());
            assert_eq!(error.parameter(), Some("axis"), "{}", error.message());
        }
    }
}

// BREAKS: as above, 10 off the plane: the guard admits a pitch of 1000 (100 times about 10),
// the path's own steepness is 1000 / 1 a turn, the helix.md's "at 1000 hung past two
// minutes" for 100 turns.
#[test]
fn an_axis_point_off_the_plane_a_hundred_turns_is_refused_not_hung() {
    let mut k = kernel();
    let (regions, axis) = off_plane(10.0);
    let faces = k.make_faces(&regions).unwrap();
    let began = Instant::now();
    let result = helix_on(&mut k, &faces.shape, axis, 1000.0, 100);
    let took = began.elapsed();
    match result {
        Ok(_) => panic!("built a helix about an axis 10 off its profile's plane"),
        Err(error) => {
            assert_structured("10 off the plane, pitch 1000", &mut k, &error, took);
            assert_eq!(error.parameter(), Some("axis"), "{}", error.message());
        }
    }
}

// BREAKS: a gentle helix about an axis 5 off the spring's plane, its direction in it: the
// kernel sweeps it (a valid solid of 789.57, 80π², the in-plane spring's volume), though the
// axis isn't in the profile's plane (decision 5; `Op::HelixSweep` says "in the face's
// plane"). It should be refused, naming `axis`.
#[test]
fn an_axis_point_off_the_plane_gentle_is_refused() {
    let mut k = kernel();
    let faces = k
        .make_faces(&disc(SketchPlane::Xz, 10.0, 0.0, 1.0))
        .unwrap();
    let axis = Axis {
        origin: [0.0, 5.0, 0.0],
        direction: [0.0, 0.0, 1.0],
    };
    let began = Instant::now();
    match helix_on(&mut k, &faces.shape, axis, 5.0, 4) {
        Ok(built) => {
            let s = k.summarize(&built.shape).unwrap();
            panic!(
                "built a helix about an axis 5 off its profile's plane: volume {}, valid {}",
                s.volume, s.valid
            );
        }
        Err(error) => {
            assert_structured("5 off the plane", &mut k, &error, began.elapsed());
            assert_eq!(error.parameter(), Some("axis"), "{}", error.message());
        }
    }
}

// --- A face frame's tilted plane ---------------------------------------------------------

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: [f64; 3]) -> [f64; 3] {
    let size = dot(a, a).sqrt();
    a.map(|c| c / size)
}

// The kernel's steepness guard reads the distance of the profile's box centre from the axis,
// in 3D; the build's path radius is a hundred times its distance in the profile's plane.
// On an origin plane the box centre lies in the plane and they're one number. On a face's
// tilted plane it doesn't: this thin triangle (found by a random search over tilted frames),
// every point at least 1e-4 from the axis, the frame's y, and its span along the axis
// (20.3) under the pitch, so the core's rules (section 7.2) take it too, has its box centre
// 0.0326 from the axis in its plane and 0.263 off it. The guard admits a pitch of 26.5,
// 100 times the 3D distance, 814 times the in-plane one: the path is as steep as the
// helix.md's 628, which crashed OCCT at 100 turns. It must build Pappus's solid or refuse
// as data, not crash or hang the worker.
// BREAKS: the worker overflows its stack after 52 s (SIGABRT, "thread 'main' has overflowed
// its stack") on input both the kernel's guards and, by section 7.2's rules, the core's
// admit: a sketch on a tilted planar face can crash the kernel worker.
#[test]
fn a_tilted_face_frame_whose_box_centre_leaves_the_plane_doesnt_fool_the_steepness_guard() {
    let n = unit([
        0.9924915217582715,
        -0.042387523857112336,
        -0.11473394031067322,
    ]);
    let x = [0.12228613282112735, 0.32404679613532134, 0.9381043522093301];
    let x = unit(sub(x, n.map(|c| c * dot(x, n))));
    let y = unit(cross(n, x));
    let frame = FaceFrame {
        origin: [0.0; 3],
        x,
        y,
    };
    let points = [
        [0.00020213611931630996, -0.0959464993001024],
        [0.00010133019374684172, 20.224063631671363],
        [4.414142373420166, 3.4935668281458487],
    ];
    // Counter-clockwise about the frame's normal, as an outer loop runs.
    let regions = on(
        SketchPlane::Face(frame),
        polygon(&[points[0], points[2], points[1]]),
        vec![],
    );
    // The box centre's distances, in the plane and out of it, as the kernel takes the box.
    let placed: Vec<[f64; 3]> = points
        .iter()
        .map(|[u, v]| [0, 1, 2].map(|k| u * x[k] + v * y[k]))
        .collect();
    let low = [0, 1, 2].map(|k| placed.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min));
    let high = [0, 1, 2].map(|k| {
        placed
            .iter()
            .map(|p| p[k])
            .fold(f64::NEG_INFINITY, f64::max)
    });
    let centre = [0, 1, 2].map(|k| 0.5 * (low[k] + high[k]));
    let (in_plane, out) = (dot(centre, x).abs(), dot(centre, n).abs());
    let reach = (in_plane * in_plane + out * out).sqrt();
    assert!(
        reach / in_plane > 7.0,
        "the box centre lies {out} off the plane and {in_plane} in it"
    );
    let pitch = 99.0 * reach;
    let span = points[1][1] - points[0][1];
    assert!(
        pitch > span,
        "the turns would meet: pitch {pitch}, span {span}"
    );
    // Pappus: the triangle's area times 2π times its centroid's distance from the axis (its
    // mean u), a turn.
    let area = 0.5
        * ((points[1][0] - points[0][0]) * (points[2][1] - points[0][1])
            - (points[2][0] - points[0][0]) * (points[1][1] - points[0][1]))
            .abs();
    let mean_u = (points[0][0] + points[1][0] + points[2][0]) / 3.0;
    let mut k = kernel();
    let faces = k.make_faces(&regions).unwrap();
    let axis = Axis {
        origin: [0.0; 3],
        direction: y,
    };
    let began = Instant::now();
    match helix_on(&mut k, &faces.shape, axis, pitch, 100) {
        Ok(built) => {
            let s = k.summarize(&built.shape).unwrap();
            assert_pappus(
                "the tilted triangle",
                &s,
                2.0 * PI * mean_u * area * 100.0,
                1e-5,
            );
        }
        Err(error) => assert_structured("the tilted triangle", &mut k, &error, began.elapsed()),
    }
}

// --- Profiles the kernel leaves to the core ------------------------------------------------

/// A helix of `regions` about Z: built, or refused as data with the worker still there.
fn builds_or_refuses(what: &str, regions: &FaceRegions, pitch: f64, whole: u32) {
    let mut k = kernel();
    let faces = k.make_faces(regions).unwrap();
    let began = Instant::now();
    if let Err(error) = helix_on(&mut k, &faces.shape, Z, pitch, whole) {
        assert_structured(what, &mut k, &error, began.elapsed());
    }
}

// BREAKS: a profile across the axis, its centre well off it (4.5): the kernel takes it (the
// core refuses it, section 7.2; OCCT builds a wrong solid it calls valid, AX_cross, the
// kernel's documented gap). But the worker's reply breaks the helix's own rule ("Edge1 has
// turns' ends at turns [4], not [1, 2, 3, 4]"): the core reads a protocol error, the
// worker's fault, advising a new worker, for a value the kernel admitted. It should be
// refused as data (OCCT's failure or an invalid result), as the helix's.
#[test]
fn a_profile_across_the_axis_is_refused_as_data_not_a_protocol_error() {
    builds_or_refuses(
        "across the axis",
        &rectangle(SketchPlane::Xz, -1.0, 0.0, 10.0, 1.0),
        5.0,
        4,
    );
}

// Its box centre 1.5e-7 from the axis, just past the guard's 1e-7 (`check_helix_steepness`,
// pinned in the kernel nowhere else): a path of radius 1.5e-5 through a profile 2 across.
#[test]
fn a_profile_centred_just_past_the_guard_off_the_axis_is_refused_as_data() {
    builds_or_refuses(
        "centred 1.5e-7 off the axis",
        &rectangle(SketchPlane::Xz, -1.0, 0.0, 1.0000003, 1.0),
        1e-5,
        1,
    );
}

// --- Scale -------------------------------------------------------------------------------

/// The spring's disc `x` out: Pappus's solid, or a refusal as data.
fn far_disc(x: f64) {
    let mut k = kernel();
    let faces = k.make_faces(&disc(SketchPlane::Xz, x, 0.0, 1.0)).unwrap();
    let began = Instant::now();
    match helix_on(&mut k, &faces.shape, Z, 5.0, 4) {
        Ok(built) => {
            let s = k.summarize(&built.shape).unwrap();
            assert_pappus(
                &format!("the disc at {x}"),
                &s,
                2.0 * PI * x * PI * 4.0,
                1e-5,
            );
        }
        Err(error) => {
            assert_structured(&format!("the disc at {x}"), &mut k, &error, began.elapsed())
        }
    }
}

// BREAKS: the spring's disc 990 m out (its farthest point and its height inside the core's
// kilometre, section 7.2's reach): the build's path radius is a hundred times that, 9.9e7,
// and FreeCAD's recipe raises the solid's tolerances to 1e-8 of its box diagonal, about 2 mm
// on a disc 1 across. ShapeFix_Solid's reshape then loses the solid in the history ("Face1
// has solids at turns [], not [1]"): the core reads a protocol error, the worker's fault,
// advising a new worker. It should build Pappus's solid or refuse as data, as the helix's.
#[test]
fn a_profile_990_metres_from_the_axis_builds_or_is_refused_as_data() {
    far_disc(9.9e5);
}

// BREAKS: a profile of many edges at the gate's cap of 100 turns (section 7.4) runs past the
// worker's minute (WorkerTimeout at 60.3 s on the CI VM, 2026-12-12). The helix.md measured
// the time on the spring and the unit square (one and four edges) only, and says the cap
// keeps a helix well inside the worker's 60 s; a 100-gon at 150 turns took 58.7 s, so the
// time grows with the edges as with the turns, and nothing caps the edges. A 200-gon at 100
// turns (20002 faces) must build within the worker's default minute, or be refused before
// OCCT as too large.
#[test]
fn many_edges_at_the_gates_most_turns_build_within_the_workers_minute() {
    let mut k = kernel();
    // 200 points of the unit circle about (10, 0), by its rational form (no platform math):
    // ((1 − t²)/(1 + t²), 2t/(1 + t²)) for t from −9.95 to 9.95, counter-clockwise; its area
    // and centroid by the shoelace formula.
    let sides: u32 = 200;
    let points: Vec<[f64; 2]> = (0..sides)
        .map(|i| {
            let t = (f64::from(i) - 99.5) / 10.0;
            let d = 1.0 + t * t;
            [10.0 + (1.0 - t * t) / d, 2.0 * t / d]
        })
        .collect();
    let (mut twice_area, mut moment) = (0.0, 0.0);
    for i in 0..points.len() {
        let ([x0, y0], [x1, y1]) = (points[i], points[(i + 1) % points.len()]);
        let cross = x0 * y1 - x1 * y0;
        twice_area += cross;
        moment += (x0 + x1) * cross;
    }
    let area = twice_area / 2.0;
    let centroid_x = moment / (3.0 * twice_area);
    let faces = k
        .make_faces(&on(SketchPlane::Xz, polygon(&points), vec![]))
        .unwrap();
    let turns = 100;
    let request =
        KernelRequest::helix(&faces.shape, Z, 5.0, turns, 0.0, Hand::Right, false).unwrap();
    let began = Instant::now();
    let result = k.run(request);
    let took = began.elapsed();
    match result {
        Ok(built) => {
            assert_eq!(built.history.helix_fault(turns), None);
            let s = k.summarize(&built.shape).unwrap();
            assert_pappus(
                "a 200-gon, 100 turns",
                &s,
                2.0 * PI * centroid_x * area * f64::from(turns),
                1e-5,
            );
        }
        Err(error) => assert_structured("a 200-gon, 100 turns", &mut k, &error, took),
    }
}

// --- The fake kernel's symbolic helix --------------------------------------------------------

fn fake_done<T>(pending: silico_core::pool::Pending<T>) -> Result<T, Error> {
    pending
        .wait_timeout(Duration::from_secs(60))
        .unwrap_or_else(|_| panic!("no outcome within a minute"))
        .done()
        .expect("superseded")
}

/// The fake's bytes for a helix of the disc at `x`, and its text.
fn fake_helix(fake: &FakeKernel, x: f64, pitch: f64, part: f64) -> (ShapeData, String) {
    let faces = fake_done(fake.submit(
        fake.generation(),
        KernelRequest::make_faces(&disc(SketchPlane::Xz, x, 0.0, 1.0 / 4.0)).unwrap(),
    ))
    .unwrap();
    let swept = fake_done(fake.submit(
        fake.generation(),
        KernelRequest::helix(&faces.shape, Z, pitch, 4, part, Hand::Right, false).unwrap(),
    ))
    .unwrap();
    let text = String::from_utf8(swept.shape.brep().as_bytes().to_vec()).unwrap();
    (swept.shape, text)
}

/// The fake's text with its helix line's values replaced by `values`.
fn forged(text: &str, values: &str) -> ShapeData {
    let mut lines: Vec<&str> = text.strip_suffix('\n').unwrap().split('\n').collect();
    let last = lines.pop().unwrap();
    assert!(last.starts_with("helix 0 "), "the helix's line: {last}");
    let line = format!("helix 0 {values}");
    lines.push(&line);
    ShapeData::unchecked(Blob::inline(format!("{}\n", lines.join("\n")).into_bytes()))
}

fn fake_summary(fake: &FakeKernel, shape: &ShapeData) -> Result<ShapeSummary, Error> {
    fake_done(fake.submit(fake.generation(), KernelRequest::summarize(shape)))
}

// Pins the fake's reading of a helix's numbers: a whole number of turns that isn't one, a
// flag that isn't 0 or 1, and a part a request can't send are bytes no request made.
#[test]
fn the_fake_reads_no_helix_a_request_couldnt_have_made() {
    let fake = FakeKernel::new(1).unwrap();
    let (shape, text) = fake_helix(&fake, 10.0, 5.0, 0.0);
    assert!(fake_summary(&fake, &shape).is_ok(), "{text}");
    for values in [
        "0 0 0 0 0 1 5 1.5 0 0 0",
        "0 0 0 0 0 1 5 4 0 2 0",
        "0 0 0 0 0 1 5 4 0 0 -1",
        "0 0 0 0 0 1 5 4 0.000001 0 0",
        "0 0 0 0 0 1 5 4 1 0 0",
        "0 0 0 0 0 1 5 4294967296 0 0 0",
        "0 0 0 0 0 1 5 151 0 0 0",
        "0 0 0 0 0 1 5 0 0 0 0",
        "0 0 0 0 0 1 NaN 4 0 0 0",
        "0 0 0 0 0 1 5 4 0 0",
        "0 0 0 0 0 2 5 4 0 0 0",
        "0 0 0 0 1 0 5 4 0 0 0",
    ] {
        assert!(
            fake_summary(&fake, &forged(&text, values)).is_err(),
            "the fake read `helix 0 {values}`"
        );
    }
}

// BREAKS: the fake reads a helix's bytes checking its values (`check_helix`) and its axis's
// direction, but not its steepness: a helix of the disc 1 from the axis at a pitch of 200,
// which `answer` refuses (as the kernel does, `check_helix_steepness`), is read back as a
// fake's shape. The fake should read only what a request could have made.
#[test]
fn the_fake_reads_no_helix_steeper_than_a_request_could_ask() {
    let fake = FakeKernel::new(1).unwrap();
    let (_, text) = fake_helix(&fake, 1.0, 5.0, 0.0);
    let faces = fake_done(fake.submit(
        fake.generation(),
        KernelRequest::make_faces(&disc(SketchPlane::Xz, 1.0, 0.0, 0.25)).unwrap(),
    ))
    .unwrap();
    let asked = fake_done(fake.submit(
        fake.generation(),
        KernelRequest::helix(&faces.shape, Z, 200.0, 4, 0.0, Hand::Right, false).unwrap(),
    ));
    assert!(
        asked.is_err(),
        "the fake built a helix at 200 times the reach"
    );
    assert!(
        fake_summary(&fake, &forged(&text, "0 0 0 0 0 1 200 4 0 0 0")).is_err(),
        "the fake read a helix at 200 times its reach: {text}"
    );
}

// BREAKS: the real kernel builds a part turn of -0 as of 0 (`part > 0` is false for both), so
// its bytes are the same; the fake writes `-0` into its shape's bytes, so a core test on the
// fake sees two shapes where the real kernel has one (as the cone's -0 radius once did,
// adversarial_fake_kernel.rs).
#[test]
fn a_part_turn_of_negative_zero_makes_the_same_bytes_as_zero_on_both_kernels() {
    let real =
        KernelPool::start_on_demand(Path::new(env!("CARGO_BIN_EXE_silico-kernel-worker")), 1)
            .unwrap();
    let fake = FakeKernel::new(1).unwrap();
    fn bytes<K: Kernel>(kernel: &K, part: f64) -> Vec<u8> {
        let faces = fake_done(kernel.submit(
            kernel.generation(),
            KernelRequest::make_faces(&disc(SketchPlane::Xz, 10.0, 0.0, 1.0)).unwrap(),
        ))
        .unwrap();
        let swept = fake_done(kernel.submit(
            kernel.generation(),
            KernelRequest::helix(&faces.shape, Z, 5.0, 4, part, Hand::Right, false).unwrap(),
        ))
        .unwrap();
        swept.shape.brep().as_bytes().to_vec()
    }
    assert!(
        bytes(&real, -0.0) == bytes(&real, 0.0),
        "the real kernel's bytes"
    );
    assert!(bytes(&fake, -0.0) == bytes(&fake, 0.0), "the fake's bytes");
}

/// 4 turns of `regions` about Z at pitch 5: valid, Pappus's volume for a profile of `area`
/// whose centroid is 10 from the axis, the counts of section 7.3, and the rule.
fn by_hand(what: &str, regions: &FaceRegions, area: f64, edges: u32, vertices: u32) {
    let (whole, part) = (4, 0.0);
    let mut k = kernel();
    let faces = k.make_faces(regions).unwrap();
    let built = helix_on(&mut k, &faces.shape, Z, 5.0, whole).unwrap_or_else(|e| {
        panic!(
            "{what}: not built: {} ({:?}; {:?})",
            e.message(),
            e.code(),
            e.cause()
        )
    });
    let turns = silico_protocol::helix_turns(whole, part);
    assert_eq!(built.history.helix_fault(turns), None, "{what}");
    let s = k.summarize(&built.shape).unwrap();
    assert_pappus(
        what,
        &s,
        2.0 * PI * 10.0 * area * (f64::from(whole) + part),
        1e-5,
    );
    assert_eq!(
        (s.faces, s.edges, s.vertices),
        (
            2 + edges * turns,
            edges * (turns + 1) + vertices * turns,
            vertices * (turns + 1)
        ),
        "{what}"
    );
}

/// The annulus 2 and 1 in radius, 10 from the axis (testHelicalTubeCase's kind).
fn annulus() -> FaceRegions {
    on(
        SketchPlane::Xz,
        vec![Curve::Circle {
            center: [10.0, 0.0],
            radius: 2.0,
        }],
        vec![vec![Curve::Circle {
            center: [10.0, 0.0],
            radius: 1.0,
        }]],
    )
}

// BREAKS: a profile with a hole (section 7.2: "Holes in it are fine", FreeCAD's
// testHelicalTubeCase) isn't built: "HelixSweep failed", KernelFailed, cause
// "Standard_DomainError: BRepFill_Pipe::Edge : Vertex not in the Profile", with the advice
// to try another pitch or a profile further out. The bridge's capture_helix asks
// BRepOffsetAPI_MakePipe::Generated(spine edge, vertex) for every vertex of the face, and
// OCCT's BRepFill_Pipe::FindVertex (BRepFill_Pipe.cxx 889-899) numbers a wire's vertices
// from the running count of the wires before it but asks the wire's own BRepFill_ShapeLaw
// for vertex `ii` by that global number, so no vertex of a second wire (the hole) is ever
// found. Only the history's capture fails: the pipe itself is built. Fails the same with a
// part turn, left-handed, reversed. Expected: the annulus's Pappus volume, 2π·10·3π a turn.
#[test]
fn a_profile_with_a_hole_builds_by_hand() {
    by_hand("the annulus", &annulus(), 3.0 * PI, 2, 2);
}
