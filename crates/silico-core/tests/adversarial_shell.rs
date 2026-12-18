//! Break-it for M6.10's shell, on the fake kernel: the document type read, written, and
//! gated with hostile values; the rebuild with hostile references and long lists; a hang
//! then edits; and the command API reaching a shell (add_feature, set_field, undo,
//! suppress_feature, move_feature). Expected values are worked by hand from
//! docs/ports/shell.md, §7 (the gate's and the rebuild's refusals) and the document format's
//! rules (a length in whole nanometres, at most a kilometre).

use std::sync::Arc;
use std::time::{Duration, Instant};

use silico_core::cache::Cache;
use silico_core::command::{CheckModel, Response, Revision, Running, SessionId, Sessions};
use silico_core::document::json::read as read_node;
use silico_core::document::{self, FeatureId, Operation, read, validate, write};
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::kernel::Op;
use silico_core::recompute::{FeatureOutcome, Model, Recompute};
use silico_core::sketch::SketchSolver;
use silico_core::{Error, ErrorCode};
use tempfile::TempDir;

use super::pattern_docs::{checked, document as doc, with};
use super::shells::{TOP, block, shell, side};
use super::sweeps::{circles, pocket};

const HANG: Duration = Duration::from_secs(60);

fn id(text: &str) -> FeatureId {
    FeatureId::new(text).unwrap()
}

fn engine() -> Recompute<FakeKernel> {
    Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new())
}

fn published(engine: &Recompute<FakeKernel>, features: &[String]) -> Arc<Model> {
    super::pattern_docs::published(engine, features, HANG)
}

/// The 20 mm cube padded from a square, and `shell` after it.
fn cube_and(shell: String) -> Vec<String> {
    with(block(20.0, "20"), &[shell])
}

/// The shell's JSON with `field`'s value written as `value` (its text).
fn shell_with(field: &str, value: &str) -> String {
    let base = shell("h0000001", "p0000001", &[TOP], "2", "inside", "arc");
    let at = base.find(&format!("\"{field}\": ")).unwrap() + field.len() + 4;
    let end = at + base[at..].find([',', '}']).unwrap();
    // The faces are an array: replace up to its closing bracket.
    let end = if base[at..].starts_with('[') {
        at + base[at..].find(']').unwrap() + 1
    } else {
        end
    };
    format!("{}{value}{}", &base[..at], &base[end..])
}

/// The reader's refusal of the cube and a shell of `shell`'s text.
#[track_caller]
fn unread(shell: String) -> Error {
    read(doc(&cube_and(shell)).as_bytes()).unwrap_err()
}

/// The gate's refusals of the cube and `shell`.
#[track_caller]
fn gated(features: &[String]) -> Vec<Error> {
    let document = read(doc(features).as_bytes()).unwrap();
    validate(&document).unwrap_err().errors().to_vec()
}

#[test]
fn a_thickness_is_whole_nanometres_above_0_and_at_most_a_kilometre() {
    // Taken: 1 nm, a kilometre, and 2 written with an exponent, which reads as 2.
    for thickness in ["0.000001", "1000000", "2e0", "20e-1"] {
        let features = cube_and(shell_with("thickness", thickness));
        let text = doc(&features);
        let document = read(text.as_bytes()).unwrap();
        validate(&document).unwrap_or_else(|e| panic!("{thickness}: {:?}", e.errors()));
    }
    // The gate's: 0, negative, a nanometre past a kilometre.
    for thickness in ["0", "-2", "-0.000001", "1000000.000001"] {
        let errors = gated(&cube_and(shell_with("thickness", thickness)));
        assert_eq!(errors.len(), 1, "{thickness}: {errors:?}");
        let error = &errors[0];
        assert_eq!(error.code(), ErrorCode::InvalidInput);
        assert_eq!(error.feature(), Some("h0000001"));
        assert_eq!(error.parameter(), Some("thickness"));
        assert!(
            error
                .message()
                .starts_with("shell thickness must be a length above 0 mm and at most 1000000 mm"),
            "{thickness}: {}",
            error.message()
        );
    }
    // The reader's: finer than the nanometre the format resolves, not a number.
    for thickness in ["0.0000001", "1e-7", "\"2\"", "null", "true", "[2]"] {
        let error = unread(shell_with("thickness", thickness));
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{thickness}");
        assert_eq!(
            error.parameter(),
            Some("thickness"),
            "{thickness}: {error:?}"
        );
        assert_eq!(error.feature(), Some("h0000001"), "{thickness}");
    }
}

