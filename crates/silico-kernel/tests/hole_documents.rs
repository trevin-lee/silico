//! M6.12 on the real kernel: holes rebuilt through the document (docs/ports/hole.md, section
//! 7.10). Every volume is worked by hand; FreeCAD 1.1.3's, where section 1 observed it, is
//! named beside it. Sketches are solved as stored, by the fake sketch solver.

use super::close::assert_close;
use super::holes::{
    NONE, at, counterbore, countersink, flat, hole, plate, pointed, points, through,
};
use super::pattern_docs::{self, down, map, summary, up, with};
use super::rebuilt::{HANG, WORKER, assert_counts, built};
use super::sweeps::{pad, rectangle};

use std::collections::BTreeSet;
use std::f64::consts::PI;
use std::path::Path;

use silico_core::ErrorCode;
use silico_core::command::wire::{Layout, ToWire, write as wire};
use silico_core::fake::FakeSketches;
use silico_core::naming::{ElementMap, Name, Role};
use silico_core::pool::KernelPool;
use silico_core::recompute::{FeatureOutcome, Model};

/// A block `size` across and `height` high from a square at the origin's corner, padded
/// down from xy, so its top is the xy plane: `p0000001`.
fn block_down(size: f64, height: &str) -> Vec<String> {
    vec![
        rectangle("s0000001", "xy", [0.0, 0.0], size, size),
        pad("p0000001", None, "s0000001", &down(height)),
    ]
}

/// TestHole's 10 mm cube, from the origin up, and a hole at its centre drilled up into it
/// from below (`reversed`, along the xy sketch's normal), as TestHole's sketch on the XY
/// plane reversed drills it.
fn test_hole(head: &str, extent: &str) -> Vec<String> {
    vec![
        rectangle("s0000001", "xy", [0.0, 0.0], 10.0, 10.0),
        pad("p0000001", None, "s0000001", &up("10")),
        at("s0000002", "xy", &[[5.0, 5.0]]),
        hole("h0000001", "p0000001", "s0000002", "6", head, extent),
    ]
}

#[test]
fn testholes_four_ports_remove_what_their_volumes_by_hand_say() {
    // docs/ports/hole.md, section 5 and 7.10: the cube's 1000 less each, by hand.
    let tan59 = libm::tan(59.0_f64.to_radians());
    for (what, head, extent, volume, faces) in [
        (
            "plain",
            NONE.to_owned(),
            flat("10", true),
            1000.0 - 90.0 * PI,
            None,
        ),
        (
            "counterbore",
            counterbore("8", "5"),
            flat("10", true),
            1000.0 - 125.0 * PI,
            None,
        ),
        (
            "countersink",
            countersink("9", "90"),
            flat("10", true),
            1000.0 - 97.875 * PI,
            None,
        ),
        (
            "drill point to the tip",
            NONE.to_owned(),
            pointed("10", "118", "tip", true),
            1000.0 - 9.0 * PI * (10.0 - 2.0 / tan59),
            Some(8),
        ),
    ] {
        let model = built(&test_hole(&head, &extent));
        let s = summary(&model, "h0000001");
        assert_close(what, s.volume, volume, 1e-9);
        if let Some(faces) = faces {
            assert_eq!(s.faces, faces, "{what}");
        }
    }
}

#[test]
fn a_blind_hole_into_a_cube_removes_its_volume_by_hand_with_freecads_counts() {
    // Section 1's table, by hand: ⌀6, 10 deep, into a 20 mm cube from its top. To the
    // shoulder, 9π(10 + 1/tan 59°) = 299.732273 (FreeCAD 299.732272582; 8, 17, 11); flat,
    // 90π (FreeCAD 282.743338823; 8, 15, 10).
    let tan59 = libm::tan(59.0_f64.to_radians());
    for (extent, removed, counts) in [
        (
            pointed("10", "118", "shoulder", false),
            9.0 * PI * (10.0 + 1.0 / tan59),
            [8, 17, 11],
        ),
        (flat("10", false), 90.0 * PI, [8, 15, 10]),
    ] {
        let model = built(&with(
            block_down(20.0, "20"),
            &[
                at("s0000002", "xy", &[[10.0, 10.0]]),
                hole("h0000001", "p0000001", "s0000002", "6", NONE, &extent),
            ],
        ));
        assert_close(
            &extent,
            8000.0 - summary(&model, "h0000001").volume,
            removed,
            1e-9,
        );
        assert_counts(&model, "h0000001", counts);
    }
}

