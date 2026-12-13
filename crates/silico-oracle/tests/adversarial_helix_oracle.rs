//! /break-it on the helix oracle's harness (Helix 4, `silico-oracle`'s `features.rs`
//! translation, `load_helices`, `Tolerance::HELIX`, and `oracle.py`'s `helix`): helices the
//! protected file doesn't hold, each compared between Silico and FreeCAD 1.1.3 and with its
//! values by hand (Pappus for a screw motion, and the screw's centre, rv x the mean of
//! (cos, sin) over its angle): the left hand in the turn forms, left and reversed, an axis
//! pointing down, along the sketch's x, tilted, off the origin, the second of two
//! construction lines, a profile on the far side, the yz plane, turns at the ninth decimal,
//! a pitch and height whose double ratio misses its whole number, a semicircle, a stray
//! point, a degenerate axis, a translation spoiled in the axis or the mode, a helix cut
//! from a torus, a pitch a nanometre past touching, a value FreeCAD rewrites, and an axis
//! line 10 long.
//! Needs the FreeCAD oracle (`pixi install -e oracle`) and the workers built.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use silico_oracle::compare::Tolerance;
use silico_oracle::features::{
    self, Cases, Helix, PartDesignFeature, SketchGeometry, against_expected,
};

/// A document of `features` (JSON, after the header), under scheme 9.
fn document(features: &str) -> Vec<u8> {
    format!(
        "{{\"silico\": 1, \"units\": {{\"length\": \"mm\", \"resolution\": \"1nm\"}}, \"naming\": 9, \"features\": [{features}]}}"
    )
    .into_bytes()
}

fn load(text: &str) -> Result<Option<Cases>, String> {
    let temp = tempfile::Builder::new()
        .prefix("silico-adversarial-helices-")
        .tempdir()
        .unwrap();
    std::fs::write(temp.path().join(features::HELICES), document(text)).unwrap();
    features::load_helices(temp.path())
}

/// A sketch `s00000NN` on `plane` of `points` (x, y, construction), `lines` (from, to,
/// construction, by index into `points`), `circles` (centre's index, radius), and `arcs`
/// (centre, start, end), its members `p`, `n`, `c`, and `a` numbered from 1.
fn sketch(
    n: u32,
    plane: &str,
    points: &[(f64, f64, bool)],
    lines: &[(usize, usize, bool)],
    circles: &[(usize, f64)],
    arcs: &[(usize, usize, usize)],
) -> String {
    let p: Vec<String> = points
        .iter()
        .enumerate()
        .map(|(i, (x, y, c))| {
            format!(
                r#"{{"id": "pa{:06}", "x": {x}, "y": {y}, "construction": {c}}}"#,
                i + 1
            )
        })
        .collect();
    let l: Vec<String> = lines
        .iter()
        .enumerate()
        .map(|(i, (a, b, c))| {
            format!(
                r#"{{"id": "na{:06}", "from": "pa{:06}", "to": "pa{:06}", "construction": {c}}}"#,
                i + 1,
                a + 1,
                b + 1
            )
        })
        .collect();
    let ci: Vec<String> = circles
        .iter()
        .enumerate()
        .map(|(i, (c, r))| {
            format!(
                r#"{{"id": "ca{:06}", "center": "pa{:06}", "radius": {r}, "construction": false}}"#,
                i + 1,
                c + 1
            )
        })
        .collect();
    let a: Vec<String> = arcs
        .iter()
        .enumerate()
        .map(|(i, (c, s, e))| {
            format!(
                r#"{{"id": "aa{:06}", "center": "pa{:06}", "start": "pa{:06}", "end": "pa{:06}", "construction": false}}"#,
                i + 1,
                c + 1,
                s + 1,
                e + 1
            )
        })
        .collect();
    format!(
        r#"{{"id": "s{n:07}", "type": "sketch", "v": 1, "name": "sketch_{n}", "plane": "{plane}", "points": [{}], "lines": [{}], "circles": [{}], "arcs": [{}], "constraints": []}}"#,
        p.join(", "),
        l.join(", "),
        ci.join(", "),
        a.join(", ")
    )
}

