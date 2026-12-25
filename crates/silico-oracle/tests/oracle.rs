//! The oracle's cases (tests/oracle/, protected) match FreeCAD; every operation has its
//! cases; every document there is laid out in canonical form; a sample of generated cases
//! matches too (`pixi run oracle-sweep` runs 500); and the harness sees a wrong result.
//! Needs the FreeCAD oracle (`pixi install -e oracle`) and the kernel worker built (`cargo
//! nextest run --workspace` builds it).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use silico_core::document::{self, NamingScheme};
use silico_core::naming::NAMING_SCHEMES_READ;
use silico_oracle::{
    Case, Difference, Outcome, Shape, Tolerance, differences, generate, load, outcomes, precisely,
    run,
};

const CASES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/oracle");

fn report(found: &[Difference]) -> String {
    found
        .iter()
        .map(Difference::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn every_case_matches_freecad() {
    let cases = load(Path::new(CASES)).unwrap();
    let found = run(&cases).unwrap().differences;
    assert!(
        found.is_empty(),
        "{} cases differ:\n{}",
        found.len(),
        report(&found)
    );
}

#[test]
fn every_operation_has_three_cases_one_near_a_tolerance_boundary() {
    let cases = load(Path::new(CASES)).unwrap();
    let mut by_operation: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for case in &cases {
        let entry = by_operation.entry(case.shape.operation()).or_default();
        entry.0 += 1;
        entry.1 += usize::from(case.boundary.is_some());
    }
    for operation in [
        "box",
        "cylinder",
        "sphere",
        "cone",
        "torus",
        "translate",
        "fuse",
        "cut",
        "common",
        "fillet",
        "chamfer",
        "extrude",
        "revolve",
    ] {
        let (all, near) = by_operation.get(operation).copied().unwrap_or_default();
        assert!(
            all >= 3 && near >= 1,
            "{operation}: {all} cases, {near} near a tolerance boundary"
        );
    }
}

/// Every `.silico` file under `dir` and its subdirectories, sorted.
fn documents_under(dir: &Path, found: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            documents_under(&path, found);
        } else if path.extension().is_some_and(|e| e == "silico") {
            found.push(path);
        }
    }
}

/// Whether `bytes`, a document, is laid out as the canonical writer lays it out, its header's
/// naming scheme as it holds it: the writer's text of the document it reads as, with the
/// writer's one line `  "naming": NUMBER,` (the scheme it writes) put back as the file's
/// own (the line exactly `  "naming": N,`, N a scheme Silico reads), or taken out if it
/// has none, must be its bytes. Substituted, not stripped from both, so a naming line out
/// of its place or spelt otherwise is a difference too.
fn laid_out_canonically(bytes: &[u8]) -> Result<(), String> {
    let text = std::str::from_utf8(bytes).map_err(|e| format!("not UTF-8: {e}"))?;
    let read = document::read(bytes).map_err(|e| format!("doesn't read: {e}"))?;
    let written = document::write(&read).map_err(|e| format!("doesn't write: {e}"))?;
    let writers = format!("  \"naming\": {},\n", NamingScheme::NUMBER);
    if written.matches(&writers).count() != 1 {
        return Err(format!("the writer's text doesn't hold {writers:?} once"));
    }
    let own = text
        .split_inclusive('\n')
        .find(|line| {
            NAMING_SCHEMES_READ
                .iter()
                .any(|n| *line == format!("  \"naming\": {n},\n"))
        })
        .unwrap_or("");
    let expected = written.replacen(&writers, own, 1);
    if expected == text {
        return Ok(());
    }
    let line = expected
        .lines()
        .zip(text.lines())
        .position(|(a, b)| a != b)
        .unwrap_or_else(|| expected.lines().count().min(text.lines().count()));
    Err(format!(
        "not laid out in canonical form, from line {} (canonical: {:?})",
        line + 1,
        expected.lines().nth(line).unwrap_or("")
    ))
}