#[test]
fn a_counterbore_and_a_countersink_through_a_plate_remove_their_volumes_by_hand() {
    // Section 7.10: ⌀6.6 through 10, a counterbore ⌀11 × 6.4: π(3.3² · 3.6 + 5.5² · 6.4) =
    // 232.804π (FreeCAD 731.375336126; 9 faces); a countersink ⌀13.4 × 90°, its cone 3.4
    // deep: 160.149333π (FreeCAD 503.123969077).
    for (head, removed, faces) in [
        (counterbore("11", "6.4"), 232.804 * PI, Some(9)),
        (
            countersink("13.4", "90"),
            PI * (3.4 / 3.0 * (6.7 * 6.7 + 6.7 * 3.3 + 3.3 * 3.3) + 3.3 * 3.3 * 6.6),
            Some(8),
        ),
    ] {
        let model = built(&with(
            plate(),
            &[
                at("s0000002", "xy", &[[0.0, 0.0]]),
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000002",
                    "6.6",
                    &head,
                    &through(false),
                ),
            ],
        ));
        let s = summary(&model, "h0000001");
        assert_close(&head, 16000.0 - s.volume, removed, 1e-9);
        if let Some(faces) = faces {
            assert_eq!(s.faces, faces, "{head}");
        }
    }
}

#[test]
fn four_points_are_four_holes_in_one_cut() {
    // Four points at (±10, ±10) on the plate, ⌀6 through: 360π (FreeCAD 1130.973355292;
    // 10 faces).
    let model = built(&with(
        plate(),
        &[
            at(
                "s0000002",
                "xy",
                &[[-10.0, -10.0], [10.0, -10.0], [10.0, 10.0], [-10.0, 10.0]],
            ),
            hole(
                "h0000001",
                "p0000001",
                "s0000002",
                "6",
                NONE,
                &through(false),
            ),
        ],
    ));
    let s = summary(&model, "h0000001");
    assert_close("four holes", 16000.0 - s.volume, 360.0 * PI, 1e-9);
    assert_eq!(s.faces, 10);
}

/// The roles every name in `map` writes, wherever in the name they are.
fn roles(map: &ElementMap) -> BTreeSet<&'static str> {
    fn walk(name: &Name, found: &mut BTreeSet<&'static str>) {
        if let Name::Role { role, .. } = name {
            found.insert(role.word());
        }
        let parts: Vec<&Name> = match name {
            Name::Element { .. } | Name::Sketch { .. } => Vec::new(),
            Name::Derived { first, more, .. } => std::iter::once(first)
                .chain(more)
                .map(|source| source.name.as_ref())
                .collect(),
            Name::Upper { upper, more, .. } => std::iter::once(upper)
                .chain(more)
                .map(AsRef::as_ref)
                .collect(),
            Name::Lower { first, more, .. } => std::iter::once(first)
                .chain(more)
                .map(AsRef::as_ref)
                .collect(),
            Name::Duplicate { name, .. }
            | Name::Modified { name, .. }
            | Name::Copy { of: name, .. }
            | Name::Role { point: name, .. }
            | Name::Turn { of: name, .. } => vec![name.as_ref()],
        };
        for part in parts {
            walk(part, found);
        }
    }
    let mut found = BTreeSet::new();
    for (_, names) in map.iter() {
        for name in names {
            walk(name, &mut found);
        }
    }
    found
}

#[test]
fn the_roles_the_grammar_holds_are_exactly_those_some_holes_element_carries() {
    // Decision 5: every head (none, a counterbore, a countersink), every end (flat, a drill
    // point to the shoulder and to the tip, through all), into the 20 mm cube from its top;
    // and each head flat and pointed inside a block, a void, where its top survives. The
    // roles their names use are exactly the grammar's: `axis` sweeps nothing, and a whole
    // turn's flat face has no vertex at its middle, so `center` and `bottom` name nothing.
    let heads = [
        NONE.to_owned(),
        counterbore("10", "3"),
        countersink("12", "90"),
    ];
    let ends = [
        flat("10", false),
        pointed("10", "118", "shoulder", false),
        pointed("10", "118", "tip", false),
        through(false),
    ];
    let mut found = BTreeSet::new();
    for head in &heads {
        for end in &ends {
            let model = built(&with(
                block_down(20.0, "20"),
                &[
                    at("s0000002", "xy", &[[10.0, 10.0]]),
                    hole("h0000001", "p0000001", "s0000002", "6", head, end),
                ],
            ));
            found.extend(roles(&map(&model, "h0000001")));
        }
        for end in [flat("5", false), pointed("5", "118", "shoulder", false)] {
            // A block centred on the origin, the hole drilled from the xz plane, inside it.
            let model = built(&[
                rectangle("s0000001", "xy", [-10.0, -10.0], 20.0, 20.0),
                pad("p0000001", None, "s0000001", &down("20")),
                points("s0000002", "xz", &[("pa000001", [0.0, -10.0], false)]),
                hole("h0000001", "p0000001", "s0000002", "4", head, &end),
            ]);
            let named = roles(&map(&model, "h0000001"));
            assert!(named.contains("top"), "{head} {end}: {named:?}");
            found.extend(named);
        }
    }
    let grammar: BTreeSet<&str> = Role::NAMED.iter().map(|role| role.word()).collect();
    assert_eq!(found, grammar);
    for unnamed in [Role::Axis, Role::Center, Role::Bottom] {
        assert!(!Role::NAMED.contains(&unnamed), "{unnamed:?}");
    }
}

