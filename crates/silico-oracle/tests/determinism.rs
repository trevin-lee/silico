//! determinism_sweep (docs/roadmap/m1-kernel.md, M1.9): every oracle case, and the suite's
//! generated ones, built twice on fresh kernel workers (the second in reverse order, after
//! the others) gives byte-identical B-reps, histories (each result's fates, counts, and
//! ends, and, beside them, its topology), summaries, each named view's camera fitted to its
//! box (M4.6), FreeCAD-style measures, and meshes;
//! and so does every sketch-feature case (M3.6), pattern case (M6.4), shell case (M6.10),
//! hole case (M6.12), plane case (construction planes, Planes 3), helix case (Helix 4),
//! draft case (M6.16), loft case (M6.L3), sweep case (M6.S4), and parametric case (M7.7,
//! its fields and dimensions expressions), its document rebuilt twice by recompute,
//! and every measure case's answer (M4.5), as the command API writes it, its witness's
//! points included, its document rebuilt twice.
//! Their digests match a committed reference, recorded on one platform, so CI on Linux and
//! on macOS ARM checks that both build every case the same, bit for bit. Rerecord (only with
//! the maintainer's agreement, as for tests/determinism/stress-reference.json) with
//! `SILICO_DETERMINISM_RECORD=1 cargo nextest run -p silico-oracle --test determinism`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;
use silico_core::command::rebuild;
use silico_core::command::render::AnsweredCamera;
use silico_core::command::wire::{Layout, ToWire, write};
use silico_core::kernel::{ElementCounts, Ends, History, InputHistory, KernelWorker, ShapeData};
use silico_core::pool::KernelPool;
use silico_core::recompute::{FeatureOutcome, Recompute};
use silico_core::views::NAMED_VIEWS;
use silico_oracle::measures::{self, Answer};
use silico_oracle::{Case, features, generate, load, parametric, silico::build_with_history};
use silico_protocol::{Projection, SweepKind};

const CASES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/oracle");
const REFERENCE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/determinism/oracle-reference.json"
);

/// FNV-1a, 64 bits: a digest that's the same everywhere.
#[derive(Default)]
struct Digest(u64);

impl Digest {
    fn bytes(&mut self, bytes: &[u8]) -> &mut Self {
        if self.0 == 0 {
            self.0 = 0xcbf2_9ce4_8422_2325;
        }
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
        self
    }

    fn f64s(&mut self, values: impl IntoIterator<Item = f64>) -> &mut Self {
        for v in values {
            self.bytes(&v.to_bits().to_le_bytes());
        }
        self
    }

    fn hex(&self) -> String {
        format!("{:016x}", self.0)
    }
}

/// A history's fates, counts, and ends, serialized as the History before M2.7 was (in
/// that order), so their digest is the one recorded then.
#[derive(Serialize)]
struct Fates<'a> {
    inputs: &'a [InputHistory],
    result: &'a ElementCounts,
    ends: &'a Ends,
}

/// `value`'s JSON, digested.
fn digest_json(value: &impl Serialize) -> String {
    Digest::default()
        .bytes(&serde_json::to_vec(value).unwrap())
        .hex()
}

/// What building `case` on `kernel` gives, digested: its B-rep, the history its last
/// operation reported (the order of OCCT's lists, which element names are built from, in
/// M2: its fates, counts, and ends as `history`, and its result's topology as `topology`),
/// its summary, FreeCAD-style measures, and mesh (deflection 0.1), each or the code of the
/// error that refused it.
fn digests(kernel: &mut KernelWorker, case: &Case) -> BTreeMap<String, String> {
    match build_with_history(kernel, &case.shape) {
        Ok((shape, history)) => digests_of(kernel, &shape, history.as_ref()),
        Err(e) => BTreeMap::from([("refused".to_owned(), e.code().as_str().to_owned())]),
    }
}

