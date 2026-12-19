//! The sweep along a path on the real kernel, through the document (docs/ports/sweep.md,
//! section 8, M6.S4): a tube's volume by Pappus's theorem; a sweep cut through a pad; a
//! fillet on a rail, found again by its two-source name after the path's later curves are
//! edited, and on the end rim, following the end when a tangent line is added there, each
//! checked by the solid's volume worked by hand; S8's and S8b's names written out exactly,
//! and S8b's again with its points' IDs permuted, every name the same; each rail's name
//! on its own path curve and each section edge's at its own joint; and FreeCAD's
//! TestPipe and element-map pipe cases, by hand. Sketches are solved as stored, by the
//! fake sketch solver.

use super::close::assert_close;
use super::helices::fillet;
use super::helix_built::{built, id};
use super::path_sweeps::{annulus, arc, line, path_sweep, point, tube_path};
use super::pattern_docs::{failure, map, names, summary};
use super::sweeps::{circles, polygon, rectangle, sketch_of};

use std::collections::BTreeSet;
use std::f64::consts::PI;

use silico_core::kernel::{ElementKind, ElementRef};
use silico_core::recompute::{FeatureOutcome, Model};
use silico_protocol::EdgeDescription;

/// The relative tolerance a sweep's volume is held to, on lines and arcs (M6.S2's hand
/// values hold to 1e-7).
const VOLUME: f64 = 1e-7;

/// Sweep `e0000001` of `type_name`, `base` if any, profile s0000001 along s0000002.
fn sweep(type_name: &str, base: Option<&str>) -> String {
    path_sweep(
        "e0000001", type_name, base, "s0000001", "s0000002", "follow",
    )
}

/// The 2 × 2 square about the origin on XY: pa000001 (−1, −1), pa000002 (1, −1), pa000003
/// (1, 1), pa000004 (−1, 1), its sides na000001 to na000004 from each in turn.
fn square() -> String {
    polygon(
        "s0000001",
        "xy",
        &[[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]],
    )
}

#[test]
fn a_tube_along_a_line_an_arc_and_a_line_sweeps_three_pi_times_its_length() {
    // 3π along 20 + 5π + 30: 3π(50 + 5π).
    let model = built(&[annulus(), tube_path(20.0, 10.0, 30.0), sweep("sweep", None)]);
    let s = summary(&model, "e0000001");
    assert!(s.valid);
    assert_close("tube", s.volume, 3.0 * PI * (50.0 + 5.0 * PI), VOLUME);
    // Two walls along each of three curves, and the two ends.
    assert_eq!(s.faces, 8);
}

#[test]
fn a_sweep_cut_through_a_pad_removes_what_lies_inside_it() {
    // The pad: 30 × 20 from (−20, −10), 40 up. A disc r 1 swept from its floor up 20, round
    // the arc r 10, and out through its side x = −20 after 10 of the last line's 30: it
    // removes π(30 + 5π).
    let model = built(&[
        rectangle("s0000003", "xy", [-20.0, -10.0], 30.0, 20.0),
        super::sweeps::pad(
            "p0000001",
            None,
            "s0000003",
            r#"{"type": "one_side", "length": 40, "reversed": false}"#,
        ),
        circles("s0000001", "xy", &[([0.0, 0.0], 1.0)]),
        tube_path(20.0, 10.0, 30.0),
        sweep("sweep_cut", Some("p0000001")),
    ]);
    let s = summary(&model, "e0000001");
    assert!(s.valid);
    assert_close(
        "the cut pad",
        s.volume,
        30.0 * 20.0 * 40.0 - PI * (30.0 + 5.0 * PI),
        VOLUME,
    );
}

/// The area a fillet of `r` takes from a square corner, and its centroid's distance from
/// the corner along each side: r²(1 − π/4) and r(10 − 3π)/(12 − 3π).
fn spandrel(r: f64) -> (f64, f64) {
    (
        r * r * (1.0 - PI / 4.0),
        r * (10.0 - 3.0 * PI) / (12.0 - 3.0 * PI),
    )
}

/// The rail of the square's corner (1, 1) along the arc aa000001, by name.
const RAIL: &str =
    "e0000001.sweep.Edge(G s0000001.sketch.Vertex.pa000003, G s0000002.sketch.Edge.aa000001)";

/// The square swept along `path`, filleted r 0.25 on [`RAIL`].
fn filleted(path: String) -> Vec<String> {
    vec![
        square(),
        path,
        sweep("sweep", None),
        fillet("f0000001", "e0000001", &[RAIL], "0.25"),
    ]
}

