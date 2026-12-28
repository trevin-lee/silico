//! What a person is told when a boolean, a pad, a pattern, or a mirror is refused, whole,
//! each sentence true of its document by hand.
//!
//! First the documents whose two shapes do overlap, or whose copies do meet, and which OCCT
//! gets wrong because two faces miss being level by a hair, their lengths typed to 4
//! decimals (docs/ports/booleans.md, "Known wrong results"; FreeCAD 1.1.3's booleans the
//! same). OCCT's answers there look just like an honest one's (two solids, nothing left, no
//! change), so a refusal says what came out, never that the shapes don't touch, and what
//! else can do it as a possibility. If OCCT ever gets one right, its test fails here, and
//! the document is right to build. Then an honest refusal of each kind, whose shapes really
//! are apart, or cover each other: the same words, true of them too, and the advice they
//! need first. The two of the ten documents that build wrong are held to their volumes, and
//! the two that lost their bore in silence are refused, or right if OCCT ever is: no face of
//! the result is the bore's.

use super::advice::{LEVEL, advice};
use super::close::assert_close;
use super::holes::{NONE, at, hole, plate, through};
use super::numbers::relative_error;
use super::pattern_docs::{
    SOLID, THROUGH, direction, failure, linear_as, of, polar, summary, up, with,
};
use super::plane_docs::{TOP, angled, mirror, on_face};
use super::rebuilt::{built, id};
use super::sweeps::{TEN, box_at, circles, one_side, pad, pocket, polygon, rectangle};

use silico_core::ErrorCode;
use silico_core::recompute::{FeatureOutcome, Model};
use silico_protocol::format_number;

/// Boolean `id`, a `kind` (`fuse`, `cut`, or `common`) of `base` and `tool`.
fn boolean(id: &str, kind: &str, base: &str, tool: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "{kind}", "v": 1, "name": "Boolean", "base": "{base}", "tool": "{tool}"}}"#
    )
}

/// That `feature` was refused, `kernel_failed`, naming it and no element or parameter, saying
/// `message` and `suggestion`, whole, and no cause.
#[track_caller]
fn assert_said(model: &Model, feature: &str, message: &str, suggestion: &str) {
    let error = failure(model, feature);
    assert_eq!(error.message(), message);
    assert_eq!(error.suggestion(), Some(suggestion), "{message}");
    assert_eq!(error.cause(), None, "{message}");
    assert_eq!(error.code(), ErrorCode::KernelFailed, "{message}");
    assert_eq!(error.feature(), Some(feature), "{message}");
    assert!(error.elements().is_empty(), "{error:?}");
    assert_eq!((error.elements_total(), error.parameter()), (0, None));
}

/// A fuse's advice where it makes more than one solid.
fn apart() -> String {
    advice(
        "if they don't touch, or meet only along an edge or at a point, move them so they overlap or share a face",
    )
}

/// A cut's advice where it leaves its base no smaller.
fn missed() -> String {
    advice("if its tool misses its base, move it so they overlap, or remove or suppress the cut")
}

/// A common's advice where nothing is left.
fn no_common() -> String {
    advice("if its tool misses its base, move it so they overlap")
}

// --- Shapes that overlap, two of their faces a hair from level --------------------------------

/// A 40 × 24 block `block` high, and a 40 × 8 bar from (20, 8), `bar` high from `from` up,
/// half in the block: fused (`f0000001`), cut (`k0000001`), and common (`c0000001`), each of
/// boxes of its own.
fn block_and_bar(block: f64, from: f64, bar: f64) -> Vec<String> {
    let pair = |base: &str, tool: &str| {
        [
            box_at(base, [0.0; 3], 40.0, 24.0, block),
            box_at(tool, [20.0, 8.0, from], 40.0, 8.0, bar),
        ]
    };
    let mut features = Vec::new();
    features.extend(pair("b0000001", "b0000002"));
    features.push(boolean("f0000001", "fuse", "b0000001", "b0000002"));
    features.extend(pair("b0000003", "b0000004"));
    features.push(boolean("k0000001", "cut", "b0000003", "b0000004"));
    features.extend(pair("b0000005", "b0000006"));
    features.push(boolean("c0000001", "common", "b0000005", "b0000006"));
    features
}

