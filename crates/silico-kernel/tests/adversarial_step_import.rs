//! break-it: STEP files made to harm their reader (docs/ports/step-import.md, *Hostile
//! files*), each read by a worker as the core reads them: numbers OCCT hangs on, assemblies
//! that hold themselves or come to more solids than atoms, placements that scale or mirror,
//! units left out, files cut short, garbage, names of other files, and faults planted in a
//! box one entity at a time. Every one ends in the answer written here or in a structured
//! error, in time, and the same worker reads the next file right; a file that brings the
//! worker down brings nothing else.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;
use std::iter::zip;
use std::os::unix::fs::PermissionsExt as _;

use super::kernel::step;
use super::step_text::{Angle, Id, Length, Part, StepText, box_of, real};

use proptest::prelude::*;
use silico_core::step_worker::{StepReader as _, StepWorker, StepWorkers};
use silico_core::{Error, ErrorCode};
use silico_protocol::vec3::dot;
use silico_protocol::{Blob, StepCame, StepRead, StepUses};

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

/// The number of solids that came sound, and of those that didn't, each at each of its places.
fn tally(read: &StepRead) -> (usize, usize) {
    let sound = read
        .placed()
        .filter(|(solid, shape)| solid.far.is_none() && matches!(shape.came, StepCame::Solid(_)))
        .count();
    (sound, read.solids.len() - sound)
}

/// Where the centre of each sound solid stands, at each of its places.
fn stand(read: &StepRead) -> Vec<[f64; 3]> {
    read.placed()
        .filter_map(|(at, shape)| {
            let StepCame::Solid(solid) = &shape.came else {
                return None;
            };
            let center = solid.summary.center;
            Some(at.place.0.map(|[x, y, z, by]| dot([x, y, z], center) + by))
        })
        .collect()
}

/// The kinds of statement OCCT has no name for, each with how many are of it.
fn unknown(read: &StepRead) -> Vec<(&str, u32)> {
    let kinds = read.unknown.first.iter();
    kinds
        .map(|one| (one.kind.as_str(), one.statements))
        .collect()
}

/// The volume and the centre of the one solid that came, sound.
#[track_caller]
fn one(read: &StepRead) -> (f64, [f64; 3]) {
    assert_eq!(tally(read), (1, 0), "{read:?}");
    let StepCame::Solid(solid) = &read.shapes[0].came else {
        panic!("{read:?}");
    };
    (solid.summary.volume, stand(read)[0])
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
        // What OCCT would misread in a STEP file.
        br#"<a href="?of=1&scope=2">#0</a>; <a href='?of=2'>'</a>;"#.to_vec(),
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
    // Eight corners, twelve lines, six planes, and the representation's own frame.
    let points = good.of_kind("CARTESIAN_POINT");
    assert_eq!(points.len(), 27);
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
        // STEP has no way to write the first two, so they're no numbers in it.
        let expected = if matches!(number, "NAN" | "INF") {
            "the STEP file doesn't hold together (Undefined Parsing: Line ".to_owned()
        } else {
            format!("the STEP file's point #{point} has a coordinate ")
        };
        assert!(said.starts_with(&expected), "{number}: {said}");
    }
}

#[test]
fn geometry_that_isnt_written_as_its_kind_is_is_refused_naming_it() {
    let (good, _) = cube();
    let first = |kind: &str| good.of_kind(kind)[0];
    let direction = first("DIRECTION");
    let edge = first("EDGE_CURVE");
    let [from, to, line] = [
        first("VERTEX_POINT"),
        good.of_kind("VERTEX_POINT")[1],
        first("LINE"),
    ];
    for (id, entity, what) in [
        // A number left out, one that's text, one of three left out, and a list that isn't one.
        (
            first("VECTOR"),
            format!("VECTOR('',#{direction},$)"),
            "(magnitude) not a Real",
        ),
        (
            first("VECTOR"),
            format!("VECTOR('',#{direction},'1.')"),
            "(magnitude) not a Real",
        ),
        (
            direction,
            "DIRECTION('',(0.,$,1.))".to_owned(),
            "not a Real",
        ),
        (
            first("CARTESIAN_POINT"),
            "CARTESIAN_POINT('',0.)".to_owned(),
            "(coordinates) not a LIST",
        ),
        // Too few parameters, and too many.
        (
            first("VECTOR"),
            format!("VECTOR('',#{direction})"),
            "Count of Parameters is not 3",
        ),
        (
            first("LINE"),
            "LINE('')".to_owned(),
            "Count of Parameters is not 3",
        ),
        (
            direction,
            "DIRECTION('',(0.,0.,1.),1.)".to_owned(),
            "Count of Parameters is not 2",
        ),
        // A reference to another kind, and left out.
        (
            first("VECTOR"),
            format!("VECTOR('',#{from},1.)"),
            "Entity has illegal type",
        ),
        (
            edge,
            format!("EDGE_CURVE('',#{from},#{to},$,.T.)"),
            "not an Entity",
        ),
        // A way round that isn't one.
        (
            edge,
            format!("EDGE_CURVE('',#{from},#{to},#{line},.X.)"),
            "Incorrect Boolean Value",
        ),
    ] {
        let mut file = good.clone();
        file.replace(id, entity.clone());
        let said = refused(&file.bytes());
        let named = format!("the STEP file's entity #{id} isn't written as its kind is (");
        assert!(
            said.starts_with(&named) && said.contains(what),
            "{entity}: {said}"
        );
    }
}

#[test]
fn a_units_size_that_isnt_a_number_is_no_unit() {
    let mut file = StepText::in_units(Length::Converted("INCH", 25.4), Angle::Radian);
    let block = file.block([0.0; 3], [1.0; 3]);
    let shape = file.part("Block", &[block]).shape;
    let size = file.of_kind("LENGTH_MEASURE_WITH_UNIT")[0];
    let entity = file.entity(size).to_owned();
    assert!(entity.contains("LENGTH_MEASURE(25.4)"), "{entity}");
    file.replace(size, entity.replace("25.4", "$"));
    assert_eq!(
        refused(&file.bytes()),
        format!("the STEP file gives no unit for the lengths of its representation #{shape}")
    );
}