/// What a shape built with `history` gives, digested, as [`digests`] says.
fn digests_of(
    kernel: &mut KernelWorker,
    shape: &ShapeData,
    history: Option<&History>,
) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    if let Some(history) = history {
        // Exhaustive: a new field must be given a key.
        let History {
            inputs,
            result,
            ends,
            topology,
            cells,
        } = history;
        found.insert(
            "history".to_owned(),
            digest_json(&Fates {
                inputs,
                result,
                ends,
            }),
        );
        found.insert("topology".to_owned(), digest_json(topology));
        // A copies boolean's cells (docs/ports/boolean-cells.md), which no other
        // operation's history has.
        if !cells.is_empty() {
            found.insert("cells".to_owned(), digest_json(cells));
        }
    }
    found.insert(
        "brep".to_owned(),
        Digest::default().bytes(shape.brep().as_bytes()).hex(),
    );
    let refused = |e: silico_core::Error| format!("refused: {}", e.code().as_str());
    let s = match kernel.summarize(shape) {
        Ok(s) => s,
        Err(e) => {
            found.insert("summary".to_owned(), refused(e));
            return found;
        }
    };
    let mut d = Digest::default();
    d.f64s([s.volume, s.area])
        .f64s(s.center)
        .bytes(
            &[s.faces, s.edges, s.vertices]
                .map(u32::to_le_bytes)
                .concat(),
        )
        .bytes(&[u8::from(s.valid)]);
    found.insert("summary".to_owned(), d.hex());
    // Each named view's camera fitted to its tight box, as a render answers it (M4.6: a
    // result, rounded as written then its up made perpendicular, in f64 with no
    // trigonometry, so the same everywhere), at 800 by 600.
    if let Some(bounds) = s.bounds {
        let mut d = Digest::default();
        for view in NAMED_VIEWS {
            let fitted = view.camera(bounds, 800, 600);
            let answered = AnsweredCamera::of(&fitted)
                .unwrap_or_else(|| panic!("{} can't be answered: {fitted:?}", view.name()))
                .camera();
            let Projection::Orthographic { view_height } = answered.projection else {
                panic!("{} isn't orthographic: {answered:?}", view.name());
            };
            d.f64s([view_height])
                .f64s(answered.eye)
                .f64s(answered.target)
                .f64s(answered.up);
        }
        found.insert("cameras".to_owned(), d.hex());
    }
    let measures = kernel.measure_as_freecad(shape).map(|m| {
        let mut d = Digest::default();
        d.f64s([m.volume, m.area])
            .f64s(m.center)
            .f64s(m.bounds.into_iter().flatten().flatten());
        d.hex()
    });
    found.insert("measures".to_owned(), measures.unwrap_or_else(refused));
    let mesh = match kernel.tessellate(shape, 0.1) {
        Ok(mesh) => mesh,
        Err(e) => {
            found.insert("mesh".to_owned(), refused(e));
            return found;
        }
    };
    let mut d = Digest::default();
    d.f64s(mesh.positions.iter().flatten().copied())
        .f64s(mesh.normals.iter().flatten().map(|&n| f64::from(n)))
        .bytes(
            &mesh
                .triangles
                .iter()
                .flatten()
                .chain(&mesh.face_triangles)
                .chain(&mesh.edge_point_counts)
                .flat_map(|i| i.to_le_bytes())
                .collect::<Vec<u8>>(),
        )
        .f64s(mesh.edge_points.iter().flatten().copied());
    found.insert("mesh".to_owned(), d.hex());
    found
}

type Digests = BTreeMap<String, BTreeMap<String, String>>;

/// Every case's digests, built in order on a fresh worker.
fn run(cases: &[Case]) -> Digests {
    let mut kernel = KernelWorker::start().unwrap();
    cases
        .iter()
        .map(|c| (c.name.clone(), digests(&mut kernel, c)))
        .collect()
}

/// Every sketch-feature case's digests (M3.6), every pattern case's (M6.4), every shell
/// case's (M6.10), every hole case's (M6.12), every plane case's (Planes 3), every
/// helix case's (Helix 4), every draft case's (M6.16), every loft case's (M6.L3), every
/// sweep case's (M6.S4), and every parametric case's, of each of its documents (M7.7):
/// each document rebuilt by recompute on a fresh pool and sketch worker, each case's solid
/// as its feature built it (its last step's history), digested on a fresh worker, under
/// the case's name.
fn run_features() -> Digests {
    let dir = Path::new(CASES);
    let mut digests = digests_of_cases(&features::load(dir).unwrap().unwrap());
    let patterns = digests_of_cases(&features::load_patterns(dir).unwrap().unwrap());
    let shells = digests_of_cases(&features::load_shells(dir).unwrap().unwrap());
    let holes = digests_of_cases(&features::load_holes(dir).unwrap().unwrap());
    let planes = digests_of_cases(&features::load_planes(dir).unwrap().unwrap());
    let helices = digests_of_cases(&features::load_helices(dir).unwrap().unwrap());
    let drafts = digests_of_cases(&features::load_drafts(dir).unwrap().unwrap());
    let lofts = digests_of_cases(&features::load_lofts(dir).unwrap().unwrap());
    let sweeps = digests_of_cases(&features::load_sweeps(dir).unwrap().unwrap());
    let models = parametric::load(dir).unwrap();
    assert_eq!(models.len(), parametric::MODELS.len());
    let driven = models
        .iter()
        .flat_map(|model| digests_of_cases(&model.cases));
    for (name, found) in patterns
        .into_iter()
        .chain(shells)
        .chain(holes)
        .chain(planes)
        .chain(helices)
        .chain(drafts)
        .chain(lofts)
        .chain(sweeps)
        .chain(driven)
    {
        assert!(
            digests.insert(name.clone(), found).is_none(),
            "{name} is a case twice"
        );
    }
    digests
}

