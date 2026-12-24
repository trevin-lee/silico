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
use super::step_text::{Angle, Id, Length, Part, StepText, real};

use proptest::prelude::*;
use silico_core::step_worker::StepWorker;
use silico_core::{Error, ErrorCode};
use silico_protocol::vec3::dot;
use silico_protocol::{Blob, StepCame, StepRead};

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
            format!("the STEP file's entity #{point} isn't written as its kind is")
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
    let gone = good.ids().last().unwrap() + 1;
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
        // A reference to nothing, to another kind, and left out.
        (
            first("VECTOR"),
            format!("VECTOR('',#{gone},1.)"),
            "Entity has illegal type",
        ),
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
                "the STEP file's assembly comes to at least {places} places, more than the 100000 \
                 Silico reads"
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
    // The shape holds the cube, and each definition gives the part 20,001 more: listed up to
    // the 100,001st, in the fifth. So the part is at one place, its shape and the cube in it at
    // five, and the other 99,995 are the tied one's.
    assert_eq!(file.of_kind("MANIFOLD_SOLID_BREP"), [cube]);
    assert_eq!(
        refused(&file.bytes()),
        "the STEP file's assembly comes to at least 100006 places, more than the 100000 Silico \
         reads"
    );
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
        for (file, _) in placed_by(|file| file.operator([100.0, 0.0, 0.0], 1.0, axes)) {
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
    let unsaid = "doesn't say which way each of its three axes points, so what it places could \
                  be mirrored";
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

/// What says what a part's shape is made of and where a part stands, as the files here write it.
const PLACES: [&str; 9] = [
    "ADVANCED_BREP_SHAPE_REPRESENTATION",
    "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION",
    "ITEM_DEFINED_TRANSFORMATION",
    "MAPPED_ITEM",
    "NEXT_ASSEMBLY_USAGE_OCCURRENCE",
    "REPRESENTATION_MAP",
    "SHAPE_DEFINITION_REPRESENTATION",
    "SHAPE_REPRESENTATION_RELATIONSHIP",
    "( REPRESENTATION_RELATIONSHIP",
];

/// A cube 100 along x, by its part's use in an assembly, the part's shape tied to the
/// representation that holds it; and by a mapped item. And the last of the cube's entities.
fn placed_cubes() -> ([StepText; 2], Id) {
    let to = |file: &mut StepText| file.placement([100.0, 0.0, 0.0], Z, X);
    let mut used = StepText::new();
    let block = used.block([0.0; 3], [10.0; 3]);
    let held = used.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[block]);
    let shape = used.representation("SHAPE_REPRESENTATION", &[]);
    used.tie("SHAPE_REPRESENTATION_RELATIONSHIP", shape, held);
    let definition = used.product("Cube", shape);
    let root = used.part("Root", &[]);
    let there = to(&mut used);
    used.place(root, Part { definition, shape }, there);
    let mut mapped = StepText::new();
    assert_eq!(mapped.block([0.0; 3], [10.0; 3]), block);
    let shape = mapped.representation("ADVANCED_BREP_SHAPE_REPRESENTATION", &[block]);
    let there = to(&mut mapped);
    let item = mapped.mapped(shape, there);
    mapped.part("Mapped", &[item]);
    ([used, mapped], block)
}

#[test]
fn a_placement_that_is_another_or_isnt_there_never_puts_a_solid_elsewhere() {
    // Each entity but the cube's own in turn, each of its references made nothing, one that
    // isn't in the file, and the cube's shell: whatever comes, the cube is never put elsewhere,
    // or twice, or left out in silence, and one that says where a part stands is refused by
    // name when it's nothing. (OCCT puts a part whose transformation it can't read where it was
    // drawn, and goes through a shape that is no part's until the worker is down.)
    let (files, block) = placed_cubes();
    let is_there = |read: &StepRead| {
        let [at] = stand(read)[..] else {
            return false;
        };
        zip(at, [105.0, 5.0, 5.0]).all(|(at, to)| (at - to).abs() < 1e-9)
    };
    let mut wrong = Vec::new();
    let mut refused = BTreeSet::new();
    for good in files {
        assert!(is_there(&try_read(&good.bytes()).unwrap()));
        let gone = format!("#{}", good.ids().last().unwrap() + 1);
        let shell = format!("#{}", good.of_kind("CLOSED_SHELL")[0]);
        // A representation with no context gives no units, which is said instead.
        let context = format!("#{})", good.context());
        for id in good.ids().filter(|&id| id > block) {
            let entity = good.entity(id).to_owned();
            let place = PLACES.into_iter().find(|kind| entity.starts_with(kind));
            let named = format!("the STEP file's entity #{id} isn't written as its kind is (");
            for (at, _) in entity.match_indices('#') {
                let rest = entity[at + 1..].trim_start_matches(|c: char| c.is_ascii_digit());
                let place = place.filter(|_| entity[at..] != context);
                for other in ["$", &gone, &shell] {
                    let entity = format!("{}{other}{rest}", &entity[..at]);
                    let mut file = good.clone();
                    file.replace(id, entity.clone());
                    let nothing = place.filter(|_| other != shell);
                    match (try_read(&file.bytes()), nothing) {
                        (Err(error), Some(kind)) if error.message().starts_with(&named) => {
                            refused.insert(kind);
                        }
                        (Err(error), None) if error.code() == ErrorCode::InvalidInput => {}
                        (Ok(read), None)
                            if is_there(&read)
                                || (stand(&read).is_empty() && read.unplaced > 0) => {}
                        (Ok(read), _) => {
                            let at = stand(&read);
                            wrong.push(format!("{entity}: {at:?}, {} left", read.unplaced));
                        }
                        (Err(error), _) => wrong.push(format!("{entity}: {error}")),
                    }
                }
            }
        }
    }
    assert_eq!(wrong, [""; 0]);
    assert_eq!(refused, BTreeSet::from(PLACES));
}

#[test]
fn a_placement_by_what_is_no_frame_is_refused_naming_it() {
    // The cube's shell where a frame is: from it, and to it, in the transformation a part is
    // placed by, and in a map and the item that maps it.
    let ([used, mapped], _) = placed_cubes();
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
                    "the STEP file's placement #{placement} gives no two frames to place by, nor \
                     an operator, so where it puts a part isn't known"
                ),
                "{other}"
            );
        }
        assert_eq!(changed, if kind.starts_with("ITEM") { 2 } else { 1 });
    }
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