#[test]
fn a_name_that_isnt_text_is_no_reason_to_refuse_a_file() {
    // Some programs leave names out, which the standard doesn't let them.
    let (mut file, _) = cube();
    let named: Vec<Id> = file
        .ids()
        .filter(|&id| {
            [
                "CARTESIAN_POINT",
                "DIRECTION",
                "VECTOR",
                "LINE",
                "EDGE_CURVE",
                "ADVANCED_FACE",
            ]
            .iter()
            .any(|kind| file.entity(id).starts_with(&format!("{kind}('',")))
        })
        .collect();
    // 27 points, 26 directions, twelve lines and their vectors, twelve edges, and six faces.
    assert_eq!(named.len(), 27 + 26 + 12 + 12 + 12 + 6);
    for id in named {
        let entity = file.entity(id).replacen("''", "$", 1);
        file.replace(id, entity);
    }
    assert_eq!(one(&try_read(&file.bytes()).unwrap()).0.round(), 1000.0);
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
                format!("the STEP file's point #{point} has a coordinate of 1.0000001e9, past 1e9")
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

/// The same, by mapped items: a representation that maps another twice.
fn doubled_by_mapping(deep: usize) -> Vec<u8> {
    let mut file = StepText::new();
    let cube = file.block([0.0; 3], [1.0; 3]);
    let mut held = file.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[cube]);
    for _ in 0..deep {
        let items = [0.0, 2.0].map(|x| {
            let to = file.placement([x, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
            file.mapped(held, to)
        });
        held = file.representation("SHAPE_REPRESENTATION", &items);
    }
    file.product("Mapped", held);
    file.bytes()
}

#[test]
fn an_assembly_that_doubles_is_counted_and_never_gone_through() {
    // 2⁹ = 512 come. 2¹⁰ = 1024 are past the 1000, and so are 2¹⁴, said as they are.
    let read = try_read(&doubled(9)).unwrap();
    assert_eq!(tally(&read), (512, 0));
    assert_eq!(read.shapes.len(), 1);
    assert_eq!(tally(&try_read(&doubled_by_mapping(9)).unwrap()), (512, 0));
    for (deep, solids) in [(10, 1024), (14, 16_384)] {
        for file in [doubled(deep), doubled_by_mapping(deep)] {
            assert_eq!(
                refused(&file),
                format!("the STEP file comes to {solids} solids, more than the 1000 Silico reads")
            );
        }
    }
    // Past that OCCT goes down every way there is, for years by 2⁶³ of them, so the ways are
    // counted before it starts. Of a product n pairs up from the cube there are 2ᵐ⁻ⁿ, each
    // with its representation, and of the cube as many as of its own: 5·2ᵐ − 2 places for m
    // pairs. A mapped representation has one entity where a product has two.
    let places = |file: &[u8], places: u64| {
        assert_eq!(
            refused(file),
            format!(
                "the STEP file's assembly comes to at least {places} parts, shapes, and solids, \
                 more than the 100000 Silico reads"
            )
        );
    };
    places(&doubled(15), 163_838);
    places(&doubled(63), u64::MAX);
    places(&doubled(1000), u64::MAX);
    // A product, 2ᵐ⁺¹ − 1 representations, and 2ᵐ cubes.
    places(&doubled_by_mapping(16), 196_608);
    places(&doubled_by_mapping(70), u64::MAX);
}

#[test]
fn a_thousand_of_one_part_are_read_and_one_more_refused() {
    let row = |count: u32| {
        let (mut file, _) = cube();
        let part = Part {
            definition: file.of_kind("PRODUCT_DEFINITION(")[0],
            shape: file.of_kind("ADVANCED_BREP_SHAPE_REPRESENTATION")[0],
        };
        let root = file.part("Row", &[]);
        for n in 0..count {
            let to = unturned(&mut file, [20.0 * f64::from(n), 0.0, 0.0]);
            file.place(root, part, to);
        }
        file.bytes()
    };
    let read = try_read(&row(1000)).unwrap();
    assert_eq!((tally(&read), read.left_out.total), ((1000, 0), 0));
    assert_eq!(read.shapes.len(), 1);
    // By the places the file gives; or, were they not counted before OCCT is asked for them, by
    // what came, in the same words.
    assert_eq!(
        refused(&row(1001)),
        "the STEP file comes to 1001 solids, more than the 1000 Silico reads"
    );
}

#[test]
fn parts_that_share_a_shape_tied_to_many_are_counted_and_never_listed() {
    // A part whose shape 20,001 definitions state, each bringing it the 20,000 representations
    // tied to that shape: 400 million in all, from two megabytes.
    let (mut file, cube) = cube();
    let shape = file.of_kind("ADVANCED_BREP_SHAPE_REPRESENTATION")[0];
    let of = file.of_kind("PRODUCT_DEFINITION_SHAPE")[0];
    let other = file.representation("SHAPE_REPRESENTATION", &[]);
    for _ in 0..20_000 {
        file.add(format!("SHAPE_DEFINITION_REPRESENTATION(#{of},#{shape})"));
        file.tie("SHAPE_REPRESENTATION_RELATIONSHIP", shape, other);
    }
    // The shape holds the cube, and each definition gives the part 20,001 more: listed no
    // further than the fifth, which passes 100,000. So the part is at one place, its shape and
    // the cube in it at five, and the tied one at 100,000.
    assert_eq!(file.of_kind("MANIFOLD_SOLID_BREP"), [cube]);
    assert_eq!(
        refused(&file.bytes()),
        "the STEP file's assembly comes to at least 100011 parts, shapes, and solids, more than \
         the 100000 Silico reads"
    );
}

#[test]
fn a_shell_that_many_entities_of_another_kind_hold_is_gone_through_once() {
    // Were each asked what else holds the shell, that would be 22 billion holders gone through.
    let (mut file, _) = cube();
    let shell = file.of_kind("CLOSED_SHELL")[0];
    for _ in 0..150_000 {
        file.add(format!("TACTILE_SHELL('',#{shell})"));
    }
    let read = try_read(&file.bytes()).unwrap();
    stand_at(&read, &[[5.0; 3]], &[]);
    assert_eq!(unknown(&read), [("TACTILE_SHELL", 150_000)]);
}

/// A cube in an assembly, that one in another, and so on, `deep` times.
fn nested(deep: usize) -> Vec<u8> {
    let mut file = StepText::new();
    let cube = file.block([0.0; 3], [1.0; 3]);
    let mut held = file.part("Cube", &[cube]);
    for n in 0..deep {
        let holder = file.part(&format!("Level {n}"), &[]);
        let to = file.placement([0.5, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        file.place(holder, held, to);
        held = holder;
    }
    file.bytes()
}

#[test]
fn an_assembly_a_thousand_deep_is_read_and_one_past_occts_stack_ends_in_an_error() {
    // Half a millimetre a level, and half the cube's own.
    let read = try_read(&nested(1000)).unwrap();
    let (volume, at) = one(&read);
    assert!((volume - 1.0).abs() < 1e-9, "{volume}");
    assert!((at[0] - 500.5).abs() < 1e-9, "{at:?}");
    // OCCT goes down it by calling itself, so its stack ends well before the 100,000 places.
    let (_, outcome) = ends(&mut step(), nested(15_000));
    assert_eq!(outcome, "WorkerCrashed");
}

/// `item` among the items of the representation `of` too.
fn list_too(file: &mut StepText, of: Id, item: Id) {
    let with = file.entity(of).replace("),#", &format!(",#{item}),#"));
    file.replace(of, with);
}

/// A cube mapped, and a cube placed by an assembly, each by an operator `made` in its file: the
/// file, and the entity that places it.
fn placed_by(made: impl Fn(&mut StepText) -> Id) -> [(StepText, Id); 2] {
    let mut mapped = StepText::new();
    let cube = mapped.block([0.0; 3], [10.0; 3]);
    let shape = mapped.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[cube]);
    let by = made(&mut mapped);
    let item = mapped.mapped(shape, by);
    let holder = mapped.representation("SHAPE_REPRESENTATION", &[item]);
    mapped.product("Mapped", holder);

    let mut placed = StepText::new();
    let cube = placed.block([0.0; 3], [10.0; 3]);
    let part = placed.part("Cube", &[cube]);
    let root = placed.part("Root", &[]);
    let by = made(&mut placed);
    placed.place_by(root, part, by);
    let tie = placed.of_kind("( REPRESENTATION_RELATIONSHIP")[0];
    [(mapped, item), (placed, tie)]
}

const X: [f64; 3] = [1.0, 0.0, 0.0];
const Y: [f64; 3] = [0.0, 1.0, 0.0];
const Z: [f64; 3] = [0.0, 0.0, 1.0];

fn down(axis: [f64; 3]) -> [f64; 3] {
    axis.map(|x| -x)
}

#[test]
fn a_placement_by_an_operator_that_only_turns_and_moves_is_made() {
    // A cube's centre (5, 5, 5): moved 100 along x; turned half round about x, y and z down,
    // and moved; and turned a third of the way round (1, 1, 1), x to y, y to z, z to x.
    for (axes, center) in [
        ([Some(X), Some(Y), Some(Z)], [105.0, 5.0, 5.0]),
        ([None; 3], [105.0, 5.0, 5.0]),
        ([Some(X), Some(down(Y)), Some(down(Z))], [105.0, -5.0, -5.0]),
        ([Some(Y), Some(Z), Some(X)], [105.0, 5.0, 5.0]),
    ] {
        // With its scale said, and left out, which is 1 (ISO 10303-42).
        let unsaid = |file: &mut StepText| {
            let by = file.operator([100.0, 0.0, 0.0], 1.0, axes);
            let entity = file.entity(by).to_owned();
            assert_eq!(entity.matches(",1.0,").count(), 1, "{entity}");
            file.replace(by, entity.replace(",1.0,", ",$,"));
            by
        };
        let said = placed_by(|file| file.operator([100.0, 0.0, 0.0], 1.0, axes));
        for (file, _) in said.into_iter().chain(placed_by(unsaid)) {
            let (volume, at) = one(&try_read(&file.bytes()).unwrap());
            assert!((volume - 1000.0).abs() < 1e-6, "{volume}");
            for (at, want) in at.into_iter().zip(center) {
                assert!((at - want).abs() < 1e-9, "{axes:?}: {at} for {want}");
            }
        }
    }
}

#[test]
fn a_placement_that_scales_or_mirrors_is_refused_naming_it() {
    // OCCT places each as if it neither scaled nor mirrored, or turned some other way.
    let all = [Some(X), Some(Y), Some(Z)];
    let mirrored = [Some(X), Some(Y), Some(down(Z))];
    let unsaid = "doesn't say which way each of its axes points, so what it places could come \
                  turned or mirrored";
    for (scale, axes, says) in [
        (2.0, all, "scales what it places by 2, "),
        (0.0, all, "scales what it places by 0, "),
        (-1.0, all, "scales what it places by -1, "),
        (1.001, all, "scales what it places by 1.001, "),
        (2.0, [None; 3], "scales what it places by 2, "),
        (1.0, mirrored, "mirrors what it places, "),
        (2.0, mirrored, "mirrors what it places, "),
        (
            1.0,
            [Some(down(X)), Some(Y), Some(Z)],
            "mirrors what it places, ",
        ),
        // What a mirror leaves, its third axis not said: OCCT makes a turn of it.
        (1.0, [Some(X), Some(down(Y)), None], unsaid),
        (1.0, [Some(X), None, Some(down(Z))], unsaid),
        (1.0, [None, None, Some(down(Z))], unsaid),
        (1.0, [Some(X), Some(X), Some(Z)], unsaid),
    ] {
        for (file, by) in placed_by(|file| file.operator([100.0, 0.0, 0.0], scale, axes)) {
            let said = refused(&file.bytes());
            assert!(
                said.starts_with(&format!("the STEP file's placement #{by} {says}")),
                "{scale} {axes:?}: {said}"
            );
        }
    }
}

#[test]
fn a_scaled_view_of_no_solid_is_no_reason_to_refuse_a_file() {
    // A drawing's view, at half scale, of points alone, beside a cube.
    let (mut file, _) = cube();
    let point = file.point([1.0, 2.0, 3.0]);
    let set = file.add(format!("GEOMETRIC_CURVE_SET('',(#{point}))"));
    let view = file.representation("SHAPE_REPRESENTATION", &[set]);
    let by = file.operator([0.0; 3], 0.5, [Some(X), Some(Y), Some(Z)]);
    let item = file.mapped(view, by);
    let sheet = file.representation("SHAPE_REPRESENTATION", &[item]);
    file.product("Sheet", sheet);
    assert_eq!(one(&try_read(&file.bytes()).unwrap()).0.round(), 1000.0);
}

#[test]
fn a_scaled_view_in_no_part_of_a_parts_cube_is_named_and_refuses_nothing() {
    // OCCT starts from the parts, so it never comes to a sheet that's none; and to the same
    // sheet in a part it does.
    let (mut file, _) = cube();
    let shape = file.of_kind("ADVANCED_BREP_SHAPE_REPRESENTATION")[0];
    let by = file.operator([0.0; 3], 0.5, [Some(X), Some(Y), Some(Z)]);
    let item = file.mapped(shape, by);
    let sheet = file.representation("SHAPE_REPRESENTATION", &[item]);
    let read = try_read(&file.bytes()).unwrap();
    assert_eq!(one(&read).0.round(), 1000.0);
    stand_at(&read, &[[5.0; 3]], &[item]);
    file.product("Sheet", sheet);
    let says = refused(&file.bytes());
    let scales = format!("the STEP file's placement #{item} scales what it places by 0.5, ");
    assert!(says.starts_with(&scales), "{says}");
}

#[test]
fn a_solid_with_no_length_unit_is_refused_naming_its_representation() {
    // No length unit among its context's; no units at all; and one of no length.
    let mut none = StepText::in_units(Length::None, Angle::Radian);
    let cube = none.block([0.0; 3], [10.0; 3]);
    let part = none.part("Cube", &[cube]);
    let says = |part: Part| {
        let shape = part.shape;
        format!("the STEP file gives no unit for the lengths of its representation #{shape}")
    };
    assert_eq!(refused(&none.bytes()), says(part));

    let mut bare = StepText::new();
    let context = bare.add("( GEOMETRIC_REPRESENTATION_CONTEXT(3) REPRESENTATION_CONTEXT('','') )");
    bare.set_context(context);
    let cube = bare.block([0.0; 3], [10.0; 3]);
    let part = bare.part("Cube", &[cube]);
    assert_eq!(refused(&bare.bytes()), says(part));

    let mut zero = StepText::in_units(Length::Converted("NOTHING", 0.0), Angle::Radian);
    let cube = zero.block([0.0; 3], [10.0; 3]);
    let part = zero.part("Cube", &[cube]);
    assert_eq!(refused(&zero.bytes()), says(part));

    // One of two: named, whichever it is.
    let mut second = StepText::new();
    let first = second.block([0.0; 3], [10.0; 3]);
    second.part("Metric", &[first]);
    second.set_units(Length::None, Angle::Radian);
    let cube = second.block([0.0; 3], [10.0; 3]);
    let part = second.part("Bare", &[cube]);
    assert_eq!(refused(&second.bytes()), says(part));

    // The assembly a cube is placed in, whose place would be read in whatever came before; and
    // one that holds nothing, which nothing is read of.
    let (mut placed, cube) = (StepText::new(), [10.0; 3]);
    let block = placed.block([0.0; 3], cube);
    let part = placed.part("Cube", &[block]);
    placed.set_units(Length::None, Angle::Radian);
    let root = placed.part("Root", &[]);
    let unused = placed.clone();
    let to = placed.placement([1.0, 0.0, 0.0], Z, X);
    placed.place(root, part, to);
    assert_eq!(refused(&placed.bytes()), says(root));
    assert_eq!(tally(&try_read(&unused.bytes()).unwrap()), (1, 0));
}

#[test]
fn a_unit_of_no_size_one_has_is_refused_and_the_least_and_greatest_are_read() {
    for (millimetres, taken) in [
        (1e-7, true),
        (1e7, true),
        (0.9e-7, false),
        (1.1e7, false),
        (-1.0, false),
        (1e30, false),
    ] {
        let mut file = StepText::in_units(Length::Converted("U", millimetres), Angle::Radian);
        let cube = file.block([0.0; 3], [10.0; 3].map(|x| x / millimetres));
        let shape = file.part("Cube", &[cube]).shape;
        // Ten millimetres is 10⁸ of the least unit, within what a coordinate may be.
        let read = try_read(&file.bytes());
        if taken {
            assert_eq!(one(&read.unwrap()).0.round(), 1000.0, "{millimetres}");
        } else {
            assert_eq!(
                read.unwrap_err().message(),
                format!(
                    "the STEP file's unit of length for its representation #{shape} is {} mm, \
                     and Silico reads one from 1e-7 to 1e7 mm",
                    silico_protocol::format_significant(millimetres)
                )
            );
        }
    }
    // An exametre: OCCT makes a valid cube of it, 6·10⁶⁶ mm³ for a box of 6000.
    let mut far = StepText::in_units(Length::Metre(".EXA."), Angle::Radian);
    let cube = far.block([0.0; 3], [10.0; 3]);
    far.part("Cube", &[cube]);
    assert!(refused(&far.bytes()).contains(" is 1e21 mm, "));
}

/// What refuses a file of no angle unit, whose representation `shape` states an angle at
/// `angle`.
fn no_angle(shape: Id, angle: Id) -> String {
    format!(
        "the STEP file gives no unit for the angles of its representation #{shape}, and #{angle} \
         states one"
    )
}

#[test]
fn an_angle_with_no_unit_is_refused_and_a_solid_that_has_none_isnt() {
    // OCCT takes degrees for a cone's half-angle where none is given. A cube has no angle, and
    // is read beside a cone whose own representation gives its unit.
    let mut cone = StepText::in_units(Length::Metre(".MILLI."), Angle::None);
    let solid = cone.frustum(10.0, 5.0, PI / 4.0);
    let shape = cone.part("Cone", &[solid]).shape;
    let surface = cone.of_kind("CONICAL_SURFACE")[0];
    assert_eq!(refused(&cone.bytes()), no_angle(shape, surface));

    let mut flat = StepText::in_units(Length::Metre(".MILLI."), Angle::None);
    let cube = flat.block([0.0; 3], [10.0; 3]);
    flat.part("Cube", &[cube]);
    flat.set_units(Length::Metre(".MILLI."), Angle::Radian);
    let solid = flat.frustum(10.0, 5.0, PI / 4.0);
    flat.part("Cone", &[solid]);
    assert_eq!(tally(&try_read(&flat.bytes()).unwrap()), (2, 0));
}

#[test]
fn a_curve_or_a_surface_cut_at_an_angle_states_one_and_a_line_cut_at_a_length_doesnt() {
    // A cube's first edge or face made one that's cut, by `cut` of a file and a frame in it.
    let with = |kind: &str, cut: &dyn Fn(&mut StepText, Id) -> Id, angle: Angle| {
        let mut file = StepText::in_units(Length::Metre(".MILLI."), angle);
        let cube = file.block([0.0; 3], [10.0; 3]);
        let shape = file.part("Cube", &[cube]).shape;
        let frame = file.placement([0.0; 3], Z, X);
        let made = cut(&mut file, frame);
        let holder = file.of_kind(kind)[0];
        let geometry = if kind == "EDGE_CURVE" {
            "LINE"
        } else {
            "PLANE"
        };
        let old = file.of_kind(geometry)[0];
        let entity = file
            .entity(holder)
            .replace(&format!("#{old},"), &format!("#{made},"));
        file.replace(holder, entity);
        (file, shape, made)
    };
    let trimmed = |file: &mut StepText, basis: Id| {
        file.add(format!(
            "TRIMMED_CURVE('',#{basis},(PARAMETER_VALUE(0.)),(PARAMETER_VALUE(10.)),.T.,\
             .PARAMETER.)"
        ))
    };
    let circle = |file: &mut StepText, frame: Id| {
        let circle = file.add(format!("CIRCLE('',#{frame},10.)"));
        trimmed(file, circle)
    };
    let ellipse = |file: &mut StepText, frame: Id| {
        let ellipse = file.add(format!("ELLIPSE('',#{frame},10.,5.)"));
        trimmed(file, ellipse)
    };
    let surface = |file: &mut StepText, frame: Id| {
        let round = file.add(format!("CYLINDRICAL_SURFACE('',#{frame},10.)"));
        file.add(format!(
            "RECTANGULAR_TRIMMED_SURFACE('',#{round},0.,1.,0.,10.,.T.,.T.)"
        ))
    };
    for (kind, cut) in [
        ("EDGE_CURVE", &circle as &dyn Fn(&mut StepText, Id) -> Id),
        ("EDGE_CURVE", &ellipse),
        ("ADVANCED_FACE", &surface),
    ] {
        let (file, shape, made) = with(kind, cut, Angle::None);
        assert_eq!(refused(&file.bytes()), no_angle(shape, made), "{kind}");
        // With its unit, the file is read, whatever it makes of the cube.
        let (file, ..) = with(kind, cut, Angle::Radian);
        assert_eq!(try_read(&file.bytes()).unwrap().solids.len(), 1, "{kind}");
    }
    let line = |file: &mut StepText, _: Id| {
        let line = file.of_kind("LINE")[0];
        trimmed(file, line)
    };
    let (file, ..) = with("EDGE_CURVE", &line, Angle::None);
    assert_eq!(try_read(&file.bytes()).unwrap().solids.len(), 1);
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
    // A reader that opened the pipe would never answer.
    let read = try_read(&file.bytes()).unwrap();
    assert_eq!(tally(&read), (1, 0));
    assert_eq!(read.other_files, 2);
}

#[test]
fn variables_that_name_other_healing_change_nothing() {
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
    let script = dir.join("worker.sh");
    let variables: String = ["CSF_STEPDefaults", "CSF_IGESDefaults", "CSF_XCAFDefaults"]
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
    // 2 mm across, which the healing named there, its precision 5 mm, wouldn't leave.
    let cube = file.block([100.0, 0.0, 0.0], [2.0 / 25.4; 3]);
    file.part("Both", &[cone, cube]);
    let plain = try_read(&file.bytes()).unwrap();
    assert_eq!(tally(&plain), (2, 0));
    let mut named = StepWorker::start_worker(&script).unwrap();
    assert_eq!(named.read_step(Blob::inline(file.bytes())).unwrap(), plain);
}

/// What a file ends in, in a word, its worker started again if it was brought down: a read, the
/// solids that came sound and those that didn't; or a structured error's code.
fn ends(worker: &mut StepWorker, file: Vec<u8>) -> (Option<StepRead>, String) {
    match worker.read_step(Blob::inline(file)) {
        Ok(read) => {
            let (sound, not) = tally(&read);
            (Some(read), format!("{sound} sound, {not} not"))
        }
        Err(error) => {
            assert!(!error.message().is_empty());
            assert!(error.suggestion().is_some(), "{error:?}");
            if error.code() != ErrorCode::InvalidInput {
                *worker = step();
            }
            (None, format!("{:?}", error.code()))
        }
    }
}

#[test]
fn an_entity_that_is_another_or_isnt_there_never_gives_a_wrong_solid() {
    // Each entity of a cube in turn, its first reference made its own, another entity's, or
    // one that isn't in the file: what comes is the cube, or no sound solid, or a refusal,
    // never a sound solid of another size. An edge run along itself is all that brings the
    // worker down: OCCT follows it with no end as it reads the file, before it can be asked.
    let (good, _) = cube();
    let ids: Vec<Id> = good.ids().collect();
    let gone = ids[ids.len() - 1] + 1;
    let mut worker = step();
    let mut outcomes = BTreeMap::new();
    let mut crashes = Vec::new();
    for &id in &ids {
        let entity = good.entity(id).to_owned();
        let Some(at) = entity.find('#') else {
            continue;
        };
        let digits = entity[at + 1..]
            .find(|c: char| !c.is_ascii_digit())
            .map_or(entity.len(), |n| at + 1 + n);
        for other in [id, ids[0], gone] {
            let mut file = good.clone();
            let entity = format!("{}#{other}{}", &entity[..at], &entity[digits..]);
            file.replace(id, entity.clone());
            let (read, outcome) = ends(&mut worker, file.bytes());
            for shape in read.iter().flat_map(|read| &read.shapes) {
                if let StepCame::Solid(solid) = &shape.came {
                    let volume = solid.summary.volume;
                    assert!((volume - 1000.0).abs() < 1e-6, "{entity}: {volume}");
                }
            }
            if entity.starts_with("ORIENTED_EDGE") && other == id {
                assert_eq!(outcome, "WorkerCrashed", "{entity}");
            } else if !outcome.ends_with("not") && outcome != "InvalidInput" {
                crashes.push(format!("{entity}: {outcome}"));
            }
            *outcomes.entry(outcome).or_insert(0) += 1;
        }
    }
    assert_eq!(crashes, [""; 0]);
    // The solid doesn't rest on every reference: some leave it whole, and some out of the file.
    for outcome in ["1 sound, 0 not", "0 sound, 0 not"] {
        assert!(outcomes.contains_key(outcome), "{outcomes:?}");
    }
}

#[test]
fn a_file_that_brings_its_worker_down_says_so_of_the_file() {
    // An edge run along itself, as above, read by a worker kept and by one started for it.
    let (mut file, _) = cube();
    let edge = file.of_kind("ORIENTED_EDGE")[0];
    file.replace(edge, format!("ORIENTED_EDGE('',*,*,#{edge},.T.)"));
    let bytes = || Blob::inline(file.bytes());
    for error in [
        step().read_step(bytes()).unwrap_err(),
        StepWorkers::new().read_step(bytes(), &|_| {}).unwrap_err(),
    ] {
        assert_eq!(error.code(), ErrorCode::WorkerCrashed, "{error:?}");
        assert_eq!(
            error.suggestion(),
            Some(
                "export the file again, or only the parts you need: reading this one crashed \
                 OCCT, and would again"
            )
        );
    }
}

/// What says what a part's shape is made of and where a part stands, as the files here write it.
const PLACES: [&str; 10] = [
    "ADVANCED_BREP_SHAPE_REPRESENTATION",
    "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION",
    "ITEM_DEFINED_TRANSFORMATION",
    "MAPPED_ITEM",
    "NEXT_ASSEMBLY_USAGE_OCCURRENCE",
    "PRODUCT_DEFINITION_SHAPE",
    "REPRESENTATION_MAP",
    "SHAPE_DEFINITION_REPRESENTATION",
    "SHAPE_REPRESENTATION_RELATIONSHIP",
    "( REPRESENTATION_RELATIONSHIP",
];

/// A frame at `at`, turned no way.
fn unturned(file: &mut StepText, at: [f64; 3]) -> Id {
    file.placement(at, Z, X)
}

/// The representation `held` made the shape of an aspect of the part `definition`, as older
/// files have a part's solid beside its own shape.
fn of_an_aspect(file: &mut StepText, definition: Id, held: Id) {
    let of = file
        .of_kind("PRODUCT_DEFINITION_SHAPE")
        .into_iter()
        .find(|&of| file.entity(of).ends_with(&format!(",#{definition})")))
        .unwrap();
    let aspect = file.add(format!("SHAPE_ASPECT('','',#{of},.T.)"));
    let property = file.add(format!("PROPERTY_DEFINITION('','',#{aspect})"));
    file.add(format!(
        "SHAPE_DEFINITION_REPRESENTATION(#{property},#{held})"
    ));
}

const TIE: &str = "SHAPE_REPRESENTATION_RELATIONSHIP";
const DRAWINGS_TIE: &str = "MECHANICAL_DESIGN_AND_DRAUGHTING_RELATIONSHIP";

/// How a part comes to a solid that isn't in its own shape: that's tied to the representation
/// that holds it, by a plain relationship or a drawing's; or an aspect of it is that one.
const APART: [&str; 3] = [TIE, DRAWINGS_TIE, "SHAPE_ASPECT"];

/// `items` in a part whose own shape holds none.
fn part_apart(file: &mut StepText, how: &str, items: &[Id]) -> Part {
    let kind = if how == DRAWINGS_TIE {
        "SHAPE_REPRESENTATION"
    } else {
        "ADVANCED_BREP_SHAPE_REPRESENTATION"
    };
    let held = file.representation(kind, items);
    let shape = file.representation("SHAPE_REPRESENTATION", &[]);
    let definition = file.product("Cube", shape);
    if how == "SHAPE_ASPECT" {
        of_an_aspect(file, definition, held);
    } else {
        file.tie(how, shape, held);
    }
    Part { definition, shape }
}

/// The representation whose last item is `item`.
fn lists(file: &StepText, item: Id) -> Id {
    file.ids()
        .find(|&id| file.entity(id).contains(&format!(",#{item}),#")))
        .unwrap()
}

/// A file, and where the centre of each of its cubes stands.
type PlacedCubes = (StepText, Vec<[f64; 3]>);

/// A cube 100 along x and one more somewhere, or none, each file with where: by its part's use
/// in an assembly, the part's shape apart from the solid as each of [`APART`] has it; by a
/// mapped item, and by two of one map in one shape, one where it was drawn; a part used twice,
/// 0 and 20 along y, in an assembly used 100 along x, its use said first; and a part that's
/// mapped, with a use that doesn't say where, its cube in its own shape or in one tied to it. And
/// the ends of the cube's own entities, which are the same in each.
fn placed_cubes() -> (Vec<PlacedCubes>, [Id; 2]) {
    let one = [105.0, 5.0, 5.0];
    let cube = || {
        let mut file = StepText::new();
        let block = file.block([0.0; 3], [10.0; 3]);
        (file, block)
    };
    let mut files = Vec::new();
    for how in APART {
        let (mut used, block) = cube();
        let part = part_apart(&mut used, how, &[block]);
        let root = used.part("Root", &[]);
        let there = unturned(&mut used, [100.0, 0.0, 0.0]);
        used.place(root, part, there);
        files.push((used, vec![one]));
    }

    let (mut mapped, block) = cube();
    let shape = mapped.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[block]);
    let there = unturned(&mut mapped, [100.0, 0.0, 0.0]);
    let item = mapped.mapped(shape, there);
    mapped.part("Mapped", &[item]);
    files.push((mapped, vec![one]));

    let (mut pair, _) = cube();
    let shape = pair.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[block]);
    let map = pair.map(shape);
    let items = [0.0, 100.0].map(|x| {
        let there = unturned(&mut pair, [x, 0.0, 0.0]);
        pair.item(map, there)
    });
    let holder = pair.representation("SHAPE_REPRESENTATION", &items);
    pair.product("Pair", holder);
    files.push((pair, vec![[5.0; 3], one]));

    let (mut twice, _) = cube();
    let part = twice.part("Cube", &[block]);
    let pair = twice.part("Pair", &[]);
    let root = twice.part("Root", &[]);
    for (parent, child, at) in [
        (root, pair, [100.0, 0.0, 0.0]),
        (pair, part, [0.0; 3]),
        (pair, part, [0.0, 20.0, 0.0]),
    ] {
        let there = unturned(&mut twice, at);
        twice.place(parent, child, there);
    }
    files.push((twice, vec![one, [105.0, 25.0, 5.0]]));

    for apart in [false, true] {
        let (mut both, _) = cube();
        let part = if apart {
            part_apart(&mut both, TIE, &[block])
        } else {
            both.part("Cube", &[block])
        };
        let shape = lists(&both, block);
        let there = unturned(&mut both, [100.0, 0.0, 0.0]);
        let item = both.mapped(shape, there);
        let root = both.part("Mapped", &[item]);
        both.use_unplaced(root, part);
        files.push((both, vec![one]));
    }
    let units = StepText::new().ids().last().unwrap();
    (files, [units, block])
}

/// The one of [`placed_cubes`] whose part's shape is tied to its solid's.
fn used_cube() -> StepText {
    placed_cubes().0.swap_remove(0).0
}
/// The one a mapped item places.
fn mapped_cube() -> StepText {
    placed_cubes().0.swap_remove(3).0
}
/// The one used twice.
fn twice_used_cube() -> StepText {
    placed_cubes().0.swap_remove(5).0
}

/// Whether what came of one of [`placed_cubes`] is all it states or all but what it names left
/// out: each cube where it's `placed`, once, and none missing in silence.
fn is_there(read: &StepRead, placed: &[[f64; 3]]) -> bool {
    let at = |a: [f64; 3], b: [f64; 3]| zip(a, b).all(|(a, b)| (a - b).abs() < 1e-9);
    let stands = stand(read);
    let found = placed
        .iter()
        .filter(|&&place| stands.iter().any(|&stand| at(stand, place)))
        .count();
    found == stands.len() && (found == placed.len() || read.left_out.total > 0)
}

/// That each cube where it's `placed` came, and no other solid, and that `left` are the entities
/// named left out.
#[track_caller]
fn stand_at(read: &StepRead, placed: &[[f64; 3]], left: &[Id]) {
    assert!(
        is_there(read, placed) && stand(read).len() == placed.len(),
        "{:?}, not {placed:?}",
        stand(read)
    );
    assert_eq!(read.left_out.first, left);
    assert_eq!(read.left_out.total as usize, left.len());
}

/// An assembly that says where its cubes go in every way a file here does, and shows them: a cube
/// used 100 along x; another mapped 100 along y, by an item with a use that says no place, and a
/// style; and a drawing, tied to the assembly's shape, of the first cube by an item and of the
/// whole by a camera's image; and one use that says more of the first. And the ends of the cubes'
/// own entities.
fn every_use() -> (PlacedCubes, [Id; 2]) {
    let mut file = StepText::new();
    let units = file.ids().last().unwrap();
    let blocks = [(); 2].map(|()| file.block([0.0; 3], [10.0; 3]));
    let [used, mapped] = blocks.map(|block| file.part("Cube", &[block]));
    let up = unturned(&mut file, [0.0, 100.0, 0.0]);
    let item = file.mapped(mapped.shape, up);
    let root = file.part("Root", &[item]);
    let along = unturned(&mut file, [100.0, 0.0, 0.0]);
    let by = file.place(root, used, along);
    file.use_unplaced(root, mapped);
    file.add(format!(
        "SPECIFIED_HIGHER_USAGE_OCCURRENCE('','','',#{},#{},$,#{by},#{by})",
        root.definition, used.definition
    ));
    let looks = file.add("PRESENTATION_STYLE_ASSIGNMENT((NULL_STYLE(.NULL.)))");
    file.add(format!("STYLED_ITEM('',(#{looks}),#{item})"));
    let shown = file.mapped(used.shape, along);
    let camera = file.add(format!("CAMERA_USAGE(#{along},#{})", root.shape));
    let image = file.add(format!("CAMERA_IMAGE('',#{camera},#{along})"));
    let drawing = file.representation("DRAUGHTING_MODEL", &[shown, image]);
    file.tie(DRAWINGS_TIE, drawing, root.shape);
    let stand = vec![[105.0, 5.0, 5.0], [5.0, 105.0, 5.0]];
    ((file, stand), [units, blocks[1]])
}

/// Every kind a statement that says where a shape goes may be taken for, and the parameters of
/// another then its own.
const KINDS: [&str; 25] = [
    "ADVANCED_BREP_SHAPE_REPRESENTATION",
    "ANNOTATION_TEXT",
    "ASSEMBLY_COMPONENT_USAGE",
    "CAMERA_IMAGE",
    "CAMERA_USAGE",
    "CONSTRUCTIVE_GEOMETRY_REPRESENTATION_RELATIONSHIP",
    "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION",
    "DESCRIPTIVE_REPRESENTATION_ITEM",
    "DRAUGHTING_MODEL",
    "ITEM_DEFINED_TRANSFORMATION",
    "MAPPED_ITEM",
    "MECHANICAL_DESIGN_AND_DRAUGHTING_RELATIONSHIP",
    "NEXT_ASSEMBLY_USAGE_OCCURRENCE",
    "PRODUCT_DEFINITION_RELATIONSHIP",
    "PRODUCT_DEFINITION_SHAPE",
    "PRODUCT_DEFINITION_USAGE",
    "PROPERTY_DEFINITION",
    "REPRESENTATION",
    "REPRESENTATION_MAP",
    "REPRESENTATION_RELATIONSHIP",
    "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION",
    "SHAPE_DEFINITION_REPRESENTATION",
    "SHAPE_REPRESENTATION",
    "SHAPE_REPRESENTATION_RELATIONSHIP",
    "SUPPLIED_PART_RELATIONSHIP",
];

/// `good` with one statement broken, one way.
struct Broken {
    file: StepText,
    /// The statement's number, and how it reads.
    id: Id,
    entity: String,
    /// The kind of statement that says where a shape goes it is, one of whose references is
    /// broken.
    place: Option<&'static str>,
    /// Whether it says another place than the good one's, and leaves that gone by nothing.
    is_elsewhere: bool,
}

/// The kind of an entity, the first of them where it's of several.
fn kind_of(entity: &str) -> &str {
    let kinds = entity.trim_start_matches("( ");
    kinds.split('(').next().unwrap()
}

/// What a file says of a place with one of its references to another entity of the same kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Swapped {
    /// Another thing altogether, as good as the first.
    Else,
    /// Which part is used in which, one way here and another elsewhere: a use says it, and so do
    /// the two shapes its place ties, each the shape of one of the two.
    Both,
    /// Another place, which is another's too, and what said the first is gone by nothing.
    Elsewhere,
}

/// What `file` says with the `other` entity for `it`, of its kind, where `entity` refers to it.
fn swapped(file: &StepText, entity: &str, it: Id, other: Id) -> Swapped {
    let refers = |entity: &str, to: Id| {
        [",", ")"]
            .iter()
            .any(|end| entity.contains(&format!("#{to}{end}")))
    };
    let of_kind = |kind: &str, to: Id| {
        let all = file.of_kind(kind).into_iter();
        all.filter(move |&id| refers(file.entity(id), to))
    };
    // Whether a place ties the shape that a `SHAPE_DEFINITION_REPRESENTATION` gives.
    let is_placed = |states: &str| {
        let shape = states.rsplit('#').next().unwrap().trim_end_matches(')');
        let places = of_kind("( REPRESENTATION_RELATIONSHIP", shape.parse().unwrap());
        places.count() != 0
    };
    let is_said_twice = match kind_of(entity) {
        "NEXT_ASSEMBLY_USAGE_OCCURRENCE" => true,
        "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION" => {
            let [it, other] = [it, other].map(|id| {
                let ties = file
                    .entity(id)
                    .split_once(" REPRESENTATION_RELATIONSHIP_WITH");
                ties.map(|(ends, _)| ends)
            });
            if it.is_some() && it == other {
                return Swapped::Elsewhere;
            }
            true
        }
        "REPRESENTATION_RELATIONSHIP" => {
            if kind_of(file.entity(it)) == "ITEM_DEFINED_TRANSFORMATION" {
                return Swapped::Elsewhere;
            }
            true
        }
        "SHAPE_DEFINITION_REPRESENTATION" => is_placed(entity),
        "PRODUCT_DEFINITION_SHAPE" => {
            let property = file.ids().find(|&id| file.entity(id) == entity).unwrap();
            kind_of(file.entity(it)) == "NEXT_ASSEMBLY_USAGE_OCCURRENCE"
                || of_kind("SHAPE_DEFINITION_REPRESENTATION", property)
                    .any(|states| is_placed(file.entity(states)))
        }
        _ => false,
    };
    if is_said_twice {
        Swapped::Both
    } else {
        Swapped::Else
    }
}

/// The kinds of `entity`, one of several at once, each with its parameters.
fn kinds_of(entity: &str) -> Vec<(&str, &str)> {
    let kinds = entity.strip_prefix("( ").unwrap();
    let kinds = kinds.strip_suffix(") )").unwrap().split(") ");
    kinds.map(|one| one.split_once('(').unwrap()).collect()
}

/// `entity`, one of several kinds at once, with each of its kinds misspelt, or left out, and as
/// one of each of [`KINDS`] alone, with all their parameters.
fn of_fewer_kinds(entity: &str) -> Vec<String> {
    let kinds = kinds_of(entity);
    let written = |kinds: &[(String, &str)]| {
        let kinds = kinds.iter().map(|(kind, said)| format!("{kind}({said})"));
        format!("( {} )", kinds.collect::<Vec<_>>().join(" "))
    };
    let mut all = Vec::new();
    for n in 0..kinds.len() {
        let broken = kinds.iter().map(|&(kind, said)| (kind.to_owned(), said));
        let mut broken = broken.collect::<Vec<_>>();
        broken[n].0.insert(0, 'X');
        all.push(written(&broken));
        broken.remove(n);
        all.push(written(&broken));
    }
    let said = kinds
        .iter()
        .map(|&(_, said)| said)
        .filter(|said| !said.is_empty());
    let said = said.collect::<Vec<_>>().join(",");
    all.extend(KINDS.map(|kind| format!("{kind}({said})")));
    all
}

/// Whether `other` is as good as `kind` where a statement of the kind `of` refers to it, so that
/// a file with the one for the other isn't broken: it says something else.
fn is_as_good(of: &str, kind: &str, other: &str) -> bool {
    let both = |ends: &str| kind.ends_with(ends) && other.ends_with(ends);
    kind == other
        || both("SHAPE_REPRESENTATION")
        || both("REPRESENTATION_RELATIONSHIP")
        || of.ends_with("SHAPE_REPRESENTATION")
            && ["MANIFOLD_SOLID_BREP", "MAPPED_ITEM"].contains(&other)
}