#[test]
fn boxes_that_overlap_with_tops_a_ten_thousandth_apart_arent_said_to_miss_each_other() {
    // level-thirds-40-4 and level-sevenths-40-4: 80/3 against 40/3 twice, and 200/7 against
    // 80/7 and 120/7, typed to 4 decimals. By hand, the block's top against the bar's:
    // 26.6667 and 13.3333 + 13.3333 = 26.6666, and 28.5714 and 11.4286 + 17.1429 = 28.5715:
    // 0.0001 apart, 1.4 times the fuzzy value (1e-6 × √(60² + 24² + 26.6667²) = 6.99e-5, and
    // 7.07e-5). The two overlap by 20 × 8 × 13.3333 = 2133.328 mm³, and by
    // 20 × 8 × (28.5714 − 11.4286) = 2742.848: right would be one solid, a block that much
    // smaller, and that much in common. OCCT gives both whole, the block whole, and nothing.
    let model = built(&block_and_bar(26.6667, 13.3333, 13.3333));
    assert_close(
        "the block",
        summary(&model, "b0000001").volume,
        40.0 * 24.0 * 26.6667,
        1e-12,
    );
    // Not "don't touch": they overlap. Two solids is what came out.
    assert_said(
        &model,
        "f0000001",
        "fuse f0000001 makes 2 solids of its base b0000001 and tool b0000002, not one",
        &apart(),
    );
    // Not "removes nothing" or "as it was": the result has 15 edges against the block's 12,
    // and measures 4e-12 mm³ more.
    assert_said(
        &model,
        "k0000001",
        "cut k0000001 leaves its base b0000003 no smaller: the result's volume, 25600.032 mm³, is more than the base's, 25600.031999999996 mm³ (6 faces, 15 edges, and 12 vertices, against the base's 6, 12, and 8)",
        &missed(),
    );
    // Not "no overlap": nothing came out.
    assert_said(
        &model,
        "c0000001",
        "common c0000001 leaves nothing of its base b0000005: the result is no solid",
        &no_common(),
    );
    // As the command line and an agent's log give it, one sentence after another.
    assert_eq!(
        failure(&model, "c0000001").to_string(),
        "kernel_failed: common c0000001 leaves nothing of its base b0000005: the result is no solid (feature c0000001). Suggestion: if its tool misses its base, move it so they overlap. Two nearly level faces can also do this, here or earlier in the part. If they should be level, give both the same value, to 6 decimals; if not, set them further apart."
    );

    let model = built(&block_and_bar(28.5714, 11.4286, 17.1429));
    assert_said(
        &model,
        "f0000001",
        "fuse f0000001 makes 2 solids of its base b0000001 and tool b0000002, not one",
        &apart(),
    );
    assert_said(
        &model,
        "k0000001",
        "cut k0000001 leaves its base b0000003 no smaller: the result's volume is the base's, 27428.544 mm³ (7 faces, 18 edges, and 14 vertices, against the base's 6, 12, and 8)",
        &missed(),
    );
    assert_said(
        &model,
        "c0000001",
        "common c0000001 leaves nothing of its base b0000005: the result is no solid",
        &no_common(),
    );
    // And the advice works: typed to 6 decimals, the tops 0.000001 apart, each is right to
    // within a slab that thick over both tops (960 + 320 − 160 = 1120 mm²).
    let model = built(&block_and_bar(28.571429, 11.428571, 17.142857));
    let (block, bar) = (960.0 * 28.571429, 320.0 * 17.142857);
    let common = 160.0 * (28.571429 - 11.428571);
    for (feature, right) in [
        ("f0000001", block + bar - common),
        ("k0000001", block - common),
        ("c0000001", common),
    ] {
        let volume = summary(&model, feature).volume;
        assert!((volume - right).abs() < 1.12e-3, "{feature}: {volume}");
    }
}

