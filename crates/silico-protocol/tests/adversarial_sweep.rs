//! break-it: the rules for M3.6's sweeps of a profile's faces (silico_protocol's sweep
//! module): values at and around every edge the checks draw, the through-all length composed
//! with the prism it becomes, and `History::sweep_fault` on histories no worker would send.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::TAU;

use proptest::prelude::*;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use silico_protocol::{
    ANGULAR_TOLERANCE, ElementCounts, ElementFate, ElementKind, ElementRef, Ends, History,
    InputHistory, LENGTH_TOLERANCE, MAX_LENGTH, Reported, SweepKind, Topology, check_prism,
    check_revolution, check_through_all, is_whole_turn, radians, through_all_length,
};

/// A direction the check takes as a unit vector, 2 ulps long: (1 + 2ε, 0, 0), whose length
/// is 1 + 2ε, within check_unit's 4ε.
const LONG_UNIT: [f64; 3] = [1.0 + 2.0 * f64::EPSILON, 0.0, 0.0];

/// The box `[0, d] × [0, 0] × [0, 0]` whose through-all length is at most a kilometre, but
/// no more than a few ulps under it.
fn box_at_the_kilometre() -> ([[f64; 3]; 2], f64) {
    let mut d = MAX_LENGTH / 2.02;
    for _ in 0..1000 {
        let corners = [[0.0; 3], [d, 0.0, 0.0]];
        match through_all_length(corners) {
            Ok(length) if length * LONG_UNIT[0] > MAX_LENGTH => return (corners, length),
            Ok(_) => d = d.next_up(),
            Err(_) => d = d.next_down(),
        }
    }
    panic!("no box found");
}

#[test]
fn every_through_all_the_rules_admit_is_a_prism_the_rules_admit() {
    // Found by break-it, fixed: check_through_all takes a direction within 4ε of unit
    // length, and through_all_length any length up to a kilometre, but check_prism refused
    // their product a few ulps past a kilometre: the kernel refused a base the rule admits
    // naming `vector`, and the fake wrote a shape it then couldn't read. check_prism now
    // allows the rounding a unit direction adds (MAX_SWEEP), so the rules compose.
    let (corners, length) = box_at_the_kilometre();
    assert!(length <= MAX_LENGTH);
    assert_eq!(check_through_all(LONG_UNIT), Ok(()));
    let vector = LONG_UNIT.map(|c| c * length);
    assert_eq!(
        check_prism([0.0; 3], vector),
        Ok(()),
        "box {corners:?}: through all {length} along {LONG_UNIT:?}"
    );
}

#[test]
fn angles_at_and_around_every_edge_the_revolution_check_draws() {
    let z = [0.0, 0.0, 1.0];
    let ok = |angle: f64| check_revolution([0.0; 3], z, 0.0, angle).is_ok();
    // OCCT refuses an angle of at most Precision::Angular (BRepSweep_Revol's constructor);
    // the check refuses the same, and takes the next float.
    assert!(!ok(ANGULAR_TOLERANCE));
    assert!(ok(ANGULAR_TOLERANCE.next_up()));
    // A whole turn is radians(360), exactly TAU; the next float up is past it.
    assert!(ok(radians(360.0)));
    assert!(ok(TAU));
    assert!(!ok(TAU.next_up()));
    assert!(!ok(-0.0));
    assert!(!ok(f64::MIN_POSITIVE));
    assert!(!ok(5e-324));
    assert!(!ok(f64::INFINITY));
    // Degrees passed as radians: 90 is refused, 6 is a valid turn (and not a whole one).
    assert!(!ok(90.0));
    assert!(ok(6.0));
    assert!(!is_whole_turn(6.0));
    // OCCT's whole-turn test (|Angle(D) − 2π| ≤ Precision::Angular, BRepSweep_Revol's
    // NumShape) against is_whole_turn, at its edges.
    for angle in [
        TAU,
        TAU - ANGULAR_TOLERANCE,
        TAU - 2.0 * ANGULAR_TOLERANCE,
        TAU.next_down(),
    ] {
        let occt = (angle - 2.0 * std::f64::consts::PI).abs() <= 1e-12;
        assert_eq!(is_whole_turn(angle), occt, "{angle}");
    }
    // Starts: within a turn either way, -0 as 0.
    for start in [-TAU, TAU, -0.0, 5e-324] {
        assert!(check_revolution([0.0; 3], z, start, 1.0).is_ok(), "{start}");
    }
    for start in [
        TAU.next_up(),
        (-TAU).next_down(),
        f64::NAN,
        f64::NEG_INFINITY,
    ] {
        let e = check_revolution([0.0; 3], z, start, 1.0).unwrap_err();
        assert_eq!(e.parameter, "start", "{start}");
    }
}

