//! The helix on the real kernel, through the document (docs/ports/helix.md, section 7.8):
//! each volume by Pappus's theorem or worked by hand, FreeCAD 1.1.3's beside it where section
//! 2 observed it; its names by turn (section 7.5), and references that follow the end or
//! break loudly when a turn goes. Sketches are solved as stored, by the fake sketch solver.

use super::close::assert_close;
use super::helices::{Helix, chamfer, fillet, rod, spring};
use super::helix_built::{VOLUME, built, id};
use super::pattern_docs::{failure, map, names, of, polar, summary};
use super::sweeps::{circles, rectangle};

use std::collections::BTreeSet;
use std::f64::consts::PI;

use silico_core::ErrorCode;
use silico_core::kernel::{ElementKind, ElementRef};
use silico_core::recompute::{FeatureOutcome, Model};
use silico_protocol::EdgeDescription;

/// The plan's disc, r 1 at `[x, y]` on the xz sketch `s0000001`: its centre pc000001, its
/// circle ca000001.
fn disc_at(at: [f64; 2]) -> String {
    circles("s0000001", "xz", &[(at, 1.0)])
}

/// The spring of section 7.8: the disc at 10, swept `height` at `pitch`.
fn the_spring(pitch: &str, height: &str) -> Vec<String> {
    vec![disc_at([10.0, 0.0]), spring(pitch, height)]
}

#[track_caller]
fn assert_counts(model: &Model, feature: &str, counts: [u32; 3]) {
    let s = summary(model, feature);
    assert_eq!([s.faces, s.edges, s.vertices], counts, "{feature}");
}

/// Each of `got` within `within` of `want`, absolutely (section 7.8: a centre on the axis is
/// 0, so it's held to a part of the box's diagonal).
#[track_caller]
fn assert_near(what: &str, got: [f64; 3], want: [f64; 3], within: f64) {
    for axis in 0..3 {
        assert!(
            (got[axis] - want[axis]).abs() <= within,
            "{what}: got {got:?}, want {want:?}, within {within}"
        );
    }
}

/// The diagonal of `model`'s `feature`'s box.
fn diagonal(model: &Model, feature: &str) -> f64 {
    let [lo, hi] = summary(model, feature).bounds.unwrap();
    let d: f64 = (0..3).map(|i| (hi[i] - lo[i]) * (hi[i] - lo[i])).sum();
    d.sqrt()
}

/// The element `name` names in `feature`'s map, if it names one.
fn named(model: &Model, feature: &str, name: &str) -> Option<ElementRef> {
    map(model, feature)
        .iter()
        .find(|(_, names)| names.iter().any(|n| n.to_string() == name))
        .map(|(element, _)| element)
}

/// The edge `name` names in `feature`'s solid, described by the kernel in this process.
fn edge_named(model: &Model, feature: &str, name: &str) -> EdgeDescription {
    let element = named(model, feature, name).unwrap_or_else(|| panic!("{name} names nothing"));
    assert_eq!(element.kind, ElementKind::Edge, "{name}");
    let Some(FeatureOutcome::Built { built, .. }) = model.outcome(&id(feature)) else {
        panic!("{feature} isn't built");
    };
    let shape = silico_kernel::from_brep(built.shape.brep().as_bytes()).unwrap();
    let (_, described) =
        silico_kernel::describe(&shape, ElementKind::Edge, element.index, 1).unwrap();
    described.edges.into_iter().next().unwrap()
}

#[test]
fn the_spring_sweeps_eighty_pi_squared_with_freecads_counts_and_box() {
    // Section 7.8: 80π² = 789.568352 (FreeCAD 789.568538846), 6/9/5, its centre (0, 0, 10)
    // (FreeCAD (0.000004, 0, 10)), its box ±11 across and −1 to 21 up.
    let model = built(&the_spring("5", "20"));
    let s = summary(&model, "x0000001");
    assert!(s.valid);
    assert_close("the spring", s.volume, 80.0 * PI * PI, VOLUME);
    assert_counts(&model, "x0000001", [6, 9, 5]);
    let within = 1e-5 * diagonal(&model, "x0000001");
    assert_near("the spring's centre", s.center, [0.0, 0.0, 10.0], within);
    let [lo, hi] = s.bounds.unwrap();
    assert_near("its box's low corner", lo, [-11.0, -11.0, -1.0], within);
    assert_near("its box's high corner", hi, [11.0, 11.0, 21.0], within);
}