/// The names of `model`'s `feature`, written out.
fn written(model: &Model, feature: &str) -> Vec<String> {
    pattern_docs::names(&map(model, feature))
        .into_iter()
        .map(|(_, name)| name)
        .collect()
}

/// `h0000001`'s element named `name`, of the point `pa000001` of `s0000002`.
fn at_point(kind: &str, source: &str) -> String {
    format!("h0000001.hole.{kind}({source} s0000002.sketch.Vertex.pa000001)")
}

#[test]
fn a_holes_rim_and_wall_are_named_by_their_roles_and_a_rim_through_a_face_by_the_section() {
    // Section 7.6's table, measured as S4 measured a pocket's (M3.6's two cases). The plate
    // under xy, a hole through it from its top: the rim where the sketch lies in the face is
    // the point's circle, `G rim`; the wall `G wall`; its seam `M wall`; where it leaves
    // through the plate's bottom, the pad's end face (`G s0000001.sketch.Face1`) and the
    // wall's section. A box from z 5 to
    // 15, a hole up through it from a sketch on xy below it: both rims are sections, the
    // box's face and the wall's.
    let model = built(&with(
        plate(),
        &[
            at("s0000002", "xy", &[[0.0, 0.0]]),
            hole(
                "h0000001",
                "p0000001",
                "s0000002",
                "6",
                NONE,
                &through(false),
            ),
        ],
    ));
    let names = written(&model, "h0000001");
    for name in [
        at_point("Edge", "G rim"),
        at_point("Face", "G wall"),
        at_point("Edge", "M wall"),
        format!(
            "h0000001.hole.Edge(G p0000001.pad.Face(G s0000001.sketch.Face1), G {})",
            at_point("Face", "G wall")
        ),
    ] {
        assert!(names.contains(&name), "{name}: {names:#?}");
    }
    let model = built(&[
        super::sweeps::box_at("k0000001", [-20.0, -20.0, 5.0], 40.0, 40.0, 10.0),
        at("s0000002", "xy", &[[0.0, 0.0]]),
        hole(
            "h0000001",
            "k0000001",
            "s0000002",
            "6",
            NONE,
            &through(true),
        ),
    ]);
    let names = written(&model, "h0000001");
    for face in ["k0000001.box.Face5", "k0000001.box.Face6"] {
        let section = format!(
            "h0000001.hole.Edge(G {face}, G {})",
            at_point("Face", "G wall")
        );
        assert!(names.contains(&section), "{section}: {names:#?}");
    }
    assert!(!names.contains(&at_point("Edge", "G rim")), "{names:#?}");
}

#[test]
fn the_walls_name_is_the_same_under_any_head_and_the_edge_atop_it_never_is() {
    // Decision 5: a curve's role names its face whatever its neighbours, and a point's the
    // two curves meeting there, so the wall's top edge is `rim`, `bore_step`, or `sink_step`.
    let mut tops = Vec::new();
    for (head, top) in [
        (NONE.to_owned(), "G rim"),
        (counterbore("11", "3"), "G bore_step"),
        (countersink("12", "90"), "G sink_step"),
    ] {
        let model = built(&with(
            plate(),
            &[
                at("s0000002", "xy", &[[0.0, 0.0]]),
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000002",
                    "6",
                    &head,
                    &through(false),
                ),
            ],
        ));
        let names = written(&model, "h0000001");
        assert!(
            names.contains(&at_point("Face", "G wall")),
            "{head}: {names:#?}"
        );
        assert!(names.contains(&at_point("Edge", top)), "{head}: {names:#?}");
        tops.push((at_point("Edge", top), names));
    }
    for (i, (top, _)) in tops.iter().enumerate() {
        for (j, (_, names)) in tops.iter().enumerate() {
            assert_eq!(names.contains(top), i == j, "{top} in head {j}'s names");
        }
    }
}

