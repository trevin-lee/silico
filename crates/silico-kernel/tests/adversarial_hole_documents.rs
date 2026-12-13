//! /break-it on the hole (M6.12 D1) on the real kernel: values the gate passes at the edges
//! of their ranges, points nearly at one place, holes that overlap, touch, or straddle the
//! base's edges, the warning's points, names read back, and references that follow a point.
//! Every volume by hand. A test that breaks the code is kept failing with a `// BREAKS:`
//! comment; one that passes stays as protection.

use super::close::assert_close;
use super::holes::{NONE, at, counterbore, countersink, flat, hole, pointed, points, through};
use super::pattern_docs::{self, down, map, summary, with};
use super::sweeps::{pad, pocket, rectangle};

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use silico_core::document::{FeatureId, Operation};
use silico_core::fake::FakeSketches;
use silico_core::naming::{Maker, Name, OpCode};
use silico_core::pool::KernelPool;
use silico_core::recompute::{FeatureOutcome, Model, Recompute};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-worker");
const HANG: Duration = Duration::from_secs(300);

fn built(features: &[String]) -> Arc<Model> {
    let pool = KernelPool::start_workers(Path::new(WORKER), 2).unwrap();
    let engine = Recompute::new(pool).with_sketches(FakeSketches::new());
    pattern_docs::published(&engine, features, HANG)
}

/// The 40 × 40 plate centred on the origin, 10 thick, its top the xy plane: `p0000001`.
fn plate() -> Vec<String> {
    vec![
        rectangle("s0000001", "xy", [-20.0, -20.0], 40.0, 40.0),
        pad("p0000001", None, "s0000001", &down("10")),
    ]
}

const PLATE: f64 = 16000.0;

/// The plate with hole `h0000001` at `points`, ⌀`diameter`, `head`, `extent`.
fn plate_hole(points: &[[f64; 2]], diameter: &str, head: &str, extent: &str) -> Vec<String> {
    with(
        plate(),
        &[
            at("s0000002", "xy", points),
            hole("h0000001", "p0000001", "s0000002", diameter, head, extent),
        ],
    )
}

/// What the plate lost to `h0000001`, its solid checked valid; or its failure.
fn removed(model: &Model) -> Result<f64, silico_core::Error> {
    match model.outcome(&super::sweeps::id("h0000001")) {
        Some(FeatureOutcome::Built { built, .. }) => {
            let s = built.summary().unwrap();
            assert!(s.valid, "the hole's solid is invalid: {s:?}");
            Ok(PLATE - s.volume)
        }
        Some(FeatureOutcome::Failed(error)) => Err(error.clone()),
        other => panic!("{other:?}"),
    }
}

// ---------------------------------------------------------------------------------------
// Cones at the edge of their range.
// ---------------------------------------------------------------------------------------

#[test]
fn a_countersink_nearly_flat_whose_cone_is_within_occts_tolerance_builds_or_is_the_gates() {
    // ⌀6 with a ⌀6.2 countersink at 179.9999°: its cone 0.1/tan(89.99995°) = 8.7e-8 mm deep,
    // its volume (π · h/3 · (3.1² + 3.1·3 + 3²) − π·3²·h) ≈ 2.5e-7, so the hole removes 90π
    // through the plate. The gate passes it (silico-core's adversarial_hole), so it must
    // build, valid, removing 90π; a refusal at the rebuild is a refusal the gate owed.
    for extent in [flat("10", false), through(false)] {
        let model = built(&plate_hole(
            &[[0.0, 0.0]],
            "6",
            &countersink("6.2", "179.9999"),
            &extent,
        ));
        match removed(&model) {
            Ok(volume) => assert_close(&extent, volume, 90.0 * PI, 1e-6),
            // BREAKS (if it fails here): the rebuild refuses what the gate passed, so the
            // refusal isn't the gate's in the hole's words (section 7.3).
            Err(error) => panic!("{extent}: refused at the rebuild: {error:?}"),
        }
    }
}