#[test]
fn the_spring_names_each_element_by_its_turn_as_section_seven_five_has_them() {
    // Section 7.5's table on the spring: the start and end faces, a side face a turn; the
    // start's and end's circles, a seam a turn, and the circles where turns meet; the
    // circle's vertex at the start, the end, and where each turn meets the next.
    let model = built(&the_spring("5", "20"));
    let got: BTreeSet<(ElementKind, String)> =
        names(&map(&model, "x0000001")).into_iter().collect();
    let curve = "s0000001.sketch.Edge.ca000001";
    let vertex = format!("s0000001.sketch.Vertex(U {curve})");
    let x = "x0000001.helix";
    let mut want = BTreeSet::new();
    for (kind, name) in [
        (
            ElementKind::Face,
            format!("{x}.Face(M s0000001.sketch.Face1)"),
        ),
        (
            ElementKind::Face,
            format!("{x}.Face(G s0000001.sketch.Face1)"),
        ),
        (ElementKind::Edge, format!("{x}.Edge(M {curve})")),
        (ElementKind::Edge, format!("{x}.Edge(G {curve})")),
        (ElementKind::Vertex, format!("{x}.Vertex(M {vertex})")),
        (ElementKind::Vertex, format!("{x}.Vertex(G {vertex})")),
    ] {
        want.insert((kind, name));
    }
    for turn in 1..=4 {
        want.insert((ElementKind::Face, format!("{x}.Face(G turn{turn} {curve})")));
        want.insert((
            ElementKind::Edge,
            format!("{x}.Edge(G turn{turn} {vertex})"),
        ));
    }
    for turn in 1..=3 {
        want.insert((ElementKind::Edge, format!("{x}.Edge(G turn{turn} {curve})")));
        want.insert((
            ElementKind::Vertex,
            format!("{x}.Vertex(G turn{turn} {vertex})"),
        ));
    }
    assert_eq!(got, want);
}

#[test]
fn a_turn_of_a_square_is_found_where_its_turn_is() {
    // A unit square at r 10, 80π = 251.327412 (FreeCAD 251.327471734), 18 faces. Its corner
    // pa000003 at (10.5, 0.5) sweeps one edge a turn, starting and ending on the xz plane at
    // x 10.5: turn k's from z 0.5 + 5(k − 1) to 0.5 + 5k.
    let model = built(&[
        rectangle("s0000001", "xz", [9.5, -0.5], 1.0, 1.0),
        spring("5", "20"),
    ]);
    let s = summary(&model, "x0000001");
    assert_close("the square", s.volume, 80.0 * PI, VOLUME);
    assert_counts(&model, "x0000001", [18, 36, 20]);
    for turn in 1..=4 {
        let edge = edge_named(
            &model,
            "x0000001",
            &format!("x0000001.helix.Edge(G turn{turn} s0000001.sketch.Vertex.pa000003)"),
        );
        let (low, high) = (0.5 + 5.0 * f64::from(turn - 1), 0.5 + 5.0 * f64::from(turn));
        let mut ends = [edge.start, edge.end];
        ends.sort_by(|a, b| a[2].total_cmp(&b[2]));
        assert_near("its start", ends[0], [10.5, 0.0, low], 1e-6);
        assert_near("its end", ends[1], [10.5, 0.0, high], 1e-6);
    }
}

#[test]
fn a_chamfer_on_the_end_follows_the_end_from_four_turns_to_five() {
    // Section 7.5: the end face's edges carry no turn, so a chamfer on the end's circle finds
    // the end at 4 turns and at 5, its centre one pitch further up the axis; the circle where
    // turns 4 and 5 now meet is `turn4`'s, new, and nothing moves to it.
    let end = "x0000001.helix.Edge(G s0000001.sketch.Edge.ca000001)";
    for (height, top) in [("20", 20.0), ("25", 25.0)] {
        let features = [
            the_spring("5", height),
            vec![chamfer("c0000001", "x0000001", &[end], "0.2")],
        ]
        .concat();
        let model = built(&features);
        // The end's circle is the pipe's last section, a B-spline: each of its points the
        // kernel gives lies on the disc's circle about (10, 0, top), in the xz plane, to the
        // sweep's largest tolerance (section 2: 2.84e-5).
        let edge = edge_named(&model, "x0000001", end);
        for point in [edge.start, edge.middle, edge.end] {
            let [x, y, z] = point;
            let off = ((x - 10.0) * (x - 10.0) + (z - top) * (z - top)).sqrt() - 1.0;
            assert!(
                off.abs() <= 1e-4 && y.abs() <= 1e-4,
                "{height}: {point:?} isn't on the end's circle about z {top}"
            );
        }
        // The chamfer took material from the top end, so the centre of what's left fell.
        let helix = summary(&model, "x0000001");
        let chamfered = summary(&model, "c0000001");
        assert!(chamfered.volume < helix.volume, "{height}");
        assert!(chamfered.center[2] < helix.center[2], "{height}");
    }
}