#[test]
fn each_holes_elements_are_named_for_its_own_point_and_none_is_a_copy() {
    // Section 7.6: every hole's elements are the tool's, named with its point in place of
    // the first's; no `C`, which only a pattern's copies write.
    let model = built(&with(
        plate(),
        &[
            at(
                "s0000002",
                "xy",
                &[[-10.0, -10.0], [10.0, -10.0], [10.0, 10.0], [-10.0, 10.0]],
            ),
            hole(
                "h0000001",
                "p0000001",
                "s0000002",
                "6",
                NONE,
                &through(false),
            ),
        ],
    ));
    let names = written(&model, "h0000001");
    for point in ["pa000001", "pa000002", "pa000003", "pa000004"] {
        for name in [
            format!("h0000001.hole.Face(G wall s0000002.sketch.Vertex.{point})"),
            format!("h0000001.hole.Edge(G rim s0000002.sketch.Vertex.{point})"),
        ] {
            assert!(names.contains(&name), "{name}");
        }
    }
    assert!(!names.iter().any(|name| name.contains("(C")), "{names:#?}");
}

/// A chamfer `c0000001` of `h0000001`'s `edge`, 0.5 each way.
fn chamfer(edge: &str) -> String {
    format!(
        r#"{{"id": "c0000001", "type": "chamfer", "v": 1, "name": "Chamfer", "base": "h0000001", "edges": ["{edge}"], "size": {{"distance": 0.5}}}}"#
    )
}

#[test]
fn a_chamfer_on_a_holes_rim_is_found_again_for_a_new_diameter_and_broken_by_a_counterbore() {
    // Section 7.10's references: the plate's top rim of a ⌀6 hole through 10, chamfered 0.5
    // by name, removes π · 0.5² · (3 + 0.5/3) = 2.487094 (Pappus: the chamfer's triangle,
    // 0.125, about the axis at its centroid's radius); at ⌀8 it's found again, π · 0.5² ·
    // (4 + 0.5/3) = 3.272492; with a counterbore its rim is `bore_rim`, so the reference is
    // `reference_broken`, with candidates, none taken.
    let rim = at_point("Edge", "G rim");
    for (diameter, removed) in [
        ("6", PI * 0.25 * (3.0 + 0.5 / 3.0)),
        ("8", PI * 0.25 * (4.0 + 0.5 / 3.0)),
    ] {
        let model = built(&with(
            plate(),
            &[
                at("s0000002", "xy", &[[0.0, 0.0]]),
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000002",
                    diameter,
                    NONE,
                    &through(false),
                ),
                chamfer(&rim),
            ],
        ));
        let before = summary(&model, "h0000001").volume;
        let after = summary(&model, "c0000001").volume;
        assert_close(diameter, before - after, removed, 1e-9);
    }
    let model = built(&with(
        plate(),
        &[
            at("s0000002", "xy", &[[0.0, 0.0]]),
            hole(
                "h0000001",
                "p0000001",
                "s0000002",
                "6",
                &counterbore("11", "3"),
                &through(false),
            ),
            chamfer(&rim),
        ],
    ));
    let error = broken(&model, "c0000001");
    assert_eq!(error.code(), ErrorCode::ReferenceBroken);
    assert!(!error.candidates().is_empty(), "{error:?}");
    assert!(!error.candidates().contains(&rim));
}

/// A feature's first broken reference.
fn broken(model: &Model, feature: &str) -> silico_core::Error {
    match model.outcome(&super::sweeps::id(feature)) {
        Some(FeatureOutcome::Broken { errors, .. }) => errors[0].clone(),
        other => panic!("{feature}: {other:?}"),
    }
}

#[test]
fn a_fillet_on_a_flat_holes_shoulder_breaks_once_the_hole_has_a_drill_point() {
    // Section 7.10: the circle where a flat floor meets the wall is `shoulder`; a drill
    // point's is `tip_shoulder`, so the reference breaks rather than moving to it.
    let fillet = |extent: &str| {
        built(&with(
            block_down(20.0, "20"),
            &[
                at("s0000002", "xy", &[[10.0, 10.0]]),
                hole("h0000001", "p0000001", "s0000002", "6", NONE, extent),
                format!(
                    r#"{{"id": "f0000001", "type": "fillet", "v": 1, "name": "Fillet", "base": "h0000001", "edges": ["{}"], "radius": 0.5}}"#,
                    at_point("Edge", "G shoulder")
                ),
            ],
        ))
    };
    let model = fillet(&flat("10", false));
    assert!(matches!(
        model.outcome(&super::sweeps::id("f0000001")),
        Some(FeatureOutcome::Built { .. })
    ));
    let model = fillet(&pointed("10", "118", "shoulder", false));
    assert_eq!(
        broken(&model, "f0000001").code(),
        ErrorCode::ReferenceBroken
    );
}