/// A helix `x00000NN` (or a helix cut, with `base`) named `name` of sketch `s00000NN` about
/// its line `axis` (`na00000k`), with `extent` (JSON), `hand`, and the note's expected
/// values `expected` (after "Expected: ").
fn helix(
    n: u32,
    name: &str,
    base: Option<&str>,
    axis: u32,
    extent: &str,
    hand: &str,
    expected: &str,
) -> String {
    let (kind, id, base) = match base {
        Some(b) => (
            "helix_cut",
            format!("y{n:07}"),
            format!(r#""base": "{b}", "#),
        ),
        None => ("helix", format!("x{n:07}"), String::new()),
    };
    format!(
        r#"{{"id": "{id}", "type": "{kind}", "v": 1, "name": "{name}", {base}"sketch": "s{n:07}", "axis": "na{axis:06}", "extent": {extent}, "hand": "{hand}", "note": "By hand. Expected: {expected}."}}"#
    )
}

/// A disc r 1 at `disc` on `plane`, about a construction line from `from` to `to`: the
/// sketch `s00000NN`, its axis `na000001`.
fn disc_about(n: u32, plane: &str, disc: (f64, f64), from: (f64, f64), to: (f64, f64)) -> String {
    sketch(
        n,
        plane,
        &[
            (from.0, from.1, true),
            (to.0, to.1, true),
            (disc.0, disc.1, false),
        ],
        &[(0, 1, true)],
        &[(2, 1.0)],
        &[],
    )
}

/// Every case of `features` that differs from FreeCAD or its values by hand, by name.
fn differ(features: &[String]) -> Vec<String> {
    let cases = load(&features.join(",\n")).unwrap().unwrap();
    features::run(&cases)
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// The 2.5-turn disc's centre off the axis: rv x 2 / (5 pi), rv = 10.025.
const Y: &str = "1.276422644";

#[test]
fn the_left_hand_in_each_turn_form_and_left_reversed_agree() {
    // HAND covers the left hand only by pitch and height, and reversed only right-handed: a
    // core whose turn forms or reversal lost the hand would pass the protected file.
    // 50 pi^2; left-handed the centre is the right's mirror in xz (y -> -y), reversed it's
    // turned end for end about +x (y -> -y, z -> -z).
    let features = [
        disc_about(1, "xz", (10.0, 0.0), (0.0, 0.0), (0.0, 1.0)),
        helix(
            1,
            "left_pitch_turns",
            None,
            1,
            r#"{"type": "pitch_turns", "pitch": 5, "turns": 2.5, "reversed": false}"#,
            "left",
            &format!(
                "volume 493.480220054; faces 5; edges 7; vertices 4; box -11 -11 -1 11 11 13.5; center 0 -{Y} 6.25"
            ),
        ),
        disc_about(2, "xz", (10.0, 0.0), (0.0, 0.0), (0.0, 1.0)),
        helix(
            2,
            "left_height_turns",
            None,
            1,
            r#"{"type": "height_turns", "height": 12.5, "turns": 2.5, "reversed": false}"#,
            "left",
            &format!(
                "volume 493.480220054; faces 5; edges 7; vertices 4; box -11 -11 -1 11 11 13.5; center 0 -{Y} 6.25"
            ),
        ),
        disc_about(3, "xz", (10.0, 0.0), (0.0, 0.0), (0.0, 1.0)),
        helix(
            3,
            "left_reversed",
            None,
            1,
            r#"{"type": "pitch_height", "pitch": 5, "height": 12.5, "reversed": true}"#,
            "left",
            &format!(
                "volume 493.480220054; faces 5; edges 7; vertices 4; box -11 -11 -13.5 11 11 1; center 0 {Y} -6.25"
            ),
        ),
        disc_about(4, "xz", (10.0, 0.0), (0.0, 0.0), (0.0, 1.0)),
        helix(
            4,
            "right_turns_reversed",
            None,
            1,
            r#"{"type": "pitch_turns", "pitch": 5, "turns": 2.5, "reversed": true}"#,
            "right",
            &format!(
                "volume 493.480220054; faces 5; edges 7; vertices 4; box -11 -11 -13.5 11 11 1; center 0 -{Y} -6.25"
            ),
        ),
    ];
    let found = differ(&features);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn axes_down_along_x_tilted_and_off_the_origin_agree() {
    // Every protected case turns about a line up its sketch's y from (0, h): none points
    // down, lies along x, is tilted, or stands off the origin. The axis's direction is the
    // line's from its `from` to its `to` on both sides (FreeCAD's `getAxis`: end - start).
    let features = [
        // Down: right-handed about -z, so from +x it turns to -y, falling: hand_right_reversed's.
        disc_about(1, "xz", (10.0, 0.0), (0.0, 0.0), (0.0, -1.0)),
        helix(
            1,
            "axis_down",
            None,
            1,
            r#"{"type": "pitch_height", "pitch": 5, "height": 12.5, "reversed": false}"#,
            "right",
            &format!(
                "volume 493.480220054; faces 5; edges 7; vertices 4; box -11 -11 -13.5 11 11 1; center 0 -{Y} -6.25"
            ),
        ),
        // Along the model's x: the disc at z 10, right-handed about +x, +z turning to -y.
        disc_about(2, "xz", (0.0, 10.0), (0.0, 0.0), (1.0, 0.0)),
        helix(
            2,
            "axis_along_x",
            None,
            1,
            r#"{"type": "pitch_height", "pitch": 5, "height": 12.5, "reversed": false}"#,
            "right",
            &format!(
                "volume 493.480220054; faces 5; edges 7; vertices 4; box -1 -11 -11 13.5 11 11; center 6.25 -{Y} 0"
            ),
        ),
        // Tilted on xy along (3, 4)/5, the disc 10 out at (8, -6), square to it at its foot:
        // e1 = (0.8, -0.6, 0), a x e1 = (0, 0, -1), so the centre is 6.25 a + Y (0, 0, -1).
        disc_about(3, "xy", (8.0, -6.0), (0.0, 0.0), (3.0, 4.0)),
        helix(
            3,
            "axis_tilted",
            None,
            1,
            r#"{"type": "pitch_height", "pitch": 5, "height": 12.5, "reversed": false}"#,
            "right",
            &format!("volume 493.480220054; faces 5; edges 7; vertices 4; center 3.75 5 -{Y}"),
        ),
        // Off the origin: the axis at x 5, the disc at 15, 4 turns: the spring moved 5 in x.
        disc_about(4, "xz", (15.0, 0.0), (5.0, 0.0), (5.0, 1.0)),
        helix(
            4,
            "axis_off_origin",
            None,
            1,
            r#"{"type": "pitch_height", "pitch": 5, "height": 20, "reversed": false}"#,
            "right",
            "volume 789.568352087; faces 6; edges 9; vertices 5; box -6 -11 -1 16 11 21; center 5 0 10",
        ),
    ];
    let found = differ(&features);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn the_second_construction_line_far_side_and_yz_plane_agree() {
    // oracle.py's AxisN counts the sketch's construction lines before the axis: every
    // protected sketch has one. Here a decoy along x comes first (`na000001`), the axis
    // second; the disc's centre lies on the decoy, so turning about it is refused, not
    // agreed. A disc at -10 (FreeCAD's `turned`) left-handed by height and turns, and the
    // yz plane (sketch x the model's y), neither in the file.
    let decoy = sketch(
        1,
        "xz",
        &[
            (0.0, 0.0, true),
            (1.0, 0.0, true),
            (0.0, 0.0, true),
            (0.0, 1.0, true),
            (10.0, 0.0, false),
        ],
        &[(0, 1, true), (2, 3, true)],
        &[(4, 1.0)],
        &[],
    );
    let features = [
        decoy,
        helix(
            1,
            "second_line",
            None,
            2,
            r#"{"type": "pitch_height", "pitch": 5, "height": 20, "reversed": false}"#,
            "right",
            "volume 789.568352087; faces 6; edges 9; vertices 5; box -11 -11 -1 11 11 21; center 0 0 10",
        ),
        // From -x, right-handed turns to -y; left to +y.
        disc_about(2, "xz", (-10.0, 0.0), (0.0, 0.0), (0.0, 1.0)),
        helix(
            2,
            "far_side_left",
            None,
            1,
            r#"{"type": "height_turns", "height": 12.5, "turns": 2.5, "reversed": false}"#,
            "left",
            &format!(
                "volume 493.480220054; faces 5; edges 7; vertices 4; box -11 -11 -1 11 11 13.5; center 0 {Y} 6.25"
            ),
        ),
        // yz: the disc at the model's +y, right-handed about +z, +y turning to -x.
        disc_about(3, "yz", (10.0, 0.0), (0.0, 0.0), (0.0, 1.0)),
        helix(
            3,
            "yz_plane",
            None,
            1,
            r#"{"type": "pitch_height", "pitch": 5, "height": 12.5, "reversed": false}"#,
            "right",
            &format!(
                "volume 493.480220054; faces 5; edges 7; vertices 4; box -11 -11 -1 11 11 13.5; center -{Y} 0 6.25"
            ),
        ),
    ];
    let found = differ(&features);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn turns_at_the_ninth_decimal_and_ratios_an_ulp_off_whole_agree() {
    // A third of a turn at nine decimals (its pitch 30.00000003 derived), 2.333333333 turns,
    // and pitch and height whose double ratio is 3 + 4e-16 (2.8, 8.4) or 3 - 4e-16 (2.7,
    // 8.1): FreeCAD's makeSpiralHelix floors it, a part period of 0.9999999999999996, Silico
    // counts nanometres exactly. Pappus: 20 pi^2 T; the third's centre 10.025 (sin, 1 - cos)
    // of 2 pi T over 2 pi T, z 5.
    let disc = |n| disc_about(n, "xz", (10.0, 0.0), (0.0, 0.0), (0.0, 1.0));
    let features = [
        disc(1),
        helix(
            1,
            "third_turn",
            None,
            1,
            r#"{"type": "height_turns", "height": 10, "turns": 0.333333333, "reversed": false}"#,
            "right",
            "volume 65.797362608; faces 3; edges 3; vertices 2; box -5.5 0 -1 11 11 11; center 4.145304142 7.179877369 5",
        ),
        disc(2),
        helix(
            2,
            "two_and_a_third",
            None,
            1,
            r#"{"type": "pitch_turns", "pitch": 5, "turns": 2.333333333, "reversed": false}"#,
            "right",
            "volume 460.581538652; faces 5; edges 7; vertices 4; box -11 -11 -1 11 11 12.666666665; center 0.592186305 1.025696766 5.833333333",
        ),
        disc(3),
        helix(
            3,
            "ratio_over_three",
            None,
            1,
            r#"{"type": "pitch_height", "pitch": 2.8, "height": 8.4, "reversed": false}"#,
            "right",
            "volume 592.176264065; faces 5; edges 7; vertices 4; box -11 -11 -1 11 11 9.4; center 0 0 4.2",
        ),
        disc(4),
        helix(
            4,
            "ratio_under_three",
            None,
            1,
            r#"{"type": "pitch_height", "pitch": 2.7, "height": 8.1, "reversed": false}"#,
            "right",
            "volume 592.176264065; faces 5; edges 7; vertices 4; box -11 -11 -1 11 11 9.1; center 0 0 4.05",
        ),
    ];
    let found = differ(&features);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn a_semicircle_whose_box_centre_isnt_its_arcs_agrees() {
    // No protected profile has an arc. A half disc r 1 at 10, z 0 to 1, about a line from
    // its box's centre height 0.5: oracle.py's start check and FreeCAD's start offset both
    // read the profile's box, not the arc's centre. Pappus: pi/2 x 2 pi x 10 x 2.5 = 25 pi^2;
    // rv 10.025 as the disc's; z 6.25 + 4 / (3 pi).
    let semi = sketch(
        1,
        "xz",
        &[
            (0.0, 0.5, true),
            (0.0, 1.5, true),
            (10.0, 0.0, false),
            (11.0, 0.0, false),
            (9.0, 0.0, false),
        ],
        &[(0, 1, true), (4, 3, false)],
        &[],
        &[(2, 3, 4)],
    );
    let features = [
        semi,
        helix(
            1,
            "semicircle",
            None,
            1,
            r#"{"type": "pitch_height", "pitch": 5, "height": 12.5, "reversed": false}"#,
            "right",
            &format!("volume 246.740110027; box -11 -11 0 11 11 13.5; center 0 {Y} 6.674413182"),
        ),
    ];
    let found = differ(&features);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

// Found by /break-it: oracle.py's start check boxed `sk.Shape`, which holds the sketch's
// non-construction points as vertices (SketchObject::buildShape), where FreeCAD's
// `getProfileCenterPoint` boxes the profile face; the spring about an axis at its profile's
// height was refused in FreeCAD as "not at its height". It now boxes the face.
#[test]
fn a_stray_point_in_the_sketch_is_built_alike_or_refused_naming_it() {
    // A point of the sketch no curve holds, not construction, 50 up the axis: it's no part
    // of the profile on either side. The start check once boxed `sk.Shape`, which counted
    // it; it boxes the profile's face now, as FreeCAD's `getProfileCenterPoint` does, which
    // doesn't. Either the spring agrees, or the refusal says why truly: never "not at its
    // height" of an axis that is at the profile's height.
    let stray = sketch(
        1,
        "xz",
        &[
            (0.0, 0.0, true),
            (0.0, 1.0, true),
            (10.0, 0.0, false),
            (0.0, 50.0, false),
        ],
        &[(0, 1, true)],
        &[(2, 1.0)],
        &[],
    );
    let features = [
        stray,
        helix(
            1,
            "stray_point",
            None,
            1,
            r#"{"type": "pitch_height", "pitch": 5, "height": 20, "reversed": false}"#,
            "right",
            "volume 789.568352087; faces 6; edges 9; vertices 5; box -11 -11 -1 11 11 21; center 0 0 10",
        ),
    ];
    let cases = match load(&features.join(",\n")) {
        // The gate or the harness refusing it as the file loads is a clear answer.
        Err(why) => {
            assert!(!why.is_empty());
            return;
        }
        Ok(cases) => cases.unwrap(),
    };
    let found: Vec<String> = features::run(&cases)
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(
        found.iter().all(|f| !f.contains("not at its height")),
        "{}",
        found.join("\n")
    );
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn an_axis_of_no_length_is_refused_as_the_file_loads_naming_its_line() {
    // A construction line from a point to itself: the gate refuses it before either side
    // builds anything, naming the line, so FreeCAD's direction (end - start).normalize() of
    // a null vector is never reached.
    let zero = sketch(
        1,
        "xz",
        &[(0.0, 0.0, true), (0.0, 0.0, true), (10.0, 0.0, false)],
        &[(0, 1, true)],
        &[(2, 1.0)],
        &[],
    );
    let features = [
        zero,
        helix(
            1,
            "zero_axis",
            None,
            1,
            r#"{"type": "pitch_height", "pitch": 5, "height": 20, "reversed": false}"#,
            "right",
            "volume 789.568352087",
        ),
    ];
    let why = load(&features.join(",\n")).unwrap_err();
    assert!(
        why.contains("na000001") && why.contains("0 mm long"),
        "{why}"
    );
}

fn helix_of(f: &mut PartDesignFeature) -> &mut Helix {
    match f {
        PartDesignFeature::AdditiveHelix(h) | PartDesignFeature::SubtractiveHelix(h) => h,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_harness_catches_a_freecad_helix_about_the_axis_turned_round_or_in_another_mode() {
    // The axis's line mirrored through its start (so the start check still passes), and the
    // mode changed with the values kept: each FreeCAD build is caught by the values by hand,
    // or refused, never agreeing.
    let features = [
        disc_about(1, "xz", (10.0, 0.0), (0.0, 0.0), (0.0, 1.0)),
        helix(
            1,
            "spring",
            None,
            1,
            r#"{"type": "pitch_height", "pitch": 5, "height": 20, "reversed": false}"#,
            "right",
            "volume 789.568352087; faces 6; edges 9; vertices 5; box -11 -11 -1 11 11 21; center 0 0 10",
        ),
    ];
    let cases = load(&features.join(",\n")).unwrap().unwrap();
    let described = features::described(&cases).unwrap();
    let mut down = described[0].clone();
    let axis = helix_of(down.model.last_mut().unwrap()).axis.clone();
    for f in &mut down.model {
        if let PartDesignFeature::Sketch { geometry, .. } = f {
            for g in geometry {
                if let SketchGeometry::Line { id, start, end, .. } = g
                    && *id == axis
                {
                    end[1] = 2.0 * start[1] - end[1];
                }
            }
        }
    }
    let mut moded = described[0].clone();
    {
        let h = helix_of(moded.model.last_mut().unwrap());
        h.mode = "pitch-turns-angle";
    }
    let mut height_mode = described[0].clone();
    {
        let h = helix_of(height_mode.model.last_mut().unwrap());
        h.mode = "height-turns-angle";
    }
    let spoiled = [down, moded, height_mode];
    let theirs = features::freecad(&spoiled).unwrap();
    for (case, outcome) in spoiled.iter().zip(&theirs) {
        assert!(
            !against_expected(case, outcome).is_empty(),
            "{}: {outcome:?}",
            case.name
        );
    }
}

#[test]
fn a_helix_cut_from_a_torus_is_held_to_a_tolerance_both_sides_meet() {
    // `tolerance` returns HELIX (1e-5) for any chain with a helix, before it looks for a
    // torus boolean, whose FreeCAD-way measures differ between the two OCCT builds by up to
    // 3e-4 (Tolerance::TORUS_BOOLEAN). A square 9.5 to 10.5, -0.5 to 0.5 in a torus R 10 r 2,
    // cut a half turn at pitch 5: Silico and FreeCAD compared alone (the volume isn't by
    // hand), at the tolerance the case is given.
    let torus = r#"{"id": "b0000001", "type": "torus", "v": 1, "name": "ring", "position": [0, 0, 0], "radius1": 10, "radius2": 2, "note": "A ring."}"#;
    let square = sketch(
        1,
        "xz",
        &[
            (0.0, 0.0, true),
            (0.0, 1.0, true),
            (9.5, -0.5, false),
            (10.5, -0.5, false),
            (10.5, 0.5, false),
            (9.5, 0.5, false),
        ],
        &[
            (0, 1, true),
            (2, 3, false),
            (3, 4, false),
            (4, 5, false),
            (5, 2, false),
        ],
        &[],
        &[],
    );
    let features = [
        torus.to_owned(),
        square,
        helix(
            1,
            "torus_cut",
            Some("b0000001"),
            1,
            r#"{"type": "pitch_height", "pitch": 5, "height": 2.5, "reversed": false}"#,
            "right",
            "volume 700",
        ),
    ];
    let cases = load(&features.join(",\n")).unwrap().unwrap();
    assert_eq!(cases.cases.len(), 1);
    let case = &cases.cases[0];
    assert_eq!(case.tolerance, Tolerance::HELIX);
    let model = features::rebuilt(&cases).unwrap();
    let ours = features::silico(&cases, &model).unwrap();
    let described = features::described(&cases).unwrap();
    let theirs = features::freecad(&described).unwrap();
    let how = features::compare(case, &ours[0].outcome(), &theirs[0]);
    assert!(
        how.is_empty(),
        "{how:?}\nours {:?}\ntheirs {:?}",
        ours[0].outcome(),
        theirs[0]
    );
}

// Found by /break-it, and inside the band docs/ports/helix.md section 7.2 documents (Fable's
// ruling, 2026-12-12: the margin stays 1e-7, following FreeCAD): at pitch 2.000001 Silico
// builds the disc's 4 turns, as FreeCAD does, and FreeCAD's boolean check of that helix finds
// its turns touching within the solid's tolerance. Pinned so a change of the margin, or of
// OCCT, is seen here; at 2.001 both agree.
#[test]
fn a_pitch_a_nanometre_past_touching_is_inside_the_documented_band() {
    // Silico refuses a pitch at most the profile's extent along the axis plus 1e-7 (turns
    // that meet); a disc r 1 is 2 tall, so 2.000001, the least pitch a document can say past
    // that, is built. FreeCAD's build goes through its boolean check (`check(True)`), which
    // finds turns that touch within the solid's tolerance. 4 turns: 80 pi^2.
    let disc = |n| disc_about(n, "xz", (10.0, 0.0), (0.0, 0.0), (0.0, 1.0));
    let features = [
        disc(1),
        helix(
            1,
            "past_touching_1nm",
            None,
            1,
            r#"{"type": "pitch_turns", "pitch": 2.000001, "turns": 4, "reversed": false}"#,
            "right",
            "volume 789.568352087; faces 6; edges 9; vertices 5",
        ),
        disc(2),
        helix(
            2,
            "past_touching_1um",
            None,
            1,
            r#"{"type": "pitch_turns", "pitch": 2.001, "turns": 4, "reversed": false}"#,
            "right",
            "volume 789.568352087; faces 6; edges 9; vertices 5",
        ),
    ];
    let found = differ(&features);
    assert_eq!(found.len(), 1, "{}", found.join("\n"));
    assert!(
        found[0].contains("past_touching_1nm") && found[0].contains("SelfIntersect"),
        "{}",
        found[0]
    );
}

#[test]
fn freecad_rewriting_a_value_it_was_given_is_refused_by_the_read_back() {
    // `height_turns`' spring with its pitch given too, 4 where FreeCAD derives 20 / 4 = 5 in
    // that mode: FreeCAD's recompute rewrites it, and the harness's read-back of every value
    // it set refuses the build, naming the value.
    let features = [
        disc_about(1, "xz", (10.0, 0.0), (0.0, 0.0), (0.0, 1.0)),
        helix(
            1,
            "spring",
            None,
            1,
            r#"{"type": "height_turns", "height": 20, "turns": 4, "reversed": false}"#,
            "right",
            "volume 789.568352087; faces 6; edges 9; vertices 5; box -11 -11 -1 11 11 21; center 0 0 10",
        ),
    ];
    let cases = load(&features.join(",\n")).unwrap().unwrap();
    let mut given = features::described(&cases).unwrap();
    helix_of(given[0].model.last_mut().unwrap()).pitch = Some(4.0);
    let theirs = features::freecad(&given).unwrap();
    let said = format!("{:?}", theirs[0]);
    assert!(
        said.contains("Pitch") && said.contains("not the 4.0"),
        "{said}"
    );
}

// Found by Helix 4's port review: FreeCAD's axis direction is a sketch line's end less its
// start, never normalized, so its path's radius (100 L r), its start offset, and its
// tolerance floor grow with the line's length L, where Silico's direction is a unit one
// (docs/ports/helix.md, section 7.3, the axis's length). Pinned both ways at L 10: the
// spring agrees within `Tolerance::HELIX`, and `testHelicalTubeCase`'s annulus fails
// FreeCAD's own boolean check (GeomAbs_C0) where Silico builds it valid.
#[test]
fn an_axis_line_ten_long_agrees_on_the_spring_and_fails_freecads_check_on_the_tube() {
    let tube = sketch(
        2,
        "xy",
        &[
            (0.0, 0.0, true),
            (0.0, 10.0, true),
            (-40.0, 0.0, false),
            (-40.0, 0.0, false),
        ],
        &[(0, 1, true)],
        &[(2, 10.0), (3, 7.5)],
        &[],
    );
    let features = [
        disc_about(1, "xz", (10.0, 0.0), (0.0, 0.0), (0.0, 10.0)),
        helix(
            1,
            "spring_axis_10",
            None,
            1,
            r#"{"type": "pitch_height", "pitch": 5, "height": 20, "reversed": false}"#,
            "right",
            "volume 789.568352087; faces 6; edges 9; vertices 5; box -11 -11 -1 11 11 21; center 0 0 10",
        ),
        tube,
        helix(
            2,
            "tube_axis_10",
            None,
            1,
            r#"{"type": "pitch_height", "pitch": 35, "height": 100, "reversed": false}"#,
            "right",
            "volume 98696.044010894; faces 8; edges 14; vertices 8",
        ),
    ];
    let found = differ(&features);
    assert_eq!(found.len(), 1, "{}", found.join("\n"));
    // Silico's tube built, and to its values by hand (no "Silico's" miss); FreeCAD's failing
    // its check.
    assert!(
        found[0].starts_with("tube_axis_10: Silico built it; FreeCAD failed:")
            && found[0].contains("GeomAbs_C0")
            && !found[0].contains("Silico's "),
        "{}",
        found[0]
    );
}