/// The filleted square's volume: the square, 4, along `lines` of line and each arc's
/// radius and turn; less the spandrel along the whole rail (the fillet follows the rail
/// on through its tangent joints), along each line its length and round each arc at the
/// spandrel's centroid's distance from its axis: `outer` the corner's side of the arc's
/// centre.
fn filleted_volume(lines: f64, arcs: &[(f64, f64, bool)]) -> f64 {
    let (area, centroid) = spandrel(0.25);
    let square: f64 = 4.0 * (lines + arcs.iter().map(|(r, turn, _)| r * turn).sum::<f64>());
    let taken: f64 = area
        * (lines
            + arcs
                .iter()
                .map(|&(r, turn, outer)| {
                    turn * if outer {
                        r + 1.0 - centroid
                    } else {
                        r - 1.0 + centroid
                    }
                })
                .sum::<f64>());
    square - taken
}

/// `feature` built, its volume `want`, and its centre of mass off to −y, where the fillet
/// on the corner at +y took its material: so the fillet is on that corner's rail, not its
/// mirror's at −y, which takes as much.
#[track_caller]
fn assert_fillet(what: &str, model: &Model, want: f64) {
    let s = summary(model, "f0000001");
    assert!(s.valid, "{what}");
    assert_close(what, s.volume, want, VOLUME);
    assert!(s.center[1] < -1e-6, "{what}: {:?}", s.center);
}