#[test]
fn a_countersink_two_nanometres_wider_than_its_hole_at_170_degrees_builds_or_is_the_gates() {
    // ⌀6, its countersink ⌀6.000002 at 170°: the cone 1e-6/tan 85° = 8.7e-8 mm deep. 90π.
    let model = built(&plate_hole(
        &[[0.0, 0.0]],
        "6",
        &countersink("6.000002", "170"),
        &flat("10", false),
    ));
    match removed(&model) {
        Ok(volume) => assert_close("countersink", volume, 90.0 * PI, 1e-6),
        Err(error) => panic!("refused at the rebuild: {error:?}"),
    }
}

#[test]
fn a_drill_point_of_nearly_half_a_turn_is_nearly_flat_either_way() {
    // 179.999999999°: h = 3/tan(89.9999999995°) = 2.6e-11 mm; to the shoulder or the tip the
    // hole removes 90π (to 1e-9 of it).
    for depth_to in ["shoulder", "tip"] {
        let model = built(&plate_hole(
            &[[0.0, 0.0]],
            "6",
            NONE,
            &pointed("8", "179.999999999", depth_to, false),
        ));
        match removed(&model) {
            Ok(volume) => assert_close(depth_to, volume, 72.0 * PI, 1e-6),
            Err(error) => panic!("{depth_to}: refused at the rebuild: {error:?}"),
        }
    }
}

#[test]
fn a_needle_drill_point_is_built_as_its_cone_or_refused() {
    // ⌀0.002 (r 0.001), 1 deep to the shoulder at 0.01°: h = 0.001/tan(0.005°) = 11.4592 mm,
    // the cone hanging below: π r² (1 + h/3) = 1.514159e-5 removed from a 0.004 square
    // post 20 deep. (⌀0.02 at 0.001° the same: r·tan(A/2) under 1e-7.)
    // Broke until the gate refused it (`hole::slender`): the gate passed it and the kernel
    // built a valid solid that removed
    // 3.458721e-5, more than twice the cone: its drill point is a *cylinder* face of radius
    // 0.001 (FreeCAD, reading the STEP `silico export` writes of it: a `Cylinder` face of
    // area 0.72 where the cone's is 0.36). FreeCAD's own revolve of that profile refuses,
    // "BRep_API: command not done". Silently wrong geometry; expected a refusal (the gate's,
    // at `extent.drill_point.angle`, or the kernel's) or the cone.
    for (diameter, angle, post, deep) in [
        ("0.002", "0.01", 0.004, "20"),
        ("0.02", "0.001", 0.04, "1200"),
    ] {
        let r: f64 = diameter.parse::<f64>().unwrap() / 2.0;
        let a: f64 = angle.parse().unwrap();
        let tall = r / libm::tan((a / 2.0).to_radians());
        let features = vec![
            rectangle("s0000001", "xy", [-post / 2.0, -post / 2.0], post, post),
            pad("p0000001", None, "s0000001", &down(deep)),
            at("s0000002", "xy", &[[0.0, 0.0]]),
            hole(
                "h0000001",
                "p0000001",
                "s0000002",
                diameter,
                NONE,
                &pointed("1", angle, "shoulder", false),
            ),
        ];
        let text = pattern_docs::document(&features);
        if silico_core::document::validate(&silico_core::document::read(text.as_bytes()).unwrap())
            .is_err()
        {
            continue;
        }
        let model = built(&features);
        let base = summary(&model, "p0000001").volume;
        match model.outcome(&super::sweeps::id("h0000001")) {
            Some(FeatureOutcome::Built { built, .. }) => {
                let s = built.summary().unwrap();
                assert!(s.valid);
                assert_close(
                    &format!("⌀{diameter} at {angle}°"),
                    base - s.volume,
                    PI * r * r * (1.0 + tall / 3.0),
                    1e-6,
                );
            }
            Some(FeatureOutcome::Failed(error)) => {
                assert_eq!(error.feature(), Some("h0000001"), "{error:?}");
            }
            other => panic!("{other:?}"),
        }
    }
}

// ---------------------------------------------------------------------------------------
// Points nearly at one place, and holes that overlap.
// ---------------------------------------------------------------------------------------