/// `good` with each statement but its cubes' own (those after `units`, up to `block`) broken in
/// turn: its kind misspelt, or each of them where it's of several, and made one of fewer
/// ([`of_fewer_kinds`]); and each entity it refers to made nothing, one that isn't in the
/// file, and the cube's shell. And each that says where a shape goes, broken every way it might
/// be: of each other of [`KINDS`]; each entity it refers to made the first of each kind the file
/// has, but for one that's as good there, and each other of those where the file then says two
/// things, or leaves a place gone by nothing ([`Swapped`]), and listed twice where it's in a list; and itself said again, by another number.
fn broken(good: &StepText, [units, block]: [Id; 2]) -> Vec<Broken> {
    let gone = good.ids().last().unwrap() + 1;
    let shell = good.of_kind("CLOSED_SHELL")[0];
    let mut firsts: BTreeMap<&str, Id> = BTreeMap::new();
    for id in good.ids() {
        firsts.entry(kind_of(good.entity(id))).or_insert(id);
    }
    let mut all = Vec::new();
    for id in good.ids().filter(|&id| id <= units || id > block) {
        let entity = good.entity(id).to_owned();
        let place = PLACES.into_iter().find(|kind| entity.starts_with(kind));
        let mut push = |entity: String, place: Option<&'static str>, is_elsewhere: bool| {
            let mut file = good.clone();
            file.replace(id, entity.clone());
            all.push(Broken {
                file,
                id,
                entity,
                place,
                is_elsewhere,
            });
        };
        if entity.starts_with("( ") {
            for fewer in of_fewer_kinds(&entity) {
                push(fewer, None, false);
            }
        } else {
            push(format!("X{entity}"), None, false);
        }
        for (at, _) in entity.match_indices('#') {
            let rest = entity[at + 1..].trim_start_matches(|c: char| c.is_ascii_digit());
            let was = &entity[at..entity.len() - rest.len()];
            let mut others = vec!["$".to_owned(), format!("#{gone}"), format!("#{shell}")];
            if place.is_some() {
                let (of, it): (&str, Id) = (kind_of(&entity), was[1..].parse().unwrap());
                let was = kind_of(good.entity(it));
                let broken = firsts
                    .iter()
                    .filter(|&(other, _)| !is_as_good(of, was, other));
                others.extend(broken.map(|(_, id)| format!("#{id}")));
                let as_good = good.ids().filter(|&other| {
                    other != it && is_as_good(of, was, kind_of(good.entity(other)))
                });
                for other in as_good {
                    match swapped(good, &entity, it, other) {
                        Swapped::Else => {}
                        Swapped::Both => others.push(format!("#{other}")),
                        Swapped::Elsewhere => {
                            push(format!("{}#{other}{rest}", &entity[..at]), None, true);
                        }
                    }
                }
            }
            for other in &others {
                push(format!("{}{other}{rest}", &entity[..at]), place, false);
            }
            if place.is_some() && rest.starts_with(",#") | rest.starts_with(")") {
                push(format!("{}{was},{was}{rest}", &entity[..at]), None, false);
            }
        }
        if place.is_none() {
            continue;
        }
        if let Some((kind, said)) = entity.split_once('(').filter(|(kind, _)| !kind.is_empty()) {
            for other in KINDS.into_iter().filter(|&other| other != kind) {
                push(format!("{other}({said}"), None, false);
            }
        }
        let mut file = good.clone();
        file.add(entity.clone());
        let entity = format!("{entity} again");
        all.push(Broken {
            file,
            id,
            entity,
            place: None,
            is_elsewhere: false,
        });
    }
    all
}

/// Where each cube of the files here is drawn.
const DRAWN: [f64; 3] = [5.0; 3];

/// Whether what came of a broken file is all the good one states, each cube where it's `placed`;
/// or names what it left out, each cube that came where it's placed, once, or where it was
/// drawn, as OCCT brings a part nothing it goes by uses.
fn is_there_or_named(read: &StepRead, placed: &[[f64; 3]]) -> bool {
    if read.left_out.total == 0 {
        return is_there(read, placed);
    }
    let mut places: Vec<[f64; 3]> = placed.to_vec();
    stand(read).into_iter().all(|stand| {
        let at = |place: &[f64; 3]| zip(stand, *place).all(|(a, b)| (a - b).abs() < 1e-9);
        let one = places.iter().position(at);
        one.map(|one| places.swap_remove(one)).is_some() || at(&DRAWN)
    })
}

/// Holds the reader to the rule, for each of [`broken`]: whatever comes, a cube is never put
/// elsewhere, or twice, or left out in silence, and nothing brings the worker down. And gives the
/// kinds that say where a part stands of which one was refused by name for one of its
/// references.
#[track_caller]
fn no_use_is_dropped_in_silence(
    (good, placed): PlacedCubes,
    own: [Id; 2],
) -> BTreeSet<&'static str> {
    let mut worker = step();
    let read =
        |worker: &mut StepWorker, file: &StepText| worker.read_step(Blob::inline(file.bytes()));
    stand_at(&read(&mut worker, &good).unwrap(), &placed, &[]);
    let (mut wrong, mut named) = (Vec::new(), BTreeSet::new());
    for Broken {
        file,
        id,
        entity,
        place,
        is_elsewhere,
    } in broken(&good, own)
    {
        let says = format!("the STEP file's entity #{id} isn't written as its kind is (");
        match read(&mut worker, &file) {
            Err(error) if error.message().starts_with(&says) => named.extend(place),
            Err(error) if error.code() == ErrorCode::InvalidInput => {}
            // Two cubes are then in one place, as the file has them, and what's gone by nothing is
            // named.
            Ok(read) if is_elsewhere && read.left_out.total > 0 => {}
            Ok(read) if !is_elsewhere && is_there_or_named(&read, &placed) => {}
            Ok(read) => wrong.push(format!(
                "#{id} {entity}: {:?}, {:?}",
                stand(&read),
                read.left_out
            )),
            Err(error) => {
                wrong.push(format!("#{id} {entity}: {error}"));
                worker = step();
            }
        }
    }
    assert_eq!(wrong, [""; 0]);
    named
}

#[test]
fn a_placement_that_is_another_or_isnt_there_never_puts_a_solid_elsewhere() {
    // (OCCT puts a part whose transformation it can't read where it was drawn, one whose use it
    // can't where another stands, and goes through a shape that is no part's until the worker
    // is down.)
    let (files, own) = placed_cubes();
    let mut named = BTreeSet::new();
    for file in files {
        named.extend(no_use_is_dropped_in_silence(file, own));
    }
    assert_eq!(named, BTreeSet::from(PLACES));
}

#[test]
fn a_use_broken_in_an_assembly_of_every_kind_of_use_is_never_dropped_in_silence() {
    let (file, own) = every_use();
    no_use_is_dropped_in_silence(file, own);
}

/// What refuses a file that doesn't hold together, as OCCT says why (`what`).
#[track_caller]
fn damaged(file: &[u8], what: &str) {
    let says = refused(file);
    assert!(
        says.starts_with("the STEP file doesn't hold together (") && says.contains(what),
        "{what}: {says}"
    );
}

#[test]
fn a_reference_to_an_entity_that_isnt_there_is_refused_whatever_its_number() {
    // OCCT takes one it can't find for the entity at that place in the file: #40 for the 40th,
    // whose own number is 373. So each number up to 99, all less than any the file has, where
    // the frame that places the cube has its point: some of them are points.
    let twice = twice_used_cube();
    let frames = twice.of_kind("AXIS2_PLACEMENT_3D");
    let to = frames[frames.len() - 2];
    let (_, axes) = twice.entity(to).split_once(",#").unwrap();
    let (_, axes) = axes.split_once(',').unwrap();
    for k in 1..100 {
        let mut file = twice.clone();
        file.replace(to, format!("AXIS2_PLACEMENT_3D('',#{k},{axes}"));
        damaged(&file.bytes(), &format!("(Id.#{k})"));
    }
    // One of a part's two solids, which would be the other, or nothing.
    let mut two = StepText::new();
    let [first, second] = [0.0, 100.0].map(|x| two.block([x, 0.0, 0.0], [10.0; 3]));
    let part = two.part("Two", &[first, second]);
    let entity = two.entity(part.shape).replace(&format!("#{second}"), "#1");
    two.replace(part.shape, entity);
    damaged(&two.bytes(), "(Id.#1)");
}

#[test]
fn a_statement_that_cant_be_parsed_or_a_number_given_twice_is_refused() {
    let (twice, block) = (twice_used_cube(), placed_cubes().1[1]);
    let text = twice.text();
    // The first place the cube is put at, cut short; and its second use given the cube's
    // number.
    let place = twice.of_kind("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION")[1];
    let cut = text.replace(
        twice.entity(place),
        "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(",
    );
    assert_ne!(cut, text);
    damaged(cut.as_bytes(), "Undefined Parsing");
    let id = twice.of_kind("NEXT_ASSEMBLY_USAGE_OCCURRENCE")[2];
    let again = text.replace(&format!("\n#{id} = "), &format!("\n#{block} = "));
    assert_ne!(again, text);
    damaged(again.as_bytes(), &format!("SEVERAL TIMES : #{block}"));

    // OCCT says nothing of it with a scope anywhere between the two: a use with no place, and
    // another of the same number, which it places.
    let mut file = StepText::new();
    let cubes = [(); 2].map(|()| {
        let block = file.block([0.0; 3], [10.0; 3]);
        file.part("Cube", &[block])
    });
    let root = file.part("Root", &[]);
    let to = unturned(&mut file, [100.0, 0.0, 0.0]);
    let used = file.place(root, cubes[1], to);
    let scope = format!(
        "\n#7 = &SCOPE\n#{used} = NEXT_ASSEMBLY_USAGE_OCCURRENCE('','','',#{},#{},$);\n\
         ENDSCOPE CARTESIAN_POINT('',(0.,0.,0.));\n#{used} = ",
        root.definition, cubes[0].definition
    );
    let text = file.text();
    let scoped = text.replace(&format!("\n#{used} = "), &scope);
    assert_ne!(scoped, text);
    let says = "it has a &SCOPE, which STEP no longer does";
    damaged(scoped.as_bytes(), says);
    // One with nothing in it, which OCCT crashes on.
    damaged(
        b"ISO-10303-21;HEADER;ENDSEC;DATA;#1=&SCOPE ENDSCOPE A();ENDSEC;END-ISO-10303-21;",
        says,
    );
}

/// What refuses a file with a text in its statement `of` that OCCT ends elsewhere than the standard
/// has it.
fn text_ends(of: Id) -> String {
    format!("OCCT ends a text in #{of} where STEP doesn't")
}

#[test]
fn a_text_that_occt_ends_elsewhere_is_refused_and_never_read_past() {
    // A cube placed at a frame 100 along x. By the standard its text goes to the first apostrophe
    // by itself, whatever's after it; but OCCT goes on to one with a comma or a bracket after it.
    // Where nothing refers to the statement it goes on through, nothing's missed, and the frame's
    // statement goes on as that one does, at a point 300 along.
    let mut file = StepText::new();
    let block = file.block([0.0; 3], [10.0; 3]);
    let [cube, root] =
        [("Cube", &[block][..]), ("Root", &[])].map(|(name, of)| file.part(name, of));
    let [to, far] = [100.0, 300.0].map(|x| unturned(&mut file, [x, 0.0, 0.0]));
    file.place(root, cube, to);
    let [said, spare] = [to, far].map(|frame| file.entity(frame).to_owned());
    file.replace(far, "DIRECTION('',(0.,0.,1.))");
    let with = |text: &str, spare: &str| {
        let text = said.replacen("''", text, 1);
        let two = format!("{text};\n#90001 = {spare};\n");
        let both = file.text().replace(&format!("{said};\n"), &two);
        assert_ne!(both, file.text());
        both
    };
    let there = [[105.0, 5.0, 5.0]];
    for good in ["''", "'' \r\n ", "'it''s'", "''''", "/* '',#1 */ ''"] {
        let read = try_read(with(good, &spare).as_bytes());
        let read = read.unwrap_or_else(|error| panic!("{good}: {error}"));
        stand_at(&read, &there, &[]);
    }
    for wrong in ["''\t", "'' \n\x0c", "''\\N\\", "''/**/", "'5' wide'"] {
        damaged(with(wrong, &spare).as_bytes(), &text_ends(to));
    }
    // And of two together, which write one in a text, it takes the second for the text's end, and
    // so one that's a letter's: so it has the frame at the point that the text names.
    let (_, others) = spare.split_once("'',").unwrap();
    for written in ["'x''", r"'\S\'"] {
        let hidden = format!("{written},{others};\n#90002 = X('");
        damaged(with(&hidden, "X('')").as_bytes(), &text_ends(to));
    }
}

#[test]
fn a_comment_that_occt_goes_on_past_is_refused_and_never_hides_a_use() {
    // A control character says nothing, wherever it is, so a comment ends at a `*` and a `/` with
    // a line end between them, and the use after it is one; but OCCT goes on to the next `*/`.
    let file = used_cube();
    let used = file.of_kind("NEXT_ASSEMBLY_USAGE_OCCURRENCE")[0];
    let line = format!("\n#{used} = {};", file.entity(used));
    let with = |before: &str| {
        let text = file.text();
        let commented = text.replace(&line, &format!("\n/* used {before}{line} /* once */"));
        assert_ne!(commented, text);
        commented
    };
    for good in ["*/", "**/", "* / */", "/* */"] {
        let read = try_read(with(good).as_bytes());
        let read = read.unwrap_or_else(|error| panic!("{good}: {error}"));
        stand_at(&read, &[[105.0, 5.0, 5.0]], &[]);
    }
    for wrong in ["*\n/", "*\r\n/", "**\t/", "*\0/"] {
        damaged(
            with(wrong).as_bytes(),
            "it has a comment that ends with a line end between its * and its /",
        );
    }
}

#[test]
fn what_is_past_the_files_end_is_refused_and_never_passed_by() {
    // A second file after the first, each of its numbers one of the first's too; or a statement.
    // OCCT stops where the first ends, and says nothing.
    let (file, _) = cube();
    let twice = file.text().repeat(2);
    let first = file.ids().next().unwrap();
    let says = |number: Id| format!("the statements that are in it, from #{number} on");
    damaged(twice.as_bytes(), &says(first));
    let more = file.text() + "#90001 = CARTESIAN_POINT('',(0.,0.,0.));\n";
    damaged(more.as_bytes(), &says(90001));
    // But not what's no statement.
    let more = file.text() + "\n/* #90001 = X(); */ \n";
    stand_at(&try_read(more.as_bytes()).unwrap(), &[[5.0; 3]], &[]);
}

#[test]
fn a_part_whose_solid_occt_makes_nothing_of_is_never_left_out_in_silence() {
    // Beside a cube used 100 along x: a cube's shell with no solid round it, a block, and a cube
    // less a ball, which OCCT reads and has no case for; a rod along a curve, which it doesn't
    // know; and a block misspelt, of a kind nobody does, which is said. In a part of its own, and
    // in the cube's. A difference's block and ball are solids that don't come in too.
    type Made = fn(&mut StepText) -> Id;
    let kinds: [(&str, Made); 5] = [
        ("a closed shell", |file| {
            file.block([0.0; 3], [10.0; 3]);
            let shell = *file.of_kind("CLOSED_SHELL").last().unwrap();
            let solid = *file.of_kind("MANIFOLD_SOLID_BREP").last().unwrap();
            file.replace(solid, "DIRECTION('',(0.,0.,1.))");
            shell
        }),
        ("a rod", |file| {
            let along = file.line([0.0; 3], [100.0, 0.0, 0.0]);
            file.add(format!("SWEPT_DISK_SOLID('',#{along},5.,$,0.,100.)"))
        }),
        ("a block", |file| {
            let at = unturned(file, [0.0; 3]);
            file.add(format!("BLOCK('',#{at},10.,10.,10.)"))
        }),
        ("a difference", |file| {
            let at = unturned(file, [0.0; 3]);
            let block = file.add(format!("BLOCK('',#{at},10.,10.,10.)"));
            let middle = file.point([5.0; 3]);
            let ball = file.add(format!("SPHERE('',2.,#{middle})"));
            file.add(format!("BOOLEAN_RESULT('',.DIFFERENCE.,#{block},#{ball})"))
        }),
        ("a block misspelt", |file| {
            let at = unturned(file, [0.0; 3]);
            file.add(format!("XBLOCK('',#{at},10.,10.,10.)"))
        }),
    ];
    for (what, made) in kinds {
        for is_apart in [true, false] {
            let mut file = StepText::new();
            let block = file.block([0.0; 3], [10.0; 3]);
            let other = made(&mut file);
            let items = if is_apart {
                &[block][..]
            } else {
                &[block, other]
            };
            let shape = file.representation("SHAPE_REPRESENTATION", items);
            let cube = Part {
                definition: file.product("Cube", shape),
                shape,
            };
            let root = file.part("Root", &[]);
            let to = unturned(&mut file, [100.0, 0.0, 0.0]);
            file.place(root, cube, to);
            if is_apart {
                let shape = file.representation("SHAPE_REPRESENTATION", &[other]);
                let part = Part {
                    definition: file.product("Other", shape),
                    shape,
                };
                let to = unturned(&mut file, [200.0, 0.0, 0.0]);
                file.place(root, part, to);
            }
            let read = try_read(&file.bytes());
            let read = read.unwrap_or_else(|error| panic!("{what}, {is_apart}: {error}"));
            assert!(is_there(&read, &[[105.0, 5.0, 5.0]]), "{what}, {is_apart}");
            let [block, ball] = ["BLOCK", "SPHERE"].map(|kind| file.of_kind(kind));
            let (left, kinds) = match what {
                "a difference" => ([block, ball, vec![other]].concat(), vec![]),
                "a rod" => (vec![other], vec![("SWEPT_DISK_SOLID", 1)]),
                "a block misspelt" => (vec![], vec![("XBLOCK", 1)]),
                _ => (vec![other], vec![]),
            };
            assert_eq!(read.left_out.first, left, "{what}, {is_apart}");
            assert_eq!(unknown(&read), kinds, "{what}, {is_apart}");
        }
    }
}

/// What refuses a file whose representation `shape` is measured in no one unit.
fn unclear(shape: Id) -> String {
    format!(
        "the STEP file gives the lengths or the angles of its representation #{shape} two units, \
         or one that isn't of metres or of radians, so what size they are isn't known"
    )
}

#[test]
fn a_unit_that_says_two_things_is_refused_and_one_nothing_is_measured_in_isnt() {
    // Millimetres and inches at once, of which OCCT takes the last, an inch of 25.4 radians,
    // which it takes for 25.4 metres, and one of 25.4 of a unit that's an angle by its kind and
    // a millimetre by its name, which it takes for 25.4 mm.
    let inch = |file: &mut StepText, of: Id| {
        let by = file.add(format!(
            "LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#{of})"
        ));
        file.add(format!(
            "( CONVERSION_BASED_UNIT('INCH',#{by}) LENGTH_UNIT() NAMED_UNIT(*) )"
        ))
    };
    let lists = |file: &mut StepText, units: &str| {
        let context = file.add(format!(
            "( GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNIT_ASSIGNED_CONTEXT(({units})) \
             REPRESENTATION_CONTEXT('','') )"
        ));
        file.set_context(context);
    };
    // Each by the units of a cone's context, its shape refused, and of the assembly it's put in.
    for (what, is_length, units) in [
        ("two lengths", true, 0),
        ("one length twice", true, 1),
        ("a length of radians", true, 2),
        ("a radian said to be a length", true, 3),
        ("a length of a metre said to be an angle", true, 4),
        ("two angles", false, 5),
        ("an angle of metres", false, 6),
    ] {
        for of_the_cone in [true, false] {
            let mut file = StepText::new();
            let [mm, radian] = ["( LENGTH_UNIT()", "( NAMED_UNIT(*) PLANE_ANGLE_UNIT()"]
                .map(|kind| file.of_kind(kind)[0]);
            let good = file.context();
            let said = match units {
                0 => format!("#{mm},#{},#{radian}", inch(&mut file, mm)),
                1 => format!("#{mm},#{mm},#{radian}"),
                2 => format!("#{},#{radian}", inch(&mut file, radian)),
                3 => {
                    let length = file.add("( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT($,.RADIAN.) )");
                    format!("#{length},#{radian}")
                }
                4 => {
                    let said = "( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT(.MILLI.,.METRE.) )";
                    let angle = file.add(said);
                    format!("#{},#{radian}", inch(&mut file, angle))
                }
                more => {
                    let of = if more == 5 { radian } else { mm };
                    let by = file.add(format!(
                        "PLANE_ANGLE_MEASURE_WITH_UNIT(PLANE_ANGLE_MEASURE(0.0174532925),#{of})"
                    ));
                    let degree = file.add(format!(
                        "( CONVERSION_BASED_UNIT('DEGREE',#{by}) NAMED_UNIT(*) PLANE_ANGLE_UNIT() )"
                    ));
                    let first = if more == 5 {
                        format!("#{radian},")
                    } else {
                        String::new()
                    };
                    format!("#{mm},{first}#{degree}")
                }
            };
            if of_the_cone {
                lists(&mut file, &said);
            }
            let solid = file.frustum(10.0, 5.0, PI / 4.0);
            let cone = file.part("Cone", &[solid]);
            if of_the_cone {
                file.set_context(good);
            } else {
                lists(&mut file, &said);
            }
            let root = file.part("Root", &[]);
            let to = unturned(&mut file, [100.0, 0.0, 0.0]);
            file.place(root, cone, to);
            if of_the_cone || is_length {
                let shape = if of_the_cone { cone } else { root }.shape;
                assert_eq!(
                    refused(&file.bytes()),
                    unclear(shape),
                    "{what}, {of_the_cone}"
                );
            } else {
                // No angle is measured in the assembly's.
                let read = try_read(&file.bytes());
                let read = read.unwrap_or_else(|error| panic!("{what}: {error}"));
                assert_eq!(tally(&read), (1, 0), "{what}");
            }
        }
    }
}

#[test]
fn a_place_by_a_frame_that_is_anothers_alone_is_refused_naming_it() {
    // A cube placed from a frame of its own to one 100 along x of its assembly's; and to one 300
    // along of a third part's, or from it, which OCCT takes as it is.
    let mut good = StepText::new();
    let block = good.block([0.0; 3], [10.0; 3]);
    let [part, root, third] = [("Cube", &[block][..]), ("Root", &[]), ("Third", &[])]
        .map(|(name, items)| good.part(name, items));
    let [from, to, other] = [0.0, 100.0, 300.0].map(|x| unturned(&mut good, [x, 0.0, 0.0]));
    for (of, frame) in [(part, from), (root, to), (third, other)] {
        list_too(&mut good, of.shape, frame);
    }
    let by = good.add(format!("ITEM_DEFINED_TRANSFORMATION('','',#{from},#{to})"));
    good.place_by(root, part, by);
    let there = [[105.0, 5.0, 5.0]];
    stand_at(&try_read(&good.bytes()).unwrap(), &there, &[]);
    let says = others_frame(&good);
    for (first, second) in [(from, other), (other, to), (from, from), (to, to)] {
        let mut file = good.clone();
        file.replace(
            by,
            format!("ITEM_DEFINED_TRANSFORMATION('','',#{first},#{second})"),
        );
        assert_eq!(refused(&file.bytes()), says, "{first}, {second}");
    }
    // One that's no shape's item at all is as good as one that is.
    let mut file = good.clone();
    let loose = unturned(&mut file, [100.0, 0.0, 0.0]);
    file.replace(
        by,
        format!("ITEM_DEFINED_TRANSFORMATION('','',#{from},#{loose})"),
    );
    stand_at(&try_read(&file.bytes()).unwrap(), &there, &[]);
    // But not one that only a saved view has, of a kind OCCT doesn't know.
    let context = file.context();
    file.add(saved_view(loose, context));
    assert_eq!(refused(&file.bytes()), says);
    // And one nothing solid stands by may be anyone's.
    let mut file = good;
    let empty = file.part("Empty", &[]);
    let by = file.add(format!("ITEM_DEFINED_TRANSFORMATION('','',#{other},#{to})"));
    file.place_by(root, empty, by);
    stand_at(&try_read(&file.bytes()).unwrap(), &there, &[]);
}

/// A saved view of `item` that's a shape too, as NIST's files have them, and so of a kind OCCT
/// doesn't know.
fn saved_view(item: Id, context: Id) -> String {
    format!(
        "( DRAUGHTING_MODEL() REPRESENTATION('Top',(#{item}),#{context}) SHAPE_REPRESENTATION() )"
    )
}

#[test]
fn a_map_onto_a_frame_that_another_shape_lists_is_taken_unless_its_in_two_lengths() {
    // A cube's shape mapped into an assembly's, from a frame of its own to that frame, or to one
    // 100 along x that only it lists, or a third part's shape. The item says whose each is, so
    // that's where the cube stands. But where the assembly's shape is in metres, a frame that
    // the other has in millimetres is 100 of both.
    for (whose, x) in [
        ("the same", 0.0),
        ("the part's", 100.0),
        ("a third's", 100.0),
    ] {
        for (metres, is_read) in [(None, true), (Some(".MILLI."), true), (Some("$"), false)] {
            let mut file = StepText::new();
            let block = file.block([0.0; 3], [10.0; 3]);
            let from = unturned(&mut file, [0.0; 3]);
            let to = if whose == "the same" {
                from
            } else {
                unturned(&mut file, [100.0, 0.0, 0.0])
            };
            let shape = file.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[from, block]);
            let third = file.representation("SHAPE_REPRESENTATION", &[]);
            let lists = if whose == "a third's" { third } else { shape };
            if to != from {
                list_too(&mut file, lists, to);
            }
            let map = file.add(format!("REPRESENTATION_MAP(#{from},#{shape})"));
            let item = file.item(map, to);
            if let Some(metres) = metres {
                file.set_units(Length::Metre(metres), Angle::Radian);
            }
            file.part("Root", &[item]);
            if is_read {
                let read = try_read(&file.bytes()).unwrap();
                stand_at(&read, &[[x + 5.0, 5.0, 5.0]], &[]);
            } else {
                let says = format!(
                    "the STEP file's placement #{item} gives no two frames of the shapes it's \
                     between to place by, nor an operator from its shape's own origin, so where it \
                     puts a part isn't known"
                );
                assert_eq!(refused(&file.bytes()), says, "{whose}");
            }
        }
    }
}