/// Every document under tests/oracle is laid out in canonical form, as the writer lays it
/// out (docs/design/m2.1-document-format.md, D7), keeping the naming scheme its header
/// holds ([`laid_out_canonically`]). Layout alone: six of them still fail `silico fmt
/// --check`, by design, since oracle files are the cases' inputs, not saves. A save would
/// add the fingerprints a rebuild measures, raise their naming schemes to the one Silico
/// writes, and solve sketches.silico's sketches from the off-true points both solvers start
/// from (Fable's ruling within Trevin's approval, 2026-12-12).
#[test]
fn every_oracle_document_is_laid_out_in_canonical_form() {
    let mut found = Vec::new();
    documents_under(Path::new(CASES), &mut found);
    assert!(!found.is_empty(), "no .silico document under {CASES}");
    let wrong: Vec<String> = found
        .iter()
        .filter_map(|path| {
            laid_out_canonically(&std::fs::read(path).unwrap())
                .err()
                .map(|why| format!("{}: {why}", path.display()))
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{} of {} oracle documents aren't in canonical form:\n{}",
        wrong.len(),
        found.len(),
        wrong.join("\n")
    );
}

#[test]
fn the_layout_check_sees_each_way_a_document_leaves_the_canonical_layout() {
    // The oracle documents all pass, so the check is shown failing here: on one of them
    // spoiled in each way its rule must see, and passing on it as it is.
    let text = std::fs::read_to_string(Path::new(CASES).join("measures/model.silico")).unwrap();
    assert!(
        text.contains("  \"naming\": 5,\n"),
        "the case's header changed"
    );
    assert_eq!(laid_out_canonically(text.as_bytes()), Ok(()));
    let spoiled = [
        // A sketch's member pulled back onto the line before it: whitespace alone.
        (
            "a member off its line",
            text.replacen("\n      \"type\": \"sketch\"", " \"type\": \"sketch\"", 1),
        ),
        // The naming line spelt otherwise, out of its place, or twice.
        (
            "the naming line respelt",
            text.replacen("  \"naming\": 5,\n", "  \"naming\":5,\n", 1),
        ),
        (
            "the naming line moved",
            text.replacen("  \"naming\": 5,\n", "", 1).replacen(
                "  \"silico\": 1,\n",
                "  \"naming\": 5,\n  \"silico\": 1,\n",
                1,
            ),
        ),
        (
            "the naming line twice",
            text.replacen(
                "  \"naming\": 5,\n",
                "  \"naming\": 5,\n  \"naming\": 5,\n",
                1,
            ),
        ),
        // The last newline gone, or a line ending CRLF.
        ("no final newline", text.trim_end_matches('\n').to_owned()),
        ("a CRLF", text.replacen("{\n", "{\r\n", 1)),
    ];
    for (how, spoiled) in spoiled {
        assert_ne!(spoiled, text, "{how}: the case's text has no such line");
        assert!(
            laid_out_canonically(spoiled.as_bytes()).is_err(),
            "{how}: passed"
        );
    }
}

#[test]
fn generated_cases_match_freecad() {
    // Each builds on both sides (both refusing would agree, and compare nothing), and
    // matches.
    let cases = generate::cases(20_261_010, 40);
    let found = run(&cases).unwrap();
    assert!(found.refused.is_empty(), "both refused {:?}", found.refused);
    assert!(
        found.differences.is_empty(),
        "{} cases differ:\n{}",
        found.differences.len(),
        report(&found.differences)
    );
}

#[test]
fn freecads_measures_are_compared_not_silicos_precise_ones() {
    // A cone fused with a cylinder (generated case 7 #782): OCCT's default integration,
    // FreeCAD's, is 3.6e-3 off the precise volume here. Compared as FreeCAD measures it,
    // Silico's matches; its precise volume wouldn't.
    let case = generate::cases(7, 783).remove(782);
    assert_eq!(case.shape.operation(), "fuse");
    let (ours, theirs) = outcomes(std::slice::from_ref(&case)).unwrap().remove(0);
    let found = differences(&ours, &theirs, Tolerance::of(&case.shape));
    assert!(found.is_empty(), "{found:?}");
    let mut kernel = silico_core::kernel::KernelWorker::start().unwrap();
    let shape = silico_oracle::silico::build(&mut kernel, &case.shape).unwrap();
    let precise = kernel.summarize(&shape).unwrap().volume;
    let Outcome::Built(theirs) = theirs else {
        panic!("{theirs:?}")
    };
    assert!((precise - theirs.volume).abs() > 1e-3 * theirs.volume);
}

#[test]
fn a_curved_boolean_only_freecads_way_measures_apart_is_no_difference() {
    // A cone common a sphere and a torus common a torus (#538): FreeCAD's way measures the two
    // sides' shapes 1.3e-5 and 1.0e-4 apart, and both of them 4e-4 and 1.2e-2 too large; the
    // first is too near the 1e-5 allowed to count on past it everywhere. By hand, slice by slice, their volumes are 641.4226563 (the two disks' intersection at each
    // height, Simpson's rule) and 375.8197210 (the annuli's, adaptive Gauss-Kronrod).
    for (seed, index, by_hand) in [(243, 21, 641.422_656_3), (105, 120, 375.819_721_0)] {
        let case = generate::cases(seed, index + 1).remove(index);
        assert_eq!(case.shape.operation(), "common");
        let tolerance = Tolerance::of(&case.shape);
        assert_eq!(tolerance, Tolerance::CURVED_BOOLEAN);
        let cases = [case];
        let (ours, theirs) = outcomes(&cases).unwrap().remove(0);
        let how = differences(&ours, &theirs, tolerance);
        assert!(
            seed != 105 || how.iter().any(|h| h.starts_with("volume")),
            "{how:?}"
        );
        let found = run(&cases).unwrap().differences;
        assert!(found.is_empty(), "{}", report(&found));
        let shape = &cases[0].shape;
        let (ours, theirs) = precisely(&[(shape, shape)]).unwrap().remove(0).unwrap();
        for side in [ours, theirs] {
            let Outcome::Built(measured) = side else {
                panic!("{side:?}")
            };
            let off = (measured.volume - by_hand).abs() / by_hand;
            assert!(off < 1e-6, "{seed}: {} against {by_hand}", measured.volume);
        }
    }
}

#[test]
fn shapes_that_differ_differ_measured_precisely_and_a_side_that_refuses_says_so() {
    // A cylinder of radius 10 less a ball at its side of radius 3.03, and of 3: 2.5e-4 of the
    // whole apart in volume.
    let bitten = |radius| Shape::Cut {
        base: Box::new(Shape::Cylinder {
            radius: 10.0,
            height: 20.0,
        }),
        tool: Box::new(Shape::Translate {
            shape: Box::new(Shape::Sphere { radius }),
            by: [10.0, 0.0, 10.0],
        }),
    };
    let (a, b) = (bitten(3.03), bitten(3.0));
    // A fillet larger than its box: neither side builds it.
    let refused = Shape::Fillet {
        shape: Box::new(Shape::Block {
            dx: 1.0,
            dy: 1.0,
            dz: 1.0,
        }),
        edges: vec![1],
        radius: 5.0,
    };
    let pairs = precisely(&[(&a, &b), (&refused, &a), (&a, &refused), (&a, &a)]).unwrap();
    let differ = |i: usize| {
        let (ours, theirs) = pairs[i].as_ref().unwrap();
        differences(ours, theirs, Tolerance::CURVED_BOOLEAN)
    };
    assert!(differ(0)[0].starts_with("volume"), "{:?}", differ(0));
    assert_eq!(differ(3), Vec::<String>::new());
    let why = |i: usize| pairs[i].as_ref().unwrap_err();
    assert!(why(1).starts_with("Silico's: "), "{}", why(1));
    assert!(why(2).starts_with("FreeCAD's: "), "{}", why(2));
}

#[test]
fn harness_catches_wrong_result_through_both_sides() {
    // Through both sides for real, then Silico's measure spoiled: a 0.1% volume error, or
    // one extra face, is a difference.
    let cases: Vec<Case> = load(Path::new(CASES))
        .unwrap()
        .into_iter()
        .filter(|c| c.name == "fillet_box_edge1")
        .collect();
    let tolerance = Tolerance::of(&cases[0].shape);
    let (ours, theirs) = outcomes(&cases).unwrap().remove(0);
    assert!(differences(&ours, &theirs, tolerance).is_empty());
    let Outcome::Built(measured) = ours else {
        panic!("{ours:?}")
    };
    let mut volume = measured.clone();
    volume.volume *= 1.001;
    assert!(!differences(&Outcome::Built(volume), &theirs, tolerance).is_empty());
    let mut face = measured;
    face.faces += 1;
    assert!(!differences(&Outcome::Built(face), &theirs, tolerance).is_empty());
}

#[test]
fn a_part_freecad_wrote_matches_as_both_sides_read_it() {
    // A filleted box FreeCAD made and wrote as a text B-rep (as the corpus's parts are):
    // Silico reads it through silico-brep-convert, FreeCAD as it is, and they match, as is
    // and moved.
    let temp = tempfile::Builder::new()
        .prefix("silico-brep-case-")
        .tempdir()
        .unwrap();
    let dir = temp.path();
    let path = dir.join("part.brep");
    let written = silico_oracle::freecad::script(&format!(
        r#"
import json, Part
s = Part.makeBox(10, 20, 30)
s = s.makeFillet(2, [s.Edges[0]])
s.exportBrep({:?})
print("SILICO_ORACLE " + json.dumps(len(s.Faces)))
"#,
        path.to_str().unwrap()
    ))
    .unwrap();
    assert_eq!(written, 7);
    let part = silico_oracle::Shape::Brep {
        path: path.to_string_lossy().into_owned(),
    };
    let cases = [
        Case {
            name: "part".to_owned(),
            note: String::new(),
            boundary: None,
            shape: part.clone(),
        },
        Case {
            name: "part_moved".to_owned(),
            note: String::new(),
            boundary: None,
            shape: silico_oracle::Shape::Translate {
                shape: Box::new(part),
                by: [1.0, 2.0, 3.0],
            },
        },
    ];
    let found = run(&cases).unwrap();
    assert!(found.refused.is_empty(), "{:?}", found.refused);
    assert!(
        found.differences.is_empty(),
        "{}",
        report(&found.differences)
    );
}

#[test]
fn a_part_the_converter_crashes_on_is_refused_saying_so() {
    // OCCT's text reader crashes on some corrupt text (here, a fillet's circle given a
    // negative radius): silico-brep-convert's crash is the part's refusal, saying so, and
    // the harness carries on.
    let temp = tempfile::Builder::new()
        .prefix("silico-brep-crash-")
        .tempdir()
        .unwrap();
    let dir = temp.path();
    let path = dir.join("part.brep");
    let text: String = serde_json::from_value(
        silico_oracle::freecad::script(
            "import json, Part\ns = Part.makeBox(10, 20, 30)\ns = s.makeFillet(2, [s.Edges[0]])\nprint('SILICO_ORACLE ' + json.dumps(s.exportBrepToString()))\n",
        )
        .unwrap(),
    )
    .unwrap();
    // The first circle in the curves: its last number is its radius.
    let curves = text.find("\nCurves ").unwrap();
    let start = curves + text[curves..].find("\n2 ").unwrap() + 1;
    let end = start + text[start..].find('\n').unwrap();
    let line = text[start..end].trim_end();
    let radius = line.rfind(' ').unwrap();
    let corrupt = format!(
        "{}{} -{}{}",
        &text[..start],
        &line[..radius],
        &line[radius + 1..],
        &text[end..]
    );
    std::fs::write(&path, corrupt).unwrap();
    let mut kernel = silico_core::kernel::KernelWorker::start().unwrap();
    let part = silico_oracle::Shape::Brep {
        path: path.to_string_lossy().into_owned(),
    };
    let outcome = silico_oracle::silico::measure(&mut kernel, &part);
    let Outcome::Failed(why) = outcome else {
        panic!("{outcome:?}")
    };
    assert!(why.contains("silico-brep-convert crashed"), "{why}");
}

#[test]
fn a_part_the_converter_refuses_is_refused_saying_why() {
    // A face of only a triangulation: silico-brep-convert refuses it as Silico would, and
    // its reason is the part's refusal, not a crash.
    let part = silico_oracle::Shape::Brep {
        path: concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../silico-kernel/tests/fixtures/brep/meshonly.brep"
        )
        .to_owned(),
    };
    let mut kernel = silico_core::kernel::KernelWorker::start().unwrap();
    let outcome = silico_oracle::silico::measure(&mut kernel, &part);
    let Outcome::Failed(why) = outcome else {
        panic!("{outcome:?}")
    };
    assert!(
        why.contains("no surface") && !why.contains("crashed"),
        "{why}"
    );
}

