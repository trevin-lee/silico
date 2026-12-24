//! break-it: STEP files made to harm their reader (docs/ports/step-import.md, *Hostile
//! files*), each read by a worker as the core reads them: numbers OCCT hangs on, assemblies
//! that hold themselves or come to more solids than atoms, placements that scale or mirror,
//! units left out, files cut short, garbage, names of other files, and faults planted in a
//! box one entity at a time. Every one ends in the answer written here or in a structured
//! error, in time, and the same worker reads the next file right; a file that brings the
//! worker down brings nothing else.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;
use std::os::unix::fs::PermissionsExt as _;
use std::time::{Duration, Instant};

use super::kernel::step;
use super::step_text::{Angle, Id, Length, StepText, real};

use proptest::prelude::*;
use silico_core::step_worker::StepWorker;
use silico_core::{Error, ErrorCode};
use silico_protocol::{Blob, SolidFault, StepCame, StepRead};

fn try_read(file: &[u8]) -> Result<StepRead, Error> {
    step().read_step(Blob::inline(file.to_vec()))
}

/// What refuses `file`: its code, its message, and the parameter it names.
#[track_caller]
fn refused(file: &[u8]) -> String {
    let error = match try_read(file) {
        Err(error) => error,
        Ok(read) => panic!("read: {read:?}"),
    };
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
    assert_eq!(error.parameter(), Some("file"), "{error:?}");
    assert!(error.suggestion().is_some(), "{error:?}");
    error.message().to_owned()
}

/// A 10 mm cube in a part, and its entity.
fn cube() -> (StepText, Id) {
    let mut file = StepText::new();
    let cube = file.block([0.0; 3], [10.0; 3]);
    file.part("Cube", &[cube]);
    (file, cube)
}

/// The number of solids that came sound, and of those that didn't.
fn tally(read: &StepRead) -> (usize, usize) {
    let sound = read
        .solids
        .iter()
        .filter(|solid| matches!(solid.came, StepCame::Solid(_)))
        .count();
    (sound, read.solids.len() - sound)
}

#[test]
fn a_file_that_isnt_step_is_refused_and_the_worker_reads_the_next() {
    let (good, _) = cube();
    let text = good.text();
    let mut binary: Vec<u8> = (0..4096u32).map(|n| (n * 167 % 256) as u8).collect();
    binary[0] = 0x1f;
    let hostile: Vec<Vec<u8>> = vec![
        vec![],
        b"\n".to_vec(),
        b"ISO-10303-21;\n".to_vec(),
        b"ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n".to_vec(),
        b"solid box\nfacet normal 0 0 1\n".to_vec(),
        br#"{"silico": 1, "features": []}"#.to_vec(),
        binary,
        vec![0; 100_000],
        vec![b'('; 100_000],
        [
            b"ISO-10303-21;\nDATA;\n#1 = X(".to_vec(),
            vec![b'('; 200_000],
        ]
        .concat(),
        // Cut short, at each tenth of it.
        text.as_bytes()[..text.len() / 10].to_vec(),
        text.as_bytes()[..text.len() / 2].to_vec(),
        text.as_bytes()[..text.len() * 9 / 10].to_vec(),
    ];
    let mut worker = step();
    for file in hostile {
        let shown = String::from_utf8_lossy(&file[..file.len().min(40)]).into_owned();
        let error = worker
            .read_step(Blob::inline(file))
            .expect_err(&format!("{shown:?} was read"));
        assert_eq!(
            error.code(),
            ErrorCode::InvalidInput,
            "{shown:?}: {error:?}"
        );
        assert_eq!(
            error.message(),
            "the file isn't a STEP file Silico can read",
            "{shown:?}"
        );
        let next = worker.read_step(Blob::inline(good.bytes())).unwrap();
        assert_eq!(tally(&next), (1, 0), "after {shown:?}");
    }
}