#[test]
fn direction_and_join_are_their_words_exactly() {
    for (field, value) in [
        ("direction", "\"Inside\""),
        ("direction", "\"both\""),
        ("direction", "\"\""),
        ("direction", "null"),
        ("direction", "1"),
        ("direction", "\"in side\""),
        ("join", "\"Arc\""),
        ("join", "\"tangent\""),
        ("join", "\"sharp\""),
        ("join", "null"),
        ("join", "[\"arc\"]"),
    ] {
        let error = unread(shell_with(field, value));
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{field} {value}");
        assert_eq!(error.parameter(), Some(field), "{field} {value}: {error:?}");
        assert_eq!(error.feature(), Some("h0000001"), "{field} {value}");
    }
    // Missing, and a member a shell hasn't (FreeCAD's `mode` and `intersection`).
    let base = shell("h0000001", "p0000001", &[TOP], "2", "inside", "arc");
    for (text, parameter) in [
        (base.replace(", \"join\": \"arc\"", ""), "join"),
        (base.replace(", \"direction\": \"inside\"", ""), "direction"),
        (base.replace(", \"thickness\": 2", ""), "thickness"),
        // Read in the order a shell's members are: the faces it lacks are said first.
        (base.replace(", \"faces\": [\"", ", \"x\": [\""), "faces"),
        (base.replace("}", ", \"mode\": \"skin\"}"), "mode"),
        (
            base.replace("}", ", \"intersection\": false}"),
            "intersection",
        ),
    ] {
        let error = unread(text.clone());
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{text}");
        assert!(
            error.parameter().is_some_and(|p| p.contains(parameter)),
            "{parameter}: {error:?}"
        );
    }
}

#[test]
fn faces_that_arent_a_list_of_names_are_refused_by_the_reader() {
    for faces in [
        "\"p0000001.pad.Face1\"",
        "null",
        "{}",
        "[1]",
        "[\"\"]",
        "[null]",
    ] {
        let error = unread(shell_with("faces", faces));
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{faces}");
        assert!(
            error.parameter().is_some_and(|p| p.starts_with("faces")),
            "{faces}: {error:?}"
        );
    }
}

#[test]
fn every_wrong_face_is_refused_at_once_each_at_its_place() {
    // No face is its own refusal; then, in one shell: a face twice, an edge's name, a
    // vertex's, a sketch's region whole, an operation's face by its number (unstable), a
    // duplicate's `~n`, a later feature's face, an unknown feature's, a name that doesn't
    // read, and a copy form under a word that copies nothing.
    let errors = gated(&cube_and(shell(
        "h0000001",
        "p0000001",
        &[],
        "2",
        "inside",
        "arc",
    )));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].parameter(), Some("faces"));
    assert_eq!(
        errors[0].message(),
        "shell h0000001 removes no face: a shell opens its solid where it removes faces"
    );
    assert_eq!(
        errors[0].suggestion(),
        Some("name at least one face of p0000001's solid to remove, as query or elements gives it")
    );
    let faces = [
        TOP,                                                                 // 0
        TOP,                                                                 // 1: twice
        "p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000001)",              // 2: an edge
        "p0000001.pad.Vertex(G s0000001.sketch.Vertex.pa000001)",            // 3: a vertex
        "s0000001.sketch.Face1",                                             // 4: a sketch whole
        "p0000001.pad.Face3",                                                // 5: by number
        "p0000001.pad.Face(G s0000001.sketch.Face1)~1",                      // 6: a duplicate's
        "z0000009.pad.Face(G s0000001.sketch.Face1)",                        // 7: unknown feature
        "p0000001.pad.Face(G s0000001",                                      // 8: doesn't read
        "p0000001.pad.Face(C1 p0000001.pad.Face(G s0000001.sketch.Face1))",  // 9: a copy
        "h0000001.shell.Face(G p0000001.pad.Face(G s0000001.sketch.Face1))", // 10: itself
    ];
    let errors = gated(&cube_and(shell(
        "h0000001", "p0000001", &faces, "2", "inside", "arc",
    )));
    let places: Vec<&str> = errors.iter().filter_map(|e| e.parameter()).collect();
    assert_eq!(
        places,
        [
            "faces.1", "faces.2", "faces.3", "faces.4", "faces.5", "faces.6", "faces.7", "faces.8",
            "faces.9", "faces.10"
        ],
        "{errors:#?}"
    );
    for error in &errors {
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
        assert_eq!(error.feature(), Some("h0000001"));
        assert!(
            error.suggestion().is_some_and(|s| !s.is_empty()),
            "{error:?}"
        );
    }
    assert_eq!(errors[0].message(), "faces.1 names the face faces.0 names");
    assert_eq!(errors[0].suggestion(), Some("name each face once"));
}