/// The digests of `cases`, as [`run_features`] takes them.
fn digests_of_cases(cases: &features::Cases) -> Digests {
    let engine = Recompute::new(KernelPool::start());
    let model = rebuild(&engine, cases.document.clone()).unwrap().unwrap();
    let mut kernel = KernelWorker::start().unwrap();
    cases
        .cases
        .iter()
        .map(|case| {
            let digests = match model.outcome(&case.feature) {
                Some(FeatureOutcome::Built { built, .. }) => {
                    digests_of(&mut kernel, &built.shape, built.history.as_ref())
                }
                other => BTreeMap::from([("refused".to_owned(), format!("{other:?}"))]),
            };
            (case.name.clone(), digests)
        })
        .collect()
}

/// Every measure case's answer (M4.5), digested as the command API writes it: the document
/// rebuilt by recompute on a fresh pool and sketch worker, each case measured on it, under
/// the case's name; a refusal, its errors' codes.
fn run_measures() -> Digests {
    let cases = measures::load(Path::new(CASES)).unwrap().unwrap();
    let written = |value: &dyn ToWire| write(&value.to_wire(), Layout::Canonical).unwrap();
    measures::silico(&cases)
        .unwrap()
        .into_iter()
        .zip(&cases.cases)
        .map(|(ours, case)| {
            let answer = match &ours.answer {
                Ok(Answer::Distance(d)) => Digest::default().bytes(written(d).as_bytes()).hex(),
                Ok(Answer::Angle(a)) => Digest::default().bytes(written(a).as_bytes()).hex(),
                Err(errors) => {
                    let codes: Vec<&str> = errors.iter().map(|e| e.code().as_str()).collect();
                    format!("refused: {}", codes.join(", "))
                }
            };
            (
                case.name.clone(),
                BTreeMap::from([("answer".to_owned(), answer)]),
            )
        })
        .collect()
}

#[test]
fn every_oracle_case_builds_the_same_every_time_and_everywhere() {
    let mut cases = load(Path::new(CASES)).unwrap();
    cases.extend(generate::cases(20_261_010, 40));
    let mut first = run(&cases);
    let mut reversed = cases.clone();
    reversed.reverse();
    let second = run(&reversed);
    for (name, digests) in &first {
        assert_eq!(
            Some(digests),
            second.get(name),
            "{name} built differently on a fresh worker"
        );
    }
    // The sketch-feature and pattern cases, each document rebuilt twice, each by a fresh
    // engine.
    let features = run_features();
    assert_eq!(
        features,
        run_features(),
        "a sketch-feature or pattern case built differently"
    );
    for (name, digests) in features {
        assert!(
            first.insert(name.clone(), digests).is_none(),
            "{name} is a case twice"
        );
    }
    // The measure cases, the document rebuilt and measured twice, each by a fresh engine.
    let measured = run_measures();
    assert_eq!(
        measured,
        run_measures(),
        "a measure case answered differently"
    );
    for (name, digests) in measured {
        assert!(
            first.insert(name.clone(), digests).is_none(),
            "{name} is a case twice"
        );
    }
    if std::env::var_os("SILICO_DETERMINISM_RECORD").is_some() {
        let json = serde_json::to_string_pretty(&first).unwrap();
        std::fs::write(REFERENCE, json + "\n").unwrap();
        return;
    }
    let reference: Digests =
        serde_json::from_str(&std::fs::read_to_string(REFERENCE).unwrap()).unwrap();
    let differ: Vec<String> = first
        .iter()
        .filter(|(name, digests)| reference.get(*name) != Some(digests))
        .map(|(name, digests)| format!("{name}: {digests:?}, reference {:?}", reference.get(name)))
        .chain(
            reference
                .keys()
                .filter(|name| !first.contains_key(*name))
                .map(|name| format!("{name}: in the reference, not built")),
        )
        .collect();
    assert!(
        differ.is_empty(),
        "{} cases differ from the reference:\n{}",
        differ.len(),
        differ.join("\n")
    );
}