#[test]
fn a_hole_goes_at_each_point_that_isnt_construction_and_nothing_else() {
    // Decision 2, section 7.10's positions, ⌀2 through the plate: a construction line with
    // construction ends and a lone point, one hole (FreeCAD's 10π); the line and its ends not
    // construction, three (30π, where FreeCAD makes one); a construction circle about a
    // point that isn't construction, a hole at its centre; a circle about a construction
    // point, none there.
    let sketch = |line: bool, ends: bool, circle: bool, center: bool| {
        format!(
            r#"{{"id": "s0000002", "type": "sketch", "v": 1, "name": "Points", "plane": "xy", "points": [{{"id": "pa000001", "x": -10, "y": 0, "construction": {ends}}}, {{"id": "pa000002", "x": 10, "y": 0, "construction": {ends}}}, {{"id": "pb000001", "x": 0, "y": 10, "construction": false}}, {{"id": "pc000001", "x": 0, "y": -10, "construction": {center}}}], "lines": [{{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": {line}}}], "circles": [{{"id": "ca000001", "center": "pc000001", "radius": 5, "construction": {circle}}}], "arcs": [], "constraints": []}}"#
        )
    };
    for (line, ends, circle, center, holes) in [
        (true, true, true, true, 1.0),
        (false, false, true, true, 3.0),
        (true, true, true, false, 2.0),
        (true, true, false, true, 1.0),
    ] {
        let model = built(&with(
            plate(),
            &[
                sketch(line, ends, circle, center),
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000002",
                    "2",
                    NONE,
                    &through(false),
                ),
            ],
        ));
        assert_close(
            &format!("{line} {ends} {circle} {center}"),
            16000.0 - summary(&model, "h0000001").volume,
            holes * 10.0 * PI,
            1e-9,
        );
    }
}

#[test]
fn a_hole_past_the_plates_edge_removes_nothing_and_is_warned_of_in_the_designs_words() {
    // Decision 8, section 7.5's example byte for byte: five holes on a 100 mm plate, the
    // fifth at x 110: four holes' volume, the warning naming that point alone.
    let model = built(&[
        rectangle("s0000001", "xy", [-50.0, -30.0], 100.0, 60.0),
        pad("p0000001", None, "s0000001", &down("10")),
        points(
            "s0000003",
            "xy",
            &[
                ("e0000001", [-20.0, -10.0], false),
                ("e0000002", [20.0, -10.0], false),
                ("e0000003", [20.0, 10.0], false),
                ("e0000004", [-20.0, 10.0], false),
                ("e0000005", [110.0, 0.0], false),
            ],
        ),
        hole(
            "h0000001",
            "p0000001",
            "s0000003",
            "6",
            NONE,
            &through(false),
        ),
    ]);
    assert_close(
        "four holes",
        60000.0 - summary(&model, "h0000001").volume,
        360.0 * PI,
        1e-9,
    );
    let spared = model
        .document()
        .features
        .iter()
        .map(|f| f.id.clone())
        .collect();
    let warnings = silico_core::warnings::of(&model, &spared);
    let written: Vec<String> = warnings
        .listed()
        .iter()
        .map(|warning| wire(&warning.to_wire(), Layout::Canonical).unwrap())
        .collect();
    let example = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(
        "../silico-core/tests/contract/commands/examples/warning/holes-changed-nothing.json",
    ))
    .unwrap();
    assert_eq!(written, [example.trim_end()]);
    let design = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/ports/hole.md"),
    )
    .unwrap();
    let start = design
        .find("**The warning, `holes_changed_nothing`**")
        .unwrap();
    let block = design[start..]
        .split("```json\n")
        .nth(1)
        .unwrap()
        .split("\n```")
        .next()
        .unwrap();
    assert_eq!(written, [block]);
}

#[test]
fn a_hole_that_cuts_its_base_in_two_or_removes_nothing_is_refused_in_a_holes_words() {
    // S5 (a deliberate departure: FreeCAD keeps a piece or both) and S7, `kernel_failed`. A
    // bar 4 wide, a ⌀6 hole across its middle: two pieces. Every hole off the plate:
    // nothing removed.
    let model = built(&[
        rectangle("s0000001", "xy", [-10.0, -2.0], 20.0, 4.0),
        pad("p0000001", None, "s0000001", &down("4")),
        at("s0000002", "xy", &[[0.0, 0.0]]),
        hole(
            "h0000001",
            "p0000001",
            "s0000002",
            "6",
            NONE,
            &through(false),
        ),
    ]);
    let error = super::pattern_docs::failure(&model, "h0000001");
    assert_eq!(error.code(), ErrorCode::KernelFailed);
    assert_eq!(
        error.message(),
        "hole h0000001 cuts its base p0000001 in two: the result is 2 solids"
    );
    assert_eq!(
        error.suggestion(),
        Some("move the sketch's points or make the holes smaller, so the base stays in one piece")
    );
    let model = built(&with(
        plate(),
        &[
            at("s0000002", "xy", &[[100.0, 0.0], [0.0, 100.0]]),
            hole(
                "h0000001",
                "p0000001",
                "s0000002",
                "6",
                NONE,
                &through(false),
            ),
        ],
    ));
    let error = super::pattern_docs::failure(&model, "h0000001");
    assert_eq!(error.code(), ErrorCode::KernelFailed);
    assert!(
        error
            .message()
            .starts_with("hole h0000001 removes nothing from its base p0000001: the result's volume is the base's"),
        "{}",
        error.message()
    );
}