/// The area two circles of radius `r`, `d` apart, cover together.
fn union_area(r: f64, d: f64) -> f64 {
    let lens = 2.0 * r * r * libm::acos(d / (2.0 * r)) - d / 2.0 * libm::sqrt(4.0 * r * r - d * d);
    2.0 * PI * r * r - lens
}

#[test]
fn two_points_just_past_occts_tolerance_apart_cut_one_holes_worth_or_are_refused_in_words() {
    // 2e-7 apart, past the rebuild's 1e-7: two tools almost one. Either the union, 10 ×
    // (9π + 6 · d), valid, to the boolean's fuzzy value (FreeCAD's automatic one, 1e-6 of
    // the box round the plate and the through-all tools, about 1.2e-4 mm here: holes 1e-6
    // and 1e-4 apart cut one hole's worth, the second's sliver within it, as FreeCAD's
    // boolean takes it); or a refusal that names the hole. Either way each name is one
    // element's.
    for apart in [0.0000002, 0.000001, 0.0001] {
        let model = built(&plate_hole(
            &[[0.0, 0.0], [apart, 0.0]],
            "6",
            NONE,
            &through(false),
        ));
        match removed(&model) {
            Ok(volume) => assert_close(
                &format!("{apart}"),
                volume,
                10.0 * union_area(3.0, apart),
                1e-4,
            ),
            Err(error) => {
                assert_eq!(error.feature(), Some("h0000001"), "{apart}: {error:?}");
                panic!("{apart}: two holes 2e-7 apart refused: {error:?}");
            }
        }
    }
}

#[test]
fn overlapping_holes_remove_their_union_and_every_name_reads_back_once() {
    // Two ⌀6 holes 3 apart, and a third 3 from both (an equilateral triangle): each pair's
    // lens is 18·acos(1/2) − 1.5·√27. Three circles of radius 3 at a triangle of side 3:
    // union = 3·9π − 3·lens + (the triple overlap). The triple overlap of three circles of
    // radius r whose centres form an equilateral triangle of side r (each centre on the
    // others' circles) is the Reuleaux-like region: r²(π − √3)/2. Through 10.
    let r: f64 = 3.0;
    let lens = 2.0 * r * r * libm::acos(0.5) - 1.5 * libm::sqrt(27.0);
    let triple = r * r * (PI - libm::sqrt(3.0)) / 2.0;
    let union = 3.0 * PI * r * r - 3.0 * lens + triple;
    let h = 3.0 * libm::sqrt(3.0) / 2.0;
    let model = built(&plate_hole(
        &[[0.0, 0.0], [3.0, 0.0], [1.5, h]],
        "6",
        NONE,
        &through(false),
    ));
    assert_close(
        "three overlapping",
        removed(&model).unwrap(),
        10.0 * union,
        1e-9,
    );
    assert_names_read_back_once(&model, "h0000001");
}

/// Every name of `feature`'s map reads back as written against `model`'s document, and no
/// name is two elements'.
#[track_caller]
fn assert_names_read_back_once(model: &Model, feature: &str) {
    let document = model.document();
    let makers = |id: &FeatureId| -> Option<Maker> {
        document
            .features
            .iter()
            .find(|f| &f.id == id)
            .map(|f| match &f.operation {
                Operation::Sketch(_) => Maker::By(OpCode::Sketch),
                other => Maker::of(other).unwrap_or(Maker::By(OpCode::Sketch)),
            })
    };
    let mut owners: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (element, names) in map(model, feature).iter() {
        for name in names {
            let text = name.to_string();
            let read = Name::parse(&text, &makers).unwrap_or_else(|e| panic!("{text}: {e}"));
            assert_eq!(read.to_string(), text);
            owners.entry(text).or_default().push(format!("{element:?}"));
        }
    }
    let shared: Vec<_> = owners.iter().filter(|(_, e)| e.len() > 1).collect();
    assert!(shared.is_empty(), "names on two elements: {shared:#?}");
}

