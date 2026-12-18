//! break-it (#707): the core's pairing of the worker's raw histories, a helix's
//! (`History::paired_helix`, `History::checked_helix`) and a sweep of faces'
//! (`History::paired_sweep`, `History::checked_sweep`). The helix's pairs are read from the
//! result's topology, so they must follow the result's elements however OCCT numbers them and
//! whatever order its lists come in; a raw history the core can't pair must be refused, never
//! panic, hang, or pair into something else; and a sweep's pairing must drop only the end
//! that is its start.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::time::Duration;

use proptest::prelude::*;

use crate::within::within;

use silico_protocol::{
    ElementCounts, ElementFate, ElementKind, ElementRef, Ends, History, InputHistory, Reported,
    SweepKind, Topology,
};

use ElementKind::{Edge, Face, Solid, Vertex};

fn r(kind: ElementKind, index: u32, position: u32) -> Reported {
    Reported {
        element: ElementRef { kind, index },
        position,
    }
}

// --- A helix's result, numbered at will ----------------------------------------------------

/// A helix of `turns` turns of a profile whose loops have these numbers of edges (1, a
/// circle: one edge from its one vertex to itself), the first the outer loop: its raw
/// history, as the worker reports it, and its pairs, worked out from where each element
/// lies, not from the topology the core reads. The result's elements are numbered in the
/// natural order, then renumbered by `relabel`, and each topology list's order reversed
/// where `flip` says, as OCCT's numbering and order are its own.
struct Helix {
    raw: History,
    paired: History,
}

/// A renumbering of a result's faces, edges, and vertices: each kind's numbers from 1,
/// permuted.
struct Relabel {
    faces: Vec<u32>,
    edges: Vec<u32>,
    vertices: Vec<u32>,
}

impl Relabel {
    fn identity(faces: u32, edges: u32, vertices: u32) -> Self {
        Self {
            faces: (1..=faces).collect(),
            edges: (1..=edges).collect(),
            vertices: (1..=vertices).collect(),
        }
    }

    /// A renumbering from `seed`, a Fisher–Yates shuffle by a small LCG, so a proptest case
    /// shrinks to its seed.
    fn shuffled(faces: u32, edges: u32, vertices: u32, seed: u64) -> Self {
        let mut state = seed | 1;
        let mut next = move || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            state >> 33
        };
        let mut shuffle = |n: u32| {
            let mut v: Vec<u32> = (1..=n).collect();
            for i in (1..v.len()).rev() {
                let j = (next() % (i as u64 + 1)) as usize;
                v.swap(i, j);
            }
            v
        };
        Self {
            faces: shuffle(faces),
            edges: shuffle(edges),
            vertices: shuffle(vertices),
        }
    }

    fn of(&self, kind: ElementKind, n: u32) -> u32 {
        match kind {
            Face => self.faces[n as usize - 1],
            Edge => self.edges[n as usize - 1],
            Vertex => self.vertices[n as usize - 1],
            Solid => n,
        }
    }
}

