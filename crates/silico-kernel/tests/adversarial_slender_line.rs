//! Break-it on the slender-line refusal on the real kernel (docs/ports/sketch-features.md,
//! *A line nearly along the axis*; `silico_core::sketch_feature::slender_line`): a profile line
//! whose length is within 1e-7 of its length along the axis, which OCCT's
//! `GeomAdaptor_SurfaceOfRevolution::GetType` builds as a cylinder through one end. At the
//! rule's exact boundary, on every origin plane and a box's face, about a slanted axis line,
//! turned symmetrically, and a kilometre long. Every volume is worked by hand: each side of
//! a profile turned about the axis is a frustum, a cone, or a disk,
//! π/3 · Δs · (r₀² + r₀r₁ + r₁²) signed by its direction along the axis. Sketches are solved as stored, by the fake sketch solver.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::sweeps;

use std::f64::consts::PI;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use silico_core::document::{Checked, read};
use silico_core::fake::FakeSketches;
use silico_core::pool::KernelPool;
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};
use silico_core::{Error, ErrorCode};
use sweeps::*;

fn engine() -> Recompute<KernelPool> {
    Recompute::new(
        KernelPool::start_workers(Path::new(env!("CARGO_BIN_EXE_silico-kernel-worker")), 2)
            .unwrap(),
    )
    .with_sketches(FakeSketches::new())
}

fn publish(engine: &Recompute<KernelPool>, features: &[&str]) -> Arc<Model> {
    let document = Checked::new(read(document(features).as_bytes()).unwrap()).unwrap();
    match engine
        .start(document)
        .wait_timeout(Duration::from_secs(120))
    {
        Ok(Ok(RunOutcome::Published(model))) => model,
        Ok(other) => panic!("{other:?}"),
        Err(_) => panic!("the recompute took more than two minutes"),
    }
}

fn outcome(model: &Model, feature: &str) -> Result<f64, Error> {
    match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Built { built, .. }) => Ok(built.summary().unwrap().volume),
        Some(FeatureOutcome::Failed(error)) => Err(error.clone()),
        other => panic!("{feature}: {other:?}"),
    }
}

fn volume(model: &Model, feature: &str) -> f64 {
    outcome(model, feature).unwrap_or_else(|e| panic!("{feature}: {e:?}"))
}

fn failed(model: &Model, feature: &str) -> Error {
    match outcome(model, feature) {
        Err(error) => error,
        Ok(v) => panic!("{feature} built, {v} mm³"),
    }
}

/// The volume of the closed polygon `corners` turned a whole turn about the line from `a`
/// through `b` (every corner on one side of it, or on it), by hand: each side a frustum.
fn turned_by_hand(corners: &[[f64; 2]], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = (dx * dx + dy * dy).sqrt();
    let u = [dx / l, dy / l];
    let rs: Vec<(f64, f64)> = corners
        .iter()
        .map(|p| {
            let (px, py) = (p[0] - a[0], p[1] - a[1]);
            ((px * u[1] - py * u[0]).abs(), px * u[0] + py * u[1])
        })
        .collect();
    let mut sum = 0.0;
    for i in 0..rs.len() {
        let (r0, s0) = rs[i];
        let (r1, s1) = rs[(i + 1) % rs.len()];
        sum += (s1 - s0) * (r0 * r0 + r0 * r1 + r1 * r1);
    }
    sum.abs() * PI / 3.0
}

/// Sketch ssssssss on `plane` (its JSON value's text) of the polygon `corners` (points
/// pa00000N, sides na00000N from the N-th corner to the next), and a construction line
/// nz000001 from pz000001 at `from` to pz000002 at `to`, the axis.
fn with_axis(plane: &str, corners: &[[f64; 2]], from: [f64; 2], to: [f64; 2]) -> String {
    let mut points: Vec<String> = corners
        .iter()
        .enumerate()
        .map(|(i, [x, y])| {
            format!(
                r#"{{"id": "pa00000{}", "x": {x}, "y": {y}, "construction": false}}"#,
                i + 1
            )
        })
        .collect();
    let n = corners.len();
    let mut lines: Vec<String> = (0..n)
        .map(|i| {
            format!(
                r#"{{"id": "na00000{}", "from": "pa00000{}", "to": "pa00000{}", "construction": false}}"#,
                i + 1,
                i + 1,
                (i + 1) % n + 1
            )
        })
        .collect();
    points.push(format!(
        r#"{{"id": "pz000001", "x": {}, "y": {}, "construction": true}}"#,
        from[0], from[1]
    ));
    points.push(format!(
        r#"{{"id": "pz000002", "x": {}, "y": {}, "construction": true}}"#,
        to[0], to[1]
    ));
    lines.push(
        r#"{"id": "nz000001", "from": "pz000001", "to": "pz000002", "construction": true}"#
            .to_owned(),
    );
    format!(
        r#"{{"id": "ssssssss", "type": "sketch", "v": 1, "name": "Sketch", "plane": {plane}, "points": [{}], "lines": [{}], "circles": [], "arcs": [], "constraints": []}}"#,
        points.join(", "),
        lines.join(", ")
    )
}