#[test]
fn freecads_element_map_test_drills_a_face_sketch_through_the_cube() {
    // TestTopologicalNamingProblem's testPartDesignElementMapHole (section 5): a sketch on
    // the 10 mm cube's top face, FreeCAD's default hole (⌀6, 25 deep to the shoulder, 118°),
    // through the cube: 90π removed, 7 faces, 15 edges, 10 vertices.
    let model = built(&[
        super::sweeps::box_at("b0000001", [0.0, 0.0, 0.0], 10.0, 10.0, 10.0),
        at("s0000001", "xy", &[[5.0, 5.0]]).replace(
            r#""plane": "xy""#,
            r#""plane": {"face": "b0000001.box.Face6", "x": "+x", "reversed": false}"#,
        ),
        hole(
            "h0000001",
            "b0000001",
            "s0000001",
            "6",
            NONE,
            &pointed("25", "118", "shoulder", false),
        ),
    ]);
    assert_close(
        "the cube's hole",
        1000.0 - summary(&model, "h0000001").volume,
        90.0 * PI,
        1e-9,
    );
    assert_counts(&model, "h0000001", [7, 15, 10]);
}

#[test]
fn a_hole_rebuilt_twice_is_the_same_bytes_and_names() {
    // Section 7.10's determinism: two engines, the same document, the same solid's bytes and
    // the same names.
    let features = with(
        plate(),
        &[
            at(
                "s0000002",
                "xy",
                &[[-10.0, -10.0], [10.0, -10.0], [10.0, 10.0]],
            ),
            hole(
                "h0000001",
                "p0000001",
                "s0000002",
                "6",
                &countersink("12", "90"),
                &pointed("8", "118", "tip", false),
            ),
        ],
    );
    let bytes = |model: &Model| match model.outcome(&super::sweeps::id("h0000001")) {
        Some(FeatureOutcome::Built { built, .. }) => built.shape.brep().as_bytes().to_vec(),
        other => panic!("{other:?}"),
    };
    let (first, second) = (built(&features), built(&features));
    assert_eq!(bytes(&first), bytes(&second));
    assert_eq!(written(&first, "h0000001"), written(&second, "h0000001"));
}

#[test]
fn several_holes_off_the_plate_are_warned_of_together_byte_for_byte() {
    // Decision 8 for two: one warning, both points, in ID order, the plural words.
    let model = built(&with(
        plate(),
        &[
            at("s0000002", "xy", &[[0.0, 0.0], [100.0, 0.0], [0.0, 100.0]]),
            hole(
                "h0000001",
                "p0000001",
                "s0000002",
                "6",
                NONE,
                &through(false),
            ),
        ],
    ));
    let spared = model
        .document()
        .features
        .iter()
        .map(|f| f.id.clone())
        .collect();
    let warnings = silico_core::warnings::of(&model, &spared);
    let written: Vec<String> = warnings
        .listed()
        .iter()
        .map(|warning| wire(&warning.to_wire(), Layout::Canonical).unwrap())
        .collect();
    assert_eq!(
        written,
        [
            r#"{"code": "holes_changed_nothing", "message": "hole h0000001: the holes at points pa000002 and pa000003 of sketch s0000002 remove nothing (no face of theirs is in the result)", "feature": "h0000001", "elements": ["pa000002", "pa000003"], "elements_total": 2, "parameter": "sketch", "cause": null, "suggestion": "move the points onto the base, or make them construction if no holes are meant there", "candidates": [], "ranking": [], "advice": null}"#
        ]
    );
}

#[test]
fn holes_from_an_xz_sketch_are_drilled_where_their_points_are_in_3d() {
    // The tests round's: two ⌀2 holes from (−10, 5) and (10, 5) on xz, at (∓10, 0, 5), along
    // +Y (against xz's normal, −Y) through all of a block 40 × 40 × 10 centred on the z axis:
    // each from y 0 to 20, 2 · 20π = 40π removed. Their centroids (∓10, 10, 5), so the
    // result's centre is (0, −400π / (16000 − 40π), 5).
    let model = built(&[
        rectangle("s0000001", "xy", [-20.0, -20.0], 40.0, 40.0),
        pad("p0000001", None, "s0000001", &up("10")),
        points(
            "s0000002",
            "xz",
            &[
                ("pa000001", [-10.0, 5.0], false),
                ("pa000002", [10.0, 5.0], false),
            ],
        ),
        hole(
            "h0000001",
            "p0000001",
            "s0000002",
            "2",
            NONE,
            &through(false),
        ),
    ]);
    let s = summary(&model, "h0000001");
    assert_close("removed", 16000.0 - s.volume, 40.0 * PI, 1e-9);
    let y = -400.0 * PI / (16000.0 - 40.0 * PI);
    assert!(s.center[0].abs() < 1e-9, "{:?}", s.center);
    assert_close("centre y", s.center[1], y, 1e-9);
    assert_close("centre z", s.center[2], 5.0, 1e-9);
}