fn helix(loops: &[u32], turns: u32, relabel: Option<&Relabel>, flip: u64) -> Helix {
    let e: u32 = loops.iter().sum();
    let v = e;
    let t = turns;
    // Each profile edge's vertices, numbered across the loops.
    let mut ends: Vec<Vec<u32>> = Vec::new();
    let mut first = 1;
    for &k in loops {
        for m in 0..k {
            ends.push(if k == 1 {
                vec![first]
            } else {
                vec![first + m, first + (m + 1) % k]
            });
        }
        first += k;
    }
    let outer_count = loops[0];
    // The natural numbering.
    let bound = |b: u32, i: u32| b * e + i;
    let side_edge = |tt: u32, j: u32| e * (t + 1) + (tt - 1) * v + j;
    let vertex = |b: u32, j: u32| b * v + j;
    let side_face = |tt: u32, i: u32| (tt - 1) * e + i;
    let (start_face, end_face) = (e * t + 1, e * t + 2);
    let counts = ElementCounts {
        faces: e * t + 2,
        edges: e * (t + 1) + v * t,
        vertices: v * (t + 1),
        solids: 1,
    };
    let identity = Relabel::identity(counts.faces, counts.edges, counts.vertices);
    let map = relabel.unwrap_or(&identity);
    let f = |n: u32| map.of(Face, n);
    let ed = |n: u32| map.of(Edge, n);
    let vx = |n: u32| map.of(Vertex, n);
    // The topology, natural face by natural face, then placed at its new number.
    let mut face_edges = vec![Vec::new(); counts.faces as usize];
    let mut outer_edges = vec![Vec::new(); counts.faces as usize];
    let mut flips = flip;
    let mut flipped = |mut list: Vec<u32>| {
        if flips & 1 == 1 {
            list.reverse();
        }
        flips = flips.rotate_right(1);
        list
    };
    for tt in 1..=t {
        for i in 1..=e {
            let mut list = vec![bound(tt - 1, i), bound(tt, i)];
            for &j in &ends[i as usize - 1] {
                list.push(side_edge(tt, j));
            }
            let list: Vec<u32> = list.into_iter().map(ed).collect();
            let mut outer = list.clone();
            outer.sort_unstable();
            face_edges[f(side_face(tt, i)) as usize - 1] = flipped(list);
            outer_edges[f(side_face(tt, i)) as usize - 1] = outer;
        }
    }
    for (b, face) in [(0, start_face), (t, end_face)] {
        let list: Vec<u32> = (1..=e).map(|i| ed(bound(b, i))).collect();
        let mut outer: Vec<u32> = (1..=outer_count).map(|i| ed(bound(b, i))).collect();
        outer.sort_unstable();
        face_edges[f(face) as usize - 1] = flipped(list);
        outer_edges[f(face) as usize - 1] = outer;
    }
    let mut edge_vertices = vec![Vec::new(); counts.edges as usize];
    for b in 0..=t {
        for i in 1..=e {
            let list = ends[i as usize - 1]
                .iter()
                .map(|&j| vx(vertex(b, j)))
                .collect();
            edge_vertices[ed(bound(b, i)) as usize - 1] = flipped(list);
        }
    }
    for tt in 1..=t {
        for j in 1..=v {
            edge_vertices[ed(side_edge(tt, j)) as usize - 1] =
                flipped(vec![vx(vertex(tt - 1, j)), vx(vertex(tt, j))]);
        }
    }
    let topology = Topology {
        face_edges,
        outer_edges,
        edge_vertices,
        solid_faces: vec![(1..=counts.faces).collect()],
    };
    let sorted = |mut list: Vec<Reported>| {
        list.sort();
        list
    };
    let face = ElementFate {
        kept: None,
        modified: vec![r(Face, f(start_face), 1)],
        generated: sorted(vec![r(Face, f(end_face), t), r(Solid, 1, 1)]),
    };
    let raw_edges: Vec<ElementFate> = (1..=e)
        .map(|i| ElementFate {
            kept: None,
            modified: Vec::new(),
            generated: sorted((1..=t).map(|tt| r(Face, f(side_face(tt, i)), tt)).collect()),
        })
        .collect();
    let paired_edges: Vec<ElementFate> = (1..=e)
        .map(|i| ElementFate {
            kept: None,
            modified: vec![r(Edge, ed(bound(0, i)), 1)],
            generated: sorted(
                (1..=t)
                    .flat_map(|tt| {
                        [
                            r(Face, f(side_face(tt, i)), tt),
                            r(Edge, ed(bound(tt, i)), tt),
                        ]
                    })
                    .collect(),
            ),
        })
        .collect();
    let raw_vertices: Vec<ElementFate> = (1..=v)
        .map(|j| ElementFate {
            kept: None,
            modified: vec![r(Vertex, vx(vertex(0, j)), 1)],
            generated: Vec::new(),
        })
        .collect();
    let paired_vertices: Vec<ElementFate> = (1..=v)
        .map(|j| ElementFate {
            kept: None,
            modified: vec![r(Vertex, vx(vertex(0, j)), 1)],
            generated: sorted(
                (1..=t)
                    .flat_map(|tt| {
                        [
                            r(Edge, ed(side_edge(tt, j)), tt),
                            r(Vertex, vx(vertex(tt, j)), tt),
                        ]
                    })
                    .collect(),
            ),
        })
        .collect();
    let history = |edges, vertices| History {
        inputs: vec![InputHistory {
            faces: vec![face.clone()],
            edges,
            vertices,
        }],
        result: counts,
        ends: Ends::default(),
        topology: topology.clone(),
        cells: Vec::new(),
    };
    Helix {
        raw: history(raw_edges, raw_vertices),
        paired: history(paired_edges, paired_vertices),
    }
}