#[test]
fn a_part_whose_shape_is_of_another_kind_is_named() {
    // A cube's shape mapped 100 along x by what a second part has for its shape, which is a
    // drawing, or no shape at all. OCCT makes nothing of it, so the cube comes where it was drawn
    // alone. (An item only a drawing holds is shown by it; one that nothing has is named too.)
    type Made = fn(&mut StepText, Id) -> Id;
    let kinds: [(&str, bool, Made); 4] = [
        ("a saved view", true, |file, item| {
            let context = file.context();
            file.add(saved_view(item, context))
        }),
        ("a drawing", true, |file, item| {
            file.representation("DRAUGHTING_MODEL", &[item])
        }),
        ("a presentation", true, |file, item| {
            let kind = "MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION";
            file.representation(kind, &[item])
        }),
        ("a representation", false, |file, item| {
            file.representation("REPRESENTATION", &[item])
        }),
    ];
    for (what, is_shown, made) in kinds {
        let (mut file, _) = cube();
        let shape = file.of_kind("ADVANCED_BREP_SHAPE_REPRESENTATION")[0];
        let to = unturned(&mut file, [100.0, 0.0, 0.0]);
        let item = file.mapped(shape, to);
        let drawn = made(&mut file, item);
        let read = try_read(&file.bytes()).unwrap();
        let left = if is_shown { &[][..] } else { &[item] };
        stand_at(&read, &[[5.0; 3]], left);
        file.product("Second", drawn);
        let read = try_read(&file.bytes()).unwrap_or_else(|error| panic!("{what}: {error}"));
        stand_at(&read, &[[5.0; 3]], &[left, &[drawn]].concat());
    }
}

#[test]
fn a_solid_in_what_isnt_a_shape_is_named_where_an_item_maps_that() {
    // Beside a cube, in an assembly's shape: a map of a representation that's no shape, or of a
    // drawing, with a block in it, of which OCCT makes nothing; with one misspelt, whose kind is
    // said; or with nothing, which loses nothing.
    for holder in [
        "REPRESENTATION",
        "DRAUGHTING_MODEL",
        "MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION",
        "PRESENTATION_VIEW",
    ] {
        for (kind, is_named) in [("BLOCK", true), ("XBLOCK", false), ("", false)] {
            let (mut file, _) = cube();
            let shape = file.of_kind("ADVANCED_BREP_SHAPE_REPRESENTATION")[0];
            let at = unturned(&mut file, [0.0; 3]);
            let solid =
                (!kind.is_empty()).then(|| file.add(format!("{kind}('',#{at},10.,10.,10.)")));
            let held = file.representation(holder, solid.as_slice());
            let to = unturned(&mut file, [100.0, 0.0, 0.0]);
            let items = [shape, held].map(|held| file.mapped(held, to));
            file.part("Root", &items);
            let read = try_read(&file.bytes());
            let read = read.unwrap_or_else(|error| panic!("{holder}, {kind}: {error}"));
            let left = if is_named { solid.as_slice() } else { &[] };
            stand_at(&read, &[[5.0; 3], [105.0, 5.0, 5.0]], left);
            let uses = StepUses {
                placed: 1,
                bare: 1,
                ..StepUses::default()
            };
            assert_eq!(read.uses, uses, "{holder}, {kind}");
            let kinds = if kind == "XBLOCK" {
                &[(kind, 1)][..]
            } else {
                &[]
            };
            assert_eq!(unknown(&read), kinds, "{holder}");
        }
    }
}

/// The ways an item [`refers`] to another that OCCT doesn't go through.
const REFERS: [&str; 3] = ["a style", "an item made of it", "several deep"];

/// An item that refers to `one` in the way `how`, one of [`REFERS`].
fn refers(file: &mut StepText, how: &str, one: Id) -> Id {
    let style = |file: &mut StepText| {
        let looks = file.add("PRESENTATION_STYLE_ASSIGNMENT((NULL_STYLE(.NULL.)))");
        file.add(format!("STYLED_ITEM('',(#{looks}),#{one})"))
    };
    let made_of = |file: &mut StepText, one: Id| {
        file.add(format!(
            "COMPOUND_REPRESENTATION_ITEM('',SET_REPRESENTATION_ITEM((#{one})))"
        ))
    };
    match how {
        "a style" => style(file),
        "an item made of it" => made_of(file, one),
        _ => {
            let styled = style(file);
            (0..5).fold(styled, |one, _| made_of(file, one))
        }
    }
}

#[test]
fn a_cube_in_a_drawing_that_an_assemblys_item_maps_is_never_lost_in_silence() {
    // A cube in its own part, and an assembly's item that maps what isn't a shape 100 along x,
    // where an item refers to the cube, or to a frame, which loses nothing.
    for holder in [
        "DRAUGHTING_MODEL",
        "MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION",
        "REPRESENTATION",
    ] {
        for how in REFERS {
            for is_the_cube in [true, false] {
                let what = format!("{holder}, {how}, {is_the_cube}");
                let (mut file, cube) = cube();
                let to = unturned(&mut file, [100.0, 0.0, 0.0]);
                let one = refers(&mut file, how, if is_the_cube { cube } else { to });
                let held = file.representation(holder, &[one]);
                let item = file.mapped(held, to);
                file.part("Root", &[item]);
                let read = try_read(&file.bytes());
                let read = read.unwrap_or_else(|error| panic!("{what}: {error}"));
                let left = if is_the_cube { &[item][..] } else { &[] };
                stand_at(&read, &[[5.0; 3]], left);
                let uses = StepUses {
                    left: u32::from(is_the_cube),
                    bare: u32::from(!is_the_cube),
                    ..StepUses::default()
                };
                assert_eq!(read.uses, uses, "{what}");
            }
        }
    }
}

#[test]
fn a_cube_that_a_shape_holds_by_another_item_is_never_lost_in_silence() {
    // A cube in its own part, and another part used 100 along x, whose shape lists an item that
    // refers to the cube, or to a frame, which loses nothing; with a cube of its own, or none.
    for how in REFERS {
        for (is_the_cube, has_its_own) in
            [(true, false), (true, true), (false, false), (false, true)]
        {
            let what = format!("{how}, {is_the_cube}, {has_its_own}");
            let (mut file, cube) = cube();
            let to = unturned(&mut file, [100.0, 0.0, 0.0]);
            let one = refers(&mut file, how, if is_the_cube { cube } else { to });
            let own = has_its_own.then(|| file.block([0.0; 3], [10.0; 3]));
            let other = file.part("Other", &[&[one][..], own.as_slice()].concat());
            let root = file.part("Root", &[]);
            file.place(root, other, to);
            let read = try_read(&file.bytes());
            let read = read.unwrap_or_else(|error| panic!("{what}: {error}"));
            let there = [[5.0; 3], [105.0, 5.0, 5.0]];
            let there = if has_its_own { &there[..] } else { &there[..1] };
            let left = if is_the_cube { &[one][..] } else { &[] };
            stand_at(&read, there, left);
            // The use, the relationship that places it, and its transformation.
            let uses = StepUses {
                placed: if has_its_own { 3 } else { 0 },
                bare: if has_its_own { 0 } else { 3 },
                ..StepUses::default()
            };
            assert_eq!(read.uses, uses, "{what}");
        }
    }
}

#[test]
fn a_solid_whose_statement_is_a_mapped_item_too_is_named() {
    // Beside a cube: a block that's an item too, one that maps a shape with nothing in it, held by
    // a shape, by a drawing, or by nothing.
    for holder in ["SHAPE_REPRESENTATION", "DRAUGHTING_MODEL", ""] {
        let (mut file, _) = cube();
        let frame = unturned(&mut file, [0.0; 3]);
        let bare = file.representation("SHAPE_REPRESENTATION", &[]);
        let map = file.map(bare);
        let block = file.add(format!(
            "( BLOCK(#{frame},10.,10.,10.) GEOMETRIC_REPRESENTATION_ITEM() \
             MAPPED_ITEM(#{map},#{frame}) REPRESENTATION_ITEM('') )"
        ));
        if !holder.is_empty() {
            file.representation(holder, &[block]);
        }
        let read = try_read(&file.bytes()).unwrap_or_else(|error| panic!("{holder}: {error}"));
        stand_at(&read, &[[5.0; 3]], &[block]);
        assert!(unknown(&read).is_empty(), "{holder}: {read:?}");
    }
}

#[test]
fn a_solid_written_in_a_shapes_list_is_named_by_that_shape() {
    // Beside a cube, a part whose shape has a block written where a reference to one goes, which
    // isn't STEP, and which OCCT passes by.
    let (mut file, _) = cube();
    let at = unturned(&mut file, [0.0; 3]);
    let context = file.context();
    let shape = file.add(format!(
        "SHAPE_REPRESENTATION('',(BLOCK('',#{at},10.,10.,10.)),#{context})"
    ));
    file.product("Other", shape);
    stand_at(&try_read(&file.bytes()).unwrap(), &[[5.0; 3]], &[shape]);
}

#[test]
fn kinds_occt_has_no_name_for_are_a_note_and_never_a_fault() {
    // Beside a cube: what a tool's catalogue has, and a solid's kind misspelt, held by nothing,
    // each kind once with how many statements are of it. Not what a statement of a kind OCCT knows
    // has in it, nor a kind it knows only among others.
    let (mut file, _) = cube();
    let at = unturned(&mut file, [0.0; 3]);
    let known = [
        "DESCRIPTIVE_REPRESENTATION_ITEM('','XTEXT(1.)')".to_owned(),
        "MEASURE_REPRESENTATION_ITEM('',XCOUNT_MEASURE(4.),$)".to_owned(),
        format!(
            "( GEOMETRIC_REPRESENTATION_ITEM() REPOSITIONED_TESSELLATED_ITEM(#{at}) \
             REPRESENTATION_ITEM('') TESSELLATED_GEOMETRIC_SET(()) TESSELLATED_ITEM() )"
        ),
    ];
    for one in known {
        file.add(one);
    }
    let read = try_read(&file.bytes()).unwrap();
    stand_at(&read, &[[5.0; 3]], &[]);
    assert_eq!((read.unknown.total, unknown(&read)), (0, vec![]));
    for one in [
        format!("XBLOCK('',#{at},10.,10.,10.)"),
        "STRING_WITH_LANGUAGE('Drill',$)".to_owned(),
        "STRING_WITH_LANGUAGE('Bohrer',$)".to_owned(),
        format!(
            "( GEOMETRIC_REPRESENTATION_ITEM() REPRESENTATION_ITEM('') XBLOCK(#{at},1.,1.,1.) )"
        ),
        "LANGUAGE('en')".to_owned(),
    ] {
        file.add(one);
    }
    let read = try_read(&file.bytes()).unwrap();
    stand_at(&read, &[[5.0; 3]], &[]);
    let kinds = [("LANGUAGE", 1), ("STRING_WITH_LANGUAGE", 2), ("XBLOCK", 2)];
    assert_eq!(unknown(&read), kinds);
    assert_eq!((read.unknown.total, read.uses), (3, StepUses::default()));
    // More than are named, and one whose name is longer than is given.
    for n in 10..28 {
        file.add(format!("A_KIND_{n}('')"));
    }
    file.add(format!("A{}('')", "B".repeat(150)));
    let read = try_read(&file.bytes()).unwrap();
    stand_at(&read, &[[5.0; 3]], &[]);
    let all = unknown(&read);
    assert_eq!((read.unknown.total, all.len()), (22, 20));
    let long = format!("A{}", "B".repeat(99));
    assert_eq!((all[0], all[1]), ((long.as_str(), 1), ("A_KIND_10", 1)));
    assert_eq!((all[18], all[19]), (("A_KIND_27", 1), ("LANGUAGE", 1)));
}

#[test]
fn a_solid_that_occt_makes_nothing_of_is_named_whatever_holds_it() {
    // Beside a cube, a block, a rod, or a volume, held by nothing; a drawing, a presentation, or a
    // saved view; an item of several, a style, or a note that nothing holds; or a solid hollowed
    // out of it, which is one too.
    let held: [(&str, bool); 8] = [
        ("", false),
        ("DRAUGHTING_MODEL('',(@frame,@it),@context)", false),
        (
            "MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION('',(@it),@context)",
            false,
        ),
        (
            "( DRAUGHTING_MODEL() REPRESENTATION('Top',(@it),@context) SHAPE_REPRESENTATION() )",
            false,
        ),
        (
            "COMPOUND_REPRESENTATION_ITEM('',SET_REPRESENTATION_ITEM((@it)))",
            false,
        ),
        ("STYLED_ITEM('',(),@it)", false),
        ("TACTILE_NOTE('',@it)", false),
        ("SHELLED_SOLID('',(),@it,1.)", true),
    ];
    for solid in [
        "BLOCK('',@frame,10.,10.,10.)",
        "SWEPT_DISK_SOLID('',@line,5.,$,0.,100.)",
        "BLOCK_VOLUME('',@frame,10.,10.,10.)",
    ] {
        for (holder, is_one_too) in held {
            let (mut file, _) = cube();
            let frame = unturned(&mut file, [0.0; 3]);
            let line = file.line([0.0; 3], [100.0, 0.0, 0.0]);
            let context = file.context();
            let written = |entity: &str, it: Id| {
                [
                    ("@frame", frame),
                    ("@line", line),
                    ("@context", context),
                    ("@it", it),
                ]
                .into_iter()
                .fold(entity.to_owned(), |entity, (name, id)| {
                    entity.replace(name, &format!("#{id}"))
                })
            };
            let solid = file.add(written(solid, 0));
            let mut left = vec![solid];
            if !holder.is_empty() {
                let holder = file.add(written(holder, solid));
                left.extend(is_one_too.then_some(holder));
            }
            let read = try_read(&file.bytes());
            let read = read.unwrap_or_else(|error| panic!("{holder}: {error}"));
            stand_at(&read, &[[5.0; 3]], &left);
        }
    }
}

#[test]
fn a_solid_in_what_a_parts_shape_is_tied_to_is_named_though_that_is_no_shape() {
    // A cube's shape, tied to a representation that's no shape, or to one item of one made of
    // several, of a block, which OCCT makes nothing of, of a rod, which it doesn't know, or of a
    // block misspelt, whose kind is said.
    for kind in [
        "SHAPE_REPRESENTATION_RELATIONSHIP",
        "REPRESENTATION_RELATIONSHIP",
    ] {
        for (what, is_together) in [
            ("BLOCK", false),
            ("SWEPT_DISK_SOLID", false),
            ("XBLOCK", false),
            ("BLOCK", true),
            ("XBLOCK", true),
        ] {
            let (mut file, _) = cube();
            let shape = file.of_kind("ADVANCED_BREP_SHAPE_REPRESENTATION")[0];
            let solid = if what == "SWEPT_DISK_SOLID" {
                let along = file.line([0.0; 3], [100.0, 0.0, 0.0]);
                file.add(format!("{what}('',#{along},5.,$,0.,100.)"))
            } else {
                let at = unturned(&mut file, [0.0; 3]);
                file.add(format!("{what}('',#{at},10.,10.,10.)"))
            };
            let item = if is_together {
                file.add(format!(
                    "COMPOUND_REPRESENTATION_ITEM('',SET_REPRESENTATION_ITEM((#{solid})))"
                ))
            } else {
                solid
            };
            let other = file.representation("REPRESENTATION", &[item]);
            file.add(format!("{kind}('','',#{shape},#{other})"));
            let read = try_read(&file.bytes());
            let read = read.unwrap_or_else(|error| panic!("{kind}, {what}: {error}"));
            let left = if what == "XBLOCK" { &[][..] } else { &[solid] };
            stand_at(&read, &[[5.0; 3]], left);
            let kinds = if what == "BLOCK" {
                &[][..]
            } else {
                &[(what, 1)]
            };
            assert_eq!(unknown(&read), kinds, "{kind}");
        }
    }
}

#[test]
fn an_item_that_a_representation_of_another_kind_holds_is_no_drawings() {
    // A cube's shape mapped 100 along x, its own part beside it: by an item only a drawing holds,
    // which shows it, or by one that something else holds, which puts a cube there that OCCT
    // doesn't bring.
    for (kind, is_shown) in [
        ("DRAUGHTING_MODEL", true),
        (
            "MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION",
            true,
        ),
        ("REPRESENTATION", false),
        ("CONSTRUCTIVE_GEOMETRY_REPRESENTATION", false),
        ("CONNECTED_FACE_SHAPE_REPRESENTATION", false),
        ("DEFINITIONAL_REPRESENTATION", false),
    ] {
        let (mut file, _) = cube();
        let shape = file.of_kind("ADVANCED_BREP_SHAPE_REPRESENTATION")[0];
        let to = unturned(&mut file, [100.0, 0.0, 0.0]);
        let item = file.mapped(shape, to);
        file.representation(kind, &[item]);
        let read = try_read(&file.bytes());
        let read = read.unwrap_or_else(|error| panic!("{kind}: {error}"));
        let left = if is_shown { &[][..] } else { &[item] };
        stand_at(&read, &[[5.0; 3]], left);
    }
}

#[test]
fn a_unit_misspelt_is_refused_and_never_a_metre() {
    // OCCT takes a prefix or a name it doesn't know for none, and a unit of neither for a
    // metre: a cube of 10 mm a thousand times as wide.
    let in_millimetres = || cube().0;
    let in_inches = || {
        let mut file = StepText::in_units(Length::Converted("INCH", 25.4), Angle::Radian);
        let block = file.block([0.0; 3], [1.0; 3]);
        file.part("Block", &[block]);
        file
    };
    for (good, from, to) in [
        (in_millimetres(), ".MILLI.", ".MILI."),
        (in_millimetres(), ".METRE.", ".METER."),
        (in_inches(), ".METRE.", ".METER."),
        (in_inches(), ".MILLI.", ".MILI."),
    ] {
        assert_eq!(tally(&try_read(&good.bytes()).unwrap()), (1, 0));
        let id = good
            .ids()
            .find(|&id| good.entity(id).contains("LENGTH_UNIT") && good.entity(id).contains(from));
        let Some(id) = id else {
            panic!("no {from} in {}", good.text());
        };
        let mut file = good.clone();
        file.replace(id, good.entity(id).replace(from, to));
        let says = refused(&file.bytes());
        assert!(
            says.starts_with(&format!(
                "the STEP file's entity #{id} isn't written as its kind is ("
            )),
            "{to}: {says}"
        );
    }
}

#[test]
fn a_part_whose_shape_no_definition_states_is_refused_where_its_placed() {
    // The cube's definition of its shape, misspelt and left out, its uses still naming that
    // shape: OCCT then places the last thing it finds tied to it, once for both uses. And so
    // where it's stated of a property of the part that isn't its shape.
    for (good, uses) in [(used_cube(), 0), (twice_used_cube(), 1)] {
        let states = good.of_kind("SHAPE_DEFINITION_REPRESENTATION")[0];
        let use_of = good.of_kind("NEXT_ASSEMBLY_USAGE_OCCURRENCE")[uses];
        let says = format!(
            "the STEP file's use #{use_of} of a part places a shape that's no part's, or not a \
             part's alone, so what stands there isn't known"
        );
        for instead in [
            "SHAPE_DEFINITION_REPRESENTATON($,$)",
            "DIRECTION('',(0.,0.,1.))",
        ] {
            let mut file = good.clone();
            file.replace(states, instead);
            assert_eq!(refused(&file.bytes()), says);
        }
        let mut file = good.clone();
        let property = good.of_kind("PRODUCT_DEFINITION_SHAPE")[0];
        let other = good.entity(property).replace("PRODUCT_DEF", "PROPERTY_DEF");
        file.replace(property, other.replace("DEFINITION_SHAPE", "DEFINITION"));
        assert_eq!(refused(&file.bytes()), says);
    }
}

#[test]
fn a_shape_stated_to_be_an_aspects_itself_never_brings_the_worker_down() {
    // The cube's shape said to be an aspect's of the part's, with no property between, as the
    // schema lets it be: where OCCT comes to that before the part's own definition, as it looks
    // for whose shape a use places, it follows a property that isn't there. So too for a part of
    // nothing, and for the assembly's own shape.
    let says = |use_of: Id| {
        format!(
            "the STEP file's use #{use_of} of a part places a shape that's no part's, or not a \
             part's alone, so what stands there isn't known"
        )
    };
    let mut nothing = StepText::new();
    let block = nothing.block([0.0; 3], [10.0; 3]);
    let [part, root] = [(); 2].map(|()| nothing.part("Nothing", &[]));
    let to = unturned(&mut nothing, [0.0; 3]);
    nothing.place(root, part, to);
    nothing.part("Cube", &[block]);
    for (good, of_the_root, placed, is_of_nothing) in [
        (used_cube(), 0, [105.0, 5.0, 5.0], false),
        (used_cube(), 1, [105.0, 5.0, 5.0], false),
        (nothing, 0, [5.0; 3], true),
    ] {
        let states = good.of_kind("SHAPE_DEFINITION_REPRESENTATION")[of_the_root];
        let its_own = good.entity(states).to_owned();
        let of = good.of_kind("PRODUCT_DEFINITION_SHAPE")[of_the_root];
        let mut file = good.clone();
        let aspect = file.add(format!("SHAPE_ASPECT('','',#{of},.F.)"));
        let of_it = its_own.replace(&format!("(#{of},"), &format!("(#{aspect},"));
        assert_ne!(of_it, its_own);
        let mut after = file.clone();
        after.add(of_it.clone());
        stand_at(&try_read(&after.bytes()).unwrap(), &[placed], &[]);

        file.replace(states, of_it);
        file.add(its_own);
        let use_of = good.of_kind("NEXT_ASSEMBLY_USAGE_OCCURRENCE")[0];
        assert_eq!(refused(&file.bytes()), says(use_of));

        // OCCT looks for no shape by a use of another kind, here of a part of nothing.
        if is_of_nothing {
            let kind = "ASSEMBLY_COMPONENT_USAGE";
            let other = file
                .entity(use_of)
                .replace("NEXT_ASSEMBLY_USAGE_OCCURRENCE", kind);
            file.replace(use_of, other);
            stand_at(&try_read(&file.bytes()).unwrap(), &[placed], &[]);
        }
    }
}