#[test]
fn directions_whose_length_overflows_or_underflows_are_refused_naming_the_axis() {
    for direction in [
        [1e300, 0.0, 1e300],
        [f64::MAX, 0.0, 0.0],
        [1e-200, 0.0, 0.0],
        [5e-324, 5e-324, 5e-324],
        [-0.0, -0.0, -0.0],
    ] {
        let e = check_revolution([0.0; 3], direction, 0.0, 1.0).unwrap_err();
        assert_eq!(e.parameter, "axis", "{direction:?}");
        let e = check_through_all(direction).unwrap_err();
        assert_eq!(e.parameter, "direction", "{direction:?}");
    }
    // A vector whose squared length overflows is refused as too long, not taken as 0.
    let e = check_prism([0.0; 3], [1e300, 0.0, 1e300]).unwrap_err();
    assert_eq!(e.parameter, "vector");
    // A vector of subnormals, whose squared length underflows to 0: refused, too short.
    let e = check_prism([0.0; 3], [5e-324, 0.0, 0.0]).unwrap_err();
    assert_eq!(e.parameter, "vector");
}

#[test]
fn a_box_with_infinite_or_inverted_corners_is_no_through_all_length() {
    for corners in [
        [[0.0; 3], [f64::INFINITY, 0.0, 0.0]],
        [[f64::NEG_INFINITY, 0.0, 0.0], [0.0; 3]],
        [[f64::NAN; 3], [f64::NAN; 3]],
        [[f64::MAX, 0.0, 0.0], [-f64::MAX, 0.0, 0.0]],
    ] {
        assert!(through_all_length(corners).is_err(), "{corners:?}");
    }
}

// --- sweep_fault on any history ------------------------------------------------------------

fn kind() -> impl Strategy<Value = ElementKind> {
    prop_oneof![
        Just(ElementKind::Face),
        Just(ElementKind::Edge),
        Just(ElementKind::Vertex),
        Just(ElementKind::Solid),
    ]
}

fn reported() -> impl Strategy<Value = Reported> {
    (
        kind(),
        prop_oneof![Just(0u32), Just(1), 1u32..12, Just(u32::MAX)],
        prop_oneof![Just(0u32), Just(1), Just(u32::MAX)],
    )
        .prop_map(|(kind, index, position)| Reported {
            element: ElementRef { kind, index },
            position,
        })
}

fn fate() -> impl Strategy<Value = ElementFate> {
    (
        prop::option::of(prop_oneof![Just(0u32), 1u32..5, Just(u32::MAX)]),
        prop::collection::vec(reported(), 0..3),
        prop::collection::vec(reported(), 0..4),
    )
        .prop_map(|(kept, modified, generated)| ElementFate {
            kept,
            modified,
            generated,
        })
}

fn history() -> impl Strategy<Value = History> {
    let fates = |n| prop::collection::vec(fate(), 0..n);
    let count = || prop_oneof![Just(0u32), 1u32..20, Just(u32::MAX)];
    (
        prop::collection::vec((fates(3), fates(6), fates(6)), 0..3),
        (count(), count(), count(), count()),
    )
        .prop_map(|(inputs, (faces, edges, vertices, solids))| History {
            inputs: inputs
                .into_iter()
                .map(|(faces, edges, vertices)| InputHistory {
                    faces,
                    edges,
                    vertices,
                })
                .collect(),
            result: ElementCounts {
                faces,
                edges,
                vertices,
                solids,
            },
            ..History::default()
        })
}