fn counts_of(loops: &[u32], turns: u32) -> (u32, u32, u32) {
    let e: u32 = loops.iter().sum();
    (e * turns + 2, e * (turns + 1) + e * turns, e * (turns + 1))
}

#[test]
fn the_generator_agrees_with_the_rule() {
    // The test's own account must be a helix the rule passes, or nothing below means much.
    for (loops, turns) in [
        (vec![1], 1),
        (vec![2], 3),
        (vec![4, 1], 2),
        (vec![3, 2, 1, 5], 4),
    ] {
        let h = helix(&loops, turns, None, 0);
        assert_eq!(h.paired.validate(1), Ok(()), "{loops:?} {turns}");
        assert_eq!(h.paired.helix_fault(turns), None, "{loops:?} {turns}");
        assert_eq!(h.raw.validate(1), Ok(()), "{loops:?} {turns}");
    }
}

#[test]
fn profiles_of_several_loops_mixing_circles_and_two_edge_loops_pair_by_hand() {
    // A square with a circle hole and a half disc's hole (two edges, each of whose vertices
    // the same two edges meet at), and a profile of nothing but circles.
    for (loops, turns) in [
        (vec![4, 1, 2], 1),
        (vec![4, 1, 2], 5),
        (vec![2, 2, 2], 3),
        (vec![1, 1, 1, 1], 2),
        (vec![3, 1], 150),
    ] {
        let h = helix(&loops, turns, None, 0);
        assert_eq!(
            h.raw.checked_helix(turns),
            Ok(h.paired.clone()),
            "{loops:?}, {turns} turns"
        );
    }
}