#[test]
fn a_reference_to_turn_five_breaks_loudly_when_four_and_a_half_turns_become_four() {
    // Section 7.5: a turn that goes is broken loudly. At 4.5 turns, turn 5's seam is there
    // and a fillet finds it; at 4, it's `reference_broken` with candidates, none taken.
    let seam =
        "x0000001.helix.Edge(G turn5 s0000001.sketch.Vertex(U s0000001.sketch.Edge.ca000001))";
    let at = |height: &str| {
        built(
            &[
                the_spring("5", height),
                vec![fillet("f0000001", "x0000001", &[seam], "0.1")],
            ]
            .concat(),
        )
    };
    let model = at("22.5");
    assert!(named(&model, "x0000001", seam).is_some());
    let model = at("20");
    let Some(FeatureOutcome::Broken { errors, total }) = model.outcome(&id("f0000001")) else {
        panic!("{:?}", model.outcome(&id("f0000001")));
    };
    assert_eq!(*total, 1);
    let error = &errors[0];
    assert_eq!(error.code(), ErrorCode::ReferenceBroken, "{error:?}");
    assert_eq!(error.feature(), Some("f0000001"));
    assert!(!error.candidates().is_empty(), "{error:?}");
    assert!(!error.candidates().iter().any(|c| c == seam), "{error:?}");
}

#[test]
fn a_fillet_on_turn_two_stays_on_turn_two_when_the_pitch_changes() {
    // Section 7.8: a turn's elements keep their names through a pitch's change. On the
    // square, turn 2's edge from its corner pa000003 spans 5.5 to 10.5 at pitch 5 and 6.5
    // to 12.5 at pitch 6, and a fillet on it is built at both.
    let edge = "x0000001.helix.Edge(G turn2 s0000001.sketch.Vertex.pa000003)";
    for (pitch, height, low, high) in [("5", "20", 5.5, 10.5), ("6", "24", 6.5, 12.5)] {
        let model = built(&[
            rectangle("s0000001", "xz", [9.5, -0.5], 1.0, 1.0),
            spring(pitch, height),
            fillet("f0000001", "x0000001", &[edge], "0.1"),
        ]);
        let found = edge_named(&model, "x0000001", edge);
        let mut z = [found.start[2], found.end[2]];
        z.sort_by(f64::total_cmp);
        assert_close("its low end", z[0], low, 1e-9);
        assert_close("its high end", z[1], high, 1e-9);
        let filleted = summary(&model, "f0000001");
        assert!(filleted.valid, "pitch {pitch}");
        assert!(
            filleted.volume < summary(&model, "x0000001").volume,
            "pitch {pitch}"
        );
    }
}

#[test]
fn two_and_a_half_turns_lean_toward_their_hand() {
    // Section 7.8: 2.5 turns, 50π² = 493.480220, 5 faces; right-handed their centre is at
    // y +1.276423 (r̄ 10.025 times the mean of sin θ over 5π, 2/(5π); FreeCAD 1.276422), and
    // left-handed at −1.276423. Reversed, right-handed, they run down to z −12.5, their
    // centre (0, −1.276423, −6.25): the half-turn about +x takes y to −y and z to −z.
    let y = 10.025 * 2.0 / (5.0 * PI);
    for (hand, reversed, want) in [
        ("right", false, [0.0, y, 6.25]),
        ("left", false, [0.0, -y, 6.25]),
        ("right", true, [0.0, -y, -6.25]),
        ("left", true, [0.0, y, -6.25]),
    ] {
        let helix = Helix {
            hand,
            reversed,
            ..Helix::new("5", "12.5")
        };
        let model = built(&[disc_at([10.0, 0.0]), helix.text()]);
        let s = summary(&model, "x0000001");
        let what = format!("{hand}, reversed {reversed}");
        assert_close(&what, s.volume, 50.0 * PI * PI, VOLUME);
        assert_counts(&model, "x0000001", [5, 7, 4]);
        let within = 1e-5 * diagonal(&model, "x0000001");
        assert_near(&what, s.center, want, within);
    }
}