#[test]
fn a_base_that_cant_be_shelled_is_refused_at_the_gate() {
    let sketch_base = with(
        block(20.0, "20"),
        &[shell("h0000001", "s0000001", &[TOP], "2", "inside", "arc")],
    );
    let itself = with(
        block(20.0, "20"),
        &[shell("h0000001", "h0000001", &[TOP], "2", "inside", "arc")],
    );
    let missing = with(
        block(20.0, "20"),
        &[shell("h0000001", "z0000009", &[TOP], "2", "inside", "arc")],
    );
    let twice = with(
        block(20.0, "20"),
        &[
            shell("h0000001", "p0000001", &[TOP], "2", "inside", "arc"),
            shell("h0000002", "p0000001", &[TOP], "2", "inside", "arc"),
        ],
    );
    for (features, feature) in [
        (sketch_base, "h0000001"),
        (itself, "h0000001"),
        (missing, "h0000001"),
        (twice, "h0000002"),
    ] {
        let errors = gated(&features);
        assert!(
            errors
                .iter()
                .any(|e| e.parameter() == Some("base") && e.feature() == Some(feature)),
            "{errors:#?}"
        );
    }
}

#[test]
fn a_shell_is_written_canonically_whatever_order_its_members_came_in_its_faces_as_written() {
    let shuffled = r#"{"join": "intersection", "faces": ["p0000001.pad.Face(G s0000001.sketch.Edge.na000002)", "p0000001.pad.Face(G s0000001.sketch.Face1)"], "direction": "outside", "thickness": 2.5, "base": "p0000001", "name": "S", "v": 1, "type": "shell", "id": "h0000001"}"#;
    let text = doc(&cube_and(shuffled.to_owned()));
    let document = read(text.as_bytes()).unwrap();
    let written = write(&document).unwrap();
    // The faces a name to a line, as a fillet's edges are (the format review), in the order
    // written.
    let block = r#"    {
      "id": "h0000001",
      "type": "shell",
      "v": 1,
      "name": "S",
      "base": "p0000001",
      "faces": [
        "p0000001.pad.Face(G s0000001.sketch.Edge.na000002)",
        "p0000001.pad.Face(G s0000001.sketch.Face1)"
      ],
      "thickness": 2.5,
      "direction": "outside",
      "join": "intersection"
    }"#;
    assert!(written.contains(block), "{written}");
    let again = read(written.as_bytes()).unwrap();
    assert_eq!(again, document);
    assert_eq!(write(&again).unwrap(), written);
}

#[test]
fn a_shell_under_scheme_5_6_or_7_reads_and_is_written_as_the_scheme_silico_names_by() {
    // Silico reads 5's, 6's, and 7's documents as they are, as it reads every scheme from 5
    // to its own, 11; a shell in one (which no Silico of 5 or 6 could have written) still
    // reads, and its save says 11.
    for scheme in ["5", "6", "7"] {
        let text = doc(&cube_and(shell(
            "h0000001",
            "p0000001",
            &[TOP],
            "2",
            "inside",
            "arc",
        )))
        .replace("\"naming\": 11", &format!("\"naming\": {scheme}"));
        assert!(text.contains(&format!("\"naming\": {scheme},")), "{text}");
        let document = read(text.as_bytes()).unwrap();
        validate(&document).unwrap();
        assert!(write(&document).unwrap().contains("\"naming\": 11,"));
    }
}