/// A triangle's prism as the rule has it: side faces 1–3, start face 4, end face 5; start
/// edges 1–3, end edges 4–6, side edges 7–9; start vertices 1–3, end 4–6; solid 1.
fn triangle_prism() -> History {
    let r = |kind, index| Reported {
        element: ElementRef { kind, index },
        position: 1,
    };
    let fate = |start, generated| ElementFate {
        kept: None,
        modified: vec![start],
        generated,
    };
    use ElementKind::{Edge, Face, Solid, Vertex};
    History {
        inputs: vec![InputHistory {
            faces: vec![fate(r(Face, 4), vec![r(Face, 5), r(Solid, 1)])],
            edges: (1..=3)
                .map(|i| fate(r(Edge, i), vec![r(Edge, i + 3), r(Face, i)]))
                .collect(),
            vertices: (1..=3)
                .map(|j| fate(r(Vertex, j), vec![r(Vertex, j + 3), r(Edge, j + 6)]))
                .collect(),
        }],
        result: ElementCounts {
            faces: 5,
            edges: 9,
            vertices: 6,
            solids: 1,
        },
        ..History::default()
    }
}

/// One change to a history: (which fate, which list, which entry, what to do, a value).
type Change = (usize, u8, usize, u8, u32);

fn spoil(history: &mut History, (fate, list, entry, what, value): Change) {
    let input = &mut history.inputs[0];
    let n = input.faces.len() + input.edges.len() + input.vertices.len();
    let fate = fate % n;
    let fate = if fate < input.faces.len() {
        &mut input.faces[fate]
    } else if fate < input.faces.len() + input.edges.len() {
        &mut input.edges[fate - input.faces.len()]
    } else {
        &mut input.vertices[fate - input.faces.len() - input.edges.len()]
    };
    let kinds = [
        ElementKind::Face,
        ElementKind::Edge,
        ElementKind::Vertex,
        ElementKind::Solid,
    ];
    let list = if list % 2 == 0 {
        &mut fate.modified
    } else {
        &mut fate.generated
    };
    match what % 5 {
        0 if !list.is_empty() => {
            let i = entry % list.len();
            list[i].element.index = value % 12;
        }
        1 if !list.is_empty() => {
            let i = entry % list.len();
            list[i].element.kind = kinds[value as usize % 4];
        }
        2 if !list.is_empty() => {
            list.remove(entry % list.len());
        }
        3 => list.push(Reported {
            element: ElementRef {
                kind: kinds[value as usize % 4],
                index: value % 12,
            },
            position: 1,
        }),
        _ => fate.kept = Some(value % 6),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4000))]

    /// A valid prism's history with one to three changes: whatever both checks pass is still
    /// a prism's (each element one start of its kind, one end of its kind, one side of the
    /// next kind up, nothing twice).
    #[test]
    fn a_spoiled_prism_history_passes_only_if_it_is_still_a_prism(
        changes in prop::collection::vec(
            (0usize..7, 0u8..2, 0usize..3, 0u8..5, 0u32..1000), 1..4
        )
    ) {
        let mut history = triangle_prism();
        for change in changes {
            spoil(&mut history, change);
        }
        if history.validate(1).is_ok() && history.sweep_fault(SweepKind::Prism).is_none() {
            let input = &history.inputs[0];
            let mut seen = std::collections::BTreeSet::new();
            for (own, side, fates) in [
                (ElementKind::Face, ElementKind::Solid, &input.faces),
                (ElementKind::Edge, ElementKind::Face, &input.edges),
                (ElementKind::Vertex, ElementKind::Edge, &input.vertices),
            ] {
                for fate in fates {
                    prop_assert!(fate.kept.is_none());
                    prop_assert_eq!(fate.modified.len(), 1);
                    prop_assert_eq!(fate.modified[0].element.kind, own);
                    prop_assert_eq!(fate.generated.len(), 2);
                    prop_assert_eq!(
                        fate.generated.iter().filter(|r| r.element.kind == own).count(), 1
                    );
                    prop_assert_eq!(
                        fate.generated.iter().filter(|r| r.element.kind == side).count(), 1
                    );
                    for r in fate.modified.iter().chain(&fate.generated) {
                        prop_assert!(seen.insert(r.element));
                    }
                }
            }
        }
    }

    /// sweep_fault never panics, and what it passes keeps the rule it states: never kept,
    /// no result element reported twice, a solid per face, and for a prism exactly one
    /// start, end, and side per element and the counts they make.
    #[test]
    fn sweep_fault_passes_only_what_keeps_the_rule(history in history()) {
        for kind in [SweepKind::Prism, SweepKind::Turn, SweepKind::WholeTurn] {
            if history.sweep_fault(kind).is_some() {
                continue;
            }
            let Some(input) = history.inputs.first() else { continue };
            prop_assert_eq!(history.result.solids as usize, input.faces.len());
            let mut seen = std::collections::BTreeSet::new();
            for fate in input.faces.iter().chain(&input.edges).chain(&input.vertices) {
                prop_assert!(fate.kept.is_none());
                for r in fate.modified.iter().chain(&fate.generated) {
                    prop_assert!(seen.insert(r.element), "{:?} twice", r.element);
                }
            }
            if kind == SweepKind::Prism {
                for (want, fates) in [
                    (ElementKind::Face, &input.faces),
                    (ElementKind::Edge, &input.edges),
                    (ElementKind::Vertex, &input.vertices),
                ] {
                    for fate in fates {
                        prop_assert_eq!(fate.modified.len(), 1);
                        prop_assert_eq!(fate.generated.len(), 2);
                        prop_assert!(fate.generated.iter().any(|r| r.element.kind == want));
                    }
                }
            }
        }
    }

    /// The checks never panic, and what they pass is finite and within the kilometre.
    #[test]
    fn the_checks_pass_only_finite_values_within_reach(
        start in prop::array::uniform3(edge_float()),
        vector in prop::array::uniform3(edge_float()),
        angle in edge_float(),
        turn in edge_float(),
    ) {
        if check_prism(start, vector).is_ok() {
            prop_assert!(start.iter().chain(&vector).all(|c| c.is_finite()));
            prop_assert!(start.iter().all(|c| c.abs() <= MAX_LENGTH));
        }
        if check_revolution(start, vector, turn, angle).is_ok() {
            prop_assert!(angle > ANGULAR_TOLERANCE && angle <= TAU);
            prop_assert!(turn.abs() <= TAU);
            let size = vector.iter().map(|c| c * c).sum::<f64>().sqrt();
            prop_assert!((size - 1.0).abs() <= 4.0 * f64::EPSILON);
        }
        if let Ok(length) = through_all_length([start, vector]) {
            prop_assert!(length > LENGTH_TOLERANCE && length <= MAX_LENGTH);
        }
    }
}