#[test]
fn turns_worked_out_in_integers_build_three_edges_where_floating_point_would_make_four() {
    // Section 7.8: H 2.1 at P 0.7, a disc r 0.25 at 5: 3 turns, 1.875π² = 18.505508, with no
    // sliver refused (2.1/0.7 is 3.0000000000000004 in floating point).
    let model = built(&[
        circles("s0000001", "xz", &[([5.0, 0.0], 0.25)]),
        spring("0.7", "2.1"),
    ]);
    let s = summary(&model, "x0000001");
    assert_close("3 turns", s.volume, 1.875 * PI * PI, VOLUME);
    assert_counts(&model, "x0000001", [5, 7, 4]);
    // P 0.1 and H 0.3, a disc r 0.04 at 5: 3 turns, 0.048π² = 0.473741.
    let model = built(&[
        circles("s0000001", "xz", &[([5.0, 0.0], 0.04)]),
        spring("0.1", "0.3"),
    ]);
    assert_close(
        "3 small turns",
        summary(&model, "x0000001").volume,
        0.048 * PI * PI,
        VOLUME,
    );
    assert_counts(&model, "x0000001", [5, 7, 4]);
}

#[test]
fn a_helix_cut_from_a_rod_removes_its_part_inside_by_pappus() {
    // Section 7.8: a rectangle r 9 to 11, 1 tall, 5 turns at pitch 3, from a cylinder r 10
    // h 30: 3000π less the inside half's sweep, 1 · 2π · 9.5 · 5, so 2905π = 9126.326659;
    // and a rectangle r 10 to 11, 1 tall, 2 turns at pitch 2, from a cylinder r 11 h 8: 968π
    // less 1 · 2π · 10.5 · 2, so 926π = 2909.114797.
    for (what, rod_radius, rod_height, from, pitch, height, want) in [
        (
            "the half-sunk thread",
            "10",
            "30",
            9.0,
            "3",
            "15",
            2905.0 * PI,
        ),
        ("the flush thread", "11", "8", 10.0, "2", "4", 926.0 * PI),
    ] {
        let model = built(&[
            rod("a0000001", rod_radius, rod_height),
            rectangle("s0000001", "xz", [from, 1.0], 2.0 - (from - 9.0), 1.0),
            Helix::new(pitch, height).cut("a0000001").text(),
        ]);
        let s = summary(&model, "x0000001");
        assert!(s.valid, "{what}");
        assert_close(what, s.volume, want, VOLUME);
    }
}

#[test]
fn a_helix_fused_to_a_rod_adds_its_part_outside() {
    // Section 7.8: the spring on a rod r 9.5 h 30, its disc at (10, 5): 2707.5π + (160/3)π²
    // + 22√3π = 9151.951769 (the disc's segment inside the rod, half-angle π/3, has area
    // π/3 − √3/4 and first moment 10π/3 − 11√3/4 about the axis).
    let model = built(&[
        rod("a0000001", "9.5", "30"),
        disc_at([10.0, 5.0]),
        Helix {
            base: Some("a0000001"),
            ..Helix::new("5", "20")
        }
        .text(),
    ]);
    let s = summary(&model, "x0000001");
    assert!(s.valid);
    let want = 2707.5 * PI + 160.0 / 3.0 * PI * PI + 22.0 * 3.0_f64.sqrt() * PI;
    assert_close("the spring on its rod", s.volume, want, VOLUME);
}

#[test]
fn a_disc_far_up_the_axis_sweeps_as_one_at_its_foot() {
    // Decision 8: the disc sketched 1000 up the axis gives 80π² to 1e-5 (FreeCAD, its start
    // offset 10⁷ out, −1.36e-4), its centre (0, 0, 1010).
    let model = built(&[disc_at([10.0, 1000.0]), spring("5", "20")]);
    let s = summary(&model, "x0000001");
    assert_close("far up", s.volume, 80.0 * PI * PI, VOLUME);
    let within = 1e-5 * diagonal(&model, "x0000001");
    assert_near("its centre", s.center, [0.0, 0.0, 1010.0], within);
}