#[test]
fn a_thousand_faces_that_find_nothing_are_counted_and_listed_in_bounded_time() {
    // Each a side of a line the square never had: every one broken, the first hundred
    // listed, all counted, and the rebuild doesn't take long.
    let names: Vec<String> = (0..1000)
        .map(|i| format!("p0000001.pad.Face(G s0000001.sketch.Edge.zz{i:06})"))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let features = cube_and(shell("h0000001", "p0000001", &names, "2", "inside", "arc"));
    let start = Instant::now();
    let model = published(&engine(), &features);
    assert!(
        start.elapsed() < Duration::from_secs(20),
        "{:?}",
        start.elapsed()
    );
    let Some(FeatureOutcome::Broken { errors, total }) = model.outcome(&id("h0000001")) else {
        panic!("{:?}", model.outcome(&id("h0000001")));
    };
    assert_eq!(*total, 1000);
    assert_eq!(errors.len(), 100);
    assert_eq!(errors[99].parameter(), Some("faces.99"));
}

#[test]
fn a_thousand_names_of_real_faces_two_of_them_ask_the_kernel_for_two_faces() {
    // The gate refuses a name written twice; a list of distinct names of two faces asks
    // the kernel for exactly those two.
    let engine = engine();
    let names = [TOP.to_owned(), side("na000001")];
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let model = published(
        &engine,
        &cube_and(shell("h0000001", "p0000001", &names, "2", "inside", "arc")),
    );
    assert!(matches!(
        model.outcome(&id("h0000001")),
        Some(FeatureOutcome::Built { .. })
    ));
    let asked: Vec<Vec<u32>> = engine
        .kernel()
        .calls()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::ThickSolid { faces, .. } => Some(faces),
            _ => None,
        })
        .collect();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].len(), 2);
}

#[test]
fn a_hang_then_an_edit_of_the_shell_asks_again_and_one_downstream_doesnt() {
    let engine = engine();
    engine.kernel().refuse(|op| {
        matches!(op, Op::ThickSolid { thickness, .. } if *thickness == -3.0)
            .then(|| Error::new(ErrorCode::WorkerTimeout, "the kernel worker timed out"))
    });
    let asked = |engine: &Recompute<FakeKernel>| {
        engine
            .kernel()
            .calls()
            .into_iter()
            .filter(|call| matches!(call.op, Op::ThickSolid { .. }))
            .count()
    };
    let hung = cube_and(shell(
        "h0000001",
        "p0000001",
        &[TOP],
        "3",
        "inside",
        "intersection",
    ));
    published(&engine, &hung);
    assert_eq!(asked(&engine), 1);
    // A pocket after it: the shell's step is the one kept, not asked again.
    let downstream = with(
        hung.clone(),
        &[
            circles("s0000002", "xy", &[([10.0, 10.0], 2.0)]),
            pocket(
                "q0000001",
                "h0000001",
                "s0000002",
                r#"{"type": "one_side", "length": 1, "reversed": true}"#,
            ),
        ],
    );
    let model = published(&engine, &downstream);
    assert_eq!(asked(&engine), 1);
    assert!(
        matches!(
            model.outcome(&id("q0000001")),
            Some(FeatureOutcome::Blocked { on }) if *on == id("h0000001")
        ),
        "{:?}",
        model.outcome(&id("q0000001"))
    );
    // The shell's thickness changed: another step, asked, and built.
    let edited = cube_and(shell(
        "h0000001",
        "p0000001",
        &[TOP],
        "2",
        "inside",
        "intersection",
    ));
    let model = published(&engine, &edited);
    assert_eq!(asked(&engine), 2);
    assert!(matches!(
        model.outcome(&id("h0000001")),
        Some(FeatureOutcome::Built { .. })
    ));
    // And back to the hung thickness: still kept for the session, not asked a third time
    // while this engine holds it (the edit dropped it from the plan, so it may be asked).
    let model = published(&engine, &hung);
    let Some(FeatureOutcome::Failed(error)) = model.outcome(&id("h0000001")) else {
        panic!("{:?}", model.outcome(&id("h0000001")));
    };
    assert_eq!(error.code(), ErrorCode::WorkerTimeout);
    assert!(error.suggestion().unwrap().contains("try the arc join"));
}