#[test]
fn a_study_meshes_a_corpus_parts_one_solid_and_nothing_beside_it() {
    // Two STEP files: a box with a square face beside it, as NIST's have loose faces and edges,
    // whose box alone is meshed; and two boxes, which a study doesn't take. And, not a file at
    // all, a part that's gone, which Silico has no solid of, said and not counted.
    let temp = tempfile::Builder::new()
        .prefix("silico-corpus-")
        .tempdir()
        .unwrap();
    let dir = temp.path();
    let write = |name: &str, shape: &str| {
        let path = serde_json::to_string(dir.join(name).to_str().unwrap()).unwrap();
        silico_oracle::freecad::script(&format!(
            "import json, Part\nfrom FreeCAD import Vector\nbox = Part.makeBox(10, 20, 30)\n\
             {shape}.exportStep({path})\nprint('SILICO_ORACLE ' + json.dumps(1))\n"
        ))
        .unwrap();
    };
    write(
        "loose.stp",
        "Part.makeCompound([box, Part.makePlane(5, 5, Vector(50, 0, 0))])",
    );
    write(
        "two.stp",
        "Part.makeCompound([box, box.translated(Vector(50, 0, 0))])",
    );
    let corpus = silico_oracle::corpus::cases(dir).unwrap();
    assert_eq!(corpus.unread, Vec::<String>::new());
    assert_eq!(corpus.cases.len(), 4);
    let mut solids = corpus.solids;
    let names: Vec<&str> = solids.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["loose.stp"]);
    // The case the oracle compares has the loose face, and the one a study meshes doesn't.
    let mut kernel = silico_core::kernel::KernelWorker::start().unwrap();
    let mut faces = |shape| {
        let shape = silico_oracle::silico::build(&mut kernel, shape).unwrap();
        kernel.summarize(&shape).unwrap().faces
    };
    assert_eq!(faces(&corpus.cases[0].shape), 7);
    assert_eq!(faces(&solids[0].shape), 6);
    let study = silico_oracle::corpus::study_meshes(&solids).unwrap();
    let all = silico_oracle::corpus::StudyMeshes {
        meshed: vec!["loose.stp".to_owned()],
        ..Default::default()
    };
    assert_eq!(study, all);
    let mut gone = solids[0].clone();
    gone.name = "gone.stp".to_owned();
    gone.shape = Shape::Brep {
        path: dir.join("gone.brep").to_str().unwrap().to_owned(),
    };
    solids.push(gone);
    let study = silico_oracle::corpus::study_meshes(&solids).unwrap();
    assert_eq!(study.meshed, all.meshed);
    assert_eq!(study.unmeshed, Vec::<String>::new());
    assert_eq!(study.refused.len(), 1, "{study:?}");
    assert!(study.refused[0].starts_with("gone.stp: "), "{study:?}");
}