#[test]
fn a_number_occt_hangs_or_crashes_on_is_refused_before_it_sees_it() {
    // In a corner, in a line's origin, and in a plane's: each of the box's points in turn,
    // so whichever OCCT would take the number to.
    let (good, _) = cube();
    let count = good.text().matches(" = ").count() as u32;
    let points: Vec<Id> = (1..=count)
        .filter(|&id| good.entity(id).starts_with("CARTESIAN_POINT"))
        .collect();
    assert!(points.len() > 30, "{}", points.len());
    let started = Instant::now();
    for (n, &point) in points.iter().enumerate() {
        // One place of its three, and one number of the seven, each in turn.
        let number = [
            "1.E999",
            "-1.E999",
            "NAN",
            "INF",
            "1.E308",
            "1.E15",
            "-1.0000001E9",
        ][n % 7];
        let mut at = ["0.", "0.", "0."];
        at[n % 3] = number;
        let mut file = good.clone();
        file.replace(point, format!("CARTESIAN_POINT('',({}))", at.join(",")));
        let said = refused(&file.bytes());
        assert!(
            said.starts_with(&format!("the STEP file's point #{point} has a coordinate ")),
            "{number}: {said}"
        );
    }
    // Refused, not timed out: a hang is 60 s each.
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_point_no_solid_uses_may_lie_as_far_as_the_limit() {
    // Good files hold points far from their parts: one at 10⁹ is read past, and one a hair
    // past it refused.
    for (x, taken) in [(1e9, true), (-1e9, true), (1.0000001e9, false)] {
        let (mut file, _) = cube();
        let point = file.point([0.0, x, 0.0]);
        let read = try_read(&file.bytes());
        if taken {
            assert_eq!(tally(&read.unwrap()), (1, 0));
        } else {
            let message = read.unwrap_err().message().to_owned();
            assert_eq!(
                message,
                format!("the STEP file's point #{point} has a coordinate of 1e9, past 1e9")
            );
        }
    }
}

#[test]
fn an_assembly_that_holds_itself_is_refused_naming_where() {
    // A product placed in itself; two that hold each other, under a root that holds one; and
    // a representation mapped into itself. OCCT reads some of these to a few of their solids,
    // without a word, and goes round the last until its stack is gone.
    let mut own = StepText::new();
    let cube = own.block([0.0; 3], [10.0; 3]);
    let part = own.part("Cube", &[cube]);
    let to = own.placement([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    own.place(part, part, to);
    assert_eq!(
        refused(&own.bytes()),
        format!(
            "the STEP file's assembly holds itself, at #{}",
            part.definition
        )
    );

    let mut two = StepText::new();
    let cube = two.block([0.0; 3], [10.0; 3]);
    let cube = two.part("Cube", &[cube]);
    let first = two.part("First", &[]);
    let second = two.part("Second", &[]);
    let root = two.part("Root", &[]);
    for (parent, child) in [
        (first, cube),
        (first, second),
        (second, first),
        (root, first),
    ] {
        let to = two.placement([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        two.place(parent, child, to);
    }
    let said = refused(&two.bytes());
    assert!(
        said == format!(
            "the STEP file's assembly holds itself, at #{}",
            first.definition
        ),
        "{said}"
    );

    let mut mapped = StepText::new();
    let cube = mapped.block([0.0; 3], [10.0; 3]);
    let part = mapped.part("Cube", &[cube]);
    let to = mapped.placement([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let item = mapped.mapped(part.shape, to);
    let context = mapped.context();
    mapped.replace(
        part.shape,
        format!("SHAPE_REPRESENTATION('',(#{cube},#{item}),#{context})"),
    );
    assert_eq!(
        refused(&mapped.bytes()),
        format!("the STEP file's assembly holds itself, at #{}", part.shape)
    );
}

/// A cube held twice by an assembly, that one twice by another, and so on, `deep` times:
/// 2^`deep` cubes in a few kilobytes.
fn doubled(deep: usize) -> Vec<u8> {
    let mut file = StepText::new();
    let cube = file.block([0.0; 3], [1.0; 3]);
    let mut held = file.part("Cube", &[cube]);
    for n in 0..deep {
        let holder = file.part(&format!("Pair {n}"), &[]);
        for x in [0.0, 2.0] {
            let to = file.placement([x, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
            file.place(holder, held, to);
        }
        held = holder;
    }
    file.bytes()
}

#[test]
fn an_assembly_that_doubles_is_counted_and_never_gone_through() {
    // 2⁹ = 512 come; 2¹⁰ = 1024 are past the 1000; 2⁶³ is said as it is, and 2⁷⁰ as the most
    // 64 bits hold.
    let read = try_read(&doubled(9)).unwrap();
    assert_eq!(tally(&read), (512, 0));
    for (deep, solids) in [
        (10, "1024"),
        (63, "9223372036854775808"),
        (70, "18446744073709551615 or more"),
    ] {
        assert_eq!(
            refused(&doubled(deep)),
            format!("the STEP file comes to {solids} solids, more than the 1000 Silico reads")
        );
    }
}

#[test]
fn a_placement_that_scales_or_mirrors_is_refused_and_one_that_doesnt_is_read() {
    // As a mapped item's target, and as an assembly's transformation; OCCT places each as if
    // it neither scaled nor mirrored.
    let up = [0.0, 0.0, 1.0];
    let down = [0.0, 0.0, -1.0];
    for (scale, z, says) in [
        (1.0, up, None),
        (2.0, up, Some("scales what it places by 2")),
        (0.0, up, Some("scales what it places by 0")),
        (-1.0, up, Some("scales what it places by -1")),
        (1.001, up, Some("scales what it places by 1.001")),
        (1.0, down, Some("mirrors what it places")),
        (2.0, down, Some("mirrors what it places")),
    ] {
        let mut mapped = StepText::new();
        let cube = mapped.block([0.0; 3], [10.0; 3]);
        let shape = mapped.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[cube]);
        let by = mapped.operator([100.0, 0.0, 0.0], scale, z);
        let item = mapped.mapped(shape, by);
        let holder = mapped.representation("SHAPE_REPRESENTATION", &[item]);
        mapped.product("Mapped", holder);

        let mut placed = StepText::new();
        let cube = placed.block([0.0; 3], [10.0; 3]);
        let part = placed.part("Cube", &[cube]);
        let root = placed.part("Root", &[]);
        let by = placed.operator([100.0, 0.0, 0.0], scale, z);
        placed.place_by(root, part, by);

        for (file, how) in [(&mapped, "mapped"), (&placed, "placed")] {
            match says {
                None => {
                    let read = try_read(&file.bytes()).unwrap();
                    assert_eq!(tally(&read), (1, 0), "{how} {scale}");
                }
                Some(says) => {
                    let said = refused(&file.bytes());
                    assert!(said.contains(says), "{how} {scale}: {said}");
                }
            }
        }
        assert!(refused_at(&mapped, says, item), "{scale}");
    }
}

/// Whether `file` is refused naming `entity`, if it's refused at all (`says`).
fn refused_at(file: &StepText, says: Option<&str>, entity: Id) -> bool {
    says.is_none()
        || refused(&file.bytes()).starts_with(&format!("the STEP file's placement #{entity} "))
}

#[test]
fn a_solid_with_no_length_unit_is_refused_naming_it() {
    // No length unit among its context's; no units at all; and one whose size isn't a
    // number, which is none.
    let mut none = StepText::in_units(Length::None, Angle::Radian);
    let cube = none.block([0.0; 3], [10.0; 3]);
    none.part("Cube", &[cube]);
    let says =
        |cube: Id| format!("the STEP file gives no unit for the lengths of its solid #{cube}");
    assert_eq!(refused(&none.bytes()), says(cube));

    let mut bare = StepText::new();
    let context = bare.add("( GEOMETRIC_REPRESENTATION_CONTEXT(3) REPRESENTATION_CONTEXT('','') )");
    bare.set_context(context);
    let cube = bare.block([0.0; 3], [10.0; 3]);
    bare.part("Cube", &[cube]);
    assert_eq!(refused(&bare.bytes()), says(cube));

    let mut zero = StepText::in_units(Length::Converted("NOTHING", 0.0), Angle::Radian);
    let cube = zero.block([0.0; 3], [10.0; 3]);
    zero.part("Cube", &[cube]);
    assert_eq!(refused(&zero.bytes()), says(cube));

    // One of two: named, whichever it is.
    let mut second = StepText::new();
    let first = second.block([0.0; 3], [10.0; 3]);
    second.part("Metric", &[first]);
    second.set_units(Length::None, Angle::Radian);
    let cube = second.block([0.0; 3], [10.0; 3]);
    second.part("Bare", &[cube]);
    assert_eq!(refused(&second.bytes()), says(cube));
}

#[test]
fn an_angle_with_no_unit_is_refused_and_a_solid_that_has_none_isnt() {
    // OCCT takes degrees for a cone's half-angle where none is given. A cube has no angle.
    let mut cone = StepText::in_units(Length::Metre(".MILLI."), Angle::None);
    let solid = cone.frustum(10.0, 5.0, PI / 4.0);
    cone.part("Cone", &[solid]);
    let said = refused(&cone.bytes());
    let surface = (1..)
        .find(|&id| cone.entity(id).starts_with("CONICAL_SURFACE"))
        .unwrap();
    assert_eq!(
        said,
        format!(
            "the STEP file gives no unit for the angles of its solid #{solid}, and #{surface} \
             states one"
        )
    );
    let mut flat = StepText::in_units(Length::Metre(".MILLI."), Angle::None);
    let cube = flat.block([0.0; 3], [10.0; 3]);
    flat.part("Cube", &[cube]);
    assert_eq!(tally(&try_read(&flat.bytes()).unwrap()), (1, 0));
}

#[test]
fn the_files_a_file_names_are_counted_and_never_opened() {
    // A named pipe with no writer, which holds up whoever opens it, and one that's not there.
    let dir = tempfile::tempdir().unwrap();
    let pipe = dir.path().join("part.stp");
    let made = std::process::Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .unwrap();
    assert!(made.success());
    let (mut file, _) = cube();
    for name in [pipe.to_str().unwrap(), "/nowhere/part.stp"] {
        let kind = file.add("DOCUMENT_TYPE('')");
        let document = file.add(format!("DOCUMENT_FILE('{name}','','',#{kind},'','')"));
        file.add(format!("PROPERTY_DEFINITION('external','',#{document})"));
    }
    let started = Instant::now();
    let read = try_read(&file.bytes()).unwrap();
    assert_eq!(tally(&read), (1, 0));
    assert_eq!(read.other_files, 2);
    assert!(started.elapsed() < Duration::from_secs(30));
}

#[test]
fn variables_that_name_other_healing_or_messages_change_nothing() {
    // OCCT reads resource files its environment names (CSF_…), which could turn healing off
    // or loosen it. A worker is started with a cleared environment; this one with them set,
    // to files that say otherwise.
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    std::fs::write(
        dir.join("STEP"),
        "read.precision.mode : 1\nread.precision.val : 5\nread.maxprecision.mode : 1\n\
         read.maxprecision.val : 9\nread.step.sequence : read.nothing\n\
         read.nothing.exec.op : DropSmallEdges\nread.step.product.mode : OFF\n\
         read.surfacecurve.mode : -3\nxstep.cascade.unit : M\n",
    )
    .unwrap();
    std::fs::write(dir.join("XSTEP.us"), "garbage\n").unwrap();
    let script = dir.join("worker.sh");
    let variables: String = [
        "CSF_STEPDefaults",
        "CSF_IGESDefaults",
        "CSF_XCAFDefaults",
        "CSF_XSMessage",
        "CSF_SHMessage",
    ]
    .map(|name| format!("export {name}='{}'\n", dir.display()))
    .concat();
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\n{variables}exec '{}'\n",
            env!("CARGO_BIN_EXE_silico-step-worker")
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut file = StepText::in_units(Length::Converted("INCH", 25.4), Angle::Degree);
    let cone = file.frustum(10.0, 5.0, 45.0);
    let cube = file.block([100.0, 0.0, 0.0], [1.0; 3]);
    file.part("Both", &[cone, cube]);
    let plain = try_read(&file.bytes()).unwrap();
    assert_eq!(tally(&plain), (2, 0));
    let mut named = StepWorker::start_worker(&script).unwrap();
    assert_eq!(named.read_step(Blob::inline(file.bytes())).unwrap(), plain);
}

/// What a planted fault may end in: a read, each solid sound or said not to be, or a
/// structured error. What a crash or a hang ends in is said too, and they're counted.
fn ends(file: &[u8]) -> Result<(usize, usize), ErrorCode> {
    match try_read(file) {
        Ok(read) => {
            for solid in &read.solids {
                if let StepCame::Solid(solid) = &solid.came {
                    assert!(solid.summary.volume > 0.0);
                }
            }
            Ok(tally(&read))
        }
        Err(error) => {
            assert!(!error.message().is_empty());
            assert!(error.suggestion().is_some(), "{error:?}");
            Err(error.code())
        }
    }
}

#[test]
fn an_entity_that_is_another_or_isnt_there_never_gives_a_wrong_solid() {
    // Each entity of a cube in turn, a reference in it made another entity's, or one that
    // isn't in the file: what comes is the cube, or not a sound solid, or an error, never a
    // sound solid of another size.
    let (good, _) = cube();
    let count = good.text().matches(" = ").count() as u32;
    let mut worker = step();
    let mut outcomes = std::collections::BTreeMap::new();
    for id in 1..=count {
        let entity = good.entity(id).to_owned();
        let Some(at) = entity.find('#') else {
            continue;
        };
        let digits = entity[at + 1..]
            .find(|c: char| !c.is_ascii_digit())
            .map_or(entity.len(), |n| at + 1 + n);
        for other in [id, 1, count + 1000] {
            let mut file = good.clone();
            file.replace(
                id,
                format!("{}#{other}{}", &entity[..at], &entity[digits..]),
            );
            let outcome = match worker.read_step(Blob::inline(file.bytes())) {
                Ok(read) => {
                    for solid in &read.solids {
                        if let StepCame::Solid(solid) = &solid.came {
                            let volume = solid.summary.volume;
                            assert!(
                                (volume - 1000.0).abs() < 1e-6,
                                "{entity} with #{other}: {volume}"
                            );
                        }
                    }
                    format!("{:?}", tally(&read))
                }
                Err(error) => {
                    // A worker brought down is started again, for the next.
                    if error.code() != ErrorCode::InvalidInput {
                        worker = step();
                    }
                    format!("{:?}", error.code())
                }
            };
            *outcomes.entry(outcome).or_insert(0) += 1;
        }
    }
    // Every reference isn't what the solid rests on: some leave it whole.
    assert!(outcomes.contains_key("(1, 0)"), "{outcomes:?}");
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 200, ..ProptestConfig::default() })]

    #[test]
    fn a_file_damaged_anywhere_ends_in_a_read_or_a_structured_error(
        at in 0.0f64..1.0,
        length in 1usize..40,
        with in proptest::collection::vec(any::<u8>(), 0..40),
    ) {
        let mut file = StepText::new();
        let cone = file.frustum(10.0, 5.0, PI / 4.0);
        let cube = file.block([100.0, 0.0, 0.0], [10.0; 3]);
        file.part("Both", &[cone, cube]);
        let mut bytes = file.bytes();
        let from = ((bytes.len() as f64) * at) as usize;
        let to = (from + length).min(bytes.len());
        bytes.splice(from..to, with);
        let end = ends(&bytes);
        // A hang is a fault of the checks before the transfer.
        prop_assert!(end != Err(ErrorCode::WorkerTimeout), "{from}..{to}");
    }

    #[test]
    fn a_box_of_any_size_in_any_unit_is_itself_or_said_to_be_too_far(
        size in proptest::array::uniform3(-3.0f64..7.0),
        unit in prop_oneof![Just(1.0), Just(25.4), Just(1000.0), Just(0.001)],
    ) {
        let size = size.map(|x| 10f64.powf(x));
        let mut file = StepText::in_units(Length::Converted("UNIT", unit), Angle::Radian);
        let block = file.block([0.0; 3], size.map(|x| x / unit));
        file.part("Block", &[block]);
        let read = try_read(&file.bytes());
        // 10⁷ mm is 10¹⁰ thousandths: past what a file may state at all.
        if size.iter().any(|x| x / unit > 1e9) {
            prop_assert_eq!(read.unwrap_err().code(), ErrorCode::InvalidInput);
            return Ok(());
        }
        let read = read.unwrap();
        prop_assert_eq!(read.solids.len(), 1);
        let volume: f64 = size.iter().product();
        let far = size.iter().any(|&x| x > 1e6);
        match &read.solids[0].came {
            StepCame::Solid(solid) => {
                prop_assert!(!far, "{size:?}");
                prop_assert!(
                    (solid.summary.volume - volume).abs() <= 1e-6 * volume,
                    "{} for {volume}, {size:?} in {}",
                    solid.summary.volume,
                    real(unit)
                );
            }
            StepCame::Faulty(SolidFault::Far { distance }) => {
                prop_assert!(far, "{distance} for {size:?}");
            }
            other => prop_assert!(far, "{other:?} for {size:?}"),
        }
    }
}