#[test]
fn a_frame_that_doesnt_say_which_way_it_faces_is_refused_wherever_it_places_a_cube() {
    // Each frame's axis and reference direction, as written, and whether OCCT takes it as the
    // standard does: down z, OCCT's x is −x, so the cube would come turned half round.
    let at = [100.0, 0.0, 0.0];
    let up = "DIRECTION('',(0.,0.,1.))";
    let down = "DIRECTION('',(0.,0.,-1.))";
    let frames = [
        (Some(up), None, true),
        (None, None, true),
        (Some(down), None, false),
        (Some(up), Some(up), false),
        (Some(up), Some("DIRECTION('',(0.,0.,0.))"), false),
        (Some(up), Some("DIRECTION('',(1.,0.))"), false),
        (Some(up), Some("DIRECTION('',(1.E100,0.,0.))"), false),
        (
            Some("DIRECTION('',(0.,0.,0.))"),
            Some("DIRECTION('',(1.,0.,0.))"),
            false,
        ),
    ];
    for (axis, reference, taken) in frames {
        let frame = |file: &mut StepText, at: [f64; 3]| {
            let at = file.point(at);
            let [axis, reference] = [axis, reference].map(|along| match along {
                Some(along) => format!("#{}", file.add(along)),
                None => "$".to_owned(),
            });
            file.add(format!("AXIS2_PLACEMENT_3D('',#{at},{axis},{reference})"))
        };
        // Where a part is used, to it and from it; where a mapped item is, to it and from it;
        // an item of a part's shape, which OCCT moves the part by; and where a part is used
        // whose solid is apart from its shape.
        let mut files = Vec::new();
        for way in 0..5 + APART.len() {
            let (mut file, block) = cube();
            let held = file.of_kind("ADVANCED_BREP_SHAPE_REPRESENTATION")[0];
            let definition = file.of_kind("PRODUCT_DEFINITION(")[0];
            let context = file.context();
            let other = unturned(&mut file, [0.0; 3]);
            let told = frame(&mut file, at);
            let forward = way % 2 == 0;
            let (from, to) = if forward {
                (other, told)
            } else {
                (told, other)
            };
            match way {
                0 | 1 => {
                    let by = file.add(format!("ITEM_DEFINED_TRANSFORMATION('','',#{from},#{to})"));
                    let root = file.part("Root", &[]);
                    let shape = held;
                    file.place_by(root, Part { definition, shape }, by);
                }
                2 | 3 => {
                    let shape = file.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[block]);
                    let map = file.add(format!("REPRESENTATION_MAP(#{from},#{shape})"));
                    let item = file.add(format!("MAPPED_ITEM('',#{map},#{to})"));
                    file.replace(
                        held,
                        format!("SHAPE_REPRESENTATION('',(#{item}),#{context})"),
                    );
                }
                4 => file.replace(
                    held,
                    format!("ADVANCED_BREP_SHAPE_REPRESENTATION('',(#{told},#{block}),#{context})"),
                ),
                _ => {
                    file = StepText::new();
                    let block = file.block([0.0; 3], [10.0; 3]);
                    let part = part_apart(&mut file, APART[way - 5], &[block]);
                    let root = file.part("Root", &[]);
                    let to = frame(&mut file, at);
                    file.place(root, part, to);
                    files.push((file, to, [105.0, 5.0, 5.0]));
                    continue;
                }
            }
            let x = if forward { 105.0 } else { -95.0 };
            files.push((file, told, [x, 5.0, 5.0]));
        }
        for (way, (file, frame, center)) in files.into_iter().enumerate() {
            let what = format!("{axis:?} {reference:?}, way {way}");
            if taken {
                let (_, stands) = one(&try_read(&file.bytes()).unwrap());
                assert!(
                    zip(stands, center).all(|(at, to)| (at - to).abs() < 1e-9),
                    "{what}: {stands:?}"
                );
            } else {
                assert_eq!(
                    refused(&file.bytes()),
                    format!(
                        "the STEP file's placement #{frame} doesn't say which way each of its \
                         axes points, so what it places could come turned or mirrored"
                    ),
                    "{what}"
                );
            }
        }
    }
}

#[test]
fn a_placement_by_what_is_no_frame_is_refused_naming_it() {
    // The cube's shell where a frame is: from it, and to it, in the transformation a part is
    // placed by, and in a map and the item that maps it.
    let (used, mapped) = (used_cube(), mapped_cube());
    for (good, kind, placement) in [
        (&used, "ITEM_DEFINED_TRANSFORMATION", "( REPRESENTATION_RE"),
        (&mapped, "REPRESENTATION_MAP", "MAPPED_ITEM"),
        (&mapped, "MAPPED_ITEM", "MAPPED_ITEM"),
    ] {
        let shell = good.of_kind("CLOSED_SHELL")[0];
        let (id, placement) = (good.of_kind(kind)[0], good.of_kind(placement)[0]);
        let frames: Vec<Id> = good.of_kind("AXIS2_PLACEMENT_3D");
        let entity = good.entity(id).to_owned();
        let mut changed = 0;
        for frame in frames {
            let other = entity.replace(&format!("#{frame}"), &format!("#{shell}"));
            if other == entity {
                continue;
            }
            changed += 1;
            let mut file = good.clone();
            file.replace(id, other.clone());
            assert_eq!(
                refused(&file.bytes()),
                format!(
                    "the STEP file's placement #{placement} gives no two frames of the shapes it's \
                     between to place by, nor an operator from its shape's own origin, so where it \
                     puts a part isn't known"
                ),
                "{other}"
            );
        }
        assert_eq!(changed, if kind.starts_with("ITEM") { 2 } else { 1 });
    }
    // And a map's, from the shell to an operator, which would place the cube by itself.
    let mut file = mapped;
    let (map, item) = (
        file.of_kind("REPRESENTATION_MAP")[0],
        file.of_kind("MAPPED_ITEM")[0],
    );
    let (_, shape) = file.entity(map).rsplit_once(",#").unwrap();
    let from_the_shell = format!(
        "REPRESENTATION_MAP(#{},#{shape}",
        file.of_kind("CLOSED_SHELL")[0]
    );
    file.replace(map, from_the_shell);
    let by = file.operator([100.0, 0.0, 0.0], 1.0, [None; 3]);
    file.replace(item, format!("MAPPED_ITEM('',#{map},#{by})"));
    let says = refused(&file.bytes());
    assert!(
        says.starts_with(&format!(
            "the STEP file's placement #{item} gives no two frames of the shapes it's between to place by"
        )),
        "{says}"
    );
}

#[test]
fn a_map_from_a_frame_of_its_own_by_an_operator_is_refused_naming_its_item() {
    // The cube is moved from 10 along x to where an operator puts it. OCCT makes nothing of the
    // 10, and what the standard has the two mean together isn't settled.
    let from = |x: f64| {
        let mut file = StepText::new();
        let block = file.block([0.0; 3], [10.0; 3]);
        let shape = file.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[block]);
        let origin = unturned(&mut file, [x, 0.0, 0.0]);
        let map = file.add(format!("REPRESENTATION_MAP(#{origin},#{shape})"));
        let by = file.operator([100.0, 0.0, 0.0], 1.0, [None; 3]);
        let item = file.add(format!("MAPPED_ITEM('',#{map},#{by})"));
        let holder = file.representation("SHAPE_REPRESENTATION", &[item]);
        file.product("Mapped", holder);
        (file.bytes(), item)
    };
    stand_at(&try_read(&from(0.0).0).unwrap(), &[[105.0, 5.0, 5.0]], &[]);
    let (file, item) = from(10.0);
    assert_eq!(
        refused(&file),
        format!(
            "the STEP file's placement #{item} gives no two frames of the shapes it's between to place by, nor an operator \
             from its shape's own origin, so where it puts a part isn't known"
        )
    );
}

/// A cube moved from a frame 10 along x to one 100 along it whose own x is `to_x`, by its part's
/// use or by a mapped item, as `how` says; and its entity.
fn from_frame_to_frame(how: &str, to_x: [f64; 3]) -> (Vec<u8>, Id) {
    let mut file = StepText::new();
    let block = file.block([0.0; 3], [10.0; 3]);
    let part = file.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[block]);
    let from = unturned(&mut file, [10.0, 0.0, 0.0]);
    let to = file.placement([100.0, 0.0, 0.0], Z, to_x);
    if how == "a use" {
        let definition = file.product("Cube", part);
        let root = file.part("Root", &[]);
        let by = file.add(format!("ITEM_DEFINED_TRANSFORMATION('','',#{from},#{to})"));
        let shape = part;
        file.place_by(root, Part { definition, shape }, by);
    } else {
        let map = file.add(format!("REPRESENTATION_MAP(#{from},#{part})"));
        let item = file.add(format!("MAPPED_ITEM('',#{map},#{to})"));
        let holder = file.representation("SHAPE_REPRESENTATION", &[item]);
        file.product("Mapped", holder);
    }
    (file.bytes(), block)
}

#[test]
fn a_part_from_a_frame_off_the_worlds_to_one_thats_turned_is_refused_where_occt_misplaces_it() {
    // In the first frame the cube's centre is at (−5, 5, 5). Unturned, that's at (95, 5, 5).
    // Turned a quarter about z, x is along y and y along −x, so it's at (95, −5, 5), the
    // origin moved by (100, −10, 0). OCCT moves the cube to the one frame before it's turned
    // from the other: to (85, 5, 5), by (90, 0, 0).
    for how in ["a use", "a map"] {
        let (moved, _) = from_frame_to_frame(how, X);
        stand_at(&try_read(&moved).unwrap(), &[[95.0, 5.0, 5.0]], &[]);
        let (turned, block) = from_frame_to_frame(how, Y);
        let says = misplaced(block, [90, 0, 0], [100, -10, 0]);
        assert_eq!(refused(&turned), says, "{how}");
    }
}

#[test]
fn frames_given_the_other_way_round_are_told_by_whose_items_they_are() {
    // The assembly's frame, 100 along x, is given first, and the part's second. Where the part's
    // shape lists the part's and the assembly's its own, that says which is which. Where only
    // one is listed so, the relationship gives a shape a frame of the other's alone, and is
    // refused: OCCT and FreeCAD would take the frames as they're given. Where no shape lists
    // either, or each lists both, nothing says they're the other way round, so they're taken as
    // they're given, and the cube goes the other way, as OCCT and FreeCAD have it.
    for (parts, assemblys, x) in [
        (&["part's"][..], &["assembly's"][..], Some(105.0)),
        (&["part's"], &[], None),
        (&[], &["assembly's"], None),
        (&[], &[], Some(-95.0)),
        (
            &["part's", "assembly's"],
            &["part's", "assembly's"],
            Some(-95.0),
        ),
    ] {
        let (mut file, _) = cube();
        let shape = file.of_kind("ADVANCED_BREP_SHAPE_REPRESENTATION")[0];
        let definition = file.of_kind("PRODUCT_DEFINITION(")[0];
        let root = file.part("Root", &[]);
        let [from, to] = [0.0, 100.0].map(|x| unturned(&mut file, [x, 0.0, 0.0]));
        for (of, lists) in [(shape, parts), (root.shape, assemblys)] {
            for &whose in lists {
                let frame = if whose == "part's" { from } else { to };
                list_too(&mut file, of, frame);
            }
        }
        let by = file.add(format!("ITEM_DEFINED_TRANSFORMATION('','',#{to},#{from})"));
        file.place_by(root, Part { definition, shape }, by);
        match x {
            Some(x) => stand_at(&try_read(&file.bytes()).unwrap(), &[[x, 5.0, 5.0]], &[]),
            None => assert_eq!(refused(&file.bytes()), others_frame(&file)),
        }
    }
}

#[test]
fn a_mapped_items_frames_are_never_taken_the_other_way_round_in_silence() {
    // A cube mapped from its own origin to 100 along x. Whose frame is which the map and the item
    // say themselves. But where the cube's shape lists the one it's put at, and the shape that
    // holds it the one it's put from, OCCT takes them the other way round, and puts it 100 back.
    for is_crossed in [false, true] {
        let mut file = StepText::new();
        let block = file.block([0.0; 3], [10.0; 3]);
        let [from, to] = [0.0, 100.0].map(|x| unturned(&mut file, [x, 0.0, 0.0]));
        let its = if is_crossed { to } else { from };
        let shape = file.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[its, block]);
        let map = file.add(format!("REPRESENTATION_MAP(#{from},#{shape})"));
        let item = file.item(map, to);
        file.part("Mapped", &[from, item]);
        if is_crossed {
            let says = misplaced(block, [-100, 0, 0], [100, 0, 0]);
            assert_eq!(refused(&file.bytes()), says);
        } else {
            stand_at(&try_read(&file.bytes()).unwrap(), &[[105.0, 5.0, 5.0]], &[]);
        }
    }
}

/// What refuses a file whose first place goes by a frame that only other shapes list.
fn others_frame(file: &StepText) -> String {
    let tie = file.of_kind("( REPRESENTATION_RELATIONSHIP")[0];
    format!(
        "the STEP file's placement #{tie} gives no two frames of the shapes it's between to place \
         by, nor an operator from its shape's own origin, so where it puts a part isn't known"
    )
}

#[test]
fn a_drawing_that_maps_the_shape_its_tied_to_holds_itself_if_its_a_shape() {
    // OCCT brings the drawing with the shape, and the shape with the drawing, until its stack
    // is gone; but goes into no drawing that isn't a shape itself, as a saved view's model
    // isn't.
    let drawn = |kind: &str| {
        let (mut file, _) = cube();
        let shape = file.of_kind("ADVANCED_BREP_SHAPE_REPRESENTATION")[0];
        let to = unturned(&mut file, [0.0; 3]);
        let item = file.mapped(shape, to);
        let drawing = file.representation(kind, &[item]);
        file.tie(DRAWINGS_TIE, drawing, shape);
        (file.bytes(), drawing)
    };
    let (file, drawing) = drawn("SHAPE_REPRESENTATION");
    assert_eq!(
        refused(&file),
        format!("the STEP file's assembly holds itself, at #{drawing}")
    );
    stand_at(
        &try_read(&drawn("DRAUGHTING_MODEL").0).unwrap(),
        &[[5.0; 3]],
        &[],
    );
}

/// `child` placed in `parent` 100 along x, by a relationship that names their shapes the other
/// way round, `shapes` those it names.
fn placed_backwards(file: &mut StepText, parent: Part, child: Part, shapes: [Id; 2]) -> Id {
    let (to, from) = (unturned(file, [100.0, 0.0, 0.0]), unturned(file, [0.0; 3]));
    let by = file.add(format!("ITEM_DEFINED_TRANSFORMATION('','',#{to},#{from})"));
    let used = file.use_unplaced(parent, child);
    let property = file.add(format!("PRODUCT_DEFINITION_SHAPE('','',#{used})"));
    let [first, second] = shapes;
    let related = file.add(format!(
        "( REPRESENTATION_RELATIONSHIP('','',#{first},#{second}) \
         REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{by}) \
         SHAPE_REPRESENTATION_RELATIONSHIP() )"
    ));
    file.add(format!(
        "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{related},#{property})"
    ));
    used
}

#[test]
fn a_part_placed_backwards_is_where_its_assembly_puts_it() {
    // The assembly's shape first: OCCT turns the placement round. And so where the cube's shape
    // is two parts', of which the relationship finds the first and the assembly uses the
    // second.
    for shared in [false, true] {
        let mut file = StepText::new();
        let block = file.block([0.0; 3], [10.0; 3]);
        let mut part = file.part("Cube", &[block]);
        if shared {
            part.definition = file.product("Same cube", part.shape);
        }
        let root = file.part("Root", &[]);
        placed_backwards(&mut file, root, part, [root.shape, part.shape]);
        let read = try_read(&file.bytes()).unwrap();
        // The other part of that shape is in no assembly, so it stands by itself.
        let placed: &[[f64; 3]] = &[[105.0, 5.0, 5.0], [5.0; 3]];
        let mut stands = stand(&read);
        stands.sort_by(|a, b| b[0].total_cmp(&a[0]));
        assert_eq!(stands.len(), if shared { 2 } else { 1 }, "{stands:?}");
        for (at, to) in zip(stands, placed) {
            assert!(
                zip(at, *to).all(|(at, to)| (at - to).abs() < 1e-9),
                "{at:?}"
            );
        }
    }
}

#[test]
fn a_use_whose_place_is_its_own_assemblys_holds_itself() {
    // The use says the cube, and its relationship the assembly's own shape, twice: OCCT places
    // the assembly in itself.
    let (mut file, _) = cube();
    let shape = file.of_kind("ADVANCED_BREP_SHAPE_REPRESENTATION")[0];
    let definition = file.of_kind("PRODUCT_DEFINITION(")[0];
    let root = file.part("Root", &[]);
    placed_backwards(&mut file, root, Part { definition, shape }, [root.shape; 2]);
    assert_eq!(
        refused(&file.bytes()),
        format!(
            "the STEP file's assembly holds itself, at #{}",
            root.definition
        )
    );
}

#[test]
fn what_no_solid_rests_on_is_no_reason_to_refuse_a_file() {
    // Beside a cube used 100 along x, what OCCT can't take and good files hold: measures in
    // units it doesn't know, one with a qualifier, a drawing's text, a representation of a
    // kind it doesn't know, stated to be the cube's shape and tied to it, one of an item it
    // doesn't know, a curve cut short in a sketch, and a context that lists another unit. And
    // what says more of a place or a shape the file gives, and gives no other: a use of a use,
    // a camera's map and an image by one of a kind OCCT doesn't know, a map for how it looks,
    // the cube listed in inches in no part, and entities OCCT doesn't know, one of them a view's.
    // Some say where a shape goes, and nothing goes by them, so each is named.
    let good = used_cube();
    let shape = good.of_kind("SHAPE_REPRESENTATION(")[0];
    let held = good.of_kind("ADVANCED_BREP_SHAPE_REPRESENTATION")[0];
    let of = good.of_kind("PRODUCT_DEFINITION_SHAPE")[0];
    let millimetre = good.of_kind("( LENGTH_UNIT()")[0];
    let block = good.of_kind("MANIFOLD_SOLID_BREP")[0];
    let shell = good.of_kind("CLOSED_SHELL")[0];
    let used = good.of_kind("NEXT_ASSEMBLY_USAGE_OCCURRENCE")[0];
    let [part, root] = good.of_kind("PRODUCT_DEFINITION(")[..] else {
        panic!("the part and its assembly alone");
    };
    let context = good.context();
    let additions: [(&str, &[&str], &[usize]); 27] = [
        (
            "a pressure and a count",
            &[
                "( DERIVED_PRESSURE_UNIT() NAMED_UNIT(*) SI_UNIT($,.PASCAL.) )",
                "MEASURE_WITH_UNIT(PRESSURE_MEASURE(5.),@0)",
                "MEASURE_WITH_UNIT(COUNT_MEASURE(4.),$)",
            ],
            &[],
        ),
        (
            "a qualified measure",
            &[
                "TYPE_OF_QUALIFIER('nominal')",
                "( LENGTH_MEASURE_WITH_UNIT() MEASURE_REPRESENTATION_ITEM() \
                 MEASURE_WITH_UNIT(LENGTH_MEASURE(5.),@mm) QUALIFIED_REPRESENTATION_ITEM((@0)) \
                 REPRESENTATION_ITEM('') )",
            ],
            &[],
        ),
        (
            "a drawing's text",
            &[
                "TEXT_SHAPE('',(),@context)",
                "REPRESENTATION_MAP(@frame,@0)",
                "ANNOTATION_TEXT('',@1,@frame)",
            ],
            &[],
        ),
        (
            "a shape of another kind",
            &[
                "TACTILE_SHAPE_REPRESENTATION('',(),@context)",
                "SHAPE_DEFINITION_REPRESENTATION(@of,@0)",
                "SHAPE_REPRESENTATION_RELATIONSHIP('','',@shape,@0)",
            ],
            &[2],
        ),
        (
            "an item of another kind",
            &[
                "TACTILE_ITEM('')",
                "SHAPE_REPRESENTATION('',(@0),@context)",
                "SHAPE_REPRESENTATION_RELATIONSHIP('','',@shape,@1)",
            ],
            &[],
        ),
        (
            "a curve cut short",
            &["LINE('',$,$)", "GEOMETRIC_CURVE_SET('',(@0))"],
            &[],
        ),
        (
            "a view by a frame down z",
            &[
                "CARTESIAN_POINT('',(0.,0.))",
                "DIRECTION('',(0.,0.,-1.))",
                "AXIS2_PLACEMENT_3D('',@0,@1,$)",
                "SHAPE_REPRESENTATION('',(@2),@context)",
                "REPRESENTATION_MAP(@2,@3)",
                "MAPPED_ITEM('',@4,@2)",
                "DRAUGHTING_MODEL('',(@5),@context)",
            ],
            &[],
        ),
        (
            "a view of the cube's shape by a frame down z",
            &[
                "CARTESIAN_POINT('',(0.,0.,$))",
                "DIRECTION('',(0.,0.,-1.))",
                "AXIS2_PLACEMENT_3D('',@0,@1,$)",
                "REPRESENTATION_MAP(@frame,@held)",
                "MAPPED_ITEM('',@3,@2)",
                "DRAUGHTING_MODEL('',(@4),@context)",
            ],
            &[],
        ),
        (
            "a view that's a shape too, which OCCT doesn't know",
            &[
                "REPRESENTATION_MAP(@frame,@held)",
                "MAPPED_ITEM('',@0,@frame)",
                "( DRAUGHTING_MODEL() REPRESENTATION('Top',(@1),@context) \
                 SHAPE_REPRESENTATION() TESSELLATED_SHAPE_REPRESENTATION() )",
            ],
            &[],
        ),
        (
            "a unit of another kind, and a whole number with a point",
            &[
                "( NAMED_UNIT(*) SCENT_UNIT() )",
                "( GEOMETRIC_REPRESENTATION_CONTEXT(3.) \
                 GLOBAL_UNIT_ASSIGNED_CONTEXT((@mm,@0)) REPRESENTATION_CONTEXT('','') )",
                "@context",
            ],
            &[],
        ),
        (
            "a use that says more of another, and not where",
            &["SPECIFIED_HIGHER_USAGE_OCCURRENCE('','','',@root,@part,$,@use,@use)"],
            &[],
        ),
        (
            "a symbol in a drawing",
            &[
                "SYMBOL_REPRESENTATION('',(@frame),@context)",
                "SYMBOL_REPRESENTATION_MAP(@frame,@0)",
                "( ANNOTATION_SYMBOL() GEOMETRIC_REPRESENTATION_ITEM() MAPPED_ITEM(@1,@frame) \
                 REPRESENTATION_ITEM('') )",
                "MAPPED_ITEM('',@1,@frame)",
                "DRAUGHTING_MODEL('',(@2,@3),@context)",
            ],
            &[],
        ),
        (
            "symbols nothing holds",
            &[
                "SYMBOL_REPRESENTATION('',(@frame),@context)",
                "SYMBOL_REPRESENTATION_MAP(@frame,@0)",
                "( ANNOTATION_SYMBOL() GEOMETRIC_REPRESENTATION_ITEM() MAPPED_ITEM(@1,@frame) \
                 REPRESENTATION_ITEM('') )",
                "MAPPED_ITEM('',@1,@frame)",
            ],
            &[2, 3],
        ),
        (
            "a drawing tied to the cube's shape as a shape is",
            &[
                "DRAUGHTING_MODEL('',(@frame),@context)",
                "SHAPE_REPRESENTATION_RELATIONSHIP('','',@held,@0)",
            ],
            &[],
        ),
        (
            "a tie of the cube's shape to one of nothing, misspelt, and one of two of nothing",
            &[
                "SHAPE_REPRESENTATION('',(@frame),@context)",
                "XSHAPE_REPRESENTATION_RELATIONSHIP('','',@held,@0)",
                "SHAPE_REPRESENTATION('',(@frame),@context)",
                "XSHAPE_REPRESENTATION_RELATIONSHIP('','',@0,@2)",
            ],
            &[1],
        ),
        (
            "a transformation nothing goes by, and one that a drawing's note does",
            &[
                "ITEM_DEFINED_TRANSFORMATION('','',@frame,@frame)",
                "ITEM_DEFINED_TRANSFORMATION('','',@frame,@frame)",
                "TACTILE_NOTE('',@1)",
                "DRAUGHTING_MODEL('',(@2),@context)",
            ],
            &[0],
        ),
        (
            "a tie of the part's shape to nothing, and one cut short",
            &[
                "SHAPE_REPRESENTATION_RELATIONSHIP('','',@shape,$)",
                "SHAPE_REPRESENTATION_RELATIONSHIP('','',@shape)",
            ],
            &[0, 1],
        ),
        (
            "a drawing's tie cut short",
            &["MECHANICAL_DESIGN_AND_DRAUGHTING_RELATIONSHIP('','',@shape)"],
            &[],
        ),
        (
            "a camera's map of the cube's shape",
            &["CAMERA_USAGE(@frame,@held)"],
            &[],
        ),
        (
            "a camera's image of the cube's shape, of another kind",
            &[
                "CAMERA_USAGE(@frame,@held)",
                "TACTILE_CAMERA_IMAGE('',@0,@frame)",
            ],
            &[],
        ),
        (
            "a sheet in inches that lists the cube",
            &[
                "LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),@mm)",
                "( CONVERSION_BASED_UNIT('INCH',@0) LENGTH_UNIT() NAMED_UNIT(*) )",
                "( GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNIT_ASSIGNED_CONTEXT((@1)) \
                 REPRESENTATION_CONTEXT('','') )",
                "SHAPE_REPRESENTATION('',(@block),@2)",
            ],
            &[],
        ),
        (
            "how a mapping of the cube's shape looks",
            &[
                "REPRESENTATION_MAP(@frame,@held)",
                "MAPPED_ITEM('',@0,@frame)",
                "PRESENTATION_STYLE_ASSIGNMENT((NULL_STYLE(.NULL.)))",
                "STYLED_ITEM('',(@2),@1)",
            ],
            &[1],
        ),
        (
            "an entity of another kind of the cube's shell",
            &["TACTILE_SHELL('',@shell)"],
            &[],
        ),
        (
            "a view of the cube's shape by an item of another kind",
            &[
                "REPRESENTATION_MAP(@frame,@held)",
                "TACTILE_MAPPED_ITEM('',@0,@frame)",
                "DRAUGHTING_MODEL('',(@1),@context)",
            ],
            &[],
        ),
        (
            "a view of the cube's shape with a note of another kind on it",
            &[
                "REPRESENTATION_MAP(@frame,@held)",
                "MAPPED_ITEM('',@0,@frame)",
                "DRAUGHTING_MODEL('',(@1),@context)",
                "TACTILE_NOTE('',@1)",
            ],
            &[],
        ),
        (
            "both",
            &[
                "REPRESENTATION_MAP(@frame,@held)",
                "TACTILE_MAPPED_ITEM('',@0,@frame)",
                "DRAUGHTING_MODEL('',(@1),@context)",
                "TACTILE_NOTE('',@1)",
            ],
            &[],
        ),
        (
            "a view by an item of another kind and a frame down z, a shape too",
            &[
                "CARTESIAN_POINT('',(0.,0.,$))",
                "DIRECTION('',(0.,0.,-1.))",
                "AXIS2_PLACEMENT_3D('',@0,@1,$)",
                "REPRESENTATION_MAP(@frame,@held)",
                "TACTILE_MAPPED_ITEM('',@3,@2)",
                "( DRAUGHTING_MODEL() REPRESENTATION('Top',(@4),@context) \
                 SHAPE_REPRESENTATION() TESSELLATED_SHAPE_REPRESENTATION() )",
            ],
            &[],
        ),
    ];
    for (what, entities, left) in additions {
        let mut file = good.clone();
        let frame = unturned(&mut file, [0.0; 3]);
        let mut added: Vec<Id> = Vec::new();
        for entity in entities {
            // The context the shapes are read in, made the last added.
            if *entity == "@context" {
                let last = file.entity(added[1]).to_owned();
                file.replace(context, last);
                continue;
            }
            let mut entity = (*entity).to_owned();
            for (name, id) in [
                ("@frame", frame),
                ("@context", context),
                ("@shape", shape),
                ("@held", held),
                ("@block", block),
                ("@mm", millimetre),
                ("@of", of),
                ("@shell", shell),
                ("@use", used),
                ("@part", part),
                ("@root", root),
            ] {
                entity = entity.replace(name, &format!("#{id}"));
            }
            for (n, id) in added.iter().enumerate() {
                entity = entity.replace(&format!("@{n}"), &format!("#{id}"));
            }
            added.push(file.add(entity));
        }
        let read = try_read(&file.bytes());
        let read = read.unwrap_or_else(|error| panic!("{what}: {error}"));
        assert!(is_there(&read, &[[105.0, 5.0, 5.0]]), "{what}: {read:?}");
        let left: Vec<Id> = left.iter().map(|&n| added[n]).collect();
        assert_eq!(read.left_out.first, left, "{what}");
    }
    // And a part of nothing, used by the place of a shape that's no part's.
    let mut file = good;
    let [root, empty] = ["Another root", "Nothing"].map(|name| file.part(name, &[]));
    let shape = file.representation("SHAPE_REPRESENTATION", &[]);
    let to = unturned(&mut file, [0.0; 3]);
    file.place(root, Part { shape, ..empty }, to);
    stand_at(&try_read(&file.bytes()).unwrap(), &[[105.0, 5.0, 5.0]], &[]);
}