#[test]
fn a_shell_on_a_suppressed_pocket_builds_on_the_pad_its_faces_found_there() {
    // The pocket bites the pad's top (N7 keeps its name), so a shell naming the top whose
    // base, the pocket, is suppressed shells the pad the pocket passes through.
    let mut features = with(
        block(20.0, "20"),
        &[
            circles("s0000002", "xy", &[([10.0, 10.0], 2.0)]),
            pocket(
                "q0000001",
                "p0000001",
                "s0000002",
                r#"{"type": "one_side", "length": 1, "reversed": true}"#,
            ),
            shell("h0000001", "q0000001", &[TOP], "2", "inside", "arc"),
        ],
    );
    features[3] = features[3].replace("\"v\": 1,", "\"v\": 1, \"suppressed\": true,");
    let engine = engine();
    let model = published(&engine, &features);
    assert!(
        matches!(
            model.outcome(&id("h0000001")),
            Some(FeatureOutcome::Built { .. })
        ),
        "{:?}",
        model.outcome(&id("h0000001"))
    );
}

#[test]
fn a_shell_of_a_shell_and_a_shell_after_a_fillet_of_the_inside_find_their_faces() {
    // The second shell removes the first's rim (the top's name); a third shell after a
    // fillet of the inside's floor edge removes an offset face by its name.
    let features = with(
        block(20.0, "20"),
        &[
            shell("h0000001", "p0000001", &[TOP], "2", "inside", "arc"),
            shell("h0000002", "h0000001", &[TOP], "0.5", "inside", "arc"),
        ],
    );
    let model = published(&engine(), &features);
    assert!(
        matches!(
            model.outcome(&id("h0000002")),
            Some(FeatureOutcome::Built { .. })
        ),
        "{:?}",
        model.outcome(&id("h0000002"))
    );
    let floor = "h0000001.shell.Face(G p0000001.pad.Face(M s0000001.sketch.Face1))";
    let features = with(
        block(20.0, "20"),
        &[
            shell("h0000001", "p0000001", &[TOP], "2", "inside", "arc"),
            r#"{"id": "f0000001", "type": "fillet", "v": 1, "name": "R", "base": "h0000001", "edges": ["p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000001)"], "radius": 1}"#.to_owned(),
            shell(
                "h0000002",
                "f0000001",
                &[floor],
                "1",
                "outside",
                "intersection",
            ),
        ],
    );
    let model = published(&engine(), &features);
    assert!(
        matches!(
            model.outcome(&id("h0000002")),
            Some(FeatureOutcome::Built { .. })
        ),
        "{:?}",
        model.outcome(&id("h0000002"))
    );
}

#[test]
fn a_shell_moved_before_its_base_is_refused_and_the_document_kept() {
    let features = cube_and(shell("h0000001", "p0000001", &[TOP], "2", "inside", "arc"));
    let checked = checked(&features);
    let error = document::chain::move_feature(&checked, &id("h0000001"), Some(&id("p0000001")))
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
}

struct Fixture {
    _dir: TempDir,
    sessions: Sessions<Arc<FakeKernel>>,
    id: SessionId,
}

fn answer<T>(running: Running<T>) -> Response<T> {
    running
        .wait_timeout(HANG)
        .unwrap_or_else(|_| panic!("no answer"))
}

fn opened(text: &str) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let secret = dir.path().join("secret");
    let kernel = Arc::new(FakeKernel::new(2).unwrap());
    let sketches = FakeSketches::new();
    let sessions = Sessions::with_stand_ins(
        kernel,
        move |cache| Cache::with_secret(cache, &secret),
        move || Ok(Box::new(sketches.clone()) as Box<dyn SketchSolver>),
    );
    let path = dir.path().join("part.silico");
    std::fs::write(&path, text).unwrap();
    let id = answer(sessions.open(&path, false)).session.unwrap().id;
    Fixture {
        _dir: dir,
        sessions,
        id,
    }
}