// M6 review (LO-7): a ruled loft's worker reports facts only, and the core pairs each section
// element with what it bounds (`History::paired_loft`). The pairs must be the history the
// bridge read off the result's boundaries before: each baseless loft case's history, as the
// core pairs and checks it, digests to the value the committed reference held for its raw
// history then, on every platform (the reference was recorded on the Mac).
#[test]
fn each_baseless_lofts_paired_history_is_the_one_the_bridge_reported_before() {
    let cases = features::load_lofts(Path::new(CASES)).unwrap().unwrap();
    let engine = Recompute::new(KernelPool::start());
    let model = rebuild(&engine, cases.document.clone()).unwrap().unwrap();
    // Each case: its name, ruled and closed as its document has them, and the history digest
    // the reference held before the core paired a loft's history.
    let before = [
        ("loft_simple_additive", false, false, "1ed9cfce85d5d956"),
        ("loft_closed_ruled", true, true, "9b73566ccda4c787"),
        ("loft_cones", false, false, "f523ad66f42c33a7"),
        ("loft_tnp", false, false, "1ed9cfce85d5d956"),
        ("loft_three_squares", true, false, "f7e1f0af8bb2098c"),
    ];
    for (name, ruled, closed, want) in before {
        let case = cases.cases.iter().find(|c| c.name == name).unwrap();
        let Some(FeatureOutcome::Built { built, .. }) = model.outcome(&case.feature) else {
            panic!("{name} wasn't built");
        };
        let raw = built.history.as_ref().unwrap();
        let paired = raw.checked_loft(ruled, closed).unwrap();
        assert_ne!(
            &paired, raw,
            "{name}: built ruled, its raw history isn't its pairs"
        );
        let digest = digest_json(&Fates {
            inputs: &paired.inputs,
            result: &paired.result,
            ends: &paired.ends,
        });
        assert_eq!(digest, want, "{name}");
    }
}

/// How a case's raw history is paired, for the proof below: a helix of so many turns, or a
/// revolution of a profile's faces.
enum Paired {
    Helix(u32),
    Revolution(SweepKind),
}