#[test]
fn a_helix_is_rebuilt_byte_for_byte() {
    let first = built(&the_spring("5", "12.5"));
    let again = built(&the_spring("5", "12.5"));
    let shape = |model: &Model| match model.outcome(&id("x0000001")) {
        Some(FeatureOutcome::Built { built, .. }) => built.shape.brep().as_bytes().to_vec(),
        other => panic!("{other:?}"),
    };
    assert_eq!(shape(&first), shape(&again));
    assert_eq!(
        names(&map(&first, "x0000001")),
        names(&map(&again, "x0000001"))
    );
}

#[test]
fn the_three_forms_of_the_spring_build_the_same_bytes() {
    // Section 7.8: P 5 and H 12.5, P 5 and T 2.5, and H 12.5 and T 2.5 are one helix, its
    // third value derived in integers, so one request and one solid, byte for byte, and
    // its volume Pappus's, 2.5 turns of the disc's 2π² a turn's 10: 50π².
    let shape = |model: &Model| match model.outcome(&id("x0000001")) {
        Some(FeatureOutcome::Built { built, .. }) => built.shape.brep().as_bytes().to_vec(),
        other => panic!("{other:?}"),
    };
    let given = built(&the_spring("5", "12.5"));
    for form in [
        Helix::pitch_turns("5", "2.5"),
        Helix::height_turns("12.5", "2.5"),
    ] {
        let other = built(&[disc_at([10.0, 0.0]), form.text()]);
        assert_eq!(shape(&other), shape(&given), "{}", form.form);
        assert_eq!(
            names(&map(&other, "x0000001")),
            names(&map(&given, "x0000001"))
        );
        assert_close(
            "volume",
            summary(&other, "x0000001").volume,
            50.0 * PI * PI,
            VOLUME,
        );
    }
}

#[test]
fn an_axis_line_one_or_ten_long_builds_the_same_bytes_and_fingerprint() {
    // Section 7.3, the axis's length: FreeCAD's direction is its line's end less its start,
    // so its path's radius, start offset, and tolerances grow with the line's length;
    // Silico's is a unit one, so the spring about a construction line 1 long, one 10 long,
    // and the sketch's own y axis is one solid, byte for byte, with one fingerprint: 80π².
    let about = |axis: &'static str, to: &str| {
        vec![
            format!(
                r#"{{"id": "s0000001", "type": "sketch", "v": 1, "name": "Sketch", "plane": "xz", "points": [{{"id": "pa000001", "x": 0, "y": 0, "construction": true}}, {{"id": "pa000002", "x": 0, "y": {to}, "construction": true}}, {{"id": "pc000001", "x": 10, "y": 0, "construction": false}}], "lines": [{{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": true}}], "circles": [{{"id": "ca000001", "center": "pc000001", "radius": 1, "construction": false}}], "arcs": [], "constraints": []}}"#
            ),
            Helix {
                axis,
                ..Helix::new("5", "20")
            }
            .text(),
        ]
    };
    let helix = id("x0000001");
    let shape = |model: &Model| match model.outcome(&helix) {
        Some(FeatureOutcome::Built { built, .. }) => built.shape.brep().as_bytes().to_vec(),
        other => panic!("{other:?}"),
    };
    let one = built(&about("na000001", "1"));
    assert_close(
        "volume",
        summary(&one, "x0000001").volume,
        80.0 * PI * PI,
        VOLUME,
    );
    for (what, other) in [
        ("a line 10 long", built(&about("na000001", "10"))),
        ("the sketch's y axis", built(&about("y_axis", "1"))),
    ] {
        assert_eq!(shape(&other), shape(&one), "{what}");
        assert_eq!(other.fingerprint(&helix), one.fingerprint(&helix), "{what}");
        assert!(one.fingerprint(&helix).is_some());
        assert_eq!(
            names(&map(&other, "x0000001")),
            names(&map(&one, "x0000001")),
            "{what}"
        );
    }
}

#[test]
fn testhelix_circle_q1_by_its_pitch_and_turns() {
    // TestHelix's testCircleQ1, FreeCAD's one test of a mode that derives a value (`Mode` 1,
    // pitch and turns): a disc r 1 at 2, P 3, T 2, its height 6 derived; Pappus's 2π · 2 ·
    // π · 1² a turn, 2 turns: 8π².
    let model = built(&[
        circles("s0000001", "xz", &[([2.0, 0.0], 1.0)]),
        Helix::pitch_turns("3", "2").text(),
    ]);
    assert_close(
        "volume",
        summary(&model, "x0000001").volume,
        8.0 * PI * PI,
        VOLUME,
    );
}