#[test]
fn every_list_in_occts_order_reversed_pairs_the_same() {
    // Each face's edges and each edge's vertices in the other order: OCCT's order, which no
    // rule of the helix's fixes.
    for (loops, turns) in [(vec![1], 3), (vec![2], 2), (vec![4, 1, 2], 3)] {
        for flip in [u64::MAX, 0xAAAA_AAAA_AAAA_AAAA, 0x5555_5555_5555_5555] {
            let h = helix(&loops, turns, None, flip);
            assert_eq!(
                h.raw.checked_helix(turns),
                Ok(h.paired.clone()),
                "{loops:?}, {turns} turns, flips {flip:x}"
            );
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1000, ..ProptestConfig::default() })]

    /// However the result numbers its elements and orders its lists, the core pairs the raw
    /// history into the pairs the elements' places give.
    #[test]
    fn a_renumbered_helix_pairs_into_its_renumbered_pairs(
        loops in prop::collection::vec(prop_oneof![Just(1u32), Just(2u32), 3u32..=6], 1..=4),
        turns in prop_oneof![Just(1u32), Just(2u32), 1u32..=12],
        seed in any::<u64>(),
        flip in any::<u64>(),
    ) {
        let (faces, edges, vertices) = counts_of(&loops, turns);
        let relabel = Relabel::shuffled(faces, edges, vertices, seed);
        let h = helix(&loops, turns, Some(&relabel), flip);
        prop_assert_eq!(h.raw.validate(1), Ok(()));
        prop_assert_eq!(h.raw.paired_helix(turns), Ok(h.paired.clone()));
        prop_assert_eq!(h.raw.checked_helix(turns), Ok(h.paired.clone()));
        // Read as any other number of turns, it's refused, never paired into another helix.
        for other in [turns - 1, turns + 1] {
            prop_assert!(h.raw.checked_helix(other).is_err(), "read as {} turns", other);
        }
    }

    /// One fact of the raw history changed (an element's number, a position, a list's entry
    /// dropped or doubled) or one topology list changed: the core refuses it or pairs it, in
    /// bounded time, and whatever it pairs keeps the helix's rule and is the same each time.
    #[test]
    fn a_raw_history_spoiled_once_is_refused_or_paired_never_a_panic(
        loops in prop::collection::vec(prop_oneof![Just(1u32), Just(2u32), 3u32..=5], 1..=3),
        turns in 1u32..=6,
        seed in any::<u64>(),
        spoil in 0u32..12,
        a in any::<u32>(),
        b in any::<u32>(),
    ) {
        let (faces, edges, vertices) = counts_of(&loops, turns);
        let relabel = Relabel::shuffled(faces, edges, vertices, seed);
        let mut h = helix(&loops, turns, Some(&relabel), seed).raw;
        let pick = |n: usize, x: u32| (x as usize) % n.max(1);
        let small = |x: u32| x % (faces.max(edges).max(vertices) + 2);
        let input = &mut h.inputs[0];
        match spoil {
            0 => {
                let i = pick(input.edges.len(), a);
                let k = pick(input.edges[i].generated.len(), b);
                input.edges[i].generated[k].element.index = small(b);
            }
            1 => {
                let i = pick(input.edges.len(), a);
                let k = pick(input.edges[i].generated.len(), b);
                input.edges[i].generated[k].position = small(b);
            }
            2 => {
                let j = pick(input.vertices.len(), a);
                input.vertices[j].modified[0].element.index = small(b);
            }
            3 => {
                input.faces[0].modified[0].element.index = small(a);
            }
            4 => {
                let k = pick(input.faces[0].generated.len(), a);
                input.faces[0].generated[k].element.index = small(b);
            }
            5 => {
                let i = pick(input.edges.len(), a);
                let k = pick(input.edges[i].generated.len(), b);
                input.edges[i].generated.remove(k);
            }
            6 => {
                let i = pick(input.edges.len(), a);
                let j = pick(input.edges.len(), b);
                let k = pick(input.edges[i].generated.len(), b);
                let moved = input.edges[i].generated[k];
                input.edges[j].generated.push(moved);
                input.edges[j].generated.sort();
                input.edges[j].generated.dedup_by_key(|r| r.element);
            }
            7 => {
                let n = pick(h.topology.face_edges.len(), a);
                let list = &mut h.topology.face_edges[n];
                let k = pick(list.len(), b);
                if !list.is_empty() {
                    list.remove(k);
                }
            }
            8 => {
                let n = pick(h.topology.face_edges.len(), a);
                let extra = 1 + b % edges;
                if !h.topology.face_edges[n].contains(&extra) {
                    h.topology.face_edges[n].push(extra);
                }
            }
            9 => {
                let n = pick(h.topology.edge_vertices.len(), a);
                let k = pick(h.topology.edge_vertices[n].len(), b);
                h.topology.edge_vertices[n][k] = 1 + b % vertices;
            }
            10 => {
                let n = pick(h.topology.edge_vertices.len(), a);
                h.topology.edge_vertices[n].truncate(1);
            }
            _ => {
                // Two edges' side faces in one turn swapped.
                let i = pick(input.edges.len(), a);
                let j = pick(input.edges.len(), b);
                let k = pick(input.edges[i].generated.len(), b);
                let (x, y) = (input.edges[i].generated[k], input.edges[j].generated[k]);
                input.edges[i].generated[k].element = y.element;
                input.edges[j].generated[k].element = x.element;
                input.edges[i].generated.sort();
                input.edges[j].generated.sort();
            }
        }
        let once = h.checked_helix(turns);
        let again = h.checked_helix(turns);
        prop_assert_eq!(&once, &again);
        if let Ok(paired) = &once {
            prop_assert_eq!(paired.validate(1), Ok(()));
            prop_assert_eq!(paired.helix_fault(turns), None);
            prop_assert_eq!(h.paired_helix(turns), Ok(paired.clone()));
        }
        // And whatever the spoiling, the pairing alone never panics.
        let _ = h.paired_helix(turns);
        let _ = h.paired_helix(turns.saturating_add(1));
    }
}