/// Floats biased to the edges the checks draw.
fn edge_float() -> impl Strategy<Value = f64> {
    prop_oneof![
        Just(0.0),
        Just(-0.0),
        Just(1.0),
        Just(-1.0),
        Just(1.0 + 4.0 * f64::EPSILON),
        Just(1.0 + 8.0 * f64::EPSILON),
        Just(LENGTH_TOLERANCE),
        Just(LENGTH_TOLERANCE.next_up()),
        Just(MAX_LENGTH),
        Just(MAX_LENGTH.next_up()),
        Just(ANGULAR_TOLERANCE),
        Just(TAU),
        Just(TAU.next_up()),
        Just(f64::NAN),
        Just(f64::INFINITY),
        Just(f64::NEG_INFINITY),
        Just(f64::MAX),
        Just(5e-324),
        -1e7f64..1e7,
    ]
}

/// `f`'s answer within `limit`, or a panic naming `what`.
fn within<T: Send + 'static>(
    what: &str,
    limit: Duration,
    f: impl FnOnce() -> T + Send + 'static,
) -> T {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let _ = send.send(f());
    });
    receive
        .recv_timeout(limit)
        .unwrap_or_else(|_| panic!("{what}: no answer within {limit:?}"))
}

/// A fate generating `elements` of `kind`, each at its place from 1.
fn generating(kind: ElementKind, elements: impl IntoIterator<Item = u32>) -> ElementFate {
    ElementFate {
        generated: (1u32..)
            .zip(elements)
            .map(|(position, index)| Reported {
                element: ElementRef { kind, index },
                position,
            })
            .collect(),
        ..ElementFate::default()
    }
}