// #707: the helix's worker and the revolution's report facts only, and the core pairs them
// (`History::paired_helix`, `History::paired_sweep`): a helix's edges' starts and ends and its
// vertices' sides by turn, read off the result's topology, and an end that is its start
// reported once. The pairs must be the history the bridge derived before: each baseless helix
// and revolution case's history, as the core pairs and checks it, digests to the value the
// committed reference held for it then, on every platform (the reference was recorded on the
// Mac). Each helix's turns are its document's (whole turns, and one more for a part turn).
#[test]
fn each_baseless_helixs_and_revolutions_paired_history_is_the_one_the_bridge_reported_before() {
    use Paired::{Helix, Revolution};
    use SweepKind::{Turn, WholeTurn};
    let dir = Path::new(CASES);
    // Each case: its name, how it's paired, and the history digest the reference held before
    // the core paired its history.
    let before: [(&str, Paired, &str); 38] = [
        (
            "barrel_across_angle_0",
            Revolution(WholeTurn),
            "08c686e96c9577b7",
        ),
        ("draft_cone_seed", Revolution(WholeTurn), "1a9427e18624c2cb"),
        (
            "groove_360_one_side_xy_cylinder",
            Revolution(WholeTurn),
            "b548aa10b1629529",
        ),
        (
            "groove_360_one_side_xz_cylinder",
            Revolution(WholeTurn),
            "b548aa10b1629529",
        ),
        (
            "groove_360_one_side_yz_cylinder",
            Revolution(WholeTurn),
            "b548aa10b1629529",
        ),
        (
            "groove_90_one_side_reversed_xy_cylinder",
            Revolution(WholeTurn),
            "b548aa10b1629529",
        ),
        (
            "groove_90_one_side_reversed_xz_cylinder",
            Revolution(WholeTurn),
            "b548aa10b1629529",
        ),
        (
            "groove_90_one_side_reversed_yz_cylinder",
            Revolution(WholeTurn),
            "b548aa10b1629529",
        ),
        (
            "groove_90_one_side_xy_cylinder",
            Revolution(WholeTurn),
            "b548aa10b1629529",
        ),
        (
            "groove_90_one_side_xz_cylinder",
            Revolution(WholeTurn),
            "b548aa10b1629529",
        ),
        (
            "groove_90_one_side_yz_cylinder",
            Revolution(WholeTurn),
            "b548aa10b1629529",
        ),
        (
            "groove_90_symmetric_xy_cylinder",
            Revolution(WholeTurn),
            "b548aa10b1629529",
        ),
        (
            "groove_90_symmetric_xz_cylinder",
            Revolution(WholeTurn),
            "b548aa10b1629529",
        ),
        (
            "groove_90_symmetric_yz_cylinder",
            Revolution(WholeTurn),
            "b548aa10b1629529",
        ),
        ("hand_left", Helix(3), "d35c6a377136604b"),
        ("hand_right", Helix(3), "d35c6a377136604b"),
        ("hand_right_reversed", Helix(3), "d35c6a377136604b"),
        ("quarter_turn", Helix(1), "45f282c9a06f4bc7"),
        (
            "rectangle_about_its_side_360_xy",
            Revolution(WholeTurn),
            "b548aa10b1629529",
        ),
        (
            "rectangle_about_its_side_90_yz",
            Revolution(Turn),
            "7b7a10dfa86174a1",
        ),
        ("sphere", Revolution(WholeTurn), "f556752b9125bf9c"),
        ("spring", Helix(4), "43119a47bcf201bd"),
        ("spring_height_turns", Helix(4), "43119a47bcf201bd"),
        ("spring_pitch_turns", Helix(4), "43119a47bcf201bd"),
        ("square", Helix(4), "fc54a69e528ec6c6"),
        ("testhelix_circle_q1", Helix(2), "39f669a7ca9b520f"),
        ("testhelix_giant_0", Helix(2), "1cc1f2df3d415fbc"),
        ("testhelix_giant_1", Helix(2), "1cc1f2df3d415fbc"),
        ("testhelix_giant_2", Helix(2), "1cc1f2df3d415fbc"),
        ("testhelix_helical_tube", Helix(3), "948e281a3f8c719f"),
        ("testhelix_rectangle", Helix(3), "5709a16bd306dadb"),
        ("thirty_turns", Helix(30), "32cde1943e28387b"),
        (
            "torus_360_one_side_xy",
            Revolution(WholeTurn),
            "673499aefde5371c",
        ),
        (
            "torus_360_one_side_xy_about_a_line",
            Revolution(WholeTurn),
            "673499aefde5371c",
        ),
        (
            "torus_360_one_side_xz",
            Revolution(WholeTurn),
            "673499aefde5371c",
        ),
        (
            "torus_360_one_side_xz_about_a_line",
            Revolution(WholeTurn),
            "673499aefde5371c",
        ),
        (
            "torus_360_one_side_yz",
            Revolution(WholeTurn),
            "673499aefde5371c",
        ),
        (
            "torus_360_one_side_yz_about_a_line",
            Revolution(WholeTurn),
            "673499aefde5371c",
        ),
    ];
    let mut found = 0;
    for cases in [
        features::load(dir),
        features::load_helices(dir),
        features::load_drafts(dir),
    ] {
        let cases = cases.unwrap().unwrap();
        let engine = Recompute::new(KernelPool::start());
        let model = rebuild(&engine, cases.document.clone()).unwrap().unwrap();
        for (name, paired, want) in &before {
            let Some(case) = cases.cases.iter().find(|c| c.name == *name) else {
                continue;
            };
            found += 1;
            let Some(FeatureOutcome::Built { built, .. }) = model.outcome(&case.feature) else {
                panic!("{name} wasn't built");
            };
            let raw = built.history.as_ref().unwrap();
            let paired = match paired {
                Helix(turns) => raw.checked_helix(*turns),
                Revolution(kind) => raw.checked_sweep(*kind),
            }
            .unwrap_or_else(|fault| panic!("{name}: {fault}"));
            assert_ne!(&paired, raw, "{name}: its raw history is its pairs");
            let digest = digest_json(&Fates {
                inputs: &paired.inputs,
                result: &paired.result,
                ends: &paired.ends,
            });
            assert_eq!(digest, *want, "{name}");
        }
    }
    assert_eq!(found, before.len(), "a case named isn't in the suites");
}