#[test]
fn an_edges_side_face_swapped_with_anothers_in_one_turn_of_several_is_refused() {
    // The worker's facts say Edge1's side in turn 2 is Edge2's and Edge2's Edge1's: no edge
    // runs between Edge1's sides in turns 1 and 2, so the core can't pair it.
    let turns = 3;
    let h = helix(&[4], turns, None, 0);
    let mut raw = h.raw.clone();
    let input = &mut raw.inputs[0];
    let (x, y) = (input.edges[0].generated[1], input.edges[1].generated[1]);
    assert_eq!((x.position, y.position), (2, 2));
    input.edges[0].generated[1].element = y.element;
    input.edges[1].generated[1].element = x.element;
    let refused = raw.checked_helix(turns).unwrap_err();
    assert!(
        refused.contains("share 0 edges, not one"),
        "refused saying {refused}"
    );
}

#[test]
fn a_helix_at_the_most_side_faces_pairs_promptly() {
    // 500 edges in 20 loops of 25, 4 turns: 2,000 side faces, MAX_HELIX_SIDES, renumbered.
    let loops = vec![25; 20];
    let turns = 4;
    let (faces, edges, vertices) = counts_of(&loops, turns);
    let relabel = Relabel::shuffled(faces, edges, vertices, 0x707);
    let h = helix(&loops, turns, Some(&relabel), 0x0f0f);
    let raw = h.raw.clone();
    let paired = within(Duration::from_secs(2), move || raw.checked_helix(turns));
    assert_eq!(paired, Ok(h.paired));
}

// --- A sweep of faces ----------------------------------------------------------------------

/// A whole prism of one triangle, valid as any history and by the sweep's rule: Face1,
/// Edge1–3, Vertex1–3. The result's side faces 1–3, the start face 4, the end 5; the start
/// edges 1–3, the end edges 4–6, the side edges 7–9; the start vertices 1–3, the end 4–6.
fn triangle_prism() -> History {
    let fate = |modified: Reported, generated: Vec<Reported>| ElementFate {
        kept: None,
        modified: vec![modified],
        generated,
    };
    let face_edges: Vec<Vec<u32>> = (1..=3)
        .map(|i| vec![i, i + 3, i + 6, i % 3 + 7])
        .chain([vec![1, 2, 3], vec![4, 5, 6]])
        .collect();
    let outer_edges = face_edges
        .iter()
        .map(|l| {
            let mut l = l.clone();
            l.sort_unstable();
            l
        })
        .collect();
    History {
        inputs: vec![InputHistory {
            faces: vec![fate(r(Face, 4, 1), vec![r(Face, 5, 1), r(Solid, 1, 1)])],
            edges: (1..=3)
                .map(|i| fate(r(Edge, i, 1), vec![r(Edge, i + 3, 1), r(Face, i, 1)]))
                .collect(),
            vertices: (1..=3)
                .map(|i| {
                    fate(
                        r(Vertex, i, 1),
                        vec![r(Vertex, i + 3, 1), r(Edge, i + 6, 1)],
                    )
                })
                .collect(),
        }],
        result: ElementCounts {
            faces: 5,
            edges: 9,
            vertices: 6,
            solids: 1,
        },
        ends: Ends::default(),
        topology: Topology {
            face_edges,
            outer_edges,
            edge_vertices: (0..3)
                .map(|i| vec![i + 1, (i + 1) % 3 + 1])
                .chain((0..3).map(|i| vec![i + 4, (i + 1) % 3 + 4]))
                .chain((1..=3).map(|j| vec![j, j + 3]))
                .collect(),
            solid_faces: vec![vec![1, 2, 3, 4, 5]],
        },
        cells: Vec::new(),
    }
}

#[test]
fn the_triangle_prism_is_a_valid_sweep() {
    let h = triangle_prism();
    for kind in [SweepKind::Prism, SweepKind::Turn] {
        assert_eq!(h.checked_sweep(kind), Ok(h.clone()), "{kind:?}");
    }
}