#[test]
fn a_holes_freecad_form_writes_its_role_and_the_revolutions_code() {
    // Section 7.6, pinned: FreeCAD's form writes the role as Silico's text before its point's
    // form, and `RVL`, a revolve's code, for a hole's element: its wall generated by the
    // revolution at OCCT's first position, then modified by the cut, which writes `RVL` too.
    let model = built(&with(
        plate(),
        &[
            at("s0000002", "xy", &[[0.0, 0.0]]),
            hole(
                "h0000001",
                "p0000001",
                "s0000002",
                "6",
                NONE,
                &through(false),
            ),
        ],
    ));
    let map = map(&model, "h0000001");
    let wall = map
        .iter()
        .flat_map(|(_, names)| names.iter())
        .find(|name| name.to_string() == at_point("Face", "G wall"))
        .unwrap();
    assert_eq!(
        silico_core::naming::freecad::text(wall),
        "wall gpa000001v;SKT;:G;RVL;:M;RVL"
    );
}

// --- A hole's sketch edited through a state with no point (Fable's ruling FQ1b) ----------

mod no_point {
    use super::*;
    use silico_core::cache::Cache;
    use silico_core::command::{CheckModel, Response, Revision, Running, SessionId, Sessions};
    use silico_core::document::FeatureId;
    use silico_core::document::json::read;
    use silico_core::sketch::SketchSolver;

    pub fn answer<T>(running: Running<T>) -> Response<T> {
        running
            .wait_timeout(HANG)
            .unwrap_or_else(|_| panic!("the command didn't answer in {HANG:?}"))
    }

    pub fn opened(dir: &Path, text: &str) -> (Sessions<KernelPool>, SessionId) {
        let secret = dir.join("secret");
        let pool = KernelPool::start_on_demand(Path::new(WORKER), 2).unwrap();
        let sessions = Sessions::with_stand_ins(
            pool,
            move |cache: &Path| Cache::with_secret(cache, &secret),
            || Ok(Box::new(FakeSketches::new()) as Box<dyn SketchSolver>),
        );
        let path = dir.join("plate.silico");
        std::fs::write(&path, text).unwrap();
        let id = answer(sessions.open(&path, false)).session.unwrap().id;
        (sessions, id)
    }

    fn errors(sessions: &Sessions<KernelPool>, id: &SessionId) -> Vec<silico_core::Error> {
        answer(sessions.check(id, CheckModel::Current { fresh: false }))
            .result
            .unwrap()
            .problems
            .errors()
            .to_vec()
    }

    fn set_construction(sessions: &Sessions<KernelPool>, id: &SessionId, to: bool) {
        let revision: Revision = sessions.status(id).session.unwrap().revision;
        let set = answer(sessions.set_field(
            id,
            revision,
            FeatureId::new("s0000002").unwrap(),
            "points.pa000001.construction".to_owned(),
            read(to.to_string().as_bytes()).unwrap(),
        ));
        assert!(set.result.is_ok(), "{:?}", set.result);
    }

    #[test]
    fn a_holes_only_point_made_construction_is_taken_and_made_a_point_again_drills_it() {
        // The plate 40 × 40 × 10 and a through hole ⌀6 at its centre: 16000 − π · 3² · 10.
        let dir = tempfile::tempdir().unwrap();
        let features = with(
            plate(),
            &[
                at("s0000002", "xy", &[[0.0, 0.0]]),
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000002",
                    "6",
                    NONE,
                    &through(false),
                ),
            ],
        );
        let (sessions, id) = opened(dir.path(), &pattern_docs::document(&features));
        let drilled = 16000.0 - 90.0 * PI;
        let volume = |sessions: &Sessions<KernelPool>| {
            summary(&sessions.published(&id).result.unwrap().model, "h0000001").volume
        };
        // Its fingerprints written first, so a drift would be an error.
        let formatted = answer(sessions.format(&id, None, true));
        assert!(formatted.result.is_ok(), "{:?}", formatted.result);
        assert!(errors(&sessions, &id).is_empty());
        assert_close("drilled", volume(&sessions), drilled, 1e-9);
        // Its one point made construction: taken; the hole fails, in section 7.5's words.
        set_construction(&sessions, &id, true);
        let errors_now = errors(&sessions, &id);
        assert_eq!(errors_now.len(), 1, "{errors_now:#?}");
        let error = &errors_now[0];
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
        assert_eq!(error.feature(), Some("h0000001"), "{error:?}");
        assert_eq!(error.parameter(), Some("sketch"), "{error:?}");
        assert_eq!(
            error.message(),
            "sketch s0000002 has no point a hole goes at: a hole goes at each of its points that isn't construction, and all of its points are"
        );
        // Made a point again: drilled as before, no drift.
        set_construction(&sessions, &id, false);
        assert!(errors(&sessions, &id).is_empty());
        assert_close("drilled again", volume(&sessions), drilled, 1e-9);
    }
}