#[test]
fn section_7_8s_turns_given_as_turns_sweep_by_pappus_to_their_heights() {
    // Section 7.8's turns given as turns: each turn of the disc r 1 at 10 sweeps Pappus's
    // 2π · 10 · π · 1² = 20π², whatever its pitch, so T turns are 20π² · T, and the solid
    // rises from the start disc's bottom, −1, to the end disc's top, P · T + 1. A quarter at
    // P 5, 5π², to 2.25; 30 at P 3, 600π², to 91; a tenth short of a turn at P 1.5 (its end
    // 36° from its start), 18π², to 2.35; a thousandth short at P 1.5 (its end 0.069 from
    // its start, past the rule's 1e-7), 0.999 · 20π², to 2.4985; and a billionth short at
    // P 3, its end above the disc's 2 at its start, 0.999999999 · 20π², to 3.999999997.
    for (pitch, turns, want, top) in [
        ("5", "0.25", 5.0, 2.25),
        ("3", "30", 600.0, 91.0),
        ("1.5", "0.9", 18.0, 2.35),
        ("1.5", "0.999", 0.999 * 20.0, 2.4985),
        ("3", "0.999999999", 0.999999999 * 20.0, 3.999999997),
    ] {
        let what = format!("P {pitch} T {turns}");
        let model = built(&[
            disc_at([10.0, 0.0]),
            Helix::pitch_turns(pitch, turns).text(),
        ]);
        let s = summary(&model, "x0000001");
        assert_close(&what, s.volume, want * PI * PI, VOLUME);
        let within = 1e-5 * diagonal(&model, "x0000001");
        let [lo, hi] = s.bounds.unwrap();
        assert!((lo[2] + 1.0).abs() <= within, "{what}: bottom {}", lo[2]);
        assert!((hi[2] - top).abs() <= within, "{what}: top {}", hi[2]);
    }
    // 100 turns of a disc r 0.5 at 5, by its height 150 at P 1.5: 2π · 5 · π · 0.25 = 2.5π²
    // a turn, 250π², from −0.5 to 150.5.
    let model = built(&[
        circles("s0000001", "xz", &[([5.0, 0.0], 0.5)]),
        Helix::height_turns("150", "100").text(),
    ]);
    let s = summary(&model, "x0000001");
    assert_close("H 150 T 100", s.volume, 250.0 * PI * PI, VOLUME);
    let within = 1e-5 * diagonal(&model, "x0000001");
    let [lo, hi] = s.bounds.unwrap();
    assert!((lo[2] + 0.5).abs() <= within, "bottom {}", lo[2]);
    assert!((hi[2] - 150.5).abs() <= within, "top {}", hi[2]);
}

#[test]
fn turns_that_meet_are_refused_and_half_a_turn_of_the_same_builds() {
    // Section 7.8: a disc 2 tall at P 2 (touching) and P 1.5 (overlapping) is refused at 4
    // turns and built at half a turn; P 2.000001 builds, a nanometre past the profile, the
    // least the document can say (the rule's margin, 1e-7, is a tenth of one).
    for pitch in ["2", "1.5"] {
        let height = if pitch == "2" { "8" } else { "6" };
        let model = built(&the_spring(pitch, height));
        let error = failure(&model, "x0000001");
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
        assert_eq!(error.parameter(), Some("extent.pitch"), "{error:?}");
        let half = if pitch == "2" { "1" } else { "0.75" };
        let model = built(&the_spring(pitch, half));
        assert_close(
            "half a turn",
            summary(&model, "x0000001").volume,
            10.0 * PI * PI,
            VOLUME,
        );
    }
    let model = built(&the_spring("2.000001", "8.000004"));
    assert_close(
        "just apart",
        summary(&model, "x0000001").volume,
        80.0 * PI * PI,
        VOLUME,
    );
}