#[test]
fn a_fillet_on_a_rail_stays_on_it_as_the_path_is_edited() {
    let quarter = PI / 2.0;
    // The path as drawn: 20 up, the arc r 10, 30 on. The corner (1, 1) is on the arc's
    // outside: the arc's centre is at −x, and the profile's +x stays outward along it.
    let model = built(&filleted(tube_path(20.0, 10.0, 30.0)));
    assert_fillet(
        "as drawn",
        &model,
        filleted_volume(50.0, &[(10.0, quarter, true)]),
    );
    // The last line 45.
    let model = built(&filleted(tube_path(20.0, 10.0, 45.0)));
    assert_fillet(
        "the last line 45",
        &model,
        filleted_volume(65.0, &[(10.0, quarter, true)]),
    );
    // The arc r 15.
    let model = built(&filleted(tube_path(20.0, 15.0, 30.0)));
    assert_fillet(
        "the arc r 15",
        &model,
        filleted_volume(50.0, &[(15.0, quarter, true)]),
    );
    // A line inserted before the arc: the first line ends at (0, 10), na000003 on to
    // (0, 20), where the arc begins.
    let inserted = sketch_of(
        "s0000002",
        "xz",
        &[
            point("pa000001", 0.0, 0.0),
            point("pa000002", 0.0, 20.0),
            point("pa000003", -10.0, 20.0),
            point("pa000004", -10.0, 30.0),
            point("pa000005", -40.0, 30.0),
            point("pa000006", 0.0, 10.0),
        ],
        &[
            line("na000001", "pa000001", "pa000006"),
            line("na000003", "pa000006", "pa000002"),
            line("na000002", "pa000004", "pa000005"),
        ],
        &[],
        &[arc("aa000001", "pa000003", "pa000002", "pa000004")],
    );
    let model = built(&filleted(inserted));
    assert_fillet(
        "a line before the arc",
        &model,
        filleted_volume(50.0, &[(10.0, quarter, true)]),
    );
    // A sketch fillet at a joint further on: the last line meets one up +z at (−40, 30),
    // rounded r 5, so the last line ends at (−30, 30), the arc aa000002 about (−30, 35)
    // turns it up to (−35, 35), and na000003 goes on up to (−35, 50). The corner (1, 1) is
    // on that arc's inside: its centre is at +z, where the profile's +x faces along the
    // last line.
    let joint = sketch_of(
        "s0000002",
        "xz",
        &[
            point("pa000001", 0.0, 0.0),
            point("pa000002", 0.0, 20.0),
            point("pa000003", -10.0, 20.0),
            point("pa000004", -10.0, 30.0),
            point("pa000005", -30.0, 30.0),
            point("pa000006", -30.0, 35.0),
            point("pa000007", -35.0, 35.0),
            point("pa000008", -35.0, 50.0),
        ],
        &[
            line("na000001", "pa000001", "pa000002"),
            line("na000002", "pa000004", "pa000005"),
            line("na000003", "pa000007", "pa000008"),
        ],
        &[],
        &[
            arc("aa000001", "pa000003", "pa000002", "pa000004"),
            // Counter-clockwise from (−35, 35) to (−30, 30): walked from its end.
            arc("aa000002", "pa000006", "pa000007", "pa000005"),
        ],
    );
    let model = built(&filleted(joint));
    assert_fillet(
        "a sketch fillet at a joint",
        &model,
        filleted_volume(55.0, &[(10.0, quarter, true), (5.0, quarter, false)]),
    );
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
fn a_fillet_on_the_end_rim_follows_the_end_when_a_tangent_line_is_added() {
    // The end rim of the square's top side, na000003 (y = 1), named from the profile alone,
    // as a pad's top edge: at the path's end (−40, 30), along −x, its middle (−40, 1, 30).
    let rim = "e0000001.sweep.Edge(G s0000001.sketch.Edge.na000003)";
    let (area, _) = spandrel(0.25);
    let tube = |extended: bool| {
        let drawn = tube_path(20.0, 10.0, 30.0);
        let drawn = if extended {
            // A line on along −x from the end, 10: the end at (−50, 30), and pa000005 a
            // joint.
            drawn
                .replace(
                    r#""lines": ["#,
                    &format!("\"lines\": [{}, ", line("na000003", "pa000005", "pa000006")),
                )
                .replace(
                    r#""points": ["#,
                    &format!("\"points\": [{}, ", point("pa000006", -50.0, 30.0)),
                )
        } else {
            drawn
        };
        vec![
            square(),
            drawn,
            sweep("sweep", None),
            fillet("f0000001", "e0000001", &[rim], "0.25"),
        ]
    };
    for (extended, end, length) in [(false, -40.0, 50.0), (true, -50.0, 60.0)] {
        let model = built(&tube(extended));
        let edge = edge_named(&model, "e0000001", rim);
        for (axis, want) in [end, 1.0, 30.0].into_iter().enumerate() {
            assert!(
                (edge.middle[axis] - want).abs() < 1e-9,
                "{extended}: {:?}",
                edge.middle
            );
        }
        // The fillet along the rim's 2: the square along the path, less the spandrel
        // along 2.
        let s = summary(&model, "f0000001");
        assert!(s.valid, "{extended}");
        assert_close(
            "the end rim",
            s.volume,
            4.0 * (length + 5.0 * PI) - 2.0 * area,
            VOLUME,
        );
    }
}

/// Every name of `feature`'s, with its element's kind, as a set.
fn name_set(model: &Model, feature: &str) -> BTreeSet<(ElementKind, String)> {
    names(&map(model, feature)).into_iter().collect()
}

#[test]
fn s8s_torus_is_named_from_its_circle_and_its_path_circle() {
    // S8: a disc r 2 at (20, 0, 0) round a circle r 20 on XZ about the origin, 160π², 1/2/1.
    // The path's one point is its circle's vertex at angle 0, (20, 0, 0), where the disc
    // lies: the seam.
    let model = built(&[
        circles("s0000001", "xy", &[([20.0, 0.0], 2.0)]),
        circles("s0000002", "xz", &[([0.0, 0.0], 20.0)]),
        sweep("sweep", None),
    ]);
    let s = summary(&model, "e0000001");
    assert_close("S8", s.volume, 160.0 * PI * PI, VOLUME);
    assert_eq!([s.faces, s.edges, s.vertices], [1, 2, 1]);
    let profile_vertex = "s0000001.sketch.Vertex(U s0000001.sketch.Edge.ca000001)";
    let path_vertex = "s0000002.sketch.Vertex(U s0000002.sketch.Edge.ca000001)";
    let want: BTreeSet<(ElementKind, String)> = [
        (
            ElementKind::Face,
            "e0000001.sweep.Face(G s0000001.sketch.Edge.ca000001, G s0000002.sketch.Edge.ca000001)"
                .to_owned(),
        ),
        // The rail: the disc's point along the path's circle.
        (
            ElementKind::Edge,
            format!("e0000001.sweep.Edge(G {profile_vertex}, G s0000002.sketch.Edge.ca000001)"),
        ),
        // The seam: the disc's circle at the path's point.
        (
            ElementKind::Edge,
            format!("e0000001.sweep.Edge(G {path_vertex}, G s0000001.sketch.Edge.ca000001)"),
        ),
        (
            ElementKind::Vertex,
            format!("e0000001.sweep.Vertex(G {profile_vertex}, G {path_vertex})"),
        ),
    ]
    .into_iter()
    .collect();
    assert_eq!(name_set(&model, "e0000001"), want);
}

/// S8b's joints where they lie on XZ (sketch (x, y) at world (x, 0, y)), the k-th from
/// (−10, −20) counter-clockwise, as [`s8b`] draws them.
const S8B_CORNERS: [(f64, f64); 8] = [
    (-10.0, -20.0),
    (10.0, -20.0),
    (20.0, -10.0),
    (20.0, 10.0),
    (10.0, 20.0),
    (-10.0, 20.0),
    (-20.0, 10.0),
    (-20.0, -10.0),
];

/// S8b's arcs' centres on XZ, the k-th arc's `pc00000{k + 1}`.
const S8B_CENTRES: [(f64, f64); 4] = [(10.0, -10.0), (10.0, 10.0), (-10.0, 10.0), (-10.0, -10.0)];

/// S8b's path on XZ: the 40 × 40 rectangle about the origin, corners rounded r 10, its
/// eight joints' IDs `joints[k]` for the k-th from (−10, −20) counter-clockwise, its
/// centres pc000001 to pc000004, its lines na000001 to na000004 (the bottom, right, top,
/// left) and arcs aa000001 to aa000004 (bottom right, top right, top left, bottom left).
fn s8b(joints: [&str; 8]) -> String {
    let mut points: Vec<String> = S8B_CORNERS
        .iter()
        .zip(joints)
        .map(|(&(x, y), id)| point(id, x, y))
        .collect();
    let centre_ids = ["pc000001", "pc000002", "pc000003", "pc000004"];
    points.extend(
        S8B_CENTRES
            .iter()
            .zip(centre_ids)
            .map(|(&(x, y), id)| point(id, x, y)),
    );
    let lines: Vec<String> = (0..4)
        .map(|k| {
            line(
                &format!("na00000{}", k + 1),
                joints[2 * k],
                joints[2 * k + 1],
            )
        })
        .collect();
    let arcs: Vec<String> = (0..4)
        .map(|k| {
            arc(
                &format!("aa00000{}", k + 1),
                centre_ids[k],
                joints[2 * k + 1],
                joints[(2 * k + 2) % 8],
            )
        })
        .collect();
    sketch_of("s0000002", "xz", &points, &lines, &[], &arcs)
}

/// The joints' IDs as first drawn, the least, pj000001, at (−10, −20).
const JOINTS: [&str; 8] = [
    "pj000001", "pj000002", "pj000003", "pj000004", "pj000005", "pj000006", "pj000007", "pj000008",
];

/// S8b: a disc r 2 at (20, 0, 0) round the rounded rectangle, 4π(80 + 20π), 8/16/8.
fn s8b_model(joints: [&str; 8]) -> std::sync::Arc<Model> {
    let model = built(&[
        circles("s0000001", "xy", &[([20.0, 0.0], 2.0)]),
        s8b(joints),
        sweep("sweep", None),
    ]);
    let s = summary(&model, "e0000001");
    assert_close("S8b", s.volume, 4.0 * PI * (80.0 + 20.0 * PI), VOLUME);
    assert_eq!([s.faces, s.edges, s.vertices], [8, 16, 8]);
    model
}

#[test]
fn s8bs_names_are_its_curves_and_joints_whichever_point_is_least() {
    let model = s8b_model(JOINTS);
    let disc = "s0000001.sketch.Edge.ca000001";
    let point = "s0000001.sketch.Vertex(U s0000001.sketch.Edge.ca000001)";
    let mut want = BTreeSet::new();
    for k in 1..=4 {
        for curve in [format!("na00000{k}"), format!("aa00000{k}")] {
            // Its wall, and its rail.
            want.insert((
                ElementKind::Face,
                format!("e0000001.sweep.Face(G {disc}, G s0000002.sketch.Edge.{curve})"),
            ));
            want.insert((
                ElementKind::Edge,
                format!("e0000001.sweep.Edge(G {point}, G s0000002.sketch.Edge.{curve})"),
            ));
        }
    }
    for joint in JOINTS {
        // Its section edge, and the disc's point there.
        want.insert((
            ElementKind::Edge,
            format!("e0000001.sweep.Edge(G s0000002.sketch.Vertex.{joint}, G {disc})"),
        ));
        want.insert((
            ElementKind::Vertex,
            format!("e0000001.sweep.Vertex(G {point}, G s0000002.sketch.Vertex.{joint})"),
        ));
    }
    assert_eq!(name_set(&model, "e0000001"), want);
    // The joints' IDs turned by two, so the least, pj000001, is at (20, −10) instead, where
    // the path's walk starts: each joint's names the same by where it is.
    let mut turned = JOINTS;
    turned.rotate_right(2);
    let model = s8b_model(turned);
    let renamed: BTreeSet<(ElementKind, String)> = want
        .iter()
        .map(|(kind, name)| {
            let mut name = name.clone();
            // Each joint's ID to the one now at its place, through a stand-in so none is
            // renamed twice.
            for (k, joint) in JOINTS.iter().enumerate() {
                name = name.replace(joint, &format!("@{k}@"));
            }
            for (k, joint) in turned.iter().enumerate() {
                name = name.replace(&format!("@{k}@"), joint);
            }
            (*kind, name)
        })
        .collect();
    assert_eq!(name_set(&model, "e0000001"), renamed);
}

fn sq(v: f64) -> f64 {
    v * v
}

#[test]
fn s8bs_section_edges_lie_at_their_own_joints_whichever_point_is_least() {
    // Each joint's section edge is the disc's circle r 2 about that joint, so its middle
    // lies 2 from the joint (and from no other: the nearest two joints are 20 apart along
    // a line, or 10√2 across an arc). As drawn and with the joints' IDs turned by two, so
    // the least ID sits elsewhere: a name given to the joint before or after its own
    // would lie at least 10√2 − 2 from it.
    let disc = "s0000001.sketch.Edge.ca000001";
    let mut turned = JOINTS;
    turned.rotate_right(2);
    for joints in [JOINTS, turned] {
        let model = s8b_model(joints);
        for (joint, (x, z)) in joints.iter().zip(S8B_CORNERS) {
            let m = edge_named(
                &model,
                "e0000001",
                &format!("e0000001.sweep.Edge(G s0000002.sketch.Vertex.{joint}, G {disc})"),
            )
            .middle;
            let d = (sq(m[0] - x) + sq(m[1]) + sq(m[2] - z)).sqrt();
            assert!((d - 2.0).abs() < 1e-6, "{joint}: {m:?}");
        }
    }
}

#[test]
fn s8bs_rails_lie_along_their_own_curves() {
    // The disc's point, its circle's vertex at (22, 0, 0), sweeps 2 outside the path in the
    // path's plane: each rail's middle is 2 from its own curve's stretch, at y 0 (the
    // bottom line from (−10, −20) to (10, −20), the arc r 10 about (10, −10) from (10, −20)
    // to (20, −10), and so on round), and further from its neighbours' (a line's rail's
    // middle 2 out from the line's middle; an arc's on the arc r 12).
    let point = "s0000001.sketch.Vertex(U s0000001.sketch.Edge.ca000001)";
    let to_line = |m: [f64; 3], k: usize| {
        let (a, b) = (S8B_CORNERS[2 * k], S8B_CORNERS[2 * k + 1]);
        let (dx, dz) = (b.0 - a.0, b.1 - a.1);
        let t = (((m[0] - a.0) * dx + (m[2] - a.1) * dz) / (dx * dx + dz * dz)).clamp(0.0, 1.0);
        (sq(m[0] - a.0 - t * dx) + sq(m[2] - a.1 - t * dz)).sqrt()
    };
    // A quarter arc: a point's direction from the centre lies between its ends' directions
    // where it has no negative part along either; past them, the nearest end.
    let to_arc = |m: [f64; 3], k: usize| {
        let c = S8B_CENTRES[k];
        let (s, e) = (S8B_CORNERS[2 * k + 1], S8B_CORNERS[(2 * k + 2) % 8]);
        let (px, pz) = (m[0] - c.0, m[2] - c.1);
        let along = |q: (f64, f64)| px * (q.0 - c.0) + pz * (q.1 - c.1);
        if along(s) >= 0.0 && along(e) >= 0.0 {
            ((px * px + pz * pz).sqrt() - 10.0).abs()
        } else {
            let to = |q: (f64, f64)| (sq(m[0] - q.0) + sq(m[2] - q.1)).sqrt();
            to(s).min(to(e))
        }
    };
    type Distance<'a> = &'a dyn Fn([f64; 3], usize) -> f64;
    let model = s8b_model(JOINTS);
    for k in 0..4 {
        let own: [(String, Distance); 2] = [
            (format!("na00000{}", k + 1), &to_line),
            (format!("aa00000{}", k + 1), &to_arc),
        ];
        for (curve, own) in own {
            let m = edge_named(
                &model,
                "e0000001",
                &format!("e0000001.sweep.Edge(G {point}, G s0000002.sketch.Edge.{curve})"),
            )
            .middle;
            assert!(m[1].abs() < 1e-6, "{curve}: {m:?}");
            assert!((own(m, k) - 2.0).abs() < 1e-6, "{curve}: {m:?}");
            // Further than 2 from every other curve.
            for j in 0..4 {
                let others = [
                    (format!("na00000{}", j + 1), to_line(m, j)),
                    (format!("aa00000{}", j + 1), to_arc(m, j)),
                ];
                for (other, d) in others {
                    if other != curve {
                        assert!(d > 2.0 + 1e-3, "{curve} lies {d} from {other}: {m:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn each_sweep_rebuilt_twice_gives_the_same_bytes_and_names() {
    let features = [annulus(), tube_path(20.0, 10.0, 30.0), sweep("sweep", None)];
    let a = built(&features);
    let b = built(&features);
    let bytes = |model: &Model| match model.outcome(&id("e0000001")) {
        Some(FeatureOutcome::Built { built, .. }) => built.shape.brep().as_bytes().to_vec(),
        other => panic!("{other:?}"),
    };
    assert_eq!(bytes(&a), bytes(&b));
    assert_eq!(name_set(&a, "e0000001"), name_set(&b, "e0000001"));
    // And a refusal, twice the same.
    let tight = [
        annulus().replace(r#""radius": 2"#, r#""radius": 12"#),
        tube_path(20.0, 10.0, 30.0),
        sweep("sweep", None),
    ];
    assert_eq!(
        format!("{:?}", failure(&built(&tight), "e0000001")),
        format!("{:?}", failure(&built(&tight), "e0000001"))
    );
}

/// The square's corners, each with where it lies on the profile's plane.
const CORNERS: [(&str, f64, f64); 4] = [
    ("pa000001", -1.0, -1.0),
    ("pa000002", 1.0, -1.0),
    ("pa000003", 1.0, 1.0),
    ("pa000004", -1.0, 1.0),
];

#[track_caller]
fn assert_at(what: &str, got: [f64; 3], want: [f64; 3]) {
    for (axis, (g, w)) in got.iter().zip(want).enumerate() {
        assert!(
            (g - w).abs() < 1e-6,
            "{what}: axis {axis}: {got:?} against {want:?}"
        );
    }
}

#[test]
fn each_rail_name_lies_along_its_own_path_curve() {
    // Review, M6.S4: the square along the tube's path, 20 up z, the quarter arc r 10 about
    // (−10, ·, 20) toward −x, and 30 on along −x. Its corner (x, y) rides up the first line
    // at (x, y, z), round the arc at x + 10 from its axis, and, the profile's x turned to
    // +z, along the last line at (·, y, 30 + x). Each rail named from a corner and a path
    // curve has its middle on that curve's stretch: a name moved to another curve's rail
    // is off by metres.
    let model = built(&[square(), tube_path(20.0, 10.0, 30.0), sweep("sweep", None)]);
    let rail = |corner: &str, curve: &str| {
        edge_named(
            &model,
            "e0000001",
            &format!(
                "e0000001.sweep.Edge(G s0000001.sketch.Vertex.{corner}, G s0000002.sketch.Edge.{curve})"
            ),
        )
        .middle
    };
    for (corner, x, y) in CORNERS {
        assert_at(corner, rail(corner, "na000001"), [x, y, 10.0]);
        assert_at(corner, rail(corner, "na000002"), [-25.0, y, 30.0 + x]);
        // Round the arc: at its corner's distance from the axis, strictly inside the
        // quarter turn (its parameter's middle needn't be the angle's).
        let m = rail(corner, "aa000001");
        let (dx, dz) = (m[0] + 10.0, m[2] - 20.0);
        let reach = (dx * dx + dz * dz).sqrt();
        assert!((reach - (10.0 + x)).abs() < 1e-6, "{corner}: {m:?}");
        assert!((m[1] - y).abs() < 1e-6, "{corner}: {m:?}");
        assert!(m[0] > -10.0 + 1e-3 && m[2] > 20.0 + 1e-3, "{corner}: {m:?}");
    }
}

#[test]
fn each_section_edge_name_lies_at_its_own_joint() {
    // The same sweep's section edges: the square's sides where the path's curves meet, at
    // pa000002, (0, ·, 20), and at pa000004, (−10, ·, 30), where the profile's x has
    // turned to +z. A side's middle (x, y) lies at (x, y, 20) at the first and at
    // (−10, y, 30 + x) at the second.
    let model = built(&[square(), tube_path(20.0, 10.0, 30.0), sweep("sweep", None)]);
    let sides = [
        ("na000001", 0.0, -1.0),
        ("na000002", 1.0, 0.0),
        ("na000003", 0.0, 1.0),
        ("na000004", -1.0, 0.0),
    ];
    for (side, x, y) in sides {
        let at = |joint: &str| {
            edge_named(
                &model,
                "e0000001",
                &format!(
                    "e0000001.sweep.Edge(G s0000002.sketch.Vertex.{joint}, G s0000001.sketch.Edge.{side})"
                ),
            )
            .middle
        };
        assert_at(side, at("pa000002"), [x, y, 20.0]);
        assert_at(side, at("pa000004"), [-10.0, y, 30.0 + x]);
    }
}

// --- FreeCAD's tests (docs/ports/sweep.md, section 5) -------------------------------------

/// FreeCAD's spine in its tests: a line 1 long up the sketch's y on XZ, which is +z.
fn unit_spine(id: &str) -> String {
    sketch_of(
        id,
        "xz",
        &[point("pa000001", 0.0, 0.0), point("pa000002", 0.0, 1.0)],
        &[line("na000001", "pa000001", "pa000002")],
        &[],
        &[],
    )
}

#[track_caller]
fn assert_every_element_named(model: &Model, feature: &str, counts: [u32; 3]) {
    let s = summary(model, feature);
    assert_eq!([s.faces, s.edges, s.vertices], counts);
    let map = map(model, feature);
    assert_eq!(
        map.iter().count() as u32,
        counts.iter().sum::<u32>(),
        "{:#?}",
        names(&map)
    );
    assert!(map.iter().all(|(_, names)| !names.is_empty()));
}

#[test]
fn freecads_element_map_pipe_is_a_unit_cube_every_element_named() {
    // testPartDesignElementMapPipe: the unit square at the origin on XY along the unit
    // spine: a cube, volume 1, its box (0, 0, 0) to (1, 1, 1), 6/12/8, 26 names.
    let model = built(&[
        rectangle("s0000001", "xy", [0.0, 0.0], 1.0, 1.0),
        unit_spine("s0000002"),
        sweep("sweep", None),
    ]);
    let s = summary(&model, "e0000001");
    assert!(s.valid);
    assert_close("pipe", s.volume, 1.0, VOLUME);
    let [low, high] = s.bounds.unwrap();
    assert_at("low", low, [0.0; 3]);
    assert_at("high", high, [1.0; 3]);
    assert_every_element_named(&model, "e0000001", [6, 12, 8]);
}

#[test]
fn freecads_element_map_sub_pipe_cuts_a_unit_cube_from_a_box_every_element_named() {
    // testPartDesignElementMapSubPipe: the same sweep cut from a 10 mm box at the origin:
    // 1000 − 1 = 999, its box the box's, 9/21/14 (the cube's corner taken: three faces
    // more, nine edges, seven vertices), 44 names.
    let model = built(&[
        super::sweeps::box_at("k0000001", [0.0; 3], 10.0, 10.0, 10.0),
        rectangle("s0000001", "xy", [0.0, 0.0], 1.0, 1.0),
        unit_spine("s0000002"),
        sweep("sweep_cut", Some("k0000001")),
    ]);
    let s = summary(&model, "e0000001");
    assert!(s.valid);
    assert_close("sub pipe", s.volume, 999.0, VOLUME);
    let [low, high] = s.bounds.unwrap();
    assert_at("low", low, [0.0; 3]);
    assert_at("high", high, [10.0; 3]);
    assert_every_element_named(&model, "e0000001", [9, 21, 14]);
}

#[test]
fn freecads_simple_subtractive_pipe_bores_a_unit_cylinder_through_a_plate() {
    // TestPipe.testSimpleSubtractivePipeCase: a circle r 1 at the origin along the unit
    // spine, cut from a pad of the 10 × 10 square about the origin, 1 thick: 100 − π, a
    // plate with a hole through it, 7/15/10 (the bore one face with its seam).
    let model = built(&[
        rectangle("s0000003", "xy", [-5.0, -5.0], 10.0, 10.0),
        super::sweeps::pad("p0000001", None, "s0000003", &super::sweeps::one_side("1")),
        circles("s0000001", "xy", &[([0.0, 0.0], 1.0)]),
        unit_spine("s0000002"),
        sweep("sweep_cut", Some("p0000001")),
    ]);
    let s = summary(&model, "e0000001");
    assert!(s.valid);
    assert_close("subtractive pipe", s.volume, 100.0 - PI, VOLUME);
    assert_eq!([s.faces, s.edges, s.vertices], [7, 15, 10]);
}

/// A profile on XY about the origin: a disc of its radius, or the 2 × 2 square.
#[derive(Clone, Copy)]
enum Shallow {
    Disc(f64),
    Square,
}

impl Shallow {
    fn sketch(self) -> String {
        match self {
            Shallow::Disc(r) => circles("s0000001", "xy", &[([0.0, 0.0], r)]),
            Shallow::Square => square(),
        }
    }

    fn area(self) -> f64 {
        match self {
            Shallow::Disc(r) => PI * r * r,
            Shallow::Square => 4.0,
        }
    }

    fn faces(self) -> u32 {
        match self {
            Shallow::Disc(_) => 3,
            Shallow::Square => 6,
        }
    }

    fn name(self) -> String {
        match self {
            Shallow::Disc(r) => format!("disc r {r}"),
            Shallow::Square => "square".to_owned(),
        }
    }
}

/// The path's far end: a line from the origin, `l` long, at `theta` to XY, on XZ.
fn far_end(theta: f64, l: f64) -> [f64; 2] {
    [l * libm::cos(theta), l * libm::sin(theta)]
}

/// `profile` swept `orientation` along the line to [`far_end`].
fn shallow_start(profile: Shallow, orientation: &str, theta: f64, l: f64) -> std::sync::Arc<Model> {
    let [x, z] = far_end(theta, l);
    let path = sketch_of(
        "s0000002",
        "xz",
        &[point("pa000001", 0.0, 0.0), point("pa000002", x, z)],
        &[line("na000001", "pa000001", "pa000002")],
        &[],
        &[],
    );
    built(&[
        profile.sketch(),
        path,
        path_sweep(
            "e0000001",
            "sweep",
            None,
            "s0000001",
            "s0000002",
            orientation,
        ),
    ])
}

/// That `profile` along the line at `theta`, `l` long, swept `orientation`, is the oblique
/// prism: valid, its faces the profile's sides and two ends, its volume the profile's area
/// times the rise (the far end's height, as the sketch's point stores it) to 1e-12, and
/// its centre the path's midpoint, where a straight extrusion by the rise would have it
/// over the origin.
#[track_caller]
fn assert_oblique_prism(profile: Shallow, orientation: &str, theta: f64, l: f64) {
    let what = format!(
        "the {} along a line {l} long at {theta:e} rad, {orientation}",
        profile.name()
    );
    let s = summary(&shallow_start(profile, orientation, theta, l), "e0000001");
    assert!(s.valid, "{what}");
    assert_eq!(s.faces, profile.faces(), "{what}");
    let [run, rise] = far_end(theta, l);
    assert_close(&what, s.volume, profile.area() * rise, 1e-12);
    // Within 1e-6 of the length: the r 100 disc at 1e-8 rad, rising 1e-6, has its centre's x
    // 1.5e-5 short of 50 by OCCT's measure, where a straight extrusion's would be 0.
    let want = [run / 2.0, 0.0, rise / 2.0];
    for k in 0..3 {
        assert!(
            (s.center[k] - want[k]).abs() <= 1e-6 * l,
            "{what}: its centre {:?}, by hand {want:?}",
            s.center
        );
    }
}

#[test]
fn a_path_leaving_the_profiles_plane_shallowly_sweeps_the_oblique_prism_or_is_refused() {
    // SW-15(a) (section 7, *Shallow starts, probed*): a line leaving the profile's plane at
    // θ sweeps the oblique prism, the profile's area A times the line's rise L sin θ (the
    // profile is carried without turning along a line, in either orientation). The core's
    // rules take every θ here (`leaves` and the fixed rule hold above 1e-9). OCCT builds
    // each exact to a few units in the last place; the kernel then refuses a solid whose
    // volume is at most 1e-7 of its area (`amount_of`: its mean thickness within OCCT's
    // tolerance) as an invalid result, never a wrong solid. That bounds the angle by the
    // profile's size, not alone: the mean thickness is about π r sin θ / 4 for a disc of
    // radius r along a long path, so the r 1 disc at 1e-8 rad (about 8e-9) is refused, and
    // the r 100 disc 100 long there (about 3e-7 with its end faces, a margin of 3) is built.
    for profile in [Shallow::Disc(1.0), Shallow::Square] {
        for orientation in ["follow", "fixed"] {
            for l in [10.0, 100.0] {
                for theta in [1e-6, 1e-4, 1e-2] {
                    assert_oblique_prism(profile, orientation, theta, l);
                }
                let what = format!(
                    "the {} along a line {l} long at 1e-8 rad, {orientation}",
                    profile.name()
                );
                let refused = failure(&shallow_start(profile, orientation, 1e-8, l), "e0000001");
                assert_eq!(
                    refused.code(),
                    silico_core::ErrorCode::InvalidResult,
                    "{what}"
                );
                assert_eq!(
                    refused.message(),
                    "Sweep gave an invalid result, which was refused",
                    "{what}"
                );
                assert_eq!(
                    refused.cause(),
                    Some("the sweep's result isn't a valid solid"),
                    "{what}"
                );
            }
        }
    }
    assert_oblique_prism(Shallow::Disc(100.0), "follow", 1e-8, 100.0);
}