#[test]
fn a_study_names_a_corpus_part_it_cant_mesh() {
    // A ring 3e-7 mm through, whose tube OCCT can't cut (silico-kernel's solid_mesh), beside a box.
    // Its own size, by hand: the root of its area, 4π² × 10 × 1.5e-7, over 50 is 0.000153906 mm.
    let ring = Shape::Torus {
        major_radius: 10.0,
        minor_radius: 1.5e-7,
    };
    let block = Shape::Block {
        dx: 10.0,
        dy: 20.0,
        dz: 30.0,
    };
    let study =
        silico_oracle::corpus::study_meshes(&[part("ring", ring), part("box", block)]).unwrap();
    assert_eq!(study.meshed, ["box"]);
    assert_eq!(study.refused, Vec::<String>::new());
    assert_eq!(
        study.unmeshed,
        [
            "ring: a study can't mesh it at 0.000154 mm, its own size: the mesher needs a whole \
          torus, or a wall round a sharp point, cut before it can mesh it, and OCCT couldn't cut \
          one (faces [1])"
        ]
    );
}

#[test]
fn the_corpus_reads_its_step_files_and_names_those_freecad_cant() {
    // A box written as STEP (named with quotes and a space, which reach FreeCAD as they are)
    // and a file that isn't STEP: the box is two cases, as it is and moved, which Silico
    // meshes; the other is named as unread.
    let temp = tempfile::Builder::new()
        .prefix("silico-corpus-")
        .tempdir()
        .unwrap();
    let dir = temp.path();
    let step = dir.join("it's \"a\" box.stp");
    silico_oracle::freecad::script(&format!(
        "import json, Part\nPart.makeBox(10, 20, 30).exportStep({})\nprint('SILICO_ORACLE ' + json.dumps(1))\n",
        serde_json::to_string(step.to_str().unwrap()).unwrap()
    ))
    .unwrap();
    std::fs::write(dir.join("bad.stp"), "not a step file").unwrap();
    let corpus = silico_oracle::corpus::cases(dir).unwrap();
    let (cases, unread) = (corpus.cases, corpus.unread);
    // The box's B-rep, named with its SHA-256, which is the file's.
    use sha2::Digest;
    let brep = std::fs::read(dir.join("brep").join("it's \"a\" box.stp.brep")).unwrap();
    let hex: String = sha2::Sha256::digest(&brep)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        corpus.breps,
        [format!("it's \"a\" box.stp: B-rep SHA-256 {hex}")]
    );
    let names: Vec<&str> = cases.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["it's \"a\" box.stp", "it's \"a\" box.stp_moved"]);
    // The moved case is the box moved by (13.7, -4.2, 9.1): its box, [0, 10] × [0, 20] ×
    // [0, 30], and its center, (5, 10, 15), each that far over, by hand (found by the
    // mutation run: both sides measured the same shape, so any offset passed).
    let mut kernel = silico_core::kernel::KernelWorker::start().unwrap();
    let outcome = silico_oracle::silico::measure(&mut kernel, &cases[1].shape);
    let Outcome::Built(moved) = outcome else {
        panic!("{:?}: {outcome:?}", cases[1].shape)
    };
    let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9);
    let center = moved.center.unwrap();
    assert!(near(center, [18.7, 5.8, 24.1]), "{center:?}");
    let [low, high] = moved.bounds.unwrap();
    assert!(
        near(low, [13.7, -4.2, 9.1]) && near(high, [23.7, 15.8, 39.1]),
        "{low:?} {high:?}"
    );
    assert_eq!(unread.len(), 1, "{unread:?}");
    assert!(
        unread[0].starts_with("bad.stp: FreeCAD can't read it"),
        "{unread:?}"
    );
    assert!(silico_oracle::corpus::meshes(&cases).unwrap().is_empty());
    let found = run(&cases).unwrap();
    assert!(found.differences.is_empty() && found.refused.is_empty());
    // Both sides' verdicts, for a known difference that doesn't show to be reported with.
    let validity: Vec<(&str, Option<bool>, Option<bool>)> = found
        .validity
        .iter()
        .map(|v| (v.case.as_str(), v.silico, v.freecad))
        .collect();
    assert_eq!(
        validity,
        [
            ("it's \"a\" box.stp", Some(true), Some(true)),
            ("it's \"a\" box.stp_moved", Some(true), Some(true)),
        ]
    );
}