/// The frustum (0, 0), (5, 0), (r, 5), (0, 5) on `plane`, about the sketch's y axis: its
/// side na000002 from (5, 0) to (r, 5), √((r − 5)² + 25) long, 5 along.
fn frustum(plane: &str, r: f64) -> String {
    polygon(
        "ssssssss",
        plane,
        &[[0.0, 0.0], [5.0, 0.0], [r, 5.0], [0.0, 5.0]],
    )
}

/// The frustum's side's length less its length along the y axis, by hand on the sketch's
/// numbers: √(dx² + 25) − 5.
fn frustum_gap(r: f64) -> f64 {
    let dx = r - 5.0;
    (dx * dx + 25.0).sqrt() - 5.0
}

/// The largest r past 5.001 whose side is within 1e-7 by the sketch's numbers, and the
/// next float, the first whose side is past it.
fn frustum_boundary() -> (f64, f64) {
    let mut r: f64 = 5.001;
    assert!(frustum_gap(r) <= 1e-7);
    loop {
        let next = f64::from_bits(r.to_bits() + 1);
        if frustum_gap(next) > 1e-7 {
            return (r, next);
        }
        r = next;
    }
}

fn frustum_by_hand(r: f64) -> f64 {
    PI * 5.0 * (25.0 + 5.0 * r + r * r) / 3.0
}