/// What refuses a solid that came moved by `came`, in mm along each axis, which the file puts
/// nowhere.
fn nowhere(solid: Id, came: [i32; 3]) -> String {
    let [x, y, z] = came;
    format!(
        "the STEP file's solid #{solid} was read moved by ({x}, {y}, {z}) mm, and the file \
         doesn't say where it stands"
    )
}

/// What refuses a solid that came moved by `came`, which the file moves by `put`, in mm along
/// each axis.
fn misplaced(solid: Id, came: [i32; 3], put: [i32; 3]) -> String {
    let [came, put] = [came, put].map(|[x, y, z]| format!("({x}, {y}, {z}) mm"));
    format!(
        "the STEP file's solid #{solid} was read moved by {came}, and by the file's placements \
         and frames it's moved by {put}, or turned another way"
    )
}

#[test]
fn a_use_given_another_kind_or_place_never_puts_a_part_elsewhere_in_silence() {
    // A kind of use OCCT doesn't go by, the last two with nowhere to name its designator: the
    // part is then one nothing uses, and stands where it was drawn.
    for (kind, ends) in [
        ("ASSEMBLY_COMPONENT_USAGE", ",$)"),
        ("PRODUCT_DEFINITION_USAGE", ")"),
        ("PRODUCT_DEFINITION_RELATIONSHIP", ")"),
    ] {
        let mut other = used_cube();
        let used = other.of_kind("NEXT_ASSEMBLY_USAGE_OCCURRENCE")[0];
        let by_another = other
            .entity(used)
            .replace("NEXT_ASSEMBLY_USAGE_OCCURRENCE", kind)
            .replace(",$)", ends);
        other.replace(used, by_another);
        let solid = other.of_kind("MANIFOLD_SOLID_BREP")[0];
        let says = misplaced(solid, [0; 3], [100, 0, 0]);
        assert_eq!(refused(&other.bytes()), says, "{kind}");
    }

    // A part of nothing, used 100 along x by one with a solid of its own, is nothing there.
    let mut empty = StepText::new();
    let block = empty.block([0.0; 3], [10.0; 3]);
    let [root, nothing] = [&[block][..], &[]].map(|items| empty.part("Part", items));
    let mut unowned = empty.clone();
    let to = unturned(&mut empty, [100.0, 0.0, 0.0]);
    empty.place(root, nothing, to);
    stand_at(&try_read(&empty.bytes()).unwrap(), &[[5.0; 3]], &[]);

    // Its place stated of a shape that's no part's: OCCT then takes what that place ties, both
    // shapes, and puts the first part's solid there as well.
    let shape = unowned.representation("SHAPE_REPRESENTATION", &[]);
    let to = unturned(&mut unowned, [100.0, 0.0, 0.0]);
    unowned.place(root, Part { shape, ..nothing }, to);
    let says = misplaced(block, [100, 0, 0], [0; 3]);
    assert_eq!(refused(&unowned.bytes()), says);

    // Two parts used, 100 and 300 along x, and the second's place then said of the first's
    // use: OCCT puts the first there, and the second nowhere.
    let mut file = StepText::new();
    let blocks = [(); 2].map(|()| file.block([0.0; 3], [10.0; 3]));
    let parts = blocks.map(|block| file.part("Part", &[block]));
    let root = file.part("Root", &[]);
    let [_, used] = [0, 1].map(|n| {
        let to = unturned(&mut file, [[100.0, 300.0][n], 0.0, 0.0]);
        file.place(root, parts[n], to)
    });
    stand_at(
        &try_read(&file.bytes()).unwrap(),
        &[[105.0, 5.0, 5.0], [305.0, 5.0, 5.0]],
        &[],
    );
    let places = file.of_kind("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION");
    let use_of = |place: Id| file.entity(place).rsplit_once(',').unwrap().1.to_owned();
    let [first, second] = [0, 1].map(|n| use_of(places[n]));
    let swapped = file.entity(places[1]).replace(&second, &first);
    file.replace(places[1], swapped);
    // The first cube isn't at 100, and the second's use has no place.
    stand_at(
        &try_read(&file.bytes()).unwrap(),
        &[[305.0, 5.0, 5.0]],
        &[blocks[0], used],
    );
}

#[test]
fn a_use_whose_place_is_in_another_assembly_than_its_own_is_refused() {
    // The second of two uses said to be in the root, its place still in the pair, 100 along x:
    // OCCT puts the part in the root, by the place it has in the pair.
    let good = twice_used_cube();
    let used = good.of_kind("NEXT_ASSEMBLY_USAGE_OCCURRENCE")[2];
    let [_, pair, root] = good.of_kind("PRODUCT_DEFINITION(")[..] else {
        panic!("the cube, the pair, and the root");
    };
    let solid = good.of_kind("MANIFOLD_SOLID_BREP")[0];
    let mut file = good.clone();
    let in_the_root = good
        .entity(used)
        .replace(&format!("#{pair},"), &format!("#{root},"));
    file.replace(used, in_the_root);
    let says = misplaced(solid, [0, 20, 0], [100, 0, 0]);
    assert_eq!(refused(&file.bytes()), says);

    // A cube used 100 along x, its place in the shape of another part, in one tied to it, in the
    // cube's own, or in one that's no part's; and in one of an aspect of the assembly's, or tied
    // to the assembly's own.
    type Shape = fn(&mut StepText, [Part; 2]) -> Id;
    let shapes: [(&str, Shape); 6] = [
        ("another's", |file, _| file.part("Other", &[]).shape),
        ("tied to another's", |file, _| {
            let other = file.part("Other", &[]).shape;
            let shape = file.representation("SHAPE_REPRESENTATION", &[]);
            file.tie(TIE, other, shape);
            shape
        }),
        ("its own", |_, [cube, _]| cube.shape),
        ("no part's", |file, _| {
            file.representation("SHAPE_REPRESENTATION", &[])
        }),
        ("an aspect's", |file, [_, root]| {
            let shape = file.representation("SHAPE_REPRESENTATION", &[]);
            of_an_aspect(file, root.definition, shape);
            shape
        }),
        ("tied to its assembly's", |file, [_, root]| {
            let shape = file.representation("SHAPE_REPRESENTATION", &[]);
            file.tie(TIE, root.shape, shape);
            shape
        }),
    ];
    for (n, (whose, shape)) in shapes.into_iter().enumerate() {
        for is_moved in [true, false] {
            let mut file = StepText::new();
            let block = file.block([0.0; 3], [10.0; 3]);
            let [cube, root] = [&[block][..], &[]].map(|items| file.part("Part", items));
            let shape = shape(&mut file, [cube, root]);
            let to = unturned(&mut file, [100.0, 0.0, 0.0]);
            file.place(root, Part { shape, ..cube }, to);
            let tie = *file
                .of_kind("( REPRESENTATION_RELATIONSHIP")
                .last()
                .unwrap();
            // As `place` has it, but for its second shape.
            let ties = file.entity(tie).to_owned();
            let between = |first: Id, second: Id| format!("#{first},#{second})");
            let mut said = ties.replace(&between(shape, root.shape), &between(cube.shape, shape));
            assert_ne!(said, ties);
            if !is_moved {
                let ends = between(cube.shape, shape);
                said = format!("SHAPE_REPRESENTATION_RELATIONSHIP('','',{ends}");
            }
            file.replace(tie, said);
            // OCCT places it all the same; by a relationship that moves nothing, where it was
            // drawn, which is where another part's shape it's tied to has it too, and nothing goes
            // by the transformation then.
            let use_of = file.of_kind("NEXT_ASSEMBLY_USAGE_OCCURRENCE")[0];
            let by = file.of_kind("ITEM_DEFINED_TRANSFORMATION")[0];
            if n < 4 && (is_moved || n != 0) {
                // (It takes the cube's own shape for its part's end at the second, so backwards.)
                let to = if n == 2 { -100 } else { 100 };
                let says = nowhere(block, [if is_moved { to } else { 0 }, 0, 0]);
                assert_eq!(refused(&file.bytes()), says, "{whose}, {is_moved}");
            } else {
                let read = try_read(&file.bytes());
                let read = read.unwrap_or_else(|error| panic!("{whose}, {is_moved}: {error}"));
                let x = if is_moved { 105.0 } else { 5.0 };
                let left = [(by, !is_moved), (use_of, n < 4)];
                let left = left
                    .iter()
                    .filter(|(_, is_left)| *is_left)
                    .map(|&(id, _)| id);
                stand_at(&read, &[[x, 5.0, 5.0]], &left.collect::<Vec<_>>());
            }
        }
    }
}

#[test]
fn a_use_in_an_assembly_with_no_shape_is_placed_where_it_says() {
    // Its place is in a shape that's no part's, and nothing says otherwise.
    let mut file = used_cube();
    let [_, root] = file.of_kind("SHAPE_DEFINITION_REPRESENTATION")[..] else {
        panic!("the cube's shape and the root's");
    };
    file.replace(root, "CARTESIAN_POINT('',(0.,0.,0.))");
    stand_at(&try_read(&file.bytes()).unwrap(), &[[105.0, 5.0, 5.0]], &[]);
    // But where that shape is another part's, the place is in that part, and the assembly has
    // none for the cube. OCCT moves it by it all the same.
    let shape = *file
        .of_kind("ADVANCED_BREP_SHAPE_REPRESENTATION")
        .last()
        .unwrap();
    file.product("Other", shape);
    let block = file.of_kind("MANIFOLD_SOLID_BREP")[0];
    assert_eq!(refused(&file.bytes()), nowhere(block, [100, 0, 0]));
}

#[test]
fn a_place_by_a_transformation_occt_passes_by_or_nothing_goes_by_is_never_silent() {
    // A cube used 100 along x by a relationship of the one kind that has a transformation, and
    // not of three at once: OCCT knows it, and doesn't move the cube.
    let mut good = used_cube();
    let tie = good.of_kind("( REPRESENTATION_RELATIONSHIP")[0];
    let by = good.of_kind("ITEM_DEFINED_TRANSFORMATION")[0];
    let kinds = kinds_of(good.entity(tie)).into_iter().map(|(_, said)| said);
    let said = kinds.filter(|said| !said.is_empty()).collect::<Vec<_>>();
    let one = format!(
        "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION({})",
        said.join(",")
    );
    assert!(one.ends_with(&format!(",#{by})")));
    let mut file = good.clone();
    file.replace(tie, one.clone());
    let block = file.of_kind("MANIFOLD_SOLID_BREP")[0];
    let says = misplaced(block, [0, 0, 0], [100, 0, 0]);
    assert_eq!(refused(&file.bytes()), says);
    // One no use has for its place moves nothing, and is named with its transformation.
    let again = good.add(one);
    let left = &[by, again];
    stand_at(
        &try_read(&good.bytes()).unwrap(),
        &[[105.0, 5.0, 5.0]],
        left,
    );

    // The second of two uses placed by the first's transformation: both are where the first is,
    // as the file has it, and nothing goes by the second's own.
    let mut file = twice_used_cube();
    let [_, _, tie] = file.of_kind("( REPRESENTATION_RELATIONSHIP")[..] else {
        panic!("three places");
    };
    let [_, first, second] = file.of_kind("ITEM_DEFINED_TRANSFORMATION")[..] else {
        panic!("three transformations");
    };
    let entity = file.entity(tie);
    let other = entity.replace(&format!("(#{second})"), &format!("(#{first})"));
    assert_ne!(other, entity);
    file.replace(tie, other);
    let there = [[105.0, 5.0, 5.0]; 2];
    stand_at(&try_read(&file.bytes()).unwrap(), &there, &[second]);
}

#[test]
fn a_file_with_a_number_no_entity_can_have_is_refused() {
    // A use numbered 0, which OCCT passes by, whatever it passes by before the file's first word;
    // and one that refers to its part by a number that's the part's own once 2^32 is taken off
    // it, as OCCT takes it.
    let good = placed_cubes().0.pop().unwrap().0;
    let used = good.of_kind("NEXT_ASSEMBLY_USAGE_OCCURRENCE")[0];
    let entity = good.entity(used);
    let text = good.text();
    let line = format!("#{used} = {entity};\n");
    let first = text
        .replace(&line, "")
        .replace("\nDATA;\n", &format!("\nDATA;\n#0 = {entity};\n"));
    assert!(text.contains(&line) && first.contains("#0 = "));
    let part = good.of_kind("PRODUCT_DEFINITION(")[0];
    let past = u64::from(part) + (1 << 32);
    let wrapped = text.replace(
        entity,
        &entity.replace(&format!("#{part},"), &format!("#{past},")),
    );
    assert_ne!(wrapped, text);
    let after_a_nul = format!("\0{first}");
    for (file, number) in [(first, 0), (after_a_nul, 0), (wrapped, past)] {
        assert_eq!(
            refused(file.as_bytes()),
            format!("the STEP file doesn't hold together (no entity's number is {number})")
        );
    }
}

#[test]
fn a_file_that_calls_a_kind_by_steps_short_name_is_refused_naming_it() {
    // OCCT takes the short names of ISO 10303's kinds too, and the file's text is held to what's
    // read of it by the long ones: so a block in a representation called by one would be lost
    // with no word.
    let mut file = used_cube();
    let at = unturned(&mut file, [0.0; 3]);
    let block = file.add(format!("BLOCK('',#{at},10.,10.,10.)"));
    file.representation("REPRESENTATION", &[block]);
    let text = file.text();
    stand_at(
        &try_read(text.as_bytes()).unwrap(),
        &[[105.0, 5.0, 5.0]],
        &[block],
    );
    for (long, short) in [
        ("= NEXT_ASSEMBLY_USAGE_OCCURRENCE(", "NAUO"),
        ("= PRODUCT_DEFINITION(", "PRDDFN"),
        ("= REPRESENTATION(", "RPRSNT"),
        ("= CARTESIAN_POINT(", "CRTPNT"),
        // One of several kinds an entity is of at once.
        (" REPRESENTATION_RELATIONSHIP(", "RPRRLT"),
    ] {
        let called = text.replace(
            long,
            &format!("{}{short}(", &long[..=long.find(' ').unwrap()]),
        );
        assert_ne!(called, text, "{long}");
        damaged(
            called.as_bytes(),
            &format!("it calls a kind of entity {short}, STEP's short name for it"),
        );
    }
}

#[test]
fn an_item_that_maps_a_part_onto_itself_is_shown_only_where_a_style_holds_it() {
    // An assembly's item that maps a cube's shape onto itself, no use beside it, the assembly
    // used 100 along x. Lost from its shape's list, the copy there is gone; held by a style
    // alone, it says how the cube looks where it was drawn, as Autodesk's files have it.
    let (mut file, _) = cube();
    let shape = file.of_kind("ADVANCED_BREP_SHAPE_REPRESENTATION")[0];
    let frame = unturned(&mut file, [0.0; 3]);
    let map = file.add(format!("REPRESENTATION_MAP(#{frame},#{shape})"));
    let item = file.item(map, frame);
    let mut styled = file.clone();
    let sub = file.part("Sub", &[item]);
    let root = file.part("Root", &[]);
    let to = unturned(&mut file, [100.0, 0.0, 0.0]);
    file.place(root, sub, to);
    let there = [[5.0; 3], [105.0, 5.0, 5.0]];
    stand_at(&try_read(&file.bytes()).unwrap(), &there, &[]);
    // And so it is in a shape whose own kind is lost, whether or not a style holds it too, and
    // that shape is named with it.
    let mut lost = file.clone();
    let plain = lost.entity(sub.shape).to_owned();
    let (_, said) = plain.split_once('(').unwrap();
    lost.replace(sub.shape, format!("REPRESENTATION({said}"));
    stand_at(
        &try_read(&lost.bytes()).unwrap(),
        &there[..1],
        &[item, sub.shape],
    );
    let empty = file.entity(sub.shape).replace(&format!(",#{item}"), "");
    file.replace(sub.shape, empty);
    stand_at(&try_read(&file.bytes()).unwrap(), &there[..1], &[item]);

    let style = |file: &mut StepText| {
        let looks = file.add("PRESENTATION_STYLE_ASSIGNMENT((NULL_STYLE(.NULL.)))");
        file.add(format!("STYLED_ITEM('',(#{looks}),#{item})"));
    };
    style(&mut lost);
    stand_at(
        &try_read(&lost.bytes()).unwrap(),
        &there[..1],
        &[item, sub.shape],
    );

    style(&mut styled);
    stand_at(&try_read(&styled.bytes()).unwrap(), &there[..1], &[]);
    // But not where it's mapped anywhere else.
    let elsewhere = unturned(&mut styled, [100.0, 0.0, 0.0]);
    let moved = styled
        .entity(item)
        .replace(&format!(",#{frame})"), &format!(",#{elsewhere})"));
    styled.replace(item, moved);
    stand_at(&try_read(&styled.bytes()).unwrap(), &there[..1], &[item]);
}

#[test]
fn an_item_that_maps_no_shape_is_named_where_its_of_a_solid() {
    // Beside a cube's part, its shape's item or one held by nothing, that maps a representation
    // of no kind in particular, of a frame or of the cube.
    let mut good = StepText::new();
    let block = good.block([0.0; 3], [10.0; 3]);
    let shape = good.part("Cube", &[block]).shape;
    let listed = good.entity(shape).to_owned();
    for (is_held, of_the_cube) in [(true, true), (true, false), (false, true), (false, false)] {
        let mut file = good.clone();
        let frame = unturned(&mut file, [0.0; 3]);
        let of = if of_the_cube { block } else { frame };
        let plain = file.representation("REPRESENTATION", &[of]);
        let map = file.map(plain);
        let item = file.item(map, frame);
        if is_held {
            let held = listed.replace(&format!("#{block}"), &format!("#{block},#{item}"));
            assert_ne!(held, listed);
            file.replace(shape, held);
        }
        let left = if of_the_cube { &[item][..] } else { &[] };
        stand_at(&try_read(&file.bytes()).unwrap(), &[[5.0; 3]], left);
    }
    // And one that a shape holds and a plain representation too, as where two say so and one's
    // kind is misspelt, is named though it's placed.
    let mut both = mapped_cube();
    let item = both.of_kind("MAPPED_ITEM")[0];
    let no_name = both.entity(item).replace("('',", "($,");
    both.replace(item, no_name);
    stand_at(&try_read(&both.bytes()).unwrap(), &[[105.0, 5.0, 5.0]], &[]);
    both.representation("REPRESENTATION", &[item]);
    stand_at(
        &try_read(&both.bytes()).unwrap(),
        &[[105.0, 5.0, 5.0]],
        &[item],
    );
}

#[test]
fn a_placement_no_use_goes_by_is_named() {
    // A cube's shape tied to an assembly's by a transformation, and no use to state it.
    let (mut file, _) = cube();
    let shape = file.of_kind("ADVANCED_BREP_SHAPE_REPRESENTATION")[0];
    let definition = file.of_kind("PRODUCT_DEFINITION(")[0];
    let root = file.part("Root", &[]);
    let to = unturned(&mut file, [100.0, 0.0, 0.0]);
    let mut stated = file.clone();
    stated.place(root, Part { definition, shape }, to);
    stand_at(
        &try_read(&stated.bytes()).unwrap(),
        &[[105.0, 5.0, 5.0]],
        &[],
    );
    let unstated = |file: &mut StepText, shape: Id, root: Id, is_named: bool| {
        let [from, to] = [0.0, 100.0].map(|x| unturned(file, [x, 0.0, 0.0]));
        let by = file.add(format!("ITEM_DEFINED_TRANSFORMATION('','',#{from},#{to})"));
        let tie = file.add(format!(
            "( REPRESENTATION_RELATIONSHIP('','',#{shape},#{root}) \
             REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{by}) \
             SHAPE_REPRESENTATION_RELATIONSHIP() )"
        ));
        let left = if is_named { &[by, tie][..] } else { &[] };
        stand_at(&try_read(&file.bytes()).unwrap(), &[[5.0; 3]], left);
    };
    unstated(&mut file, shape, root.shape, true);
    // And where the cube isn't in the part's own shape, which the transformation ties, but in
    // one tied to it.
    let mut file = StepText::new();
    let block = file.block([0.0; 3], [10.0; 3]);
    let part = part_apart(&mut file, TIE, &[block]);
    let root = file.part("Root", &[]);
    unstated(&mut file, part.shape, root.shape, true);
    // Where no solid OCCT knows is at either end it loses none, be one a drawing.
    for kind in ["SHAPE_REPRESENTATION", "DRAUGHTING_MODEL"] {
        let (mut file, _) = cube();
        let [bare, held] =
            ["SHAPE_REPRESENTATION", kind].map(|kind| file.representation(kind, &[]));
        unstated(&mut file, held, bare, false);
    }
    // But a drawing that shows the cube has one.
    let (mut file, block) = cube();
    let styled = refers(&mut file, "a style", block);
    let drawing = file.representation("DRAUGHTING_MODEL", &[styled]);
    let bare = file.representation("SHAPE_REPRESENTATION", &[]);
    unstated(&mut file, drawing, bare, true);

    // The second of two uses placed by the first's, so that both are where the first is, and
    // nothing goes by its own.
    let mut file = twice_used_cube();
    let places = file.of_kind("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION");
    let relationship = |place: Id| {
        let (by, _) = file.entity(place).split_once(',').unwrap();
        by.to_owned()
    };
    let [_, first, second] = places[..] else {
        panic!("three places");
    };
    let [firsts, seconds] = [first, second].map(relationship);
    let swapped = file.entity(second).replace(&seconds, &firsts);
    file.replace(second, swapped);
    let (_, tie) = seconds.split_once('#').unwrap();
    let by = *file.of_kind("ITEM_DEFINED_TRANSFORMATION").last().unwrap();
    stand_at(
        &try_read(&file.bytes()).unwrap(),
        &[[105.0, 5.0, 5.0]; 2],
        &[by, tie.parse().unwrap()],
    );
}