#[test]
fn every_head_and_end_names_its_elements_once_each_reading_back() {
    for head in [
        NONE.to_owned(),
        counterbore("10", "3"),
        countersink("12", "90"),
    ] {
        for end in [
            flat("8", false),
            pointed("8", "118", "shoulder", false),
            pointed("8", "118", "tip", false),
            through(false),
        ] {
            let model = built(&plate_hole(
                &[[-10.0, -10.0], [10.0, -10.0], [0.0, 10.0]],
                "6",
                &head,
                &end,
            ));
            assert!(removed(&model).is_ok(), "{head} {end}");
            assert_names_read_back_once(&model, "h0000001");
        }
    }
}

// ---------------------------------------------------------------------------------------
// Holes on the base's edges: halves, quarters, and tangents.
// ---------------------------------------------------------------------------------------

#[test]
fn holes_on_the_plates_edge_corner_and_tangent_to_its_side_remove_what_they_cover() {
    // Centred on the edge x = 20: half a hole, 45π through 10; on the corner (20, 20): a
    // quarter, 22.5π; at (17, 0), its wall tangent to x = 20: the whole, 90π.
    for (point, volume) in [
        ([20.0, 0.0], 45.0 * PI),
        ([20.0, 20.0], 22.5 * PI),
        ([17.0, 0.0], 90.0 * PI),
    ] {
        let model = built(&plate_hole(&[point], "6", NONE, &through(false)));
        match removed(&model) {
            Ok(got) => assert_close(&format!("{point:?}"), got, volume, 1e-9),
            Err(error) => panic!("{point:?}: {error:?}"),
        }
    }
    // Tangent to two sides at once, at (−17, 17): the corner's sliver is left touching the
    // plate along two lines only, a second solid: refused in S5's words.
    let model = built(&plate_hole(&[[-17.0, 17.0]], "6", NONE, &through(false)));
    let error = removed(&model).unwrap_err();
    assert_eq!(
        error.message(),
        "hole h0000001 cuts its base p0000001 in two: the result is 2 solids"
    );
}

#[test]
fn a_blind_hole_whose_floor_is_the_plates_bottom_removes_the_whole_bore() {
    // 10 deep in a 10 plate, flat: its floor on the plate's bottom face, coplanar: 90π.
    let model = built(&plate_hole(&[[0.0, 0.0]], "6", NONE, &flat("10", false)));
    assert_close(
        "floor on the bottom",
        removed(&model).unwrap(),
        90.0 * PI,
        1e-9,
    );
}

#[test]
fn a_counterbore_whose_floor_is_the_plates_bottom_is_through_with_a_wider_bore() {
    // A counterbore 10 deep in a 10 plate, the hole 15 deep: its floor on the plate's
    // bottom, so it removes the counterbore's 250π and nothing of the hole below.
    let model = built(&plate_hole(
        &[[0.0, 0.0]],
        "6",
        &counterbore("10", "10"),
        &flat("15", false),
    ));
    assert_close(
        "counterbore through",
        removed(&model).unwrap(),
        250.0 * PI,
        1e-9,
    );
}

// ---------------------------------------------------------------------------------------
// The warning, by the cut's inputs.
// ---------------------------------------------------------------------------------------

fn warnings(model: &Model) -> Vec<silico_core::Warning> {
    let spared = model
        .document()
        .features
        .iter()
        .map(|f| f.id.clone())
        .collect();
    silico_core::warnings::of(model, &spared).listed().to_vec()
}