/// A sweep's raw history of these profile and path fates, on a result of `faces` faces each
/// bounded by `face_edges`, and `edges` edges with no vertices.
fn sweep_reply(
    profile: (Vec<ElementFate>, Vec<ElementFate>),
    path: (Vec<ElementFate>, Vec<ElementFate>),
    face_edges: Vec<Vec<u32>>,
    edges: u32,
) -> History {
    let faces = u32::try_from(face_edges.len()).unwrap();
    History {
        inputs: vec![
            InputHistory {
                faces: vec![ElementFate::default()],
                edges: profile.0,
                vertices: profile.1,
            },
            InputHistory {
                faces: vec![],
                edges: path.0,
                vertices: path.1,
            },
        ],
        result: ElementCounts {
            faces,
            edges,
            vertices: 0,
            solids: 0,
        },
        ends: Ends::default(),
        topology: Topology {
            outer_edges: face_edges.clone(),
            face_edges,
            edge_vertices: vec![vec![]; edges as usize],
            solid_faces: vec![],
        },
        cells: vec![],
    }
}

/// Replies of a few tens of kilobytes that the path sweep's pairing would turn into
/// 16,000,000 pairs before any rule refused them (the M6 review's round 2, as the loft's):
/// 4,000 profile edges all generating Face1, which 4,000 section edges at the start bound;
/// and 4,000 profile vertices all generating Edge1, which bounds the walls of 4,000 path
/// curves. Each refused before it's paired, as one element reported for two of the
/// profile's.
#[test]
fn a_sweep_reply_that_reports_one_element_for_many_is_refused_before_its_paired() {
    let n = 4000u32;
    let face = ElementKind::Face;
    let edge = ElementKind::Edge;
    let walls = sweep_reply(
        (vec![generating(face, [1]); n as usize], vec![]),
        (
            vec![ElementFate::default()],
            vec![generating(edge, 1..=n), ElementFate::default()],
        ),
        vec![(1..=n).collect()],
        n,
    );
    let rails = sweep_reply(
        (vec![], vec![generating(edge, [1]); n as usize]),
        (
            (1..=n).map(|c| generating(face, [c])).collect(),
            vec![ElementFate::default(); n as usize + 1],
        ),
        vec![vec![1]; n as usize],
        1,
    );
    for (history, what) in [
        (walls, "Face1 is reported for the profile's Edge2"),
        (rails, "Edge1 is reported for the profile's Vertex2"),
    ] {
        assert_eq!(history.validate(2), Ok(()));
        let bytes = silico_protocol::encoded_len(&history).unwrap();
        assert!(bytes < 200_000, "the reply is {bytes} bytes");
        let got = within("pairing", Duration::from_secs(5), move || {
            history.paired_path_sweep(false)
        });
        assert_eq!(
            got,
            Err(format!("{what} and for another of its elements")),
            "a {bytes}-byte reply"
        );
    }
}

/// A reply of 20,000 profile vertices and edges, each with its own rail or wall, along a path
/// of 20,000 curves: nothing repeated, but each profile element was walked against every
/// point and every curve against every rail, 400,000,000 steps. Paired in time.
#[test]
fn a_sweep_reply_of_many_profile_elements_and_path_curves_is_paired_in_time() {
    let n = 20_000u32;
    let face = ElementKind::Face;
    let edge = ElementKind::Edge;
    let history = sweep_reply(
        (
            (1..=n).map(|i| generating(face, [i])).collect(),
            (1..=n).map(|j| generating(edge, [j])).collect(),
        ),
        (
            (1..=n).map(|c| generating(face, [n + c])).collect(),
            (1..=n + 1).map(|k| generating(edge, [n + k])).collect(),
        ),
        vec![vec![]; 2 * n as usize],
        2 * n + 1,
    );
    assert_eq!(history.validate(2), Ok(()));
    let paired = within("pairing", Duration::from_secs(10), move || {
        history.paired_path_sweep(false)
    })
    .unwrap();
    // Nothing bounds anything, so each element pairs with nothing but what it reported.
    assert_eq!(paired.inputs[0].edges[0].generated.len(), 1);
    assert_eq!(paired.inputs[1].edges[0].generated.len(), 1);
}