// The raw form's end is OCCT's LastShape, one shape: an edge reports at most one generated
// edge. A reply whose edge off the axis reports two ends, one of them its start, is a reply
// no worker sends; before #707 the rule refused it (two end counterparts).
#[test]
fn an_edge_reporting_two_ends_one_its_start_is_refused() {
    let mut raw = triangle_prism();
    // Edge2, off the axis: its start Edge2, its end Edge5, its side Face2; and Edge2 again.
    let fate = &mut raw.inputs[0].edges[1];
    fate.generated.push(r(Edge, 2, 1));
    fate.generated.sort();
    assert_eq!(raw.validate(1), Ok(()));
    // Found by break-it, fixed: paired_sweep dropped the end that is its start whatever else
    // the element reported, so the second end went unseen and the reply was accepted as a
    // valid turn (and prism). It now drops only an end that is the element's one end.
    assert!(
        raw.checked_sweep(SweepKind::Turn).is_err(),
        "an edge with two ends, one its start, accepted: {:?}",
        raw.checked_sweep(SweepKind::Turn)
            .map(|p| p.inputs[0].edges[1].clone())
    );
}

/// A sweep's fates drawn at will: small element numbers of every kind at small positions.
fn fate() -> impl Strategy<Value = ElementFate> {
    let reported = (0u8..4, 1u32..=6, 1u32..=3).prop_map(|(k, index, position)| {
        let kind = [Face, Edge, Vertex, Solid][k as usize];
        r(kind, index, position)
    });
    (
        prop::option::of(1u32..=6),
        prop::collection::btree_set(reported.clone(), 0..=2),
        prop::collection::btree_set(reported, 0..=4),
    )
        .prop_map(|(kept, modified, generated)| {
            let dedup = |set: BTreeSet<Reported>| {
                let mut v: Vec<Reported> = set.into_iter().collect();
                v.dedup_by_key(|r| r.element);
                v
            };
            ElementFate {
                kept,
                modified: dedup(modified),
                generated: dedup(generated),
            }
        })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, ..ProptestConfig::default() })]

    /// The pairing drops from each element's `generated` only an end that is its one start:
    /// its one entry of its own kind, at position 1, the same element as its one `modified`;
    /// it keeps everything else in order, is the same paired again, and leaves a history that
    /// already keeps the rule as it is (so an entry cached before #707, paired, still fits).
    #[test]
    fn a_sweeps_pairing_drops_only_an_end_that_is_its_start(
        faces in prop::collection::vec(fate(), 0..=2),
        edges in prop::collection::vec(fate(), 0..=4),
        vertices in prop::collection::vec(fate(), 0..=4),
    ) {
        let history = History {
            inputs: vec![InputHistory { faces, edges, vertices }],
            ..triangle_prism()
        };
        let paired = history.paired_sweep();
        let before = history.inputs[0].faces.iter().chain(&history.inputs[0].edges).chain(&history.inputs[0].vertices);
        let after = paired.inputs[0].faces.iter().chain(&paired.inputs[0].edges).chain(&paired.inputs[0].vertices);
        for (raw, pair) in before.zip(after) {
            prop_assert_eq!(raw.kept, pair.kept);
            prop_assert_eq!(&raw.modified, &pair.modified);
            let same: Vec<&Reported> = raw
                .generated
                .iter()
                .filter(|r| raw.modified.len() == 1 && r.element.kind == raw.modified[0].element.kind)
                .collect();
            let dropped = match (raw.modified.as_slice(), same.as_slice()) {
                ([start], [end]) if end.element == start.element && end.position == 1 => Some(**end),
                _ => None,
            };
            let kept: Vec<Reported> = raw
                .generated
                .iter()
                .filter(|r| Some(**r) != dropped)
                .copied()
                .collect();
            prop_assert_eq!(&pair.generated, &kept);
        }
        prop_assert_eq!(paired.paired_sweep(), paired.clone());
        for kind in [SweepKind::Prism, SweepKind::Turn, SweepKind::WholeTurn] {
            if history.validate(1).is_ok() && history.sweep_fault(kind).is_none() {
                prop_assert_eq!(&history.paired_sweep(), &history);
                prop_assert_eq!(history.checked_sweep(kind), Ok(history.clone()));
            }
        }
    }
}