#[test]
fn a_line_a_hair_past_the_rule_about_a_slanted_axis_isnt_built_as_occts_cylinder() {
    // Break-it's, fixed: the rule measured the side along the axis's direction as the core
    // works it out, (dx, dy)/|(dx, dy)| = (0.7071067811865475, 0.7071067811865475) for the
    // line from (0, 0) to (10, 10), whose norm is 0.9999999999999999; the kernel's gp_Dir
    // normalizes it again, a hair longer, and GetType's projected length grows by 2 ulps of
    // 5.66. So the side from (5, 0) to (9.001504382662434, 4), its length less its length
    // along the axis 1.0000000028e-7 by the sketch's numbers and 9.9999998504e-8 by OCCT's,
    // passed the rule and was built as a cylinder through one end: 222.17571 mm³ for
    // 222.210992 by hand (the frustum sum below). The rule now normalizes the direction again
    // as gp_Dir does: refused, or built right. 9.0016 (past both) is built right, 9.0015
    // (within both) refused.
    let axis = ([0.0, 0.0], [10.0, 10.0]);
    let engine = engine();
    for x in [9.001504382662434, 9.0016] {
        let corners = [[0.0, 0.0], [5.0, 0.0], [x, 4.0], [4.0, 4.0]];
        let model = publish(
            &engine,
            &[
                &with_axis(r#""xy""#, &corners, axis.0, axis.1),
                &turned("rrrrrrrr", "revolve", None, "ssssssss", "nz000001", TURN),
            ],
        );
        match outcome(&model, "rrrrrrrr") {
            Ok(got) => super::close::assert_close(
                &format!("x = {x}"),
                got,
                turned_by_hand(&corners, axis.0, axis.1),
                1e-9,
            ),
            Err(error) => {
                assert_eq!(error.parameter(), Some("axis"), "{x}: {error:?}");
                assert_eq!(error.elements(), ["na000002"], "{x}");
            }
        }
    }
    let corners = [[0.0, 0.0], [5.0, 0.0], [9.0015, 4.0], [4.0, 4.0]];
    let model = publish(
        &engine,
        &[
            &with_axis(r#""xy""#, &corners, axis.0, axis.1),
            &turned("rrrrrrrr", "revolve", None, "ssssssss", "nz000001", TURN),
        ],
    );
    assert_eq!(failed(&model, "rrrrrrrr").elements(), ["na000002"]);
}

#[test]
fn the_rule_s_exact_boundary_is_occts_on_every_origin_plane() {
    // The frustum's side at the last r whose length less its length along the axis is within
    // 1e-7 by the sketch's numbers (√(dx² + 25) − 5, stepped float by float from 5.001), and
    // the next float. An origin plane places the sketch's numbers exactly and the y axis is
    // a unit axis, so OCCT's GetType reckons the same: the first refused on XY, XZ, and YZ,
    // the second built, to 1e-9 of π·5·(25 + 5r + r²)/3, not as a cylinder (0.05 mm³ off).
    let (within, past) = frustum_boundary();
    let engine = engine();
    for plane in ["xy", "xz", "yz"] {
        let model = publish(
            &engine,
            &[
                &frustum(plane, within),
                &turned("rrrrrrrr", "revolve", None, "ssssssss", "y_axis", TURN),
            ],
        );
        let error = failed(&model, "rrrrrrrr");
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{plane}");
        assert_eq!(error.elements(), ["na000002"], "{plane}");
        let model = publish(
            &engine,
            &[
                &frustum(plane, past),
                &turned("rrrrrrrr", "revolve", None, "ssssssss", "y_axis", TURN),
            ],
        );
        super::close::assert_close(
            &format!("{plane}, r = {past}"),
            volume(&model, "rrrrrrrr"),
            frustum_by_hand(past),
            1e-9,
        );
    }
}

#[test]
fn symmetric_quarter_turns_a_hair_past_the_rule_are_built_right() {
    // A symmetric turn rotates the profile back by half its angle before the sweep
    // (`sweep_revolution`'s gp_Trsf), so OCCT reckons the side on rotated coordinates. The
    // first twelve lengths past the boundary (the side's length steps by an ulp of 5 every
    // few thousand floats of r), each turned 90° symmetrically about the y axis: a quarter of
    // the frustum, or refused, never the cylinder's quarter.
    let (_, mut r) = frustum_boundary();
    let mut candidates = vec![r];
    while candidates.len() < 12 {
        let gap = frustum_gap(r);
        while frustum_gap(r) == gap {
            r = f64::from_bits(r.to_bits() + 1);
        }
        candidates.push(r);
    }
    let engine = engine();
    let quarter = r#"{"type": "symmetric", "angle": 90}"#;
    for r in candidates {
        let model = publish(
            &engine,
            &[
                &frustum("xy", r),
                &turned("rrrrrrrr", "revolve", None, "ssssssss", "y_axis", quarter),
            ],
        );
        match outcome(&model, "rrrrrrrr") {
            Ok(got) => {
                super::close::assert_close(&format!("r = {r}"), got, frustum_by_hand(r) / 4.0, 1e-9)
            }
            Err(error) => assert_eq!(error.parameter(), Some("axis"), "{r}: {error:?}"),
        }
    }
}

#[test]
fn a_frustum_on_a_box_s_face_is_refused_within_the_rule_and_built_past_it() {
    // The frustum on the top of a 10 mm cube (b0000001.box.Face6, `+x`: x = +X, y = +Y, on
    // z = 10), turned about the sketch's y axis with no base: 5.0009 (8.1e-8) refused,
    // 5.0011 (1.21e-7) built, π·5·(25 + 5r + r²)/3.
    let top = r#"{"face": "b0000001.box.Face6", "x": "+x", "reversed": false}"#;
    let cube = box_at("b0000001", [0.0, 0.0, 0.0], 10.0, 10.0, 10.0);
    let engine = engine();
    let on_top =
        |r: f64| frustum("xy", r).replace(r#""plane": "xy""#, &format!(r#""plane": {top}"#));
    let model = publish(
        &engine,
        &[
            &cube,
            &on_top(5.0009),
            &turned("rrrrrrrr", "revolve", None, "ssssssss", "y_axis", TURN),
        ],
    );
    assert_eq!(failed(&model, "rrrrrrrr").elements(), ["na000002"]);
    let model = publish(
        &engine,
        &[
            &cube,
            &on_top(5.0011),
            &turned("rrrrrrrr", "revolve", None, "ssssssss", "y_axis", TURN),
        ],
    );
    super::close::assert_close(
        "on the face",
        volume(&model, "rrrrrrrr"),
        frustum_by_hand(5.0011),
        1e-9,
    );
}

#[test]
fn a_kilometre_frustum_is_refused_within_the_rule_and_built_right_past_it() {
    // (0, 0), (5, 0), (r, 1e6), (0, 1e6) about the y axis: the side 1e6 along, its length
    // less that (r − 5)²/2e6 to first order: 0.4 across, 8e-8, refused; 0.5 across,
    // 1.25e-7, built, π·1e6·(25 + 5r + r²)/3.
    let engine = engine();
    let km = |r: f64| {
        polygon(
            "ssssssss",
            "xy",
            &[[0.0, 0.0], [5.0, 0.0], [r, 1e6], [0.0, 1e6]],
        )
    };
    let model = publish(
        &engine,
        &[
            &km(5.4),
            &turned("rrrrrrrr", "revolve", None, "ssssssss", "y_axis", TURN),
        ],
    );
    assert_eq!(failed(&model, "rrrrrrrr").elements(), ["na000002"]);
    let model = publish(
        &engine,
        &[
            &km(5.5),
            &turned("rrrrrrrr", "revolve", None, "ssssssss", "y_axis", TURN),
        ],
    );
    super::close::assert_close(
        "the kilometre frustum",
        volume(&model, "rrrrrrrr"),
        PI * 1e6 * (25.0 + 5.0 * 5.5 + 5.5 * 5.5) / 3.0,
        1e-9,
    );
}

#[test]
fn a_side_rising_under_the_tolerance_is_built_as_the_plane_occt_makes_of_it() {
    // Fable for the maintainer, 2026-12-17 (the maintainer's veto open): a side rising 1e-7
    // or less along the axis isn't refused, as the cylinder's line is, but built as OCCT's
    // `GetType` makes it: a plane at the height of the side's first point as the profile
    // walks it (docs/ports/sketch-features.md, *A line nearly square to the axis*). A disc
    // r = 5, t = 1e-3 thick, its top side from the rim to the axis rising or falling
    // h = 5e-8, a whole turn about the y axis. By hand, the true solid is the cylinder
    // π r² t and, over it, a cone π r² h / 3 (the top rising to the axis) or a cylinder of
    // height h less that cone, 2 π r² h / 3 (the top falling to it).
    // The core walks every outer loop counter-clockwise, whatever order the file gives its
    // corners, so on the +x side the top is walked from the rim and on the −x side from the
    // axis. With the plane at y_p and the wall up to H, the faces meet only to within h, and
    // the divergence theorem gives the measure π r² (y_p + 2H) / 3:
    //   - Rising, walked from the rim: y_p = H = t, the cylinder π r² t, the cone short.
    //   - Rising, mirrored onto −x (its corners clockwise in the file), walked from the
    //     axis: y_p = t + h, H = t, π r² t + π r² h / 3, right.
    //   - Falling, walked from the rim: y_p = H = t + h, the cylinder π r² (t + h), a cone
    //     over the true π r² t + 2π r² h / 3.
    // The cone, 1.309e-6 mm³, is 1.7e-5 of the disc, so each is told from the others far
    // beyond the 1e-9 the measure is held to.
    let (r, t, h) = (5.0_f64, 1e-3_f64, 5e-8_f64);
    let cylinder = PI * r * r * t;
    let cone = PI * r * r * h / 3.0;
    let engine = engine();
    for (what, corners, measured) in [
        (
            "rising, walked from the rim",
            [[0.0, 0.0], [r, 0.0], [r, t], [0.0, t + h]],
            cylinder,
        ),
        (
            "rising, mirrored, walked from the axis",
            [[0.0, 0.0], [-r, 0.0], [-r, t], [0.0, t + h]],
            cylinder + cone,
        ),
        (
            "falling, walked from the rim",
            [[0.0, 0.0], [r, 0.0], [r, t + h], [0.0, t]],
            PI * r * r * (t + h),
        ),
    ] {
        let model = publish(
            &engine,
            &[
                &with_axis(r#""xy""#, &corners, [0.0, 0.0], [0.0, 10.0]),
                &turned("rrrrrrrr", "revolve", None, "ssssssss", "nz000001", TURN),
            ],
        );
        // Built, not refused: the near-square side is no slender line.
        super::close::assert_close(what, volume(&model, "rrrrrrrr"), measured, 1e-9);
    }
    // The hand values against the frustum sum, which gives the true solid: the cone short,
    // exact, and the cone over.
    super::close::assert_close(
        "rising, true",
        turned_by_hand(
            &[[0.0, 0.0], [r, 0.0], [r, t], [0.0, t + h]],
            [0.0, 0.0],
            [0.0, 10.0],
        ),
        cylinder + cone,
        1e-12,
    );
    super::close::assert_close(
        "falling, true",
        turned_by_hand(
            &[[0.0, 0.0], [r, 0.0], [r, t + h], [0.0, t]],
            [0.0, 0.0],
            [0.0, 10.0],
        ),
        cylinder + 2.0 * cone,
        1e-12,
    );
}