impl Fixture {
    fn revision(&self) -> Revision {
        self.sessions.status(&self.id).session.unwrap().revision
    }

    fn text(&self) -> String {
        answer(self.sessions.text(&self.id, None))
            .result
            .unwrap()
            .text
    }

    fn set(&self, field: &str, value: &str) -> Result<(), Vec<Error>> {
        answer(self.sessions.set_field(
            &self.id,
            self.revision(),
            id("h0000001"),
            field.to_owned(),
            read_node(value.as_bytes()).unwrap(),
        ))
        .result
        .map(|_| ())
        .map_err(|p| p.errors().to_vec())
    }

    fn check_clean(&self) {
        let checked = answer(
            self.sessions
                .check(&self.id, CheckModel::Current { fresh: false }),
        )
        .result
        .unwrap();
        assert!(
            checked.problems.errors().is_empty(),
            "{:?}",
            checked.problems.errors()
        );
    }
}

#[test]
fn the_command_api_adds_edits_undoes_and_suppresses_a_shell_and_refuses_bad_values() {
    let f = opened(&doc(&block(20.0, "20")));
    let start = f.text();
    // A shell wrong three ways at once: every problem answered, nothing changed.
    let bad = shell("h0000001", "p0000001", &[TOP, TOP], "0", "inside", "arc");
    let refused = answer(f.sessions.add_feature(
        &f.id,
        f.revision(),
        None,
        read_node(bad.as_bytes()).unwrap(),
    ));
    let errors = refused.result.unwrap_err().errors().to_vec();
    let mut params: Vec<&str> = errors.iter().filter_map(|e| e.parameter()).collect();
    params.sort_unstable();
    assert_eq!(params, ["faces.1", "thickness"], "{errors:#?}");
    assert_eq!(f.text(), start);
    // A good one.
    let good = shell("h0000001", "p0000001", &[TOP], "2", "inside", "arc");
    answer(f.sessions.add_feature(
        &f.id,
        f.revision(),
        None,
        read_node(good.as_bytes()).unwrap(),
    ))
    .result
    .unwrap();
    f.check_clean();
    let added = f.text();
    // Fields set, in a transaction so they can be undone: words outside the enum refused,
    // each naming its field; good values taken.
    answer(f.sessions.begin(&f.id)).result.unwrap();
    for (field, value) in [
        ("direction", "\"both\""),
        ("join", "\"tangent\""),
        ("thickness", "0"),
        ("thickness", "-1"),
        ("faces", "[]"),
    ] {
        let errors = f.set(field, value).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| e.parameter().is_some_and(|p| p.starts_with(field))),
            "{field} {value}: {errors:#?}"
        );
        assert_eq!(f.text(), added, "{field} {value}");
    }
    for (field, value) in [
        ("direction", "\"outside\""),
        ("join", "\"intersection\""),
        ("thickness", "1.5"),
    ] {
        f.set(field, value).unwrap();
        f.check_clean();
    }
    let edited = f.text();
    for written in [
        "\"thickness\": 1.5,",
        "\"direction\": \"outside\",",
        "\"join\": \"intersection\"",
    ] {
        assert!(edited.contains(written), "{written}: {edited}");
    }
    // Undo back to the shell as added, byte for byte.
    for _ in 0..3 {
        answer(f.sessions.undo(&f.id, f.revision(), None))
            .result
            .unwrap();
    }
    assert_eq!(f.text(), added);
    answer(f.sessions.commit(&f.id)).result.unwrap();
    // Suppressing the pad suppresses the shell with it.
    let suppressed = answer(
        f.sessions
            .suppress_feature(&f.id, f.revision(), id("p0000001"), true),
    )
    .result
    .unwrap();
    assert_eq!(suppressed.suppressed, [id("p0000001"), id("h0000001")]);
    let doc_now = read(f.text().as_bytes()).unwrap();
    let shell_now = doc_now
        .features
        .iter()
        .find(|feature| feature.id == id("h0000001"))
        .unwrap();
    assert!(shell_now.suppressed);
    assert!(matches!(shell_now.operation, Operation::Shell { .. }));
}