#[test]
fn a_three_start_thread_cut_three_times_names_each_start_by_its_copy() {
    // Section 7.8: a `helix_cut` on a rod r 10 h 30, a rectangle r 9 to 11 and 1 tall, 5
    // turns at pitch 4, patterned 3 about the rod's axis: each start a third of a pitch, 4/3,
    // above the last, more than the profile's height, so none meets another. Each cut removes
    // its inside half's sweep, 1 · 2π · 9.5 · 5 = 95π, so 3000π − 285π = 2715π; each copy's
    // turns are named under its own `C1` and `C2`.
    let model = built(&[
        rod("a0000001", "10", "30"),
        rectangle("s0000001", "xz", [9.0, 1.0], 2.0, 1.0),
        Helix::new("4", "20").cut("a0000001").text(),
        polar("t0000001", "x0000001", &of("x0000001"), "z", "360", 3),
    ]);
    assert_close(
        "one start",
        summary(&model, "x0000001").volume,
        2905.0 * PI,
        VOLUME,
    );
    let s = summary(&model, "t0000001");
    assert!(s.valid);
    assert_close("three starts", s.volume, 2715.0 * PI, VOLUME);
    let got: BTreeSet<String> = names(&map(&model, "t0000001"))
        .into_iter()
        .map(|(_, name)| name)
        .collect();
    for copy in 1..=2 {
        for turn in 1..=5 {
            let name = format!(
                "t0000001.polar_pattern.Face(C{copy} x0000001.helix_cut.Face(G turn{turn} s0000001.sketch.Edge.na000001))"
            );
            assert!(got.contains(&name), "{name} isn't among {got:?}");
        }
    }
}

#[test]
fn testhelixs_tube_sweeps_by_pappus_and_names_both_circles_by_turn() {
    // TestHelix's testHelicalTubeCase through the document: circles r 7.5 and 10 about
    // (−40, 0) on xz, about the y axis at P 35 to H 100, 20/7 turns (2 whole and 6/7). The
    // annulus, 43.75π about r̄ 40, sweeps 43.75π · 2π · 40 · 20/7 = 10000π² (section 7.8);
    // 8 faces (the start, the end, and each circle's 3 turns), 14 edges, 8 vertices.
    let model = built(&[
        circles(
            "s0000001",
            "xz",
            &[([-40.0, 0.0], 7.5), ([-40.0, 0.0], 10.0)],
        ),
        spring("35", "100"),
    ]);
    let s = summary(&model, "x0000001");
    assert!(s.valid);
    assert_close("the tube", s.volume, 10000.0 * PI * PI, VOLUME);
    assert_counts(&model, "x0000001", [8, 14, 8]);
    let got: BTreeSet<(ElementKind, String)> =
        names(&map(&model, "x0000001")).into_iter().collect();
    let x = "x0000001.helix";
    let mut want = BTreeSet::new();
    want.insert((
        ElementKind::Face,
        format!("{x}.Face(M s0000001.sketch.Face1)"),
    ));
    want.insert((
        ElementKind::Face,
        format!("{x}.Face(G s0000001.sketch.Face1)"),
    ));
    for circle in ["ca000001", "ca000002"] {
        let curve = format!("s0000001.sketch.Edge.{circle}");
        let vertex = format!("s0000001.sketch.Vertex(U {curve})");
        for end in ["M", "G"] {
            want.insert((ElementKind::Edge, format!("{x}.Edge({end} {curve})")));
            want.insert((ElementKind::Vertex, format!("{x}.Vertex({end} {vertex})")));
        }
        for turn in 1..=3 {
            want.insert((ElementKind::Face, format!("{x}.Face(G turn{turn} {curve})")));
            want.insert((
                ElementKind::Edge,
                format!("{x}.Edge(G turn{turn} {vertex})"),
            ));
        }
        for turn in 1..=2 {
            want.insert((ElementKind::Edge, format!("{x}.Edge(G turn{turn} {curve})")));
            want.insert((
                ElementKind::Vertex,
                format!("{x}.Vertex(G turn{turn} {vertex})"),
            ));
        }
    }
    assert_eq!(got, want);
}

#[test]
fn testhelixs_rectangle_moved_off_its_axis_sweeps_by_pappus() {
    // TestHelix's testRectangle, (0, 0) to (5, 5), lies on its axis, which is refused
    // (decision 7); moved off it, (1, 0) to (6, 5), at P 50 to H 150: 25 · 2π · 3.5 · 3 =
    // 525π, its lowest point at its sketch's plane.
    let model = built(&[
        rectangle("s0000001", "xz", [1.0, 0.0], 5.0, 5.0),
        spring("50", "150"),
    ]);
    let s = summary(&model, "x0000001");
    assert!(s.valid);
    assert_close("the rectangle", s.volume, 525.0 * PI, VOLUME);
    let [lo, _] = s.bounds.unwrap();
    assert!(lo[2].abs() <= 1e-6, "{lo:?}");
}