#[test]
fn the_first_point_off_the_base_is_the_one_the_warning_names() {
    // The tool is the first point's (input 1), the copies the rest: the first point, by ID,
    // off the plate, and the others on it: 3 holes' volume, the warning naming the first.
    let model = built(&with(
        plate(),
        &[
            points(
                "s0000002",
                "xy",
                &[
                    ("e0000001", [100.0, 0.0], false),
                    ("e0000002", [-10.0, 0.0], false),
                    ("e0000003", [10.0, 0.0], false),
                    ("e0000004", [0.0, 10.0], false),
                ],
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
    assert_close("three holes", removed(&model).unwrap(), 270.0 * PI, 1e-9);
    let said = warnings(&model);
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].elements(), ["e0000001"]);
}

/// The six points c0000001 to c0000006 on a circle of radius 2 about the origin, 60° apart.
fn ring_of_six() -> Vec<(&'static str, [f64; 2], bool)> {
    let ids = [
        "c0000001", "c0000002", "c0000003", "c0000004", "c0000005", "c0000006",
    ];
    ids.iter()
        .enumerate()
        .map(|(k, &id)| {
            let a = (k as f64) * PI / 3.0;
            (id, [2.0 * libm::cos(a), 2.0 * libm::sin(a)], false)
        })
        .collect()
}

/// The area of the union of seven ⌀6 discs, one at the origin and six on `ring_of_six`, by
/// hand: the centre disc lies inside the six (each point of it within 3 of a neighbour),
/// whose outline is six arcs of radius r = 3 about centres R = 2 out, meeting at
/// d = R cos 30° + √(r² − (R/2)²) = √3 + 2√2 from the axis; each arc spans 2φ about its
/// centre, φ = atan2(d sin 30°, d cos 30° − R), so by Green's theorem the area is
/// 6 (r² φ + r R sin φ) = 73.988394586721 mm² (a 3000 × 3000 midpoint grid gives 73.98867).
fn seven_holes_area() -> f64 {
    let (r, big_r) = (3.0_f64, 2.0_f64);
    let d = libm::sqrt(3.0) + 2.0 * libm::sqrt(2.0);
    let phi = libm::atan2(d * 0.5, d * libm::sqrt(3.0) / 2.0 - big_r);
    6.0 * (r * r * phi + r * big_r * libm::sin(phi))
}

#[test]
fn a_hole_drilled_first_inside_the_others_union_cuts_its_disc_and_isnt_named() {
    // Six ⌀6 holes on a circle of radius 2 round a seventh at its centre, through: the
    // seventh's wall lies wholly inside the others' union (each point of it within 1.61 of
    // a neighbour's centre), so none of its faces is in the result. The faces' rule alone
    // named it; the boolean's cells don't (docs/ports/boolean-cells.md).
    let mut at_points = vec![("c0000000", [0.0, 0.0], false)];
    at_points.extend(ring_of_six());
    let model = built(&with(
        plate(),
        &[
            points("s0000002", "xy", &at_points),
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
    // The seven holes' union through the plate's 10 (`seven_holes_area`).
    let area = seven_holes_area();
    assert_close(
        "the seven holes' union",
        removed(&model).unwrap(),
        10.0 * area,
        1e-9,
    );
    // M6.0 section 4.3's ordered reading (Fable, 2026-12-12): the earlier inputs are the
    // base and the holes before it, in their points' ID order. The centre's point,
    // c0000000, is first: it cuts its whole disc, 90π, from the base; each of the six
    // after it cuts its crescent outside what is already cut. So no hole removes nothing,
    // and nothing is said, though the six together cover the centre's disc.
    let said = warnings(&model);
    assert!(said.is_empty(), "{said:?}");
}

#[test]
fn a_hole_inside_the_others_union_drilled_last_by_id_is_named() {
    // The same seven holes, the centre's point's ID now last (c0000009): by section 4.3's
    // order the six cut first, and their union covers the centre's whole disc (each point
    // of it within 1.61 of a neighbour's centre, under the radius 3), so the centre removes
    // nothing: every piece of the plate it holds an earlier hole holds, and none of its
    // faces is in the result. Named, as missed; the volume the seven's union as before.
    let mut at_points: Vec<(&str, [f64; 2], bool)> = Vec::new();
    at_points.extend(ring_of_six());
    at_points.push(("c0000009", [0.0, 0.0], false));
    let model = built(&with(
        plate(),
        &[
            points("s0000002", "xy", &at_points),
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
    let area = seven_holes_area();
    assert_close(
        "the seven holes' union",
        removed(&model).unwrap(),
        10.0 * area,
        1e-9,
    );
    let said = warnings(&model);
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(
        said[0].code(),
        silico_core::WarningCode::HolesChangedNothing
    );
    assert_eq!(said[0].elements(), ["c0000009"]);
    assert_eq!(
        said[0].message(),
        "hole h0000001: the hole at point c0000009 of sketch s0000002 removes nothing (no face of it is in the result)"
    );
}

#[test]
fn the_grids_centre_drilled_last_by_id_cuts_its_core_and_isnt_named() {
    // ⌀2 through holes at a 1.2 pitch, 3 × 3, as one hole's nine points, the centre's ID
    // last (g0000009): its wall lies wholly inside its four neighbours, so none of its
    // faces is in the result, yet it alone removes its core, 0.172807 mm² (silico-kernel's
    // adversarial_hole_patterns, by hand) through the 10: it cuts, and isn't named. The
    // nine's union, 178.896015, removed.
    let mut at_points: Vec<(String, [f64; 2], bool)> = Vec::new();
    let mut n = 0;
    for i in 0..3 {
        for j in 0..3 {
            if (i, j) != (1, 1) {
                n += 1;
                let at = [1.2 * f64::from(i), 1.2 * f64::from(j)];
                at_points.push((format!("g000000{n}"), at, false));
            }
        }
    }
    at_points.push(("g0000009".to_owned(), [1.2, 1.2], false));
    let listed: Vec<(&str, [f64; 2], bool)> = at_points
        .iter()
        .map(|(id, at, construction)| (id.as_str(), *at, *construction))
        .collect();
    let model = built(&with(
        plate(),
        &[
            points("s0000002", "xy", &listed),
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
        "the nine holes' union",
        removed(&model).unwrap(),
        178.896_015_239_359_3,
        1e-9,
    );
    let said = warnings(&model);
    assert!(said.is_empty(), "{said:?}");
}

// ---------------------------------------------------------------------------------------
// Where the sketch can't be placed, and bases passed through.
// ---------------------------------------------------------------------------------------

#[test]
fn a_hole_whose_sketch_is_on_a_curved_face_is_blocked_on_its_sketch() {
    // A sketch on a cylinder's side: no plane, so the sketch fails (as attacher.md has it);
    // the hole is blocked on it, never a bug.
    let model = built(&[
        r#"{"id": "b0000001", "type": "cylinder", "v": 1, "name": "C", "position": [0, 0, 0], "radius": 10, "height": 10}"#.to_owned(),
        at("s0000002", "xy", &[[0.0, 0.0]]).replace(
            r#""plane": "xy""#,
            r#""plane": {"face": "b0000001.cylinder.Face1", "x": "+x", "reversed": false}"#,
        ),
        hole("h0000001", "b0000001", "s0000002", "6", NONE, &through(false)),
    ]);
    match model.outcome(&super::sweeps::id("h0000001")) {
        Some(FeatureOutcome::Blocked { on }) => assert_eq!(on.as_str(), "s0000002"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_hole_whose_suppressed_base_passes_through_to_the_pad_drills_the_pad() {
    // A pocket, suppressed, between the plate and the hole: the hole takes the plate as its
    // base (M5's suppression), and removes its 90π from the whole plate.
    let mut features = plate();
    features.push(rectangle("s0000003", "xy", [-5.0, -5.0], 10.0, 10.0));
    features.push(
        pocket(
            "k0000001",
            "p0000001",
            "s0000003",
            &super::sweeps::one_side("5"),
        )
        .replace(r#""v": 1,"#, r#""v": 1, "suppressed": true,"#),
    );
    features.push(at("s0000002", "xy", &[[12.0, 12.0]]));
    features.push(hole(
        "h0000001",
        "k0000001",
        "s0000002",
        "6",
        NONE,
        &through(false),
    ));
    let model = built(&features);
    match model.outcome(&super::sweeps::id("h0000001")) {
        Some(FeatureOutcome::Suppressed) => {}
        _ => assert_close(
            "through the plate",
            removed(&model).unwrap(),
            90.0 * PI,
            1e-9,
        ),
    }
}

// ---------------------------------------------------------------------------------------
// A reference follows its point, not the order the cut takes the holes in.
// ---------------------------------------------------------------------------------------

#[test]
fn a_chamfer_on_a_holes_rim_follows_its_point_when_the_points_ids_swap_places() {
    // Two holes, at A (−10, 0) and B (10, 5); a chamfer on the rim of the hole at B. Written
    // once with B's point pa000002 (the copy), once with B's point pa000001 (the tool): the
    // same solid either way, its centre of mass where a chamfer at B puts it.
    let at_b = |b_first: bool| {
        let (a, b) = if b_first {
            ("pa000002", "pa000001")
        } else {
            ("pa000001", "pa000002")
        };
        with(
            plate(),
            &[
                points(
                    "s0000002",
                    "xy",
                    &[(a, [-10.0, 0.0], false), (b, [10.0, 5.0], false)],
                ),
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000002",
                    "6",
                    NONE,
                    &through(false),
                ),
                format!(
                    r#"{{"id": "c0000001", "type": "chamfer", "v": 1, "name": "Chamfer", "base": "h0000001", "edges": ["h0000001.hole.Edge(G rim s0000002.sketch.Vertex.{b})"], "size": {{"distance": 1}}}}"#
                ),
            ],
        )
    };
    let (first, second) = (built(&at_b(false)), built(&at_b(true)));
    let (one, two) = (summary(&first, "c0000001"), summary(&second, "c0000001"));
    assert_close("volume", one.volume, two.volume, 1e-9);
    for k in 0..3 {
        assert_close("centre", one.center[k], two.center[k], 1e-9);
    }
    // The chamfer at B takes material at B: the centre moves away from B, toward −x.
    let hole_centre = summary(&first, "h0000001").center;
    assert!(
        one.center[0] < hole_centre[0],
        "{:?} {:?}",
        one.center,
        hole_centre
    );
}

// ---------------------------------------------------------------------------------------
// Bases FreeCAD's hole crashed or misbehaved on (e05e17c954, a hole in an additive loft):
// curved bases, and holes in holes.
// ---------------------------------------------------------------------------------------

#[test]
fn a_hole_through_a_sphere_removes_the_sphere_less_its_napkin_ring() {
    // A sphere of radius 10 at the origin, a ⌀6 hole through it from a point on xy at the
    // centre: the napkin ring left is π/6 · h³, h = 2√(10² − 3²) = 2√91; removed the
    // sphere's 4000π/3 less that.
    let model = built(&[
        r#"{"id": "b0000001", "type": "sphere", "v": 1, "name": "S", "position": [0, 0, 0], "radius": 10}"#.to_owned(),
        at("s0000002", "xy", &[[0.0, 0.0]]),
        hole("h0000001", "b0000001", "s0000002", "6", NONE, &through(false)),
    ]);
    let h = 2.0 * libm::sqrt(91.0);
    let sphere = 4000.0 * PI / 3.0;
    let s = summary(&model, "h0000001");
    assert!(s.valid);
    // From the sketch's plane through the centre, against xy's normal: the lower half only.
    assert_close(
        "half through",
        sphere - s.volume,
        (sphere - PI / 6.0 * h * h * h) / 2.0,
        1e-9,
    );
}

#[test]
fn a_hole_drilled_into_a_hole_widens_it_and_a_narrower_one_inside_is_refused_in_words() {
    // ⌀6 through the plate at the origin, then on it ⌀8 at the same point: π(16 − 9) · 10
    // more; then on that ⌀4 inside it: nothing removed, S7's refusal in a hole's words.
    let model = built(&with(
        plate_hole(&[[0.0, 0.0]], "6", NONE, &through(false)),
        &[
            hole(
                "h0000002",
                "h0000001",
                "s0000002",
                "8",
                NONE,
                &through(false),
            ),
            hole(
                "h0000003",
                "h0000002",
                "s0000002",
                "4",
                NONE,
                &through(false),
            ),
        ],
    ));
    let one = summary(&model, "h0000001").volume;
    let two = summary(&model, "h0000002").volume;
    assert_close("widened", one - two, 70.0 * PI, 1e-9);
    let error = pattern_docs::failure(&model, "h0000003");
    assert!(
        error
            .message()
            .starts_with("hole h0000003 removes nothing from its base h0000002"),
        "{error:?}"
    );
}