/// The path's side, as the profile's: 4,000 path curves all claiming Face1, which 4,000
/// profile vertices' rails bound (each curve would pair with every rail), and three path
/// points all reporting Edge1 as their section. Each refused before it's paired.
#[test]
fn a_sweep_reply_whose_path_elements_all_claim_one_element_is_refused_before_its_paired() {
    let n = 4000u32;
    let (face, edge) = (ElementKind::Face, ElementKind::Edge);
    let curves = sweep_reply(
        (vec![], (1..=n).map(|j| generating(edge, [j])).collect()),
        (
            vec![generating(face, [1]); n as usize],
            vec![ElementFate::default(); n as usize + 1],
        ),
        vec![(1..=n).collect()],
        n,
    );
    let points = sweep_reply(
        (vec![], vec![]),
        (
            vec![ElementFate::default(); 2],
            vec![generating(edge, [1]); 3],
        ),
        vec![],
        1,
    );
    for (history, what) in [
        (curves, "Face1 is reported for the path's Edge2"),
        (points, "Edge1 is reported for the path's Vertex2"),
    ] {
        assert_eq!(history.validate(2), Ok(()));
        let got = within("pairing", Duration::from_secs(5), move || {
            history.paired_path_sweep(false).map(|_| ())
        });
        assert_eq!(got, Err(format!("{what} and for another of its elements")));
    }
}

/// A circle swept along a closed path of `c` curves, as the worker would report it if the
/// path had that many: its one edge's walls, its one vertex's rails, each curve's wall, and
/// each point's section edge, every count and rule kept.
fn ring_reply(c: u32) -> History {
    let (face, edge) = (ElementKind::Face, ElementKind::Edge);
    let section = |k: u32| c + k + 1;
    let rail_vertices = |n: u32| {
        let mut v = vec![n, (n % c) + 1];
        v.sort_unstable();
        v
    };
    let wall_edges = |n: u32| {
        let mut e = vec![n, section(n - 1), section(n % c)];
        e.sort_unstable();
        e
    };
    let face_edges: Vec<Vec<u32>> = (1..=c).map(wall_edges).collect();
    let mut edge_vertices: Vec<Vec<u32>> = (1..=c).map(rail_vertices).collect();
    edge_vertices.extend((0..c).map(|k| vec![k + 1]));
    History {
        inputs: vec![
            InputHistory {
                faces: vec![ElementFate::default()],
                edges: vec![generating(face, 1..=c)],
                vertices: vec![generating(edge, 1..=c)],
            },
            InputHistory {
                faces: vec![],
                edges: (1..=c).map(|n| generating(face, [n])).collect(),
                vertices: (0..c).map(|k| generating(edge, [section(k)])).collect(),
            },
        ],
        result: ElementCounts {
            faces: c,
            edges: 2 * c,
            vertices: c,
            solids: 1,
        },
        ends: Ends::default(),
        topology: Topology {
            outer_edges: face_edges.clone(),
            face_edges,
            edge_vertices,
            solid_faces: vec![(1..=c).collect()],
        },
        cells: vec![],
    }
}

/// The reader's whole check of a sweep's reply (pairing, validation, and the rule) is
/// linear in the reply: a circle along a closed path of 30,000 curves, a sound history of
/// a megabyte and more, was walked once per curve along its vertex's every rail (the M6
/// review's round 2, 6.4 s at 16,000 curves in release); now well under a second in debug.
#[test]
fn the_readers_whole_check_of_a_sweep_is_linear_in_the_reply() {
    let history = ring_reply(30_000);
    let got = within("the whole check", Duration::from_secs(20), move || {
        history.checked_path_sweep(true).map(|_| ())
    });
    assert_eq!(got, Ok(()));
    // And it's a sweep's, by hand: the same reply of three curves is a ring of three walls.
    let small = ring_reply(3).checked_path_sweep(true).unwrap();
    assert_eq!(small.inputs[0].edges[0].generated.len(), 3 + 3);
}