// --- A hole's diameter set to an expression, and to a number again (M7.5) ----------------

#[test]
fn a_holes_diameter_set_to_an_expression_is_drilled_at_its_value_and_a_number_replaces_it() {
    use no_point::{answer, opened};
    use silico_core::command::{Call, CheckModel, SessionId, Sessions};

    /// The command `name` called on `session`, `fields` its request's others: its result.
    fn call(sessions: &Sessions<KernelPool>, name: &str, fields: &str) -> serde_json::Value {
        let request = if fields.is_empty() {
            r#"{"session": "s1"}"#.to_owned()
        } else {
            format!(r#"{{"session": "s1", {fields}}}"#)
        };
        let Call::Running(calling) = sessions.call(name, &request) else {
            panic!("{name} is no command");
        };
        let answered = calling
            .wait_timeout(HANG)
            .unwrap_or_else(|_| panic!("{name} didn't answer in {HANG:?}"));
        let envelope: serde_json::Value = serde_json::from_str(&answered.text).unwrap();
        assert_eq!(envelope["ok"], true, "{name}: {}", answered.text);
        envelope["result"].clone()
    }
    let volume = |sessions: &Sessions<KernelPool>, id: &SessionId| {
        let checked = answer(sessions.check(id, CheckModel::Current { fresh: false }));
        assert!(checked.result.unwrap().problems.is_empty());
        summary(&sessions.published(id).result.unwrap().model, "h0000001").volume
    };

    // The plate 60 × 40 × 5, its hole ⌀6 through its middle.
    let text = pattern_docs::document(&[
        rectangle("s0000001", "xy", [-30.0, -20.0], 60.0, 40.0),
        pad("p0000001", None, "s0000001", &down("5")),
        at("s0000002", "xy", &[[0.0, 0.0]]),
        hole(
            "h0000001",
            "p0000001",
            "s0000002",
            "6",
            NONE,
            &through(false),
        ),
    ])
    .replacen(
        r#""features": ["#,
        r#""parameters": [{"name": "width", "kind": "length", "value": 40}], "features": ["#,
        1,
    );
    let dir = tempfile::tempdir().unwrap();
    let (sessions, id) = opened(dir.path(), &text);
    call(&sessions, "begin", "");
    let set = |value: &str, revision: u64| {
        call(
            &sessions,
            "set_field",
            &format!(
                r#""revision": {revision}, "feature": "h0000001", "field": "diameter", "value": {value}"#
            ),
        )
    };
    let revision = || sessions.status(&id).session.unwrap().revision.number();
    let first = set(r#""=width / 2""#, revision());
    assert_eq!(
        (&first["before"], &first["after"]),
        (&6.into(), &"=width / 2".into())
    );
    // ⌀20: 60 · 40 · 5 − π · 10² · 5 = 12000 − 500π.
    assert_close("⌀20", volume(&sessions, &id), 12000.0 - 500.0 * PI, 1e-9);
    // The parameter 24: ⌀12, the hole alone following it: 12000 − π · 6² · 5.
    let followed = call(
        &sessions,
        "set_parameter",
        &format!(
            r#""revision": {}, "parameter": "width", "field": "value", "value": 24"#,
            revision()
        ),
    );
    assert_eq!(
        followed["readers"],
        serde_json::json!([{"feature": "h0000001", "field": "diameter"}])
    );
    assert_close("⌀12", volume(&sessions, &id), 12000.0 - 180.0 * PI, 1e-9);
    let second = set("5", revision());
    assert_eq!(
        (&second["before"], &second["after"]),
        (&"=width / 2".into(), &5.into())
    );
    // ⌀5: 12000 − π · 2.5² · 5 = 12000 − 31.25π; and nothing reads `width` now.
    assert_close("⌀5", volume(&sessions, &id), 12000.0 - 31.25 * PI, 1e-9);
    let read = call(&sessions, "parameters", r#""model": "current""#);
    assert_eq!(read["parameters"][0]["readers"], serde_json::json!([]));
}
