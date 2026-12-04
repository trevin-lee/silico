//! M6.12 on the real kernel: holes rebuilt through the document (docs/ports/hole.md, section
//! 7.10). Every volume is worked by hand; FreeCAD 1.1.3's, where section 1 observed it, is
//! named beside it. Sketches are solved as stored, by the fake sketch solver.

use super::close::assert_close;
use super::holes::{NONE, at, counterbore, countersink, flat, hole, pointed, points, through};
use super::pattern_docs::{self, down, map, summary, up, with};
use super::sweeps::{pad, rectangle};

use std::collections::BTreeSet;
use std::f64::consts::PI;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use silico_core::fake::FakeSketches;
use silico_core::naming::{ElementMap, Name, Role};
use silico_core::pool::KernelPool;
use silico_core::recompute::{Model, Recompute};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-worker");

/// Long enough for any rebuild here, so one that hangs fails instead.
const HANG: Duration = Duration::from_secs(300);

fn engine() -> Recompute<KernelPool> {
    let pool = KernelPool::start_workers(Path::new(WORKER), 2).unwrap();
    Recompute::new(pool).with_sketches(FakeSketches::new())
}

fn built(features: &[String]) -> Arc<Model> {
    pattern_docs::published(&engine(), features, HANG)
}

/// A block `size` across and `height` high from a square at the origin's corner, padded
/// down from xy, so its top is the xy plane: `p0000001`.
fn block_down(size: f64, height: &str) -> Vec<String> {
    vec![
        rectangle("s0000001", "xy", [0.0, 0.0], size, size),
        pad("p0000001", None, "s0000001", &down(height)),
    ]
}

/// A 40 × 40 plate centred on the origin, 10 thick, its top the xy plane: `p0000001`.
fn plate() -> Vec<String> {
    vec![
        rectangle("s0000001", "xy", [-20.0, -20.0], 40.0, 40.0),
        pad("p0000001", None, "s0000001", &down("10")),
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

#[track_caller]
fn assert_counts(model: &Model, feature: &str, counts: [u32; 3]) {
    let s = summary(model, feature);
    assert_eq!([s.faces, s.edges, s.vertices], counts, "{feature}");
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
            | Name::Role { point: name, .. } => vec![name.as_ref()],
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