#[test]
fn an_assembly_by_mapped_items_whose_uses_say_no_place_is_whole() {
    let mut file = StepText::new();
    let block = file.block([0.0; 3], [10.0; 3]);
    let part = file.part("Cube", &[block]);
    let items = [100.0, 300.0].map(|x| {
        let to = unturned(&mut file, [x, 0.0, 0.0]);
        file.mapped(part.shape, to)
    });
    let root = file.part("Pair", &items);
    for _ in 0..2 {
        file.use_unplaced(root, part);
    }
    stand_at(
        &try_read(&file.bytes()).unwrap(),
        &[[105.0, 5.0, 5.0], [305.0, 5.0, 5.0]],
        &[],
    );

    // One use that says its place and one that doesn't, whose item it is.
    let mut file = StepText::new();
    let block = file.block([0.0; 3], [10.0; 3]);
    let part = file.part("Cube", &[block]);
    let [first, second] = [100.0, 300.0].map(|x| unturned(&mut file, [x, 0.0, 0.0]));
    let item = file.mapped(part.shape, second);
    let root = file.part("Pair", &[item]);
    file.place(root, part, first);
    file.use_unplaced(root, part);
    stand_at(
        &try_read(&file.bytes()).unwrap(),
        &[[105.0, 5.0, 5.0], [305.0, 5.0, 5.0]],
        &[],
    );

    // Two deep: the cube 100 along x in an assembly 1000 along y in another.
    let mut file = StepText::new();
    let block = file.block([0.0; 3], [10.0; 3]);
    let cube = file.part("Cube", &[block]);
    let along = unturned(&mut file, [100.0, 0.0, 0.0]);
    let item = file.mapped(cube.shape, along);
    let sub = file.part("Sub", &[item]);
    let up = unturned(&mut file, [0.0, 1000.0, 0.0]);
    let item = file.mapped(sub.shape, up);
    let root = file.part("Root", &[item]);
    file.use_unplaced(sub, cube);
    file.use_unplaced(root, sub);
    stand_at(
        &try_read(&file.bytes()).unwrap(),
        &[[105.0, 1005.0, 5.0]],
        &[],
    );

    // The part's own shape an aspect's of another part too, which nothing uses: it's the part's
    // that's mapped, and the other brings the cube where it was drawn.
    let mut file = StepText::new();
    let block = file.block([0.0; 3], [10.0; 3]);
    let [part, other] = [&[block][..], &[]].map(|items| file.part("Part", items));
    of_an_aspect(&mut file, other.definition, part.shape);
    let along = unturned(&mut file, [100.0, 0.0, 0.0]);
    let item = file.mapped(part.shape, along);
    let root = file.part("Root", &[item]);
    file.use_unplaced(root, part);
    stand_at(
        &try_read(&file.bytes()).unwrap(),
        &[[105.0, 5.0, 5.0], [5.0; 3]],
        &[],
    );

    // The cubes in the part's own shape or in one apart from it, and the items so too. (A shape a
    // drawing's relationship ties can't be mapped: OCCT brings it once more, where it was drawn.)
    for part_how in ["own", TIE, "SHAPE_ASPECT"] {
        for how in ["own", TIE, DRAWINGS_TIE, "SHAPE_ASPECT"] {
            let mut file = StepText::new();
            let block = file.block([0.0; 3], [10.0; 3]);
            let made = |file: &mut StepText, how: &str, items: &[Id]| match how {
                "own" => file.part("Own", items),
                _ => part_apart(file, how, items),
            };
            let part = made(&mut file, part_how, &[block]);
            let held = lists(&file, block);
            let items = [100.0, 300.0].map(|x| {
                let to = unturned(&mut file, [x, 0.0, 0.0]);
                file.mapped(held, to)
            });
            let root = made(&mut file, how, &items);
            for _ in 0..2 {
                file.use_unplaced(root, part);
            }
            let read = try_read(&file.bytes());
            let read = read.unwrap_or_else(|error| panic!("{part_how}, {how}: {error}"));
            let there = [[105.0, 5.0, 5.0], [305.0, 5.0, 5.0]];
            assert!(is_there(&read, &there), "{part_how}, {how}: {read:?}");
            assert_eq!(read.left_out.total, 0, "{part_how}, {how}");
        }
    }
}

#[test]
fn a_part_mapped_and_used_by_nothing_occt_goes_by_is_refused_where_it_was_drawn() {
    // A cube's part mapped 100 along x, and said to be used there too, by a use misspelt or of
    // another kind: OCCT takes the part for one nothing uses, and brings the cube where it was
    // drawn as well.
    let mut good = StepText::new();
    let block = good.block([0.0; 3], [10.0; 3]);
    let part = good.part("Cube", &[block]);
    let to = unturned(&mut good, [100.0, 0.0, 0.0]);
    let item = good.mapped(part.shape, to);
    let root = good.part("Mapped", &[item]);
    let [in_it, it] = [root, part].map(|part| part.definition);
    let there = [[105.0, 5.0, 5.0], [5.0; 3]];
    let ways: [fn(Id, Id) -> String; 6] = [
        |root, part| format!("XNEXT_ASSEMBLY_USAGE_OCCURRENCE('','','',#{root},#{part},$)"),
        |root, part| format!("ASSEMBLY_COMPONENT_USAGE('','','',#{root},#{part},$)"),
        |root, part| format!("PRODUCT_DEFINITION_USAGE('','','',#{root},#{part})"),
        |root, part| format!("PRODUCT_DEFINITION_RELATIONSHIP('','','',#{root},#{part})"),
        |root, part| format!("TACTILE_COMPARISON('',#{root},#{part},#{part})"),
        |root, part| {
            format!(
                "( XASSEMBLY_COMPONENT_USAGE() \
                 PRODUCT_DEFINITION_RELATIONSHIP('','','',#{root},#{part}) )"
            )
        },
    ];
    for by in ways {
        let mut file = good.clone();
        let by_it = file.add(by(in_it, it));
        let says = misplaced(block, [0; 3], [100, 0, 0]);
        assert_eq!(refused(&file.bytes()), says, "{}", file.entity(by_it));
        // With a use of it that OCCT goes by, it's only where the item puts it, and the other
        // use has no place.
        file.use_unplaced(root, part);
        stand_at(&try_read(&file.bytes()).unwrap(), &there[..1], &[by_it]);
        // And where nothing maps it, it's where it was drawn, and not where the use has it.
        let mut file = StepText::new();
        let block = file.block([0.0; 3], [10.0; 3]);
        let [part, root] = [&[block][..], &[]].map(|items| file.part("Part", items).definition);
        let by_it = file.add(by(root, part));
        stand_at(&try_read(&file.bytes()).unwrap(), &there[1..], &[by_it]);
        // Or where another assembly's item does, and not that one's.
        let mut file = good.clone();
        let other = file.part("Other", &[]);
        let by_it = file.add(by(other.definition, it));
        stand_at(&try_read(&file.bytes()).unwrap(), &there, &[by_it]);
    }
    // What says something else of one of the two, or lists them, is no use: where the cube was
    // drawn, it's its part's. One of a kind OCCT doesn't know that has the part first may be one of
    // the assembly in it, so it's named.
    // So is one written as another kind with its own parameters, which could say no such thing.
    stand_at(&try_read(&good.bytes()).unwrap(), &there, &[]);
    for (of, is_named) in [
        (format!("ANNOTATION_TEXT('','','',#{in_it},#{it},$)"), true),
        (
            format!("SUPPLIED_PART_RELATIONSHIP('','','',#{in_it})"),
            true,
        ),
        (format!("{DRAWINGS_TIE}('','','',#{in_it},#{it},$)"), true),
        (format!("TACTILE_NOTE('',#{it})"), false),
        (format!("TACTILE_ASSIGNMENT('',(#{in_it},#{it}))"), false),
        (format!("TACTILE_RELATION('',#{it},#{in_it})"), true),
    ] {
        let mut file = good.clone();
        let of = file.add(of);
        let left = if is_named { &[of][..] } else { &[] };
        stand_at(&try_read(&file.bytes()).unwrap(), &there, left);
    }
    // Who made a part is said of two parts too, and puts neither in the other.
    let mut file = StepText::new();
    let block = file.block([0.0; 3], [10.0; 3]);
    let [part, other] = [&[block][..], &[]].map(|items| file.part("Part", items).definition);
    file.add(format!(
        "SUPPLIED_PART_RELATIONSHIP('','','',#{other},#{part})"
    ));
    stand_at(&try_read(&file.bytes()).unwrap(), &[[5.0; 3]], &[]);
}

#[test]
fn a_copy_lost_from_an_assembly_by_mapped_items_is_named() {
    // Two cubes, 100 and 300 along x, by two items of one map, with a use for each or none. The
    // second is lost: its item misspelt, listed no more, or the first listed in its place. A
    // style says how it looks all the while, and a drawing shows it.
    let there = [[105.0, 5.0, 5.0], [305.0, 5.0, 5.0]];
    for uses in [2, 0] {
        let mut file = StepText::new();
        let block = file.block([0.0; 3], [10.0; 3]);
        let part = file.part("Cube", &[block]);
        let map = file.map(part.shape);
        let items = [100.0, 300.0].map(|x| {
            let to = unturned(&mut file, [x, 0.0, 0.0]);
            file.item(map, to)
        });
        let shape = file.representation("SHAPE_REPRESENTATION", &items);
        let definition = file.product("Pair", shape);
        let uses: Vec<Id> = (0..uses)
            .map(|_| file.use_unplaced(Part { definition, shape }, part))
            .collect();
        let looks = file.add("PRESENTATION_STYLE_ASSIGNMENT((NULL_STYLE(.NULL.)))");
        file.add(format!("STYLED_ITEM('',(#{looks}),#{})", items[1]));
        let context = file.context();
        file.add(format!("DRAUGHTING_MODEL('',(#{}),#{context})", items[1]));
        // With no use, the cube's own part is one nothing uses, and stands too.
        let own = uses.is_empty().then_some([5.0; 3]);
        let placed =
            |mapped: &[[f64; 3]]| -> Vec<[f64; 3]> { mapped.iter().copied().chain(own).collect() };
        stand_at(&try_read(&file.bytes()).unwrap(), &placed(&there), &[]);

        let [first, second] = items.map(|item| format!(",#{item}"));
        let listed = file.entity(shape).to_owned();
        let misspelt = format!("X{}", file.entity(items[1]));
        // Misspelt, it's named by itself, and so is the use that has no item left. A file that
        // doesn't say how many there are has lost nothing where it lists one fewer, and shows
        // the other in a drawing.
        let unplaced = uses.get(1).copied();
        for (id, instead, left) in [
            (items[1], misspelt, [Some(items[1]), unplaced]),
            (shape, listed.replace(&second, ""), [None, unplaced]),
            (shape, listed.replace(&second, &first), [None, unplaced]),
        ] {
            let mut file = file.clone();
            file.replace(id, instead.clone());
            let read = try_read(&file.bytes()).unwrap_or_else(|error| panic!("{instead}: {error}"));
            let left: Vec<Id> = left.into_iter().flatten().collect();
            stand_at(&read, &placed(&there[..1]), &left);
        }
    }

    // The second's item another part's, which nothing says is used: that one comes there, and
    // where it was drawn, and one of the first is missing.
    let mut file = StepText::new();
    let [cube, other] = [0.0, 50.0].map(|y| {
        let block = file.block([0.0, y, 0.0], [10.0; 3]);
        file.part("Cube", &[block])
    });
    let items = [(cube, 100.0), (other, 300.0)].map(|(part, x)| {
        let to = unturned(&mut file, [x, 0.0, 0.0]);
        file.mapped(part.shape, to)
    });
    let root = file.part("Pair", &items);
    let [_, unplaced] = [(); 2].map(|()| file.use_unplaced(root, cube));
    stand_at(
        &try_read(&file.bytes()).unwrap(),
        &[[105.0, 5.0, 5.0], [305.0, 55.0, 5.0], [5.0, 55.0, 5.0]],
        &[unplaced],
    );

    // One item listed in the assembly's own shape and in one tied to it, and two uses.
    let mut file = StepText::new();
    let block = file.block([0.0; 3], [10.0; 3]);
    let part = file.part("Cube", &[block]);
    let to = unturned(&mut file, [100.0, 0.0, 0.0]);
    let item = file.mapped(part.shape, to);
    let root = file.part("Root", &[item]);
    let tied = file.representation("SHAPE_REPRESENTATION", &[item]);
    file.tie(TIE, root.shape, tied);
    let [_, unplaced] = [(); 2].map(|()| file.use_unplaced(root, part));
    stand_at(&try_read(&file.bytes()).unwrap(), &there[..1], &[unplaced]);

    // One assembly with an item more than its uses, and one with a use and no item.
    let mut file = StepText::new();
    let block = file.block([0.0; 3], [10.0; 3]);
    let part = file.part("Cube", &[block]);
    let items = [100.0, 300.0].map(|x| {
        let to = unturned(&mut file, [x, 0.0, 0.0]);
        file.mapped(part.shape, to)
    });
    let [pair, other] = [&items[..], &[]].map(|items| file.part("Assembly", items));
    file.use_unplaced(pair, part);
    let unplaced = file.use_unplaced(other, part);
    stand_at(
        &try_read(&file.bytes()).unwrap(),
        &[[105.0, 5.0, 5.0], [305.0, 5.0, 5.0]],
        &[unplaced],
    );
}

#[test]
fn a_solid_lost_from_a_part_by_itself_is_named_and_one_misspelt_by_its_kind() {
    // Nothing ties the second part to the first, so what OCCT couldn't take of it refuses
    // nothing.
    let mut file = StepText::new();
    let blocks = [0.0, 100.0].map(|x| file.block([x, 0.0, 0.0], [10.0; 3]));
    let [_, second] = blocks.map(|block| file.part("Part", &[block]));
    let block = blocks[1];
    let misspelt = format!("X{}", file.entity(block));
    let gone = file.entity(second.shape).replace(&format!("#{block}"), "$");
    let [misspelt, gone] = [(block, misspelt), (second.shape, gone)];
    // Misspelt, it's a solid only to who reads its kind, whether its shape lists it or not.
    let kind = ("XMANIFOLD_SOLID_BREP", 1);
    let both = [misspelt.clone(), gone.clone()];
    for (changes, left, kinds) in [
        (&[misspelt][..], &[][..], &[kind][..]),
        (&[gone], &[block], &[]),
        (&both, &[], &[kind]),
    ] {
        let mut file = file.clone();
        for (id, instead) in changes {
            file.replace(*id, instead.clone());
        }
        let read = try_read(&file.bytes()).unwrap();
        stand_at(&read, &[[5.0; 3]], left);
        assert_eq!(unknown(&read), kinds, "{changes:?}");
    }
    // And a part's shape that maps another's: its kind, its item's, or what states it to be the
    // part's misspelt, and its kind that of a representation of nothing in particular; both the
    // first two; or its item's, and nothing left that holds it but a style, which OCCT reads as
    // one of nothing where it doesn't know the item's kind, or a misspelt one. A style says how
    // the mapped one looks, whatever else becomes of it.
    let (mut file, _) = cube();
    let shape = file.of_kind("ADVANCED_BREP_SHAPE_REPRESENTATION")[0];
    let there = unturned(&mut file, [100.0, 0.0, 0.0]);
    let item = file.mapped(shape, there);
    let holder = file.representation("SHAPE_REPRESENTATION", &[item]);
    file.product("Mapped", holder);
    let looks = file.add("PRESENTATION_STYLE_ASSIGNMENT((NULL_STYLE(.NULL.)))");
    let style = file.add(format!("STYLED_ITEM('',(#{looks}),#{item})"));
    let there = [[5.0; 3], [105.0, 5.0, 5.0]];
    stand_at(&try_read(&file.bytes()).unwrap(), &there, &[]);
    let mut noted = file.clone();
    noted.add(format!("TACTILE_NOTE('',#{item})"));
    stand_at(&try_read(&noted.bytes()).unwrap(), &there, &[]);
    let mut drawn = file.clone();
    let context = drawn.context();
    drawn.add(format!("DRAUGHTING_MODEL('',(#{item}),#{context})"));
    stand_at(&try_read(&drawn.bytes()).unwrap(), &there, &[]);
    let states = *file
        .of_kind("SHAPE_DEFINITION_REPRESENTATION")
        .last()
        .unwrap();
    let of = |id: Id| file.entity(id).to_owned();
    let plain = of(holder).replace("SHAPE_REPRESENTATION", "REPRESENTATION");
    let [holders, items] = [holder, item].map(|id| (id, format!("X{}", of(id))));
    let empty = (holder, of(holder).replace(&format!(",#{item}"), ""));
    for changes in [
        vec![holders.clone()],
        vec![items.clone()],
        vec![(states, format!("X{}", of(states)))],
        vec![(holder, plain.clone())],
        vec![items.clone(), holders],
        vec![items.clone(), empty.clone()],
        vec![items, empty, (style, "TACTILE_STYLE('')".to_owned())],
    ] {
        let mut file = file.clone();
        for (id, instead) in &changes {
            file.replace(*id, instead.clone());
        }
        let read = try_read(&file.bytes()).unwrap_or_else(|error| panic!("{changes:?}: {error}"));
        // A part's shape that's no shape is named itself too.
        let left = if file.entity(holder) == plain {
            &[item, holder][..]
        } else {
            &[item]
        };
        stand_at(&read, &[[5.0; 3]], left);
    }
    // And so where a drawing shows it too, which says nothing of what else held it.
    drawn.replace(holder, format!("X{}", of(holder)));
    stand_at(&try_read(&drawn.bytes()).unwrap(), &[[5.0; 3]], &[item]);
}

#[test]
fn a_frame_whose_origin_is_of_two_coordinates_is_refused_where_it_places_a_cube() {
    // OCCT crashes on one: in the frame a part is used by, in one a mapped item is placed by,
    // and in one a part's own shape has.
    let two = |good: &StepText, frame: Id| {
        let (mut file, entity) = (good.clone(), good.entity(frame).to_owned());
        let (_, rest) = entity.split_once(",#").unwrap();
        let (_, axes) = rest.split_once(',').unwrap();
        let at = file.add("CARTESIAN_POINT('',(100.,0.))");
        file.replace(frame, format!("AXIS2_PLACEMENT_3D('',#{at},{axes}"));
        let says = format!(
            "the STEP file's entity #{frame} isn't written as its kind is (its origin hasn't \
             three coordinates)"
        );
        assert_eq!(refused(&file.bytes()), says);
    };
    // The two frames that place each's cube, from and to.
    for good in [used_cube(), mapped_cube()] {
        let mut places = good.of_kind("AXIS2_PLACEMENT_3D");
        places.retain(|frame| {
            [
                "ITEM_DEFINED_TRANSFORMATION",
                "REPRESENTATION_MAP",
                "MAPPED_ITEM",
            ]
            .into_iter()
            .flat_map(|kind| good.of_kind(kind))
            .any(|by| good.entity(by).contains(&format!("#{frame}")))
        });
        assert_eq!(places.len(), 2);
        for frame in places {
            two(&good, frame);
        }
    }
    let (good, _) = cube();
    two(&good, *good.of_kind("AXIS2_PLACEMENT_3D").last().unwrap());
}

#[test]
fn a_part_moved_by_a_frame_of_one_of_its_two_shapes_is_refused() {
    // OCCT moves a part nothing uses by a frame among its shape's items, and leaves what's tied
    // to that shape where it was drawn: the two solids of the part would come apart.
    let part = |with: [bool; 2]| {
        let mut file = StepText::new();
        let mut blocks = Vec::new();
        let [shape, tied] = [0.0, 50.0].map(|y| {
            let block = file.block([0.0, y, 0.0], [10.0; 3]);
            blocks.push(block);
            file.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[block])
        });
        file.tie(TIE, shape, tied);
        file.product("Two", shape);
        for (shape, block, with) in [(shape, blocks[0], with[0]), (tied, blocks[1], with[1])] {
            let (frame, context) = (unturned(&mut file, [100.0, 0.0, 0.0]), file.context());
            if with {
                let items = format!("(#{frame},#{block})");
                file.replace(
                    shape,
                    format!("ADVANCED_BREP_SHAPE_REPRESENTATION('',{items},#{context})"),
                );
            }
        }
        (file.bytes(), blocks[1])
    };
    let read = |with| try_read(&part(with).0).unwrap();
    stand_at(&read([false; 2]), &[[5.0; 3], [5.0, 55.0, 5.0]], &[]);
    stand_at(
        &read([true; 2]),
        &[[105.0, 5.0, 5.0], [105.0, 55.0, 5.0]],
        &[],
    );
    // All of the part is said to go with its own shape, so it's the second that came apart.
    for (with, came, put) in [
        ([true, false], [0; 3], [100, 0, 0]),
        ([false, true], [100, 0, 0], [0; 3]),
    ] {
        let (file, second) = part(with);
        assert_eq!(refused(&file), misplaced(second, came, put), "{with:?}");
    }
}

#[test]
fn a_frame_among_a_parts_items_moves_it_only_as_occt_and_freecad_have_it() {
    // The solid isn't in the part's own shape, and the one it's in lists a frame 100 along x.
    // What a plain relationship ties is moved by it; what a drawing's does, or an aspect has,
    // isn't.
    for how in APART {
        let mut file = StepText::new();
        let block = file.block([0.0; 3], [10.0; 3]);
        part_apart(&mut file, how, &[block]);
        let held = lists(&file, block);
        let frame = unturned(&mut file, [100.0, 0.0, 0.0]);
        list_too(&mut file, held, frame);
        let at = if how == TIE { 105.0 } else { 5.0 };
        let read = try_read(&file.bytes()).unwrap_or_else(|error| panic!("{how}: {error}"));
        stand_at(&read, &[[at, 5.0, 5.0]], &[]);
    }

    // An assembly with a cube of its own isn't moved by the frame it places another by, which
    // its shape lists, as OCCT's own writer has it.
    let mut file = StepText::new();
    let [own, bolt] = [0.0, 50.0].map(|y| file.block([0.0, y, 0.0], [10.0; 3]));
    let bolt = file.part("Bolt", &[bolt]);
    let root = file.part("Plate", &[own]);
    let to = unturned(&mut file, [100.0, 0.0, 0.0]);
    file.place(root, bolt, to);
    list_too(&mut file, root.shape, to);
    let stands = [[5.0; 3], [105.0, 55.0, 5.0]];
    stand_at(&try_read(&file.bytes()).unwrap(), &stands, &[]);

    // But one that maps a cube 100 along x, and lists that frame, is moved by it as well: OCCT
    // and FreeCAD have the cube 200 along.
    let mut file = StepText::new();
    let block = file.block([0.0; 3], [10.0; 3]);
    let shape = file.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[block]);
    let to = unturned(&mut file, [100.0, 0.0, 0.0]);
    let item = file.mapped(shape, to);
    file.part("Mapped", &[item, to]);
    stand_at(&try_read(&file.bytes()).unwrap(), &[[205.0, 5.0, 5.0]], &[]);

    // OCCT takes a frame nearer than 1e-7 mm to the world's own for it, and passes it by; and one
    // just that far off moves the part, so the one before it, 100 along, doesn't.
    for (x, at) in [(0.9e-7, 105.0), (1e-7, 5.0 + 1e-7)] {
        let mut file = StepText::new();
        let block = file.block([0.0; 3], [10.0; 3]);
        let [far, near] = [100.0, x].map(|x| unturned(&mut file, [x, 0.0, 0.0]));
        file.part("Near", &[far, near, block]);
        stand_at(&try_read(&file.bytes()).unwrap(), &[[at, 5.0, 5.0]], &[]);
    }

    // In inches: 2 along x, and half a cube.
    let mut file = StepText::in_units(Length::Converted("INCH", 25.4), Angle::Radian);
    let block = file.block([0.0; 3], [1.0; 3]);
    let frame = unturned(&mut file, [2.0, 0.0, 0.0]);
    file.part("Inch", &[frame, block]);
    stand_at(
        &try_read(&file.bytes()).unwrap(),
        &[[63.5, 12.7, 12.7]],
        &[],
    );
}