/// A face whose edges cross (a bowtie, 10 mm across, at x and y from 100 to 110), as
/// FreeCAD writes it, at `path`: Silico reads it but can't mesh it.
fn write_bowtie(path: &Path) {
    silico_oracle::freecad::script(&format!(
        "import json, Part, FreeCAD\nV = FreeCAD.Vector\n\
         w = Part.makePolygon([V(100, 100, 0), V(110, 110, 0), V(110, 100, 0), V(100, 110, 0), \
         V(100, 100, 0)])\n\
         Part.Face(Part.Plane(), w).exportBrep({})\nprint('SILICO_ORACLE ' + json.dumps(1))\n",
        serde_json::to_string(path.to_str().unwrap()).unwrap()
    ))
    .unwrap();
}

fn part(name: &str, shape: silico_oracle::Shape) -> Case {
    Case {
        name: name.to_owned(),
        note: String::new(),
        boundary: None,
        shape,
    }
}

#[test]
fn the_corpus_names_a_part_silico_cant_mesh() {
    // The bowtie: the corpus says Silico can't mesh it, with the deflection it tried (a
    // thousandth of the part's size, 10 mm: away from the origin, so it's the size, not
    // the distance).
    let temp = tempfile::Builder::new()
        .prefix("silico-corpus-mesh-")
        .tempdir()
        .unwrap();
    let dir = temp.path();
    let path = dir.join("bowtie.brep");
    write_bowtie(&path);
    let cases = [part(
        "bowtie",
        silico_oracle::Shape::Brep {
            path: path.to_string_lossy().into_owned(),
        },
    )];
    let found = silico_oracle::corpus::meshes(&cases).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    let rest = found[0]
        .strip_prefix("bowtie: Silico can't mesh it at a deflection of ")
        .unwrap();
    let (deflection, why) = rest.split_once(": ").unwrap();
    // The part's tight box, 10 mm across but for OCCT's tolerance.
    let deflection: f64 = deflection.parse().unwrap();
    assert!((deflection - 0.01).abs() < 1e-9, "{deflection}");
    assert!(why.contains("Face1 couldn't be meshed"), "{why}");
}