/// A 40 × 24 pad 13.3333 high, a `w` × `h` one from `at` as high on its top, `p0000002`, and a
/// bar over x 20 to 56 and y 8 to 16, 26.6667 high from the ground: `p0000003`, on `base` or
/// on none.
fn stacked(at: [f64; 2], w: f64, h: f64, base: Option<&str>) -> Vec<String> {
    let third = r#"{"type": "one_side", "length": 13.3333, "reversed": false}"#;
    let on_top = format!(r#""plane": {}"#, on_face(TOP, "+x", false));
    vec![
        rectangle("s0000001", "xy", [0.0, 0.0], 40.0, 24.0),
        pad("p0000001", None, "s0000001", third),
        rectangle("s0000002", "xy", at, w, h).replace(r#""plane": "xy""#, &on_top),
        pad("p0000002", Some("p0000001"), "s0000002", third),
        rectangle("s0000003", "xy", [20.0, 8.0], 36.0, 8.0),
        pad("p0000003", base, "s0000003", &up("26.6667")),
    ]
}

#[test]
fn stacked_pads_a_ten_thousandth_short_of_a_bars_top_arent_said_to_miss_it() {
    // Two pads of 13.3333 stacked, 26.6666 high, and a bar of 26.6667: tops 0.0001 apart.
    // neighbour-same-cut-40-4: the bar takes 20 × 8 × 26.6666 = 4266.656 mm³ of the stack's
    // 40 × 24 × 26.6666 = 25599.936, so 21333.28 is right. OCCT leaves the stack whole.
    let model = built(&with(
        stacked([0.0, 0.0], 40.0, 24.0, None),
        &[boolean("k0000001", "cut", "p0000002", "p0000003")],
    ));
    assert_close(
        "the stack",
        summary(&model, "p0000002").volume,
        25599.936,
        1e-12,
    );
    assert_said(
        &model,
        "k0000001",
        "cut k0000001 leaves its base p0000002 no smaller: the result's volume is the base's, 25599.936 mm³ (15 faces, 35 edges, and 22 vertices, against the base's 10, 20, and 12)",
        &missed(),
    );
    // neighbour-smaller-common-40-4, the upper pad 28 × 16 from (4, 4): the stack is
    // 960 × 13.3333 + 448 × 13.3333 = 18773.2864, and holds 160 × 13.3333 + 96 × 13.3333 =
    // 3413.3248 of the bar. OCCT gives nothing.
    let model = built(&with(
        stacked([4.0, 4.0], 28.0, 16.0, None),
        &[boolean("c0000001", "common", "p0000002", "p0000003")],
    ));
    assert_close(
        "the stack",
        summary(&model, "p0000002").volume,
        18773.2864,
        1e-12,
    );
    assert_said(
        &model,
        "c0000001",
        "common c0000001 leaves nothing of its base p0000002: the result is no solid",
        &no_common(),
    );
    // neighbour-smaller-fuse-40-4, the bar a pad on that stack: right is 18773.2864 +
    // 288 × 26.6667 − 3413.3248 = 23039.9712. OCCT gives nothing, which no fuse honestly
    // does, so there's nothing of the pad's own to try first.
    let model = built(&stacked([4.0, 4.0], 28.0, 16.0, Some("p0000002")));
    assert_said(
        &model,
        "p0000003",
        "pad p0000003 leaves nothing of its base p0000002: the result is no solid",
        &format!("two nearly level faces can {LEVEL}"),
    );
}

#[test]
fn a_mirror_that_meets_its_copy_but_for_a_hair_is_refused_by_what_came_out() {
    // mirrored-37-25p4-4: a rectangle with one side along the line at 37°, its corners typed
    // to 4 decimals, padded 8.4667 and mirrored in the upright plane through that line. By
    // hand, a corner's distance from the line is x sin 37° − y cos 37°: 3.5e-5 over it for
    // the first corner, 2.4e-5 short for the second. So the side and its image cross at a
    // hair's angle, and the two meet: together 4369.9035164 mm³ (twice the pad's part on its
    // own side of the plane). OCCT gives nothing.
    let corners = [
        [4.0571, 3.0572],
        [20.2853, 15.2861],
        [12.6423, 25.4288],
        [-3.586, 13.1999],
    ];
    let model = built(&[
        angled("w0000001", "xz", "z", "37"),
        polygon("s0000001", "xy", &corners),
        pad("p0000001", None, "s0000001", &up("8.4667")),
        mirror("m0000001", "p0000001", "w0000001"),
    ]);
    assert_said(
        &model,
        "m0000001",
        "mirror m0000001 leaves nothing of its base p0000001: the result is no solid",
        &format!("two nearly level faces can {LEVEL}"),
    );
}

// --- Known wrong answers, accepted as FreeCAD's are -------------------------------------------

/// The area of the polygon `corners`, counter-clockwise, by its corners.
fn area(corners: &[[f64; 2]]) -> f64 {
    let next = corners.iter().cycle().skip(1);
    let twice = corners.iter().zip(next);
    twice.map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>() / 2.0
}

/// The part of the convex polygon `corners` on the left of the line from `a` to `b`.
fn left_of(corners: &[[f64; 2]], a: [f64; 2], b: [f64; 2]) -> Vec<[f64; 2]> {
    let side = |p: [f64; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let mut kept = Vec::new();
    for (&p, &q) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        let (s, t) = (side(p), side(q));
        if s >= 0.0 {
            kept.push(p);
        }
        if s * t < 0.0 {
            let k = s / (s - t);
            kept.push([p[0] + k * (q[0] - p[0]), p[1] + k * (q[1] - p[1])]);
        }
    }
    kept
}

/// The area that `n` of the convex polygon `outline` cover, each turned a whole turn over `n`
/// about the origin from the one before: all of them, less what each shares with the next.
fn all_round(outline: &[[f64; 2]], n: u32) -> f64 {
    let (sin, cos) = libm::sincos(std::f64::consts::TAU / f64::from(n));
    let turned = |&[x, y]: &[f64; 2]| [x * cos - y * sin, x * sin + y * cos];
    let next: Vec<[f64; 2]> = outline.iter().map(turned).collect();
    let sides = next.iter().zip(next.iter().cycle().skip(1));
    let shared = sides.fold(outline.to_vec(), |part, (&a, &b)| left_of(&part, a, b));
    f64::from(n) * (area(outline) - area(&shared))
}

/// That `volume` is `right`, or `occts`, OCCT's known wrong one, each to 1e-9 of it, and
/// nothing else.
#[track_caller]
fn assert_right_or_occts(what: &str, volume: f64, right: f64, occts: f64) {
    assert!(
        relative_error(volume, right) <= 1e-9 || relative_error(volume, occts) <= 1e-9,
        "{what}: {volume}, right {right}, OCCT's known {occts}"
    );
}

#[test]
fn a_mirror_about_a_plane_its_side_crosses_at_a_hair_is_right_or_occts_known_wrong_answer() {
    // mirrored-52-5-4 (docs/ports/booleans.md, Known wrong results): as the mirror above, at
    // 52° and 5 mm. By hand, x sin 52° − y cos 52° puts its first corner 3.7e-5 over the line
    // and its second 3.4e-5 short, so the side and its image cross. The solid's section is
    // the rectangle's part on its own side of the line, and that part's image (what's over the
    // line lies in the image, but for a corner of 1e-14 mm²): twice its area, 1.6667 high.
    let corners = [
        [0.6157, 0.788],
        [3.0783, 3.9401],
        [1.1083, 5.4792],
        [-1.3544, 2.3272],
    ];
    let line = [libm::cos(52f64.to_radians()), libm::sin(52f64.to_radians())];
    let right = 2.0 * 1.6667 * area(&left_of(&corners, [0.0, 0.0], line));
    assert_close("by hand", right, 33.334_151_566_3, 1e-11);
    let model = built(&[
        angled("w0000001", "xz", "z", "52"),
        polygon("s0000001", "xy", &corners),
        pad("p0000001", None, "s0000001", &up("1.6667")),
        mirror("m0000001", "p0000001", "w0000001"),
    ]);
    // 8% short, valid, and one solid (or it wouldn't have built), as FreeCAD 1.1.3's:
    // accepted, as FreeCAD accepts it.
    let mirrored = summary(&model, "m0000001");
    assert_right_or_occts("the mirror", mirrored.volume, right, 30.631_259_565_4);
    assert!(mirrored.valid, "{mirrored:?}");
}

#[test]
fn eleven_sectors_that_meet_but_for_a_hair_are_right_or_occts_known_wrong_answer() {
    // sectors-11-ring-5-4 (docs/ports/booleans.md, Known wrong results): an eleventh of a ring
    // between 1.5 and 5, its outline typed to 4 decimals, padded 1.6667 and turned 11 times
    // about z. By hand, its last side is 2.2e-5 past the next copy's first at the bore and
    // 2.1e-5 short of it at the rim, so each two cross. The solid's section is eleven of the
    // outline, less what each shares with the next.
    let outline = [[1.5, 0.0], [5.0, 0.0], [4.2063, 2.7032], [1.2619, 0.811]];
    let right = 1.6667 * all_round(&outline, 11);
    assert_close("by hand", right, 112.748_605_110_4, 1e-11);
    let model = built(&[
        polygon("s0000001", "xy", &outline),
        pad("p0000001", None, "s0000001", &up("1.6667")),
        polar("n0000001", "p0000001", SOLID, "z", "360", 11),
        r#"{"id": "d0000001", "type": "cylinder", "v": 1, "name": "Disc", "position": [0, 0, -1], "radius": 2.25, "height": 3.6667}"#.to_owned(),
        boolean("k0000001", "cut", "n0000001", "d0000001"),
    ]);
    // 4 parts in a million short, valid, and one solid (or it wouldn't have built), as
    // FreeCAD 1.1.3's: accepted.
    let ring = summary(&model, "n0000001");
    assert_right_or_occts("the pattern", ring.volume, right, 112.748_175_142_715);
    assert!(ring.valid, "{ring:?}");
    // The disc r 2.25 through it takes 15.4 mm³, what of the section is within 2.25 of z,
    // clear of the rim (its sides are 4.8 off at the least). Right off a right ring.
    let left = 97.392_057_910_5;
    if relative_error(ring.volume, right) <= 1e-9 {
        assert_close("the cut", summary(&model, "k0000001").volume, left, 1e-9);
        return;
    }
    // And off OCCT's it takes nothing: the damage is in the pattern before it, which
    // "earlier in the part" says to look at.
    assert_said(
        &model,
        "k0000001",
        "cut k0000001 leaves its base n0000001 no smaller: the result's volume is the base's, 112.74817514271533 mm³ (99 faces, 214 edges, and 115 vertices, against the base's 99, 214, and 115)",
        &missed(),
    );
}

#[test]
fn a_rod_that_only_touches_a_blocks_side_is_said_to_make_no_valid_solid() {
    // One of docs/ports/booleans.md's invalid fuses: a rod r 5 upright at (27.5, 7.5), its
    // side touching the block's face y = 12.5 along a line (7.5 + 5), from outside. OCCT's
    // fuse of the two is one shell of 9380 mm³, the block less the rod, and not valid: so
    // refused, in the fuse's words, and touching is what the advice says to look at first.
    let model = built(&[
        box_at("b0000001", [22.5, 12.5, 0.0], 15.0, 27.5, 27.5),
        r#"{"id": "c0000001", "type": "cylinder", "v": 1, "name": "Rod", "position": [27.5, 7.5, 10], "radius": 5, "height": 25}"#.to_owned(),
        boolean("f0000001", "fuse", "b0000001", "c0000001"),
    ]);
    let error = failure(&model, "f0000001");
    assert_eq!(error.code(), ErrorCode::InvalidResult);
    assert_eq!(error.feature(), Some("f0000001"));
    assert_eq!(
        error.message(),
        "fuse f0000001 makes no valid solid with its base b0000001"
    );
    assert_eq!(error.cause(), None);
    assert_eq!(
        error.suggestion(),
        Some(&*advice(
            "if the shapes only just touch, move one so they clearly overlap or stay clearly apart"
        ))
    );
}

// --- A cut that leaves no face of its tool ----------------------------------------------------

/// A sector `outline` padded `high`, patterned `n` times all the way round z (`n0000001`), and
/// a bore of radius `bore` cut through the middle of it (`k0000001`).
fn bored(outline: &[[f64; 2]], n: u32, high: f64, bore: f64) -> Vec<String> {
    vec![
        polygon("s0000001", "xy", outline),
        pad("p0000001", None, "s0000001", &up(&high.to_string())),
        polar("n0000001", "p0000001", SOLID, "z", "360", n),
        format!(
            r#"{{"id": "d0000001", "type": "cylinder", "v": 1, "name": "Bore", "position": [0, 0, -1], "radius": {bore}, "height": {}}}"#,
            high + 2.0
        ),
        boolean("k0000001", "cut", "n0000001", "d0000001"),
    ]
}

/// [`bored`]'s volume by hand, where no two of its sectors leave a gap. Outside the bore,
/// each covers what one from the axis to the same two corners of its rim would, `outline`'s
/// second and third; and the bore takes the whole of its disc from those.
fn bored_by_hand(outline: &[[f64; 2]], n: u32, high: f64, bore: f64) -> f64 {
    let from_axis = [[0.0, 0.0], outline[1], outline[2]];
    high * (all_round(&from_axis, n) - std::f64::consts::PI * bore * bore)
}

#[test]
fn a_bore_that_leaves_no_face_of_its_own_is_refused_not_built_without_its_hole() {
    // sectors-11-40-3 and sectors-9-ring-3p175-4 (docs/ports/booleans.md, Known wrong
    // results): a disc of 11 sectors and a ring of 9, their corners typed to 3 and to 4
    // decimals, each bored. By hand, each sector is 9.6e-6 and 1.0e-5 rad wider than its share
    // of the turn, so none leaves a gap, and the bores take π × 14² × 13.333 = 8209.824 mm³,
    // and 4.00897 (28.08142 less 24.07244). OCCT's take next to nothing, their results valid,
    // one solid, and over S7's limit (1e-9 of the base's volume): so they built, in silence,
    // with no hole in them.
    let disc = [[0.0, 0.0], [40.0, 0.0], [33.65, 21.626]];
    let ring = [
        [0.9525, 0.0],
        [3.175, 0.0],
        [2.4322, 2.0409],
        [0.7297, 0.6123],
    ];
    for (outline, n, high, bore, right, took) in [
        (
            &disc[..],
            11,
            13.333,
            14.0,
            55_223.726_755_2,
            "0.00318442077",
        ),
        (
            &ring[..],
            9,
            1.0583,
            1.4287,
            24.072_443_932_0,
            "2.06421819e-6",
        ),
    ] {
        let by_hand = bored_by_hand(outline, n, high, bore);
        assert_close("by hand", by_hand, right, 1e-11);
        let model = built(&bored(outline, n, high, bore));
        if let Some(FeatureOutcome::Built { .. }) = model.outcome(&id("k0000001")) {
            // OCCT's patterns are up to a part in a million short of by hand; a bore lost is
            // over by more than a tenth.
            assert_close("mended", summary(&model, "k0000001").volume, right, 1e-6);
            continue;
        }
        assert_said(
            &model,
            "k0000001",
            &format!(
                "cut k0000001 takes {took} mm³ from its base n0000001, and none of the result's faces is the cut's"
            ),
            &advice("if the cut should take nothing, remove or suppress it"),
        );
    }
    // And the advice works: the disc's corners typed to 6 decimals, each joint is within
    // 4.3e-7 of closed, over 11 × 40 × 13.333333 = 5867 mm² of them: 0.0025 mm³, 5e-8 of it.
    let disc = [[0.0, 0.0], [40.0, 0.0], [33.650141, 21.625633]];
    let right = bored_by_hand(&disc, 11, 13.333333, 14.0);
    assert_close("by hand", right, 55_225.158_709_9, 1e-11);
    let model = built(&bored(&disc, 11, 13.333333, 14.0));
    assert_close("bored", summary(&model, "k0000001").volume, right, 5e-8);
}

#[test]
fn the_bores_lost_as_cylinders_are_right_drawn_as_a_pocket_or_a_hole() {
    // The rule never asks a hole, and a pocket drawn on its base's own face could keep its flat
    // end there with its bore gone. Neither is lost here: each the volume by hand, to the part
    // in a million OCCT's patterns are right to.
    let disc = [[0.0, 0.0], [40.0, 0.0], [33.65, 21.626]];
    let ring = [
        [0.9525, 0.0],
        [3.175, 0.0],
        [2.4322, 2.0409],
        [0.7297, 0.6123],
    ];
    for (outline, n, high, bore, across) in [
        (&disc[..], 11, 13.333, 14.0, "28"),
        (&ring[..], 9, 1.0583, 1.4287, "2.8574"),
    ] {
        let right = bored_by_hand(outline, n, high, bore);
        // The sector, its pad, and the pattern, then the bore up from the pattern's underside.
        let pattern = &bored(outline, n, high, bore)[..3];
        let round = circles("s0000009", "xy", &[([0.0, 0.0], bore)]);
        let middle = at("s0000009", "xy", &[[0.0, 0.0]]);
        let up = through(true);
        for bore in [
            [round, pocket("k0000009", "n0000001", "s0000009", &up)],
            [
                middle,
                hole("k0000009", "n0000001", "s0000009", across, NONE, &up),
            ],
        ] {
            let model = built(&with(pattern.to_vec(), &bore));
            assert_close(&bore[1], summary(&model, "k0000009").volume, right, 1e-6);
        }
    }
}

#[test]
fn a_right_cut_is_built_however_its_tools_faces_lie_on_its_bases() {
    // Whole numbers, each volume by hand: what a rule that a cut leaves a face of its tool's
    // must never refuse. A cut always does, if only where it went through its base.
    let mut features = vec![
        // A boss cut off a 60 × 40 × 10 plate, flush with its top.
        box_at("b0000001", [0.0; 3], 60.0, 40.0, 10.0),
        box_at("c0000001", [20.0, 10.0, 10.0], 20.0, 20.0, 15.0),
        boolean("f0000001", "fuse", "b0000001", "c0000001"),
        box_at("d0000001", [15.0, 5.0, 10.0], 30.0, 30.0, 20.0),
        boolean("k0000001", "cut", "f0000001", "d0000001"),
        // The last 20 of a bar 100 long, by a box of the bar's own section: five of its faces
        // lie on the bar's.
        box_at("b0000002", [0.0; 3], 100.0, 10.0, 10.0),
        box_at("d0000002", [80.0, 0.0, 0.0], 20.0, 10.0, 10.0),
        boolean("k0000002", "cut", "b0000002", "d0000002"),
        // A piece fused to a plate's side, taken back by its twin.
        box_at("b0000003", [0.0; 3], 60.0, 40.0, 10.0),
        box_at("c0000003", [60.0, 0.0, 0.0], 20.0, 40.0, 10.0),
        boolean("f0000003", "fuse", "b0000003", "c0000003"),
        box_at("d0000003", [60.0, 0.0, 0.0], 20.0, 40.0, 10.0),
        boolean("k0000003", "cut", "f0000003", "d0000003"),
        // A pocket 5 deep in a 60 × 40 × 20 block, deepened to 12 on its own walls.
        box_at("b0000004", [0.0, 0.0, -20.0], 60.0, 40.0, 20.0),
        rectangle("s0000004", "xy", [20.0, 15.0], 20.0, 10.0),
        pocket("q0000004", "b0000004", "s0000004", &one_side("5")),
        rectangle("s0000005", "xy", [20.0, 15.0], 20.0, 10.0),
        pocket("k0000004", "q0000004", "s0000005", &one_side("12")),
        // A tool past its base, a 40 cube, on every side but one.
        box_at("b0000005", [0.0; 3], 40.0, 40.0, 40.0),
        box_at("d0000005", [10.0, -10.0, -10.0], 60.0, 60.0, 60.0),
        boolean("k0000005", "cut", "b0000005", "d0000005"),
        // A closed cavity, a 20 cube in a 60 cube, and a rod r 3 up out of it.
        box_at("b0000006", [0.0; 3], 60.0, 60.0, 60.0),
        box_at("c0000006", [20.0; 3], 20.0, 20.0, 20.0),
        boolean("f0000006", "cut", "b0000006", "c0000006"),
        r#"{"id": "d0000006", "type": "cylinder", "v": 1, "name": "Rod", "position": [30, 30, 30], "radius": 3, "height": 40}"#.to_owned(),
        boolean("k0000006", "cut", "f0000006", "d0000006"),
    ];
    // A box beside its base and 2e-6 short of it, which the fuzzy value (3.7e-5) takes as on
    // it: it takes nothing by hand, a sliver by OCCT's, and each of its faces in the result is
    // the base's too. Still built.
    features.extend([
        box_at("b0000007", [0.0; 3], 10.000001, 10.0, 20.0),
        box_at("d0000007", [-10.0, -10.000002, 0.0], 20.0, 10.0, 10.000001),
        boolean("k0000007", "cut", "b0000007", "d0000007"),
    ]);
    let model = built(&features);
    for (cut, volume) in [
        ("k0000001", 60.0 * 40.0 * 10.0),
        ("k0000002", 80.0 * 10.0 * 10.0),
        ("k0000003", 60.0 * 40.0 * 10.0),
        ("k0000004", 60.0 * 40.0 * 20.0 - 20.0 * 10.0 * 12.0),
        ("k0000005", 10.0 * 40.0 * 40.0),
        (
            "k0000006",
            216_000.0 - 8_000.0 - std::f64::consts::PI * 9.0 * 20.0,
        ),
    ] {
        assert_close(cut, summary(&model, cut).volume, volume, 1e-9);
    }
    let volume = summary(&model, "k0000007").volume;
    assert!((volume - 2_000.000_2).abs() < 0.01, "{volume}");
}

// --- Honest refusals, one of each kind --------------------------------------------------------

/// A 10 mm cube `id` from `position`.
fn cube(id: &str, position: [f64; 3]) -> String {
    box_at(id, position, 10.0, 10.0, 10.0)
}

/// What a refusal says of `feature`, whole and unchanged, its volume as the kernel measured
/// it, held to `volume` by hand: a box's 6 faces, 12 edges, and 8 vertices, the result's too.
#[track_caller]
fn unchanged(model: &Model, feature: &str, volume: f64) -> String {
    let measured = summary(model, feature).volume;
    assert_close(feature, measured, volume, 1e-12);
    format!(
        "the result's volume is the base's, {} mm³ (6 faces, 12 edges, and 8 vertices, against the base's 6, 12, and 8)",
        format_number(measured)
    )
}

#[test]
fn booleans_of_boxes_really_apart_or_covering_each_other_are_told_to_look_there_first() {
    // Two 10 mm cubes, 10 mm apart: the fuse is both, the cut takes nothing, and they have
    // nothing in common.
    let boxes = [
        cube("b0000001", [0.0; 3]),
        cube("b0000002", [20.0, 0.0, 0.0]),
    ];
    let boxes_apart = |kind: &str| {
        built(&with(
            boxes.to_vec(),
            &[boolean("f0000001", kind, "b0000001", "b0000002")],
        ))
    };
    assert_said(
        &boxes_apart("fuse"),
        "f0000001",
        "fuse f0000001 makes 2 solids of its base b0000001 and tool b0000002, not one",
        &apart(),
    );
    let model = boxes_apart("cut");
    let said = unchanged(&model, "b0000001", 1000.0);
    assert_said(
        &model,
        "f0000001",
        &format!("cut f0000001 leaves its base b0000001 no smaller: {said}"),
        &missed(),
    );
    assert_said(
        &boxes_apart("common"),
        "f0000001",
        "common f0000001 leaves nothing of its base b0000001: the result is no solid",
        &no_common(),
    );
    // A 5 mm cube well inside a 10 mm one: fused into it, it adds nothing; less it, the small
    // one is gone; and the common of the small one and the large is the small one.
    let nested = |kind: &str, base: &str, tool: &str| {
        built(&[
            cube("b0000001", [0.0; 3]),
            box_at("b0000002", [2.0, 2.0, 2.0], 5.0, 5.0, 5.0),
            boolean("f0000001", kind, base, tool),
        ])
    };
    let model = nested("fuse", "b0000001", "b0000002");
    let said = unchanged(&model, "b0000001", 1000.0);
    assert_said(
        &model,
        "f0000001",
        &format!("fuse f0000001 leaves its base b0000001 no larger: {said}"),
        &advice(
            "if its tool lies inside its base, move it so it reaches out of it, or remove or suppress the fuse",
        ),
    );
    assert_said(
        &nested("cut", "b0000002", "b0000001"),
        "f0000001",
        "cut f0000001 leaves nothing of its base b0000002: the result is no solid",
        &advice("if its tool covers all of its base, move or shrink it"),
    );
    let model = nested("common", "b0000002", "b0000001");
    let said = unchanged(&model, "b0000002", 125.0);
    assert_said(
        &model,
        "f0000001",
        &format!("common f0000001 leaves its base b0000002 no smaller: {said}"),
        &advice(
            "if its tool holds all of its base, the common is its base: move or shrink the tool, or remove or suppress the common",
        ),
    );
}

#[test]
fn a_pad_or_pocket_really_off_its_base_or_taking_all_of_it_is_told_to_look_there_first() {
    // A 4 × 2 rectangle from (20, 0), padded 10 up beside a cube under the xy plane.
    let below = cube("b0000001", [-1.0, -1.0, -10.0]);
    assert_said(
        &built(&[
            below.clone(),
            rectangle("s0000001", "xy", [20.0, 0.0], 4.0, 2.0),
            pad("p0000001", Some("b0000001"), "s0000001", TEN),
        ]),
        "p0000001",
        "pad p0000001 makes 2 solids with its base b0000001, not one",
        &advice(
            "if it doesn't touch its base, or meets it only along an edge or at a point, move the sketch or lengthen the pad, or pad it with no base",
        ),
    );
    // A pocket runs down from its sketch, so a 4 × 2 one from the origin misses a cube 1 above.
    let model = built(&[
        cube("b0000001", [-1.0, -1.0, 1.0]),
        rectangle("s0000001", "xy", [0.0, 0.0], 4.0, 2.0),
        pocket("q0000001", "b0000001", "s0000001", TEN),
    ]);
    let said = unchanged(&model, "b0000001", 1000.0);
    assert_said(
        &model,
        "q0000001",
        &format!("pocket q0000001 leaves its base b0000001 no smaller: {said}"),
        &advice(
            "if the pocket points away from its base, reverse it; if it misses it, move its sketch",
        ),
    );
    // A 12 × 12 one round the whole of the cube under the plane, through all of it.
    assert_said(
        &built(&[
            below,
            rectangle("s0000001", "xy", [-2.0, -2.0], 12.0, 12.0),
            pocket("q0000001", "b0000001", "s0000001", &through(false)),
        ]),
        "q0000001",
        "pocket q0000001 leaves nothing of its base b0000001: the result is no solid",
        &advice("if the cut takes all of its base, move the sketch or shorten the cut"),
    );
}

#[test]
fn a_hole_or_pattern_really_off_its_base_or_taking_all_of_it_is_told_to_look_there_first() {
    // A ⌀6 hole at (100, 0), off a 40 × 40 plate 10 thick: 16,000 mm³ whole.
    let model = built(&with(
        plate(),
        &[
            at("s0000002", "xy", &[[100.0, 0.0]]),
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
    let said = unchanged(&model, "p0000001", 16_000.0);
    assert_said(
        &model,
        "h0000001",
        &format!("hole h0000001 leaves its base p0000001 no smaller: {said}"),
        &advice(
            "if the holes go away from the base, reverse them; if their points miss it, move them onto it",
        ),
    );
    // A ⌀10 one down the middle of a post 2 mm square, whose corners are √2 from its axis.
    assert_said(
        &built(&[
            box_at("b0000001", [-1.0, -1.0, -2.0], 2.0, 2.0, 2.0),
            at("s0000001", "xy", &[[0.0, 0.0]]),
            hole(
                "h0000001",
                "b0000001",
                "s0000001",
                "10",
                NONE,
                &through(false),
            ),
        ]),
        "h0000001",
        "hole h0000001 leaves nothing of its base b0000001: the result is no solid",
        &advice(
            "if the holes take all of the base, move the sketch's points or make the holes smaller",
        ),
    );
    // A pocket over x −1 to 11 of a bar 20 long leaves its last 9 mm, which its copy 10 along,
    // over x 9 to 21, takes.
    assert_said(
        &built(&[
            rectangle("s0000001", "xy", [0.0, 0.0], 20.0, 10.0),
            pad("p0000001", None, "s0000001", TEN),
            rectangle("s0000002", "xy", [-1.0, -1.0], 12.0, 12.0),
            pocket("q0000001", "p0000001", "s0000002", THROUGH),
            linear_as(
                "t0000001",
                "q0000001",
                &of("q0000001"),
                &[direction("x", "spacing", "10", 2)],
                "[]",
            ),
        ]),
        "t0000001",
        "linear_pattern t0000001 leaves nothing of its base q0000001: the result is no solid",
        &advice("if the copies take all of the base, move or shrink them"),
    );
}

#[test]
fn a_pattern_of_two_originals_says_whose_copies_added_nothing_and_to_what() {
    // A 40 × 20 plate 10 thick (8000 mm³), a 5 × 5 boss 5 high on it (125), and a lug half
    // off its end, x −5 to 5, y 12 to 17, 10 high (250 more): 8375, both copied 20 along x.
    // The boss's copy makes it 8500; the lug's, x 15 to 25, is all inside the plate. So the
    // pattern did add to its base, and it's the lug's copies that didn't, to what the boss's
    // had made of it.
    let model = built(&[
        rectangle("s0000001", "xy", [0.0, 0.0], 40.0, 20.0),
        pad("p0000001", None, "s0000001", TEN),
        rectangle("s0000002", "xy", [2.0, 2.0], 5.0, 5.0),
        pad("p0000002", Some("p0000001"), "s0000002", &up("15")),
        rectangle("s0000003", "xy", [-5.0, 12.0], 10.0, 5.0),
        pad("p0000003", Some("p0000002"), "s0000003", TEN),
        linear_as(
            "t0000001",
            "p0000003",
            r#"{"type": "features", "features": ["p0000002", "p0000003"]}"#,
            &[direction("x", "spacing", "20", 2)],
            "[]",
        ),
    ]);
    assert_close(
        "the base",
        summary(&model, "p0000003").volume,
        8375.0,
        1e-12,
    );
    let error = failure(&model, "t0000001");
    let message = error.message();
    assert!(
        message.starts_with("linear_pattern t0000001, copying p0000003, leaves the solid it had built on its base p0000003 no larger: the result's volume"),
        "{message}"
    );
    // Its volume, counts, and all are that solid's, never called the base's, 8375.
    assert!(message.contains("against that solid's"), "{message}");
    assert!(!message.contains("the base's"), "{message}");
    assert_eq!(
        error.suggestion(),
        Some(&*advice(
            "if every copy lies inside the base or misses it, change the direction, length, count, or plane; a mirror about the original's own plane of symmetry changes nothing"
        ))
    );
}