#[test]
fn what_solids_in_two_units_are_both_made_of_is_refused_naming_it() {
    // OCCT reads it once, in the unit of the part it comes to first, and the other's solid by
    // that: one of 10 mm, or of 10 in. The solid itself, its shell, and the line under one of
    // its edges.
    let inches = Length::Converted("INCH", 25.4);
    let millimetres = Length::Metre(".MILLI.");
    let two = |length: Length, what: &str| {
        let (mut file, block) = cube();
        file.set_units(length, Angle::Radian);
        let first = |file: &StepText, kind: &str| file.of_kind(kind)[0];
        let (shared, other) = match what {
            "the solid" => (block, block),
            "its shell" => {
                let shell = first(&file, "CLOSED_SHELL");
                (shell, file.add(format!("MANIFOLD_SOLID_BREP('',#{shell})")))
            }
            _ => {
                let other = file.block([0.0; 3], [10.0; 3]);
                let edges = file.of_kind("EDGE_CURVE");
                let [one, of_other] = [edges[0], edges[edges.len() / 2]].map(|edge| {
                    let curve = file.entity(edge).split(',').nth(3).unwrap();
                    curve.trim_start_matches('#').parse::<Id>().unwrap()
                });
                let edge = file.entity(edges[edges.len() / 2]).to_owned();
                let with = edge.replace(&format!("#{of_other},"), &format!("#{one},"));
                assert_ne!(edge, with);
                file.replace(edges[edges.len() / 2], with);
                (one, other)
            }
        };
        file.part("Other", &[other]);
        (file.bytes(), shared)
    };
    for (what, solids) in [("the solid", 1), ("its shell", 2), ("a line", 2)] {
        let (file, shared) = two(inches, what);
        assert_eq!(
            refused(&file),
            format!(
                "the STEP file's entity #{shared} is of solids measured in two different units, \
                 so it has two sizes"
            ),
            "{what}"
        );
        // In one unit, stated twice, they're one size.
        let read = try_read(&two(millimetres, what).0).unwrap();
        stand_at(&read, &vec![[5.0; 3]; solids], &[]);
    }
}

#[test]
fn a_cone_in_two_units_of_angle_is_refused_and_a_cube_beside_one_isnt() {
    // A part in radians, and one after it in degrees: with the same cube and a cone of 45° of
    // its own; or with the cube alone, and another with the cone.
    let millimetres = Length::Metre(".MILLI.");
    let radians = |own_cone: bool| {
        let mut file = StepText::in_units(millimetres, Angle::Radian);
        let cube = file.block([50.0, 0.0, 0.0], [10.0; 3]);
        let cone = file.frustum(10.0, 5.0, PI / 4.0);
        let both = [cube, cone];
        file.part("First", if own_cone { &both[..1] } else { &both });
        file.set_units(millimetres, Angle::Degree);
        (file, cube, cone)
    };
    let (mut file, cube, _) = radians(true);
    let cone = file.frustum(10.0, 5.0, 45.0);
    file.part("Second", &[cube, cone]);
    // A frustum's centre is (R² + 2Rr + 3r²) / 4(R² + Rr + r²) of its height up from its base:
    // 5 · 275/700 mm.
    let read = try_read(&file.bytes()).unwrap();
    assert_eq!(tally(&read), (2, 0));
    assert!(
        is_there(&read, &[[55.0, 5.0, 5.0], [0.0, 0.0, 13.75 / 7.0]]),
        "{:?}",
        stand(&read)
    );

    let (mut file, cube, cone) = radians(false);
    file.part("Second", &[cube]);
    file.part("Third", &[cone]);
    assert_eq!(
        refused(&file.bytes()),
        format!(
            "the STEP file's entity #{cone} is of solids measured in two different units, so it \
             has two sizes"
        )
    );
}

#[test]
fn a_vertex_and_a_loop_of_no_edge_may_be_of_solids_in_two_units() {
    // OCCT reads each again for each solid, in its own unit: here cubes of 10 mm and of 10 in.
    let two = || {
        let (mut file, _) = cube();
        file.set_units(Length::Converted("INCH", 25.4), Angle::Radian);
        let block = file.block([0.0; 3], [10.0; 3]);
        file.part("Inches", &[block]);
        file
    };
    let come = |file: &StepText, centers: [[f64; 3]; 2], what: &str| {
        let read = try_read(&file.bytes()).unwrap_or_else(|error| panic!("{what}: {error}"));
        stand_at(&read, &centers, &[]);
    };
    let (corners, faces) = box_of([0.0; 3], [10.0; 3]);
    // The vertex furthest from the origin, 10 along each axis, of both.
    let mut file = two();
    let far = corners.iter().position(|&at| at == [10.0; 3]).unwrap();
    let vertices = file.of_kind("VERTEX_POINT");
    let [first, second] = [vertices[far], vertices[far + 8]].map(|vertex| format!("#{vertex},"));
    let mut changed = 0;
    for edge in file.of_kind("EDGE_CURVE") {
        let of = file.entity(edge).to_owned();
        let with = of.replace(&second, &first);
        changed += usize::from(with != of);
        file.replace(edge, with);
    }
    assert_eq!(changed, 3);
    come(&file, [[5.0; 3], [127.0; 3]], "a vertex");
    // Each face of both bounded by the same four points.
    let mut file = two();
    let corners: Vec<Id> = corners.iter().map(|&at| file.point(at)).collect();
    let bounds = file.of_kind("FACE_OUTER_BOUND");
    for (n, face) in faces.iter().enumerate() {
        let points: Vec<String> = face.iter().map(|&k| format!("#{}", corners[k])).collect();
        let around = file.add(format!("POLY_LOOP('',({}))", points.join(",")));
        for bound in [bounds[n], bounds[n + 6]] {
            file.replace(bound, format!("FACE_OUTER_BOUND('',#{around},.T.)"));
        }
    }
    come(&file, [[5.0; 3], [127.0; 3]], "loops of points");
    // A cone each, 10 high, their apexes one loop of one vertex. A cone's centre is a quarter of
    // its height up.
    let mut file = StepText::new();
    for length in [Length::Metre(".MILLI."), Length::Converted("INCH", 25.4)] {
        file.set_units(length, Angle::Radian);
        let cone = file.cone(10.0, PI / 4.0);
        file.part("Cone", &[cone]);
    }
    let apexes = file.of_kind("VERTEX_LOOP");
    let bound = file.of_kind("FACE_BOUND")[1];
    let with = file
        .entity(bound)
        .replace(&format!("#{},", apexes[1]), &format!("#{},", apexes[0]));
    assert_ne!(with, file.entity(bound));
    file.replace(bound, with);
    come(
        &file,
        [[0.0, 0.0, 2.5], [0.0, 0.0, 63.5]],
        "a loop of one vertex",
    );
}

#[test]
fn a_line_a_solid_shares_with_a_loose_shell_in_another_unit_is_its_own_or_fails_it() {
    // OCCT keeps each line as it read it first, for a shell in inches, so one is moved by 24.4
    // times how far it is from the origin: the three through a cube's near corner, there or
    // some hundredths of a millimetre along x, and the three through its far one. Past 1 mm,
    // healing gives an edge no tolerance that takes it in.
    for (near, at_far, sound) in [
        (0.0, false, 1),
        (0.02, false, 1),
        (0.06, false, 0),
        (0.0, true, 0),
    ] {
        let near = [near, 0.0, 0.0];
        let (corners, _) = box_of(near, [10.0; 3]);
        let at = if at_far { near.map(|x| x + 10.0) } else { near };
        let mut file = StepText::in_units(Length::Converted("INCH", 25.4), Angle::Radian);
        let sheet = file.block(near, [10.0; 3]);
        let shell = file.of_kind("CLOSED_SHELL")[0];
        file.replace(sheet, format!("SHELL_BASED_SURFACE_MODEL('',(#{shell}))"));
        file.part("Sheet", &[sheet]);
        file.set_units(Length::Metre(".MILLI."), Angle::Radian);
        let block = file.block(near, [10.0; 3]);
        file.part("Cube", &[block]);
        let corner = corners.iter().position(|&corner| corner == at).unwrap();
        let corner = format!("#{},", file.of_kind("VERTEX_POINT")[8 + corner]);
        let (edges, lines) = (file.of_kind("EDGE_CURVE"), file.of_kind("LINE("));
        let mut changed = 0;
        for n in 12..24 {
            let edge = file.entity(edges[n]).to_owned();
            if edge.contains(&corner) {
                let [own, shells] = [lines[n], lines[n - 12]].map(|line| format!("#{line},"));
                file.replace(edges[n], edge.replace(&own, &shells));
                changed += 1;
            }
        }
        assert_eq!(changed, 3);
        let read = try_read(&file.bytes()).unwrap();
        assert_eq!(tally(&read), (sound, 1 - sound), "{read:?}");
        assert_eq!((read.loose.shells, read.left_out.total), (1, 0));
        if sound == 1 {
            let (volume, _) = one(&read);
            assert!((volume - 1000.0).abs() < 1e-6, "{near:?}: {volume}");
            stand_at(&read, &[near.map(|x| x + 5.0)], &[]);
        }
    }
}

#[test]
fn a_solid_brought_by_another_parts_shape_in_another_unit_is_refused() {
    // The cube's part is used 100 along x, by the place of the shape of a part in inches that
    // has the same cube, and that something else uses and doesn't place: OCCT brings that one,
    // 254 mm across.
    let (mut file, block) = cube();
    let definition = file.of_kind("PRODUCT_DEFINITION(")[0];
    let [root, elsewhere] = ["Root", "Elsewhere"].map(|name| file.part(name, &[]));
    let to = unturned(&mut file, [100.0, 0.0, 0.0]);
    file.set_units(Length::Converted("INCH", 25.4), Angle::Radian);
    let other = file.part("Other", &[block]);
    file.use_unplaced(elsewhere, other);
    let shape = other.shape;
    file.place(root, Part { definition, shape }, to);
    assert_eq!(
        refused(&file.bytes()),
        format!(
            "the STEP file's entity #{block} is of solids measured in two different units, so it \
             has two sizes"
        )
    );
}

#[test]
fn what_kind_of_curve_a_spline_is_said_to_be_is_nothing_to_refuse_it_for() {
    // An edge of the cube on a B-spline of degree 1 along it. OCCT makes nothing of its kind,
    // nor of its knots'.
    let (good, _) = cube();
    let edge = good.of_kind("EDGE_CURVE")[0];
    let entity = good.entity(edge).to_owned();
    let ends: Vec<&str> = entity.split(',').collect();
    let [from, to] = [1, 2].map(|n| {
        let vertex: Id = ends[n].trim_start_matches('#').parse().unwrap();
        let (_, point) = good.entity(vertex).rsplit_once(",#").unwrap();
        point.trim_end_matches(')').parse::<Id>().unwrap()
    });
    for (curve, closed, knots, read) in [
        (".POLYLINE_FORM.", ".F.", ".UNSPECIFIED.", true),
        ("$", ".F.", "$", true),
        (".POLY_LINE.", ".F.", ".UNSPECIFED.", true),
        (".POLYLINE_FORM.", "$", ".UNSPECIFIED.", false),
    ] {
        let mut file = good.clone();
        let spline = file.add(format!(
            "B_SPLINE_CURVE_WITH_KNOTS('',1,(#{from},#{to}),{curve},{closed},.F.,(2,2),(0.,10.),\
             {knots})"
        ));
        file.replace(
            edge,
            format!("EDGE_CURVE('',{},{},#{spline},.T.)", ends[1], ends[2]),
        );
        if read {
            let (volume, center) = one(&try_read(&file.bytes()).unwrap());
            assert!((volume - 1000.0).abs() < 1e-9, "{volume}");
            assert!(center.iter().all(|x| (x - 5.0).abs() < 1e-9), "{center:?}");
        } else {
            let says = refused(&file.bytes());
            let entity = format!("the STEP file's entity #{spline} isn't written as its kind is (");
            assert!(says.starts_with(&entity), "{says}");
        }
    }
}

#[test]
fn a_shape_tied_to_one_thats_mapped_is_never_left_behind_or_brought_twice_in_silence() {
    // A cube mapped, and another tied to its representation, 50 along y; or a drawing. Moved,
    // OCCT moves the first cube, and adds the second as it was drawn; and with a drawing, the
    // first once more, even where it's moved nowhere.
    let mapped = |kind: &str, drawing: bool, at: [f64; 3], x: [f64; 3]| {
        let mut file = StepText::new();
        let first = file.block([0.0; 3], [10.0; 3]);
        let second = file.block([0.0, 50.0, 0.0], [10.0; 3]);
        let shape = file.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[first]);
        let tied = if drawing {
            file.representation("DRAUGHTING_MODEL", &[])
        } else {
            file.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[second])
        };
        file.tie(kind, tied, shape);
        let to = file.placement(at, Z, x);
        let item = file.mapped(shape, to);
        let holder = file.representation("SHAPE_REPRESENTATION", &[item]);
        file.product("Mapped", holder);
        (file.bytes(), [first, second])
    };
    let along = [100.0, 0.0, 0.0];
    for (kind, drawing, at, x, solid) in [
        (TIE, false, along, X, 1),
        // Turned a quarter where it stands, and not moved.
        (TIE, false, [0.0; 3], Y, 1),
        (DRAWINGS_TIE, false, along, X, 0),
        (DRAWINGS_TIE, true, along, X, 0),
        (DRAWINGS_TIE, true, [0.0; 3], Y, 0),
    ] {
        let (file, solids) = mapped(kind, drawing, at, x);
        let to = if at == along { [100, 0, 0] } else { [0; 3] };
        assert_eq!(
            refused(&file),
            misplaced(solids[solid], [0; 3], to),
            "{kind} {drawing} {at:?} {x:?}"
        );
    }
    // Moved nowhere, it's twice in the one place.
    for drawing in [false, true] {
        let (file, [first, _]) = mapped(DRAWINGS_TIE, drawing, [0.0; 3], X);
        assert_eq!(
            refused(&file),
            format!(
                "the STEP file's solid #{first} was read more often in one place than the file \
                 puts it there"
            ),
            "{drawing}"
        );
    }
    let nowhere = try_read(&mapped(TIE, false, [0.0; 3], X).0).unwrap();
    stand_at(&nowhere, &[[5.0; 3], [5.0, 55.0, 5.0]], &[]);
    // And so of a part whose own shape has nothing but a frame, its solid tied to it.
    let hybrid = |x: f64| {
        let mut file = StepText::new();
        let block = file.block([0.0; 3], [10.0; 3]);
        let held = file.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[block]);
        let shape = file.representation("SHAPE_REPRESENTATION", &[]);
        file.tie(TIE, shape, held);
        let to = unturned(&mut file, [x, 0.0, 0.0]);
        let item = file.mapped(shape, to);
        let holder = file.representation("SHAPE_REPRESENTATION", &[item]);
        file.product("Mapped", holder);
        (file.bytes(), block)
    };
    stand_at(&try_read(&hybrid(0.0).0).unwrap(), &[[5.0; 3]], &[]);
    let (moved, block) = hybrid(100.0);
    assert_eq!(refused(&moved), misplaced(block, [0; 3], [100, 0, 0]));
}

#[test]
fn a_tie_of_two_shapes_that_brings_nothing_is_named_with_the_solid_it_doesnt_bring() {
    // A cube in a part, and a second in a shape of no part's, tied to the part's or to another of
    // no part's that has a frame alone. OCCT starts from the parts, and goes from shape to shape
    // by a plain relationship of the two alone, not by one of the general kind.
    const GENERAL: &str = "REPRESENTATION_RELATIONSHIP";
    for (kind, is_the_parts) in [(TIE, true), (TIE, false), (GENERAL, true), (GENERAL, false)] {
        let (mut file, _) = cube();
        let own = file.of_kind("ADVANCED_BREP_SHAPE_REPRESENTATION")[0];
        let [bare, other] = [(); 2].map(|()| file.representation("SHAPE_REPRESENTATION", &[]));
        let second = file.block([100.0, 0.0, 0.0], [10.0; 3]);
        let held = file.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[second]);
        let tie = file.tie(kind, if is_the_parts { own } else { bare }, held);
        let read = try_read(&file.bytes());
        let read = read.unwrap_or_else(|error| panic!("{kind}, {is_the_parts}: {error}"));
        let mut uses = StepUses::default();
        if kind == TIE && is_the_parts {
            stand_at(&read, &[[5.0; 3], [105.0, 5.0, 5.0]], &[]);
            uses.placed = 1;
        } else {
            stand_at(&read, &[[5.0; 3]], &[second, tie]);
            uses.left = 1;
        }
        assert_eq!(read.uses, uses, "{kind}, {is_the_parts}");
        // Between two shapes of nothing it loses nothing, and the second cube is in no part.
        file.replace(tie, format!("{kind}('','',#{bare},#{other})"));
        let read = try_read(&file.bytes()).unwrap();
        stand_at(&read, &[[5.0; 3]], &[second]);
        let uses = StepUses {
            bare: 1,
            ..StepUses::default()
        };
        assert_eq!(read.uses, uses, "{kind}, between two of nothing");
    }
}

#[test]
fn a_solid_left_behind_by_a_millimetre_is_refused_however_far_its_frames_are() {
    // A thousand kilometres out, where two places may be a micrometre apart and be one, and no
    // more.
    let mut file = StepText::new();
    let [first, second] = [0.0, 50.0].map(|y| file.block([0.0, y, 0.0], [10.0; 3]));
    let [shape, tied] = [first, second]
        .map(|block| file.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[block]));
    file.tie(TIE, tied, shape);
    let [from, to] = [999_999_998.0, 999_999_999.0].map(|x| unturned(&mut file, [x, 0.0, 0.0]));
    let map = file.add(format!("REPRESENTATION_MAP(#{from},#{shape})"));
    let item = file.add(format!("MAPPED_ITEM('',#{map},#{to})"));
    let holder = file.representation("SHAPE_REPRESENTATION", &[item]);
    file.product("Mapped", holder);
    assert_eq!(refused(&file.bytes()), misplaced(second, [0; 3], [1, 0, 0]));
}

#[test]
fn shapes_tied_to_a_mapped_one_are_counted_with_it() {
    // Each level's shape maps the one below, and is tied to another that maps it too: 2ⁿ ways
    // down to the cube.
    let doubled = |deep: usize| {
        let mut file = StepText::new();
        let block = file.block([0.0; 3], [1.0; 3]);
        let mut held = file.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[block]);
        for _ in 0..deep {
            let [shape, tied] = [(); 2].map(|()| {
                let to = unturned(&mut file, [0.0; 3]);
                let item = file.mapped(held, to);
                file.representation("SHAPE_REPRESENTATION", &[item])
            });
            file.tie("SHAPE_REPRESENTATION_RELATIONSHIP", shape, tied);
            held = shape;
        }
        file.product("Mapped", held);
        file.bytes()
    };
    assert!(try_read(&doubled(5)).is_ok());
    for deep in [17, 40, 500] {
        let says = refused(&doubled(deep));
        assert!(
            says.starts_with("the STEP file's assembly comes to at least "),
            "{deep}: {says}"
        );
    }
}

#[test]
fn a_part_of_a_parts_shape_is_counted_with_it() {
    // A part whose own shape is one cube, and 20 more are stated of an aspect of it, doubled
    // by assemblies.
    let doubled = |deep: usize| {
        let mut file = StepText::new();
        let block = file.block([0.0; 3], [1.0; 3]);
        let mut held = file.part("Cube", &[block]);
        let of = file.of_kind("PRODUCT_DEFINITION_SHAPE")[0];
        let more: Vec<Id> = (1..=20)
            .map(|n| file.block([0.0, 2.0 * f64::from(n), 0.0], [1.0; 3]))
            .collect();
        let more = file.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &more);
        let aspect = file.add(format!("SHAPE_ASPECT('','',#{of},.T.)"));
        let property = file.add(format!("PROPERTY_DEFINITION('','',#{aspect})"));
        file.add(format!(
            "SHAPE_DEFINITION_REPRESENTATION(#{property},#{more})"
        ));
        for n in 0..deep {
            let holder = file.part(&format!("Pair {n}"), &[]);
            for x in [0.0, 2.0] {
                let to = unturned(&mut file, [x * libm::exp2(n as f64), 0.0, 0.0]);
                file.place(holder, held, to);
            }
            held = holder;
        }
        file.bytes()
    };
    assert_eq!(tally(&try_read(&doubled(2)).unwrap()), (4 * 21, 0));
    // As `doubled` says, 5·2¹² − 2, and 21 more at each of the 2¹² places of the cube's part.
    assert_eq!(
        refused(&doubled(12)),
        "the STEP file's assembly comes to at least 106494 parts, shapes, and solids, more than \
         the 100000 Silico reads"
    );
}

#[test]
fn a_solid_a_drawing_brings_again_is_counted_once() {
    // 600 cubes, brought again by the drawing their part's shape is tied to: 1200 in all, of
    // 600 places.
    let mut file = StepText::new();
    let cubes: Vec<Id> = (0..600)
        .map(|n| file.block([2.0 * f64::from(n), 0.0, 0.0], [1.0; 3]))
        .collect();
    let part = file.part("Cubes", &cubes);
    let drawing = file.representation("SHAPE_REPRESENTATION", &cubes);
    file.tie(
        "MECHANICAL_DESIGN_AND_DRAUGHTING_RELATIONSHIP",
        drawing,
        part.shape,
    );
    assert_eq!(tally(&try_read(&file.bytes()).unwrap()), (600, 0));
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 200, ..ProptestConfig::default() })]

    /// Read, refused, or, for one in some thousands, a worker brought down
    /// (docs/ports/step-import.md, *Hostile files*), and never a hang.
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
        let (_, outcome) = ends(&mut step(), bytes);
        prop_assert!(
            outcome.ends_with("not") || outcome == "InvalidInput" || outcome == "WorkerCrashed",
            "{from}..{to}: {outcome}"
        );
    }

    /// A cube about as small as two points may be apart: itself, or no sound solid, and never a
    /// worker that contradicts itself (OCCT gave one of 1e-7 mm, healed, a face of an area
    /// below 0).
    #[test]
    fn a_speck_is_itself_or_no_solid(exponent in -9.0f64..-5.0) {
        let size = libm::exp10(exponent);
        let mut file = StepText::new();
        let speck = file.block([0.0; 3], [size; 3]);
        file.part("Speck", &[speck]);
        let read = try_read(&file.bytes()).unwrap();
        prop_assert_eq!(read.shapes.len(), 1);
        if let StepCame::Solid(solid) = &read.shapes[0].came {
            let volume = size * size * size;
            prop_assert!((solid.summary.volume - volume).abs() <= 1e-6 * volume, "{size}");
        } else {
            // A sixth of its size on average is no thickness up to 6e-7 mm.
            prop_assert!(size < 6.1e-7, "{size}: {:?}", read.shapes[0].came);
        }
    }

    #[test]
    fn a_box_of_any_size_in_any_unit_is_itself_or_said_to_be_too_far(
        size in proptest::array::uniform3(-3.0f64..7.0),
        unit in prop_oneof![Just(1.0), Just(25.4), Just(1000.0), Just(0.001)],
    ) {
        let size = size.map(libm::exp10);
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
        match &read.shapes[0].came {
            StepCame::Solid(solid) => {
                prop_assert_eq!(read.solids[0].far.is_some(), far, "{:?}", size);
                prop_assert!(
                    (solid.summary.volume - volume).abs() <= 1e-6 * volume,
                    "{} for {volume}, {size:?} in {}",
                    solid.summary.volume,
                    real(unit)
                );
            }
            other => prop_assert!(false, "{other:?} for {size:?} in {}", real(unit)),
        }
    }
}