#[test]
fn a_worker_lost_on_one_part_doesnt_hide_the_next() {
    // Filleting a filleted box's Edge1 again at a radius it can't hold crashes OCCT (and the
    // worker); the bowtie after it is still meshed, on a new worker, and named.
    let temp = tempfile::Builder::new()
        .prefix("silico-corpus-lost-")
        .tempdir()
        .unwrap();
    let dir = temp.path();
    let path = dir.join("bowtie.brep");
    write_bowtie(&path);
    let block = silico_oracle::Shape::Block {
        dx: 10.0,
        dy: 20.0,
        dz: 30.0,
    };
    let once = silico_oracle::Shape::Fillet {
        shape: Box::new(block),
        edges: vec![1],
        radius: 4.0,
    };
    let twice = silico_oracle::Shape::Fillet {
        shape: Box::new(once),
        edges: vec![1],
        radius: 14.9,
    };
    let cases = [
        part("crash", twice),
        part(
            "bowtie",
            silico_oracle::Shape::Brep {
                path: path.to_string_lossy().into_owned(),
            },
        ),
    ];
    let found = silico_oracle::corpus::meshes(&cases).unwrap();
    assert!(
        found
            .iter()
            .any(|f| f.starts_with("bowtie: Silico can't mesh it")),
        "{found:?}"
    );
}
