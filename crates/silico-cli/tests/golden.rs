//! M2's first exit test: the golden models (`tests/golden/`, protected) save and rebuild
//! byte-identically on every platform. Each is a document in canonical form with its
//! fingerprints, recorded on the Mac. On whatever machine this runs (the Mac, and CI's
//! Linux runner), `silico check` finds nothing wrong with it, so every feature rebuilds to
//! the measures stored with it; `silico fmt --check` finds it canonical; and `silico fmt`
//! leaves its bytes as they are. The fingerprints' volumes were checked by hand when the
//! models were recorded: a chamfer of three edges, a fillet of an edge between a chamfer and
//! a side, an inside corner's fillet, holes' rims, a pointed cone's bore, and M3.6's plate
//! padded from a sketch, two holes pocketed through it, a boss revolved onto it, and a
//! fillet of the pad's front top edge by name (each feature's volume held to its hand-worked
//! value below). The plate's holes are each their own size, so a fillet of the wrong rim
//! measures otherwise; the chamfered box's vertical edges are alike, so which of them its
//! fillet takes is held by silico-kernel's tests/references.rs, not here.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
#[path = "common/run.rs"]
mod run;

use std::process::{Command, Output, Stdio};

use silico_core::document::FeatureId;
use silico_core::pool::KernelPool;
use silico_core::recompute::{Recompute, RunOutcome};
use silico_core::sketch::SketchWorker;

/// The golden models, by file name.
const MODELS: [&str; 7] = [
    "chamfered-box.silico",
    "example.silico",
    "fused-boxes.silico",
    "parameters.silico",
    "plate-with-boss.silico",
    "plate-with-holes.silico",
    "pointed-cone.silico",
];

fn golden() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden")
}

/// A directory of its own for one model, removed after.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("golden-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `silico ARGS FILE`, with the kernel and sketch workers beside it and the cache in
/// `scratch`.
fn silico(scratch: &Scratch, args: &[&str], file: &Path) -> Output {
    let exe = Path::new(env!("CARGO_BIN_EXE_silico"));
    let worker = exe.with_file_name("silico-kernel-worker");
    let sketches = exe.with_file_name("silico-sketch-worker");
    for worker in [&worker, &sketches] {
        assert!(
            worker.exists(),
            "{} isn't built: build the workspace (pixi run test does)",
            worker.display()
        );
    }
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .arg(file)
        .env("SILICO_KERNEL_WORKER", &worker)
        .env("SILICO_SKETCH_WORKER", &sketches)
        .env("XDG_CACHE_HOME", scratch.0.join("cache-home"))
        .env_remove("SILICO_LOG")
        .stdin(Stdio::null());
    run::output(cmd)
}

#[test]
fn every_golden_model_is_listed_here() {
    // A model added to tests/golden/ is checked only once it's listed.
    // (Not a dotfile: a `.silico-cache/` a run of silico on a model in place leaves, or
    // Finder's `.DS_Store`, both ignored by git.)
    let mut found: Vec<String> = std::fs::read_dir(golden())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with('.'))
        .collect();
    found.sort();
    assert_eq!(found, MODELS);
}

#[test]
fn every_golden_model_rebuilds_to_its_fingerprints_and_formats_to_its_own_bytes() {
    for model in MODELS {
        let scratch = Scratch::new(model.trim_end_matches(".silico"));
        let committed = std::fs::read(golden().join(model)).unwrap();
        let file = scratch.0.join(model);
        std::fs::write(&file, &committed).unwrap();
        // Every feature builds, to the measures stored with it: no failure, no drift.
        let checked = silico(&scratch, &["check"], &file);
        assert_eq!(
            checked.status.code(),
            Some(0),
            "{model}: {}{}",
            String::from_utf8_lossy(&checked.stdout),
            String::from_utf8_lossy(&checked.stderr)
        );
        // Canonical, fingerprints and all.
        let canonical = silico(&scratch, &["fmt", "--check"], &file);
        assert_eq!(
            canonical.status.code(),
            Some(0),
            "{model}: {}",
            String::from_utf8_lossy(&canonical.stderr)
        );
        // And a save leaves it as it is: `fmt` exits clean and writes nothing over it.
        let saved = silico(&scratch, &["fmt"], &file);
        assert_eq!(
            saved.status.code(),
            Some(0),
            "{model}: {}",
            String::from_utf8_lossy(&saved.stderr)
        );
        assert!(
            std::fs::read(&file).unwrap() == committed,
            "{model}: a save changed its bytes"
        );
    }
}

#[test]
fn the_document_saved_under_naming_scheme_5_rebuilds_with_every_name_finding_its_edge() {
    // silico-core's tests/contract/naming-scheme-5.silico (M4.0, protected): saved by `silico
    // fmt` under scheme 5. On the real kernel every name finds its edge (a name that finds
    // none is a `reference_broken` problem) and every feature rebuilds to its fingerprint,
    // whose volumes are worked by hand: the block 40 x 20 x 10 = 8000; the pin
    // pi 2.5^2 12 = 235.619449; the cut 8000 - pi 2.5^2 10 = 7803.650459; the tab
    // 10 x 10 x 5 = 500. A later scheme's migration is held to this file.
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../silico-core/tests/contract/naming-scheme-5.silico");
    let committed = std::fs::read_to_string(&fixture).unwrap();
    for (volume, at) in [
        ("8000", "\"volume\": 8000,"),
        ("235.619449", "\"volume\": 235.619449,"),
        ("7803.650459", "\"volume\": 7803.650459,"),
        ("500", "\"volume\": 500,"),
    ] {
        assert!(committed.contains(at), "no volume {volume}");
    }
    let scratch = Scratch::new("naming-scheme-5");
    let file = scratch.0.join("naming-scheme-5.silico");
    std::fs::write(&file, &committed).unwrap();
    let checked = silico(&scratch, &["check", "--json"], &file);
    let out = String::from_utf8_lossy(&checked.stdout);
    assert_eq!(
        checked.status.code(),
        Some(0),
        "{out}{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    assert!(
        out.contains(r#""ok":true"#) && out.contains(r#""total":0"#),
        "{out}"
    );
    // Read under scheme 7, a strict superset of 5 (N10, N11), it isn't in canonical form
    // until one `fmt` writes its `naming` line as 7, the only line that changes (M6.10).
    let canonical = silico(&scratch, &["fmt", "--check"], &file);
    assert_eq!(
        canonical.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&canonical.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&canonical.stderr),
        format!(
            "{}: not in canonical form; `silico fmt` would rewrite it\n",
            file.display()
        )
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), committed);
    let line = "\n  \"naming\": 5,\n";
    assert_eq!(committed.matches(line).count(), 1);
    let saved = silico(&scratch, &["fmt"], &file);
    assert_eq!(
        saved.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&saved.stderr)
    );
    // No fingerprint or solve written: every feature rebuilt to the one stored.
    assert!(
        saved.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&saved.stderr)
    );
    let ten = committed.replacen(line, "\n  \"naming\": 11,\n", 1);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), ten);
    let again = silico(&scratch, &["fmt", "--check"], &file);
    assert_eq!(again.status.code(), Some(0));
    let rechecked = silico(&scratch, &["check", "--json"], &file);
    assert_eq!(rechecked.status.code(), Some(0));
    std::fs::write(&file, &committed).unwrap();

    // And the check can fail: a rim named from the block's side at x = 0, which the pin
    // never meets, finds no edge.
    let wrong = committed.replacen(
        "m3tq8v0z.cut.Edge(G k7f2qx3m.box.Face6, G a91cw0de.cylinder.Face1)",
        "m3tq8v0z.cut.Edge(G k7f2qx3m.box.Face1, G a91cw0de.cylinder.Face1)",
        1,
    );
    assert_ne!(wrong, committed);
    std::fs::write(&file, &wrong).unwrap();
    let broken = silico(&scratch, &["check", "--json"], &file);
    let out = String::from_utf8_lossy(&broken.stdout);
    assert_eq!(broken.status.code(), Some(1), "{out}");
    assert!(
        out.contains(r#""code":"reference_broken""#) && out.contains(r#""feature":"f0000001""#),
        "{out}"
    );
}

#[test]
fn the_document_saved_under_naming_scheme_6_rebuilds_with_every_name_finding_its_edge() {
    // silico-core's tests/contract/naming-scheme-6.silico (M6.4, protected): saved by `silico
    // fmt` under scheme 6. On the real kernel every name finds its edge and every feature
    // rebuilds to its fingerprint, whose volumes and centres are worked by hand (the notes
    // and below). Each fillet, r 2 along a straight convex edge 10 long whose ends meet
    // faces square to it, removes (1 - pi/4) 2^2 10 = 40 - 10 pi, its cross-section's
    // centroid d = 2 (5/6 - pi/4) / (1 - pi/4) = 0.446736 in from the edge each way:
    // - the strip 100 x 20 x 5 with 10 x 10 tabs 10 above it at x = 5, 55, 80 (instance 1
    //   skipped): 13000; C2's top edge at x = 65 filleted: 12991.415927, its centre
    //   ((500000 + 1000 (10 + 60 + 85)) - (40 - 10 pi) (65 - d), ..., (25000 + 30000)
    //   - (40 - 10 pi) (15 - d)) / 12991.415927 = (50.375253, 10, 4.223949);
    // - the plate 100 x 60 x 5 with posts at x = 5, 45, 85, y = 5, 30: 36000; C2,1's top
    //   edge at x = 95: 35991.415927, centred (49.989374, 28.748509, 3.747423);
    // - the disc r 30 5 thick with four 6 x 6 lugs 10 above it: 4500 pi + 1440 =
    //   15577.166941;
    // - the bar 100 x 20 x 5 with a block at x = 30 to 40 and its mirror in yz: 12000; the
    //   mirror's C1 top edge at x = -40: 11991.415927, centred (0.028314, 10, 3.742266);
    // - the base 40 x 20 x 5 with 6 x 10 ribs at x = 5 and 20, 5200, mirrored whole in yz:
    //   10400; S1's copy of C1's rib's edge at x = -26: 10391.415927, centred
    //   (0.021109, 10, 4.222242).
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../silico-core/tests/contract/naming-scheme-6.silico");
    let committed = std::fs::read_to_string(&fixture).unwrap();
    for at in [
        r#""volume": 13000, "#,
        r#""volume": 12991.415927, "area": 6389.699112, "center": [50.375253, 10, 4.223949]"#,
        r#""volume": 36000, "#,
        r#""volume": 35991.415927, "area": 15989.699112, "center": [49.989374, 28.748509, 3.747423]"#,
        r#""volume": 15577.166941, "#,
        r#""volume": 12000, "#,
        r#""volume": 11991.415927, "area": 5989.699112, "center": [0.028314, 10, 3.742266]"#,
        r#""volume": 10400, "#,
        r#""volume": 10391.415927, "area": 5469.699112, "center": [0.021109, 10, 4.222242]"#,
    ] {
        assert!(committed.contains(at), "no {at}");
    }
    let scratch = Scratch::new("naming-scheme-6");
    let file = scratch.0.join("naming-scheme-6.silico");
    std::fs::write(&file, &committed).unwrap();
    let checked = silico(&scratch, &["check", "--json"], &file);
    let out = String::from_utf8_lossy(&checked.stdout);
    assert_eq!(
        checked.status.code(),
        Some(0),
        "{out}{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    assert!(
        out.contains(r#""ok":true"#) && out.contains(r#""total":0"#),
        "{out}"
    );
    // Saved under 6 and read under 11, a strict superset of 6 (N11 to N15), it isn't in
    // canonical form until one `fmt` writes its `naming` line as 11, the only line that changes: every
    // feature rebuilt to the fingerprint stored (M6.10).
    let canonical = silico(&scratch, &["fmt", "--check"], &file);
    assert_eq!(
        canonical.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&canonical.stderr)
    );
    let saved = silico(&scratch, &["fmt"], &file);
    assert_eq!(saved.status.code(), Some(0));
    assert!(
        saved.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&saved.stderr)
    );
    let line = "\n  \"naming\": 6,\n";
    assert_eq!(committed.matches(line).count(), 1);
    let ten = committed.replacen(line, "\n  \"naming\": 11,\n", 1);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), ten);
    let again = silico(&scratch, &["fmt", "--check"], &file);
    assert_eq!(again.status.code(), Some(0));
    std::fs::write(&file, &committed).unwrap();

    // And the check can fail: the skipped instance's edge, C1, and the second rib's copy
    // in a pattern of two, C2, name nothing, each a `reference_broken` of its fillet.
    for (from, to, feature) in [
        (
            "(C2 p0000002.pad.Edge(G s0000002.sketch.Edge.na000002))",
            "(C1 p0000002.pad.Edge(G s0000002.sketch.Edge.na000002))",
            "f0000001",
        ),
        (
            "(S1 t0000004.linear_pattern.Edge(C1 p0000010",
            "(S1 t0000004.linear_pattern.Edge(C2 p0000010",
            "f0000004",
        ),
    ] {
        let wrong = committed.replacen(from, to, 1);
        assert_ne!(wrong, committed);
        std::fs::write(&file, &wrong).unwrap();
        let broken = silico(&scratch, &["check", "--json"], &file);
        let out = String::from_utf8_lossy(&broken.stdout);
        assert_eq!(broken.status.code(), Some(1), "{out}");
        assert!(
            out.contains(r#""code":"reference_broken""#)
                && out.contains(&format!(r#""feature":"{feature}""#))
                && out.contains(r#""total":1"#),
            "{out}"
        );
    }
}

#[test]
fn the_document_saved_under_naming_scheme_7_rebuilds_with_every_name_finding_its_element() {
    // silico-core's tests/contract/naming-scheme-7.silico (M6.10, protected): saved by
    // `silico fmt` under scheme 7. On the real kernel every name finds its element and every
    // feature rebuilds to its fingerprint, whose volumes and centres are worked by hand (the
    // notes and below):
    // - a 20 mm cube, its top removed, 2 inward: 8000 - 16 x 16 x 18 = 3392, centred at z =
    //   (80000 - 4608 x 11) / 3392 = 8.641509, area 2000 + 1408 + 144 = 3552;
    // - the inside's corner edge at (18, 2), named from its two offset faces, rounded r 1:
    //   + (1 - pi/4) 18 = 3395.862833, the section's centroid d = (5/6 - pi/4)/(1 - pi/4) in
    //   from each wall, so centred ((3392 x 10 + 3.862833 (18 - d)) / 3395.862833, ...) =
    //   (10.008846, 9.991154, 8.644192), area 3552 - 36 + 9 pi = 3544.274334;
    // - the whole solid mirrored about the rim, by the rim's name (the top's, N7): twice it,
    //   6791.725666, centred at z = 20;
    // - a second cube, its top removed, 2 outward with the arc join: 4000 + 496 pi/3 =
    //   4519.409985.
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../silico-core/tests/contract/naming-scheme-7.silico");
    let committed = std::fs::read_to_string(&fixture).unwrap();
    assert_eq!(committed.matches("\n  \"naming\": 7,\n").count(), 1);
    for at in [
        r#""volume": 3392, "area": 3552, "center": [10, 10, 8.641509]"#,
        r#""volume": 3395.862833, "area": 3544.274334, "center": [10.008846, 9.991154, 8.644192]"#,
        r#""volume": 6791.725666, "#,
        r#""center": [10.008846, 9.991154, 20]"#,
        r#""volume": 4519.409985, "#,
    ] {
        assert!(committed.contains(at), "no {at}");
    }
    let scratch = Scratch::new("naming-scheme-7");
    let file = scratch.0.join("naming-scheme-7.silico");
    std::fs::write(&file, &committed).unwrap();
    let checked = silico(&scratch, &["check", "--json"], &file);
    let out = String::from_utf8_lossy(&checked.stdout);
    assert_eq!(
        checked.status.code(),
        Some(0),
        "{out}{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    assert!(
        out.contains(r#""ok":true"#) && out.contains(r#""total":0"#),
        "{out}"
    );
    // Saved under 7 and read under 11, a strict superset of 7 (N12 to N15), it isn't in
    // canonical form until one `fmt` writes its `naming` line as 11, the only line that changes: every
    // feature rebuilt to the fingerprint stored (M6.12).
    let canonical = silico(&scratch, &["fmt", "--check"], &file);
    assert_eq!(
        canonical.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&canonical.stderr)
    );
    let saved = silico(&scratch, &["fmt"], &file);
    assert_eq!(saved.status.code(), Some(0));
    assert!(
        saved.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&saved.stderr)
    );
    let line = "\n  \"naming\": 7,\n";
    let ten = committed.replacen(line, "\n  \"naming\": 11,\n", 1);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), ten);
    let again = silico(&scratch, &["fmt", "--check"], &file);
    assert_eq!(again.status.code(), Some(0));
    std::fs::write(&file, &committed).unwrap();

    // And the check can fail: the inside's edge between two walls that never meet, and a
    // region the second box's profile hasn't, name nothing, each a `reference_broken` of
    // its feature.
    for (from, to, feature) in [
        (
            "h0000001.shell.Face(G p0000001.pad.Face(G s0000001.sketch.Edge.na000002)))",
            "h0000001.shell.Face(G p0000001.pad.Face(G s0000001.sketch.Edge.na000003)))",
            "f0000001",
        ),
        (
            "\"p0000002.pad.Face(G s0000002.sketch.Face1)\"\n",
            "\"p0000002.pad.Face(G s0000002.sketch.Edge.na000009)\"\n",
            "h0000002",
        ),
    ] {
        let wrong = committed.replacen(from, to, 1);
        assert_ne!(wrong, committed);
        std::fs::write(&file, &wrong).unwrap();
        let broken = silico(&scratch, &["check", "--json"], &file);
        let out = String::from_utf8_lossy(&broken.stdout);
        assert_eq!(broken.status.code(), Some(1), "{out}");
        assert!(
            out.contains(r#""code":"reference_broken""#)
                && out.contains(&format!(r#""feature":"{feature}""#))
                && out.contains(r#""total":1"#),
            "{out}"
        );
    }
}

#[test]
fn a_golden_model_saved_before_naming_was_recorded_is_checked_clean_and_formatted_to_its_bytes() {
    // M4.0: a document saved before the header recorded its naming scheme reads as scheme
    // 5. `check` finds nothing wrong with it (as with any layout that isn't canonical);
    // `fmt --check` says `fmt` would rewrite it; `fmt` writes exactly the committed model,
    // its one new line `"naming": 11` (the scheme every save writes, the sweep's), and nothing else;
    // and then leaves it as it is.
    for model in ["chamfered-box.silico", "plate-with-boss.silico"] {
        let scratch = Scratch::new(&format!(
            "before-naming-{}",
            model.trim_end_matches(".silico")
        ));
        let committed = std::fs::read_to_string(golden().join(model)).unwrap();
        let line = "  \"naming\": 11,\n";
        assert_eq!(committed.matches(line).count(), 1, "{model}");
        let before = committed.replacen(line, "", 1);
        let file = scratch.0.join(model);
        std::fs::write(&file, &before).unwrap();
        let checked = silico(&scratch, &["check"], &file);
        assert_eq!(
            checked.status.code(),
            Some(0),
            "{model}: {}",
            String::from_utf8_lossy(&checked.stderr)
        );
        assert!(checked.stderr.is_empty(), "{model}");
        let dry = silico(&scratch, &["fmt", "--check"], &file);
        assert_eq!(dry.status.code(), Some(1), "{model}");
        assert_eq!(
            String::from_utf8_lossy(&dry.stderr),
            format!(
                "{}: not in canonical form; `silico fmt` would rewrite it\n",
                file.display()
            ),
            "{model}"
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before, "{model}");
        let saved = silico(&scratch, &["fmt"], &file);
        assert_eq!(
            saved.status.code(),
            Some(0),
            "{model}: {}",
            String::from_utf8_lossy(&saved.stderr)
        );
        // No fingerprint or solve written: the field is all that changed.
        assert!(
            saved.stderr.is_empty(),
            "{model}: {}",
            String::from_utf8_lossy(&saved.stderr)
        );
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            committed,
            "{model}"
        );
        let again = silico(&scratch, &["fmt", "--check"], &file);
        assert_eq!(again.status.code(), Some(0), "{model}");
        let again = silico(&scratch, &["fmt"], &file);
        assert_eq!(again.status.code(), Some(0), "{model}");
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            committed,
            "{model}"
        );
    }
}

#[test]
fn the_plate_with_a_boss_measures_what_its_features_make_by_hand() {
    // M3.6's golden model (docs/design/m3.6-sketch-features.md, S10): the 60 × 30 rectangle
    // about the origin padded 8 (14400); holes of radii 3 and 4 pocketed through it, up from
    // its bottom (π (9 + 16) 8 = 200π less); the 5 × 6 rectangle on XZ from (0, 8) turned
    // whole about the sketch's y axis, a boss of radius 5 and height 6 on its top (150π
    // more); and a fillet of radius 1 of the top edge over the plate's front side, 60 long
    // between two square ends, by its name `p0000001.pad.Edge(G
    // s0000001.sketch.Edge.na000001)` ((1 − π/4) × 60 less). Each fingerprint's volume
    // (written to 6 decimals) is the formula's.
    use std::f64::consts::PI;
    let text = std::fs::read_to_string(golden().join("plate-with-boss.silico")).unwrap();
    let document = silico_core::document::read(text.as_bytes()).unwrap();
    let volume = |feature: &str| {
        document
            .features
            .iter()
            .find(|f| f.id.as_str() == feature)
            .and_then(|f| f.fingerprint.as_ref())
            .map(|f| f.volume.to_string().parse::<f64>().unwrap())
            .unwrap()
    };
    for (feature, want) in [
        ("p0000001", 14400.0),
        ("q0000001", 14400.0 - 200.0 * PI),
        ("r0000001", 14400.0 - 50.0 * PI),
        ("f0000001", 14400.0 - 50.0 * PI - (1.0 - PI / 4.0) * 60.0),
    ] {
        assert!(
            (volume(feature) - want).abs() <= 5e-7,
            "{feature}: {} against {want}",
            volume(feature)
        );
    }
    assert!(text.contains("\"p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)\""));
}

#[test]
fn the_golden_models_centres_are_where_their_material_is_by_hand() {
    // Every fingerprint's centre of mass in the seven goldens, all 27, worked by hand from each
    // model's construction and held to the nanometre the file writes (Fable's derivation, M5's
    // milestone review, 2026-11-27). A part is its volume and its centroid; a feature's
    // centre is the volume-weighted mean of what it adds and takes away (`comb`). A fillet of
    // radius r along a straight edge between two faces at right angles adds or takes the sliver of the
    // square r × r less the quarter disc: area A r² with A = 1 − π/4, its centroid K r from the
    // corner along each face, K = (5/6 − π/4) / A; round a rim of radius ρ₀ its centroid runs
    // round ρ = ρ₀ ± K r, so it's 2π ρ A r² by Pappus.
    use std::f64::consts::PI;
    type Part = (f64, [f64; 3]);
    fn comb(parts: &[Part]) -> Part {
        let volume: f64 = parts.iter().map(|(v, _)| v).sum();
        let at = |i: usize| parts.iter().map(|(v, c)| v * c[i]).sum::<f64>() / volume;
        (volume, [at(0), at(1), at(2)])
    }
    let a = 1.0 - PI / 4.0;
    let k = (5.0 / 6.0 - PI / 4.0) / a;

    // example: a block 40 × 20 × 10, a pin r 2.5 through it, 12 long, at (20, 10), cut.
    let block = (8000.0, [20.0, 10.0, 5.0]);
    let pin = (PI * 6.25 * 12.0, [20.0, 10.0, 5.0]);
    let pinned = comb(&[block, (-PI * 6.25 * 10.0, [20.0, 10.0, 5.0])]);

    // fused-boxes: a 10 mm cube, a 10 × 10 × 5 step beside it, fused; the inside corner along
    // y at x 10, z 5 filleted r 1, adding its sliver into +x, +z.
    let cube = (1000.0, [5.0, 5.0, 5.0]);
    let step = (500.0, [15.0, 5.0, 2.5]);
    let fused = comb(&[cube, step]);
    let rounded = comb(&[fused, (a * 10.0, [10.0 + k, 5.0, 5.0 + k])]);

    // chamfered-box: the cube's vertical edges at (0, 0), (10, 0), and (10, 10) chamfered 1,
    // each taking a prism of a right triangle of legs 1, area 1/2, centroid 1/3 from the
    // corner; then a fillet r 0.5 of the edge at (10, 9), between the side x = 10 and the
    // chamfer's face toward (9, 10), whose turn is 45°: it takes the kite (P, T1, C, T2) less
    // the circle's sector of 45°, the tangent points r tan(22.5°) from P, the circle's centre
    // r / cos(22.5°) from P along the bisector. (Its twin edge at (9, 10) would give
    // (4.976092, 5.023419), so this row pins which edge it took.)
    let third = 1.0 / 3.0;
    let chamfered = comb(&[
        cube,
        (-5.0, [third, third, 5.0]),
        (-5.0, [10.0 - third, third, 5.0]),
        (-5.0, [10.0 - third, 10.0 - third, 5.0]),
    ]);
    let filleted = {
        let r = 0.5;
        let turn = PI / 4.0;
        let reach = r * libm::tan(turn / 2.0);
        let p = [10.0, 9.0];
        let u1 = [0.0, -1.0];
        let u2 = [-0.5f64.sqrt(), 0.5f64.sqrt()];
        let t1 = [p[0] + reach * u1[0], p[1] + reach * u1[1]];
        let t2 = [p[0] + reach * u2[0], p[1] + reach * u2[1]];
        let sum = [u1[0] + u2[0], u1[1] + u2[1]];
        let length = libm::hypot(sum[0], sum[1]);
        let bisector = [sum[0] / length, sum[1] / length];
        let apart = r / libm::cos(turn / 2.0);
        let c = [p[0] + apart * bisector[0], p[1] + apart * bisector[1]];
        let kite = r * reach;
        let kite_at = [
            (p[0] + t1[0] + c[0]) / 6.0 + (p[0] + t2[0] + c[0]) / 6.0,
            (p[1] + t1[1] + c[1]) / 6.0 + (p[1] + t2[1] + c[1]) / 6.0,
        ];
        let sector = r * r * turn / 2.0;
        let toward = 4.0 * r * libm::sin(turn / 2.0) / (3.0 * turn);
        let sector_at = [c[0] - toward * bisector[0], c[1] - toward * bisector[1]];
        let taken = kite - sector;
        let at = |i: usize| (kite * kite_at[i] - sector * sector_at[i]) / taken;
        comb(&[chamfered, (-taken * 10.0, [at(0), at(1), 5.0])])
    };

    // pointed-cone: a cone r 5 to a point over 10; a pin r 1 from z −1 to 11; the bore, the
    // cone less the pin's cylinder to z 8 and its tip, a cone r 1 over 8 to 10; then the
    // bore's rim at ρ 1, z 0 filleted r 0.2, its sliver taken round ρ = 1 + K r.
    let cone = (PI * 25.0 * 10.0 / 3.0, [0.0, 0.0, 2.5]);
    let rod = (PI * 12.0, [0.0, 0.0, 5.0]);
    let bore = comb(&[
        cone,
        (-PI * 8.0, [0.0, 0.0, 4.0]),
        (-PI * 2.0 / 3.0, [0.0, 0.0, 8.5]),
    ]);
    let rim = {
        let r = 0.2;
        comb(&[
            bore,
            (-2.0 * PI * (1.0 + k * r) * a * r * r, [0.0, 0.0, k * r]),
        ])
    };

    // plate-with-holes: a plate 60 × 30 × 5; holes r 1.5 at (15, 15) through it, r 2 at
    // (30, 15) 3 deep from z 2 (the pin 4 long, at its middle z 4), r 2.5 at (45, 15)
    // through; the r 2 hole's rim at z 5 filleted r 0.5, round ρ = 2 + K r.
    let plate = (9000.0, [30.0, 15.0, 2.5]);
    let first = comb(&[plate, (-PI * 2.25 * 5.0, [15.0, 15.0, 2.5])]);
    let second = comb(&[first, (-PI * 4.0 * 3.0, [30.0, 15.0, 3.5])]);
    let third_hole = comb(&[second, (-PI * 6.25 * 5.0, [45.0, 15.0, 2.5])]);
    let holes_rim = {
        let r = 0.5;
        comb(&[
            third_hole,
            (
                -2.0 * PI * (2.0 + k * r) * a * r * r,
                [30.0, 15.0, 5.0 - k * r],
            ),
        ])
    };

    // plate-with-boss (M3.6, S10): the pad 60 × 30 × 8 about the origin; pockets r 3 at
    // (−15, 0) and r 4 at (15, 0) through it; the boss r 5, 6 high, on its top; the front top
    // edge (y −15, z 8, 60 long) filleted r 1, its sliver taken from the corner into +y, −z.
    let pad = (14400.0, [0.0, 0.0, 4.0]);
    let pocketed = comb(&[
        pad,
        (-PI * 9.0 * 8.0, [-15.0, 0.0, 4.0]),
        (-PI * 16.0 * 8.0, [15.0, 0.0, 4.0]),
    ]);
    let bossed = comb(&[pocketed, (PI * 25.0 * 6.0, [0.0, 0.0, 11.0])]);
    let edged = comb(&[bossed, (-a * 60.0, [0.0, -15.0 + k, 8.0 - k])]);

    let centre = |model: &str, feature: &str| {
        let text = std::fs::read_to_string(golden().join(model)).unwrap();
        let document = silico_core::document::read(text.as_bytes()).unwrap();
        document
            .features
            .iter()
            .find(|f| f.id.as_str() == feature)
            .and_then(|f| f.fingerprint.as_ref())
            .and_then(|f| f.center)
            .map(|c| c.map(silico_core::document::Length::nm))
            .unwrap_or_else(|| panic!("{model}: {feature} has no centre"))
    };
    let nm = |mm: f64| (mm * 1e6).round() as i64;
    let rows: [(&str, &str, Part); 27] = [
        ("example.silico", "k7f2qx3m", block),
        ("example.silico", "a91cw0de", pin),
        ("example.silico", "m3tq8v0z", pinned),
        ("fused-boxes.silico", "aaaaaaaa", cube),
        ("fused-boxes.silico", "bbbbbbbb", step),
        ("fused-boxes.silico", "rrrrrrrr", fused),
        ("fused-boxes.silico", "ffffffff", rounded),
        ("chamfered-box.silico", "aaaaaaaa", cube),
        ("chamfered-box.silico", "cccccccc", chamfered),
        ("chamfered-box.silico", "ffffffff", filleted),
        ("pointed-cone.silico", "kkkkkkkk", cone),
        ("pointed-cone.silico", "pppppppp", rod),
        ("pointed-cone.silico", "hhhhhhhh", bore),
        ("pointed-cone.silico", "ffffffff", rim),
        ("plate-with-holes.silico", "pppppppp", plate),
        (
            "plate-with-holes.silico",
            "y0000001",
            (PI * 2.25 * 7.0, [15.0, 15.0, 2.5]),
        ),
        ("plate-with-holes.silico", "c0000001", first),
        (
            "plate-with-holes.silico",
            "y0000002",
            (PI * 4.0 * 4.0, [30.0, 15.0, 4.0]),
        ),
        ("plate-with-holes.silico", "c0000002", second),
        (
            "plate-with-holes.silico",
            "y0000003",
            (PI * 6.25 * 7.0, [45.0, 15.0, 2.5]),
        ),
        ("plate-with-holes.silico", "c0000003", third_hole),
        ("plate-with-holes.silico", "f0000001", holes_rim),
        ("plate-with-boss.silico", "p0000001", pad),
        ("plate-with-boss.silico", "q0000001", pocketed),
        ("plate-with-boss.silico", "r0000001", bossed),
        ("plate-with-boss.silico", "f0000001", edged),
        // parameters: a plate 60 × 40 × 5 from the origin.
        (
            "parameters.silico",
            "p0000001",
            (12000.0, [30.0, 20.0, 2.5]),
        ),
    ];
    for (model, feature, (_, want)) in rows {
        assert_eq!(centre(model, feature), want.map(nm), "{model}: {feature}");
    }
    // Every fingerprint the goldens hold has its row, and no row is another's twice.
    let fingerprinted: std::collections::BTreeSet<(&str, String)> = MODELS
        .iter()
        .flat_map(|model| {
            let text = std::fs::read_to_string(golden().join(model)).unwrap();
            let document = silico_core::document::read(text.as_bytes()).unwrap();
            document
                .features
                .iter()
                .filter(|f| f.fingerprint.is_some())
                .map(|f| (*model, f.id.as_str().to_owned()))
                .collect::<Vec<_>>()
        })
        .collect();
    let held: std::collections::BTreeSet<(&str, String)> = rows
        .iter()
        .map(|(model, feature, _)| (*model, (*feature).to_owned()))
        .collect();
    assert_eq!(held.len(), rows.len(), "a row is listed twice");
    assert_eq!(held, fingerprinted);
}

/// `text` with every fingerprint's centre taken out (`"center": [x, y, z], `), as Silico
/// wrote fingerprints before #389; a circle's centre, a point's ID, is left.
fn without_centres(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(r#""center": ["#) {
        out.push_str(&rest[..at]);
        let after = &rest[at..];
        let end = after.find("], ").unwrap() + "], ".len();
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

/// The `warning: CODE:` lines `stderr` says, by code.
fn warned(stderr: &str, code: &str) -> usize {
    stderr
        .lines()
        .filter(|line| line.contains(&format!(": warning: {code}: ")))
        .count()
}

#[test]
fn a_golden_model_saved_before_fingerprints_held_centres_checks_clean_and_formats_to_its_bytes() {
    // Fable's decision of 2026-11-09: a fingerprint stored before #389 holds its box and no
    // centre. `check` compares nothing on a centre it never recorded, so every feature
    // checks clean (exit 0, no drift), and warns `fingerprint_incomplete` once for each
    // fingerprint the model holds; `fmt` writes exactly the committed model, its centres
    // back in; and then nothing warns.
    for model in MODELS {
        let scratch = Scratch::new(&format!(
            "before-centres-{}",
            model.trim_end_matches(".silico")
        ));
        let committed = std::fs::read_to_string(golden().join(model)).unwrap();
        let centres = committed.matches(r#""center": ["#).count();
        assert!(centres > 0, "{model}");
        let before = without_centres(&committed);
        assert!(!before.contains(r#""center": ["#), "{model}");
        let file = scratch.0.join(model);
        std::fs::write(&file, &before).unwrap();
        let checked = silico(&scratch, &["check"], &file);
        let said = String::from_utf8_lossy(&checked.stderr).into_owned();
        assert_eq!(checked.status.code(), Some(0), "{model}: {said}");
        assert_eq!(
            warned(&said, "fingerprint_incomplete"),
            centres,
            "{model}: {said}"
        );
        assert_eq!(
            said.lines().count(),
            centres,
            "{model}: nothing else said: {said}"
        );
        let saved = silico(&scratch, &["fmt"], &file);
        assert_eq!(
            saved.status.code(),
            Some(0),
            "{model}: {}",
            String::from_utf8_lossy(&saved.stderr)
        );
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            committed,
            "{model}"
        );
        let again = silico(&scratch, &["check"], &file);
        assert_eq!(again.status.code(), Some(0), "{model}");
        assert!(
            again.stderr.is_empty(),
            "{model}: {}",
            String::from_utf8_lossy(&again.stderr)
        );
    }
}

#[test]
fn m4s_live_bracket_saved_before_centres_checks_with_no_error_and_a_warning_a_feature() {
    // Main's (2026-11-09): M4's live bracket, as recorded (docs/walkthrough/m4-live,
    // saved 2026-10-29, before #389), opened all-red before Fable's decision, each feature
    // drifting on `center none → [x, y, z]`. Now: no error, and one
    // `fingerprint_incomplete` for each of its six fingerprints; formatted (in a copy, the
    // record kept as it is), each centre written and nothing warns.
    let recorded =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/walkthrough/m4-live/bracket.silico");
    let text = std::fs::read_to_string(&recorded).unwrap();
    let fingerprints = text.matches(r#""fingerprint": {"#).count();
    assert_eq!(fingerprints, 6);
    assert!(
        !text.contains(r#""center": ["#),
        "the recorded bracket holds no centre"
    );
    let scratch = Scratch::new("m4-live-bracket");
    let file = scratch.0.join("bracket.silico");
    std::fs::write(&file, &text).unwrap();
    let checked = silico(&scratch, &["check"], &file);
    let said = String::from_utf8_lossy(&checked.stderr).into_owned();
    assert_eq!(checked.status.code(), Some(0), "{said}");
    // Each line said a warning of the new code: no error, no drift.
    assert!(
        said.lines()
            .all(|line| line.contains(": warning: fingerprint_incomplete: ")),
        "{said}"
    );
    assert_eq!(
        warned(&said, "fingerprint_incomplete"),
        fingerprints,
        "{said}"
    );
    assert_eq!(
        said.lines().count(),
        fingerprints,
        "nothing else said: {said}"
    );
    let saved = silico(&scratch, &["fmt"], &file);
    assert_eq!(
        saved.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&saved.stderr)
    );
    let formatted = std::fs::read_to_string(&file).unwrap();
    assert_eq!(formatted.matches(r#""center": ["#).count(), fingerprints);
    // The centres it wrote, by hand, to the nanometre: the base leg 60 × 40 × 5 at its
    // middle, (30, 20, 2.5); the upright 5 × 40 × 50, (2.5, 20, 25); and their fuse, the
    // two less the 5 × 40 × 5 block they share at (2.5, 20, 2.5), so x = (12000 · 30 +
    // 10000 · 2.5 − 1000 · 2.5) / 21000 = 382500 / 21000 and z = (12000 · 2.5 + 10000 · 25
    // − 1000 · 2.5) / 21000 = 277500 / 21000, y 20.
    let document = silico_core::document::read(formatted.as_bytes()).unwrap();
    let centre = |feature: &str| {
        document
            .features
            .iter()
            .find(|f| f.id.as_str() == feature)
            .and_then(|f| f.fingerprint.as_ref())
            .and_then(|f| f.center)
            .map(|c| c.map(silico_core::document::Length::nm))
            .unwrap_or_else(|| panic!("{feature} has no centre"))
    };
    let nm = |mm: f64| (mm * 1e6).round() as i64;
    for (feature, want) in [
        ("base0000", [30.0, 20.0, 2.5]),
        ("rght0000", [2.5, 20.0, 25.0]),
        (
            "merge000",
            [382_500.0 / 21_000.0, 20.0, 277_500.0 / 21_000.0],
        ),
    ] {
        assert_eq!(centre(feature), want.map(nm), "{feature}");
    }
    let again = silico(&scratch, &["check"], &file);
    assert_eq!(again.status.code(), Some(0));
    assert!(
        again.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&again.stderr)
    );
}

#[test]
fn the_document_saved_under_naming_scheme_8_rebuilds_with_every_name_finding_its_element() {
    // silico-core's tests/contract/naming-scheme-8.silico (M6.12, protected): saved by
    // `silico fmt` under scheme 8. On the real kernel every name finds its element and every
    // feature rebuilds to its fingerprint, whose volumes and centres are worked by hand (the
    // notes and below), from a 40 x 40 x 10 plate, its top the xy plane, 16000 centred
    // (20, 20, -5), each hole's volume and z moment taken from it:
    // - two ⌀6 holes through at (10, 10) and (20, 10): 2 x 90 pi, 15434.513322;
    // - a counterbore ⌀6.6 through, its head ⌀11 6.4 deep, at (30, 10): 5.5^2 pi 6.4 +
    //   3.3^2 pi 3.6 = 232.804 pi, 14703.137986;
    // - a countersink ⌀12 at 90° to ⌀6, 8 deep to the tip of a 118° point, at (10, 30): its
    //   cone 3 deep (63 pi, its centroid 297/252 down), the bore to 8 - h, h = 3 / tan 59°
    //   = 1.802582, and the point's cone h tall: (108 - 6h) pi, 14397.823847;
    // - a ⌀6 hole 5 deep to a flat floor at (30, 30): 45 pi, 14256.452178;
    // - its rim chamfered 1, by its role: the triangle (3, 0), (4, 0), (3, -1) turned,
    //   10 pi/3, its z moment -13 pi/12: 14245.980202;
    // - the two simple holes patterned 10 along y, to (10, 20) and (20, 20): 2 x 90 pi,
    //   13680.493525;
    // - the copy's rim at (20, 20) chamfered 1 by its copy's name (`C1`): 10 pi/3 again,
    //   13670.021549.
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../silico-core/tests/contract/naming-scheme-8.silico");
    let committed = std::fs::read_to_string(&fixture).unwrap();
    assert_eq!(committed.matches("\n  \"naming\": 8,\n").count(), 1);
    for at in [
        r#""volume": 16000, "area": 4800, "center": [20, 20, -5]"#,
        r#""volume": 15434.513322, "area": 5063.893783, "center": [20.183189, 20.366378, -5]"#,
        r#""volume": 14703.137986, "#,
        r#""center": [19.694873, 20.882031, -5.047654]"#,
        r#""volume": 14397.823847, "#,
        r#""center": [19.900459, 20.688679, -5.101771]"#,
        r#""volume": 14256.452178, "#,
        r#""center": [19.800308, 20.596345, -5.127571]"#,
        r#""volume": 14245.980202, "#,
        r#""center": [19.792811, 20.589432, -5.131101]"#,
        r#""volume": 13680.493525, "area": 5739.799496, "center": [19.990923, 20.613797, -5.13652]"#,
        r#""volume": 13670.021549, "#,
        r#""center": [19.990916, 20.614267, -5.140206]"#,
    ] {
        assert!(committed.contains(at), "no {at}");
    }
    let scratch = Scratch::new("naming-scheme-8");
    let file = scratch.0.join("naming-scheme-8.silico");
    std::fs::write(&file, &committed).unwrap();
    let checked = silico(&scratch, &["check", "--json"], &file);
    let out = String::from_utf8_lossy(&checked.stdout);
    assert_eq!(
        checked.status.code(),
        Some(0),
        "{out}{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    assert!(
        out.contains(r#""ok":true"#) && out.contains(r#""total":0"#),
        "{out}"
    );
    // Saved under 8 and read under 11, a strict superset of 8 (N13, N14, N15), it isn't in canonical
    // form until one `fmt` writes its `naming` line as 11, the only line that changes: every
    // feature rebuilt to the fingerprint stored.
    let canonical = silico(&scratch, &["fmt", "--check"], &file);
    assert_eq!(
        canonical.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&canonical.stderr)
    );
    let saved = silico(&scratch, &["fmt"], &file);
    assert_eq!(saved.status.code(), Some(0));
    assert!(
        saved.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&saved.stderr)
    );
    let ten = committed.replacen("\n  \"naming\": 8,\n", "\n  \"naming\": 11,\n", 1);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), ten);
    let again = silico(&scratch, &["fmt", "--check"], &file);
    assert_eq!(again.status.code(), Some(0));
    std::fs::write(&file, &committed).unwrap();

    // And the check can fail: the rim of a point this hole wasn't drilled at, the rim of a
    // counterbore this hole hasn't, and a copy the pattern of two hasn't (`C2`), name
    // nothing, each a `reference_broken` of its chamfer.
    let rim = "h0000004.hole.Edge(G rim s0000005.sketch.Vertex.pe000001)";
    let copy = "(C1 h0000001.hole.Edge(G rim s0000002.sketch.Vertex.pb000002))";
    for (from, to, feature) in [
        (
            rim,
            "h0000004.hole.Edge(G rim s0000004.sketch.Vertex.pd000001)",
            "c0000001",
        ),
        (
            rim,
            "h0000004.hole.Edge(G bore_rim s0000005.sketch.Vertex.pe000001)",
            "c0000001",
        ),
        (
            copy,
            "(C2 h0000001.hole.Edge(G rim s0000002.sketch.Vertex.pb000002))",
            "c0000002",
        ),
    ] {
        let wrong = committed.replacen(from, to, 1);
        assert_ne!(wrong, committed);
        std::fs::write(&file, &wrong).unwrap();
        let broken = silico(&scratch, &["check", "--json"], &file);
        let out = String::from_utf8_lossy(&broken.stdout);
        assert_eq!(broken.status.code(), Some(1), "{out}");
        assert!(
            out.contains(r#""code":"reference_broken""#)
                && out.contains(&format!(r#""feature":"{feature}""#))
                && out.contains(r#""total":1"#),
            "{out}"
        );
    }
}

#[test]
fn the_document_saved_under_naming_scheme_9_rebuilds_with_every_name_finding_its_element() {
    // silico-core's tests/contract/naming-scheme-9.silico (Helix 3, protected): saved by
    // `silico fmt` under scheme 9. On the real kernel every name finds its element and every
    // feature rebuilds to its fingerprint, whose volumes are worked by hand by Pappus (a
    // profile in a plane through the axis, swept by a screw motion, sweeps its area times
    // its centroid's path about the axis, whatever the pitch):
    // - the coil, a 1 x 1 square at radius 19.5 to 20.5, 4 turns of pitch 5: 160 pi,
    //   centred on the axis at half its rise, z 10;
    // - its chamfer of 0.1 on the end face's edge and the second turn's outer edge, which
    //   OCCT carries on along the helical edge's tangent chain through all four turns: about
    //   a 0.005 triangle along 4 x sqrt((41 pi)^2 + 5^2) + 1, 2.583, where one turn's would
    //   be 0.65;
    // - the rod, radius 10 and 30 tall: 3000 pi;
    // - the thread, a 2 x 1 rectangle from radius 9 to 11, cut 2.5 turns of pitch 4: the
    //   part inside the rod, 1 x 1 at radius 9.5, 47.5 pi, leaving 2952.5 pi;
    // - three starts of it, 120° apart, 4/3 apart along the axis where the profile is 1 tall,
    //   so none meets another: 2857.5 pi.
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../silico-core/tests/contract/naming-scheme-9.silico");
    let committed = std::fs::read_to_string(&fixture).unwrap();
    assert_eq!(committed.matches("\n  \"naming\": 9,\n").count(), 1);
    let document: serde_json::Value = serde_json::from_str(&committed).unwrap();
    let volume = |id: &str| {
        document["features"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["id"] == id)
            .unwrap()["fingerprint"]["volume"]
            .as_f64()
            .unwrap()
    };
    let pi = std::f64::consts::PI;
    // A B-spline sweep's volume is within 1e-6 of its own of the closed form.
    for (id, hand) in [
        ("x0000001", 160.0 * pi),
        ("a0000001", 3000.0 * pi),
        ("y0000001", 2952.5 * pi),
        ("t0000001", 2857.5 * pi),
    ] {
        let built = volume(id);
        assert!(
            (built - hand).abs() <= 1e-6 * hand,
            "{id}: {built} against {hand}"
        );
    }
    let chamfered = volume("x0000001") - volume("c0000001");
    let along = 4.0 * libm::hypot(41.0 * pi, 5.0) + 1.0;
    assert!(
        (chamfered - 0.005 * along).abs() <= 0.01,
        "{chamfered} against {}",
        0.005 * along
    );
    assert!(committed.contains(r#""center": [0.000007, 0, 10]"#));
    let scratch = Scratch::new("naming-scheme-9");
    let file = scratch.0.join("naming-scheme-9.silico");
    std::fs::write(&file, &committed).unwrap();
    let checked = silico(&scratch, &["check", "--json"], &file);
    let out = String::from_utf8_lossy(&checked.stdout);
    assert_eq!(
        checked.status.code(),
        Some(0),
        "{out}{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    assert!(
        out.contains(r#""ok":true"#) && out.contains(r#""total":0"#),
        "{out}"
    );
    // Saved under 9 and read under 11, a strict superset of 9 (N14, N15), it isn't in canonical
    // form until one `fmt` writes its `naming` line as 11, the only line that changes: every
    // feature rebuilt to the fingerprint stored.
    let canonical = silico(&scratch, &["fmt", "--check"], &file);
    assert_eq!(
        canonical.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&canonical.stderr)
    );
    let saved = silico(&scratch, &["fmt"], &file);
    assert_eq!(saved.status.code(), Some(0));
    assert!(
        saved.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&saved.stderr)
    );
    let ten = committed.replacen("\n  \"naming\": 9,\n", "\n  \"naming\": 11,\n", 1);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), ten);
    let again = silico(&scratch, &["fmt", "--check"], &file);
    assert_eq!(again.status.code(), Some(0));
    std::fs::write(&file, &committed).unwrap();

    // And the check can fail: a fifth turn of a coil of four, and the end face's edge from a
    // line the profile hasn't, name nothing, each a `reference_broken` of the chamfer.
    for (from, to) in [
        (
            "x0000001.helix.Edge(G turn2 s0000001.sketch.Vertex.pa000003)",
            "x0000001.helix.Edge(G turn5 s0000001.sketch.Vertex.pa000003)",
        ),
        (
            "x0000001.helix.Edge(G s0000001.sketch.Edge.na000002)",
            "x0000001.helix.Edge(G s0000001.sketch.Edge.na000009)",
        ),
    ] {
        let wrong = committed.replacen(from, to, 1);
        assert_ne!(wrong, committed);
        std::fs::write(&file, &wrong).unwrap();
        let broken = silico(&scratch, &["check", "--json"], &file);
        let out = String::from_utf8_lossy(&broken.stdout);
        assert_eq!(broken.status.code(), Some(1), "{out}");
        assert!(
            out.contains(r#""code":"reference_broken""#)
                && out.contains(r#""feature":"c0000001""#)
                && out.contains(r#""total":1"#),
            "{out}"
        );
    }
}

#[test]
fn the_document_saved_under_naming_scheme_10_rebuilds_with_every_name_finding_its_element() {
    // silico-core's tests/contract/naming-scheme-10.silico (M6.L3, protected): saved by
    // `silico fmt` under scheme 10. On the real kernel every name finds its element and every
    // feature rebuilds to its fingerprint, worked by hand:
    // - the pyramid, a square of side 10 on XY lofted to a point 15 above its centre: volume
    //   100 x 15 / 3 = 500; area 100 and four triangles of base 10 and slant height
    //   sqrt(15^2 + 5^2) = sqrt(250), 100 + 20 sqrt(250) = 416.227766; centre a quarter of
    //   the way up, z 3.75; 5 faces, 8 edges, 5 vertices;
    // - the ring, ruled and closed: a circle r 5, a square of side 10, and the square again
    //   (the same point IDs), each centred 20 out along its sketch's x on a vertical plane
    //   through Z at 0, 120, and -120 degrees, x radial and y +Z (construction-planes.md,
    //   7.3). Its box: x from 25 cos 120 = -12.5 to 25, y within 25 sin 120 = 12.5 sqrt 3
    //   = 21.650635, z within 5. Its counts: five columns (the circle's vertex at angle 0
    //   and the squares' four corners, the rays through them from each centre cutting the
    //   others, loft.md 7), so 5 walls, 5 side edges, 5 section edges, and 5 points on
    //   each of 3 spans and sections: 15 faces, 30 edges, 15 vertices. Its volume, area,
    //   and centre, by Gauss-Legendre (96 points a side on each wall) in Python, with no
    //   Silico code: the matching carries each section onto the next by a turn about Z, so a point
    //   (u, w) about one centre goes to (u, w) about the next's, and the columns are the rays
    //   at 0, 45, 135, 225, and 315 degrees on all three; OCCT's ruled wall between two
    //   pieces (BRepFill_Generator, GeomFill_Profiler reparametrising both to one range)
    //   pairs an arc's points by angle and a line's by length at the same fraction s (an
    //   arc's by angle to about 1e-7: GeomFill_Profiler::AddCurve approximates a conic by
    //   GeomConvert_ApproxCurve to Precision::Confusion, 1e-7, its parameter still the
    //   angle, inside the 1e-6 these values are checked to), so
    //   each wall is P(s, t) = (1 - t) A(s) + t B(s), and, the walls closing the ring,
    //     V = (1/3) sum of the integral of P . (P_s x P_t) ds dt = 4833.246763043
    //       (the field (0, 0, z) gives the same, 4833.246763043),
    //     area = sum of the integral of |P_s x P_t| = 2882.028847032,
    //     x of the centre = (sum of the integral of (x^2 / 2) n_x) / V = -0.792401654,
    //   the same in either ring order; its y and z 0 by its symmetries;
    // - the double pyramid, ruled: a point at (40, 0, 0), a square of side 10 about
    //   (40, 0, 10), and a point at (40, 0, 20), two pyramids of base 100 and height 10:
    //   volume 2 x 100 x 10 / 3 = 2000/3; area eight triangles of base 10 and slant height
    //   sqrt(10^2 + 5^2) = sqrt(125), 8 x 5 sqrt(125) = 200 sqrt(5) = 447.213595; centre
    //   (40, 0, 10) by its symmetry; box [35, -5, 0, 45, 5, 20]; 8 faces (four walls to each
    //   point, flat triangles with no degenerate edge), 12 edges (four sides and eight to
    //   the points), and 6 vertices. A sketch on its lower wall by the wall's name, both its
    //   ends (Fable, 2026-12-13, N14).
    // The loft's other name forms (LO-22), each held by a feature that stores it, so it's
    // read, found, and rebuilt:
    // - the cube, a square of side 10 about (0, -40) on XY lofted ruled to itself 10 above:
    //   1000, area 600, centre (0, -40, 5), 6 faces, 12 edges, 8 vertices. A sketch on its
    //   front wall by the wall's name between two face sections, its two curves; and a
    //   chamfer, 2 each way, of its side edge at (-5, -45) by its two corners, which takes
    //   off the prism of the triangle (-5, -45), (-3, -45), (-5, -43), 2 x 10 = 20, centred
    //   (-13/3, -133/3, 5): 980, centre ((0 + 20 13/3) / 980, (-40000 + 20 133/3) / 980, 5)
    //   = (13/147, -5867/147, 5), area 600 less 2 x 20 from its sides and 2 x 2 from its
    //   ends, plus the chamfer's 10 x 2 sqrt 2: 556 + 20 sqrt 2; 7 faces, 15 edges, 10
    //   vertices;
    // - the box, a square of side 10 about (-40, 0) at 0, 10, and 20, ruled, the top's side
    //   at x -35 split at (-35, 0) by a fifth point: the ray through that point cuts the
    //   lower squares' side there too, so the lower span's two walls on that side join the
    //   same two curves and are alike, each named by the causes of the columns it lies
    //   between, walked counter-clockwise about +Z (the corner at (-35, -5), its cause the
    //   first square's; the split, the top's fifth point, the first section with a point in
    //   that column; the corner at (-35, 5)); a sketch on each half. 2000, area 1000, centre
    //   (-40, 0, 10); 5 walls a span and two ends, 12 faces; 5 section edges a section and 5
    //   side edges a span, 25 edges; 15 vertices. Its two side edges at the split, below
    //   from cut point to cut point (its cause and the two cut curves) and above from the
    //   cut curve to the top's point (the corner first, its role), lie between coplanar
    //   walls, so no fillet or chamfer takes them (OCCT's corner too shallow), and a plane
    //   square to one or about one wants a line or a circle, where a loft's side edge is a
    //   Bezier: those two forms are pinned in the box's element map, below;
    // - a chamfer, 0.5 each way, of the double pyramid's side edge from its lower point to
    //   the corner at (35, -5, 10), the apex first. Its two walls there, 2y + z = 0 and
    //   2x + z = 0 about (40, 0, 0), and the edge along (-1, -1, 2): the lines in them 0.5
    //   from the edge lie in the plane s = (x - 40) + y + z = k, the edge's points at s = 0
    //   and the rest of the solid above, with k = 0.5 (5, -1, 2) . (1, 1, 1) / sqrt 30 =
    //   3/sqrt 30. The cap s <= k is cut off, its vertices the edge's ends and the hexagon
    //   where s = k meets the edges from them: from the lower point, k/10 of the way to
    //   (45, -5, 10) and (35, 5, 10) and k/20 to (45, 5, 10); from the corner, k along
    //   +x and +y and k/20 of the way to the upper point. From the lower point, the cap is
    //   the pyramids over the hexagon (in u = -x' - y' + 2z, v = x' - y', x' = x - 40, from
    //   (k/2, 0) to (30 + k/2, 0), its sides at v = +-k from u = 2k to 30 - k: area
    //   (60 - 3k) k / sqrt 12, k/sqrt 3 away) and over the two upper walls' triangles at the
    //   corner (each k^2 sqrt 5 / 8, 4 sqrt 5 away): (1/3)((10 - k/2) k^2 + 5 k^2) =
    //   5 k^2 - k^3/6, so the volume is 2000/3 - 3/2 + sqrt 30/200 = 665.194052795. Each
    //   pyramid's centroid is 3/4 of the way to its base's: the hexagon's at u =
    //   (450 - 7.5k - 0.75k^2) / (30 - 1.5k), v = 0, the triangles' at the corner plus
    //   k (5/12, 1/12, 1/6) and k (1/12, 5/12, 1/6); so the centre, by moments, is
    //   (40.005332905, 0.005332905, 10.010665810). Its area: 200 sqrt 5 less the cap's
    //   walls (two quadrilaterals, 25 sqrt 5 (1 - (1 - k/10)^2) each, and four triangles,
    //   k^2 sqrt 5 / 8 each: 10 sqrt 5 k in all) plus the hexagon: 444.193172145. Its box
    //   rises to the hexagon's lowest point, z = k/2; 9 faces, 17 edges, 10 vertices
    //   (silico-kernel's loft_documents.rs, by half-spaces, has the same);
    // - the cone, a circle r 5 about (-40, -40) lofted ruled to a point 12 above: 100 pi,
    //   area 25 pi + 5 pi sqrt(5^2 + 12^2) = 90 pi, centre a quarter of the way up, z 3;
    //   2 faces, 3 edges (the circle, the seam, and the degenerate edge at the apex), 2
    //   vertices. No feature that builds can hold its degenerate edge (it has no length:
    //   OCCT fillets and chamfers none, Silico refusing them as degenerate, and a plane
    //   wants a line or a circle), so that form is pinned in the cone's element map, below,
    //   with every other name it has.
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../silico-core/tests/contract/naming-scheme-10.silico");
    let committed = std::fs::read_to_string(&fixture).unwrap();
    assert_eq!(committed.matches("\n  \"naming\": 10,\n").count(), 1);
    let document: serde_json::Value = serde_json::from_str(&committed).unwrap();
    let fingerprint = |id: &str| {
        document["features"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["id"] == id)
            .unwrap()["fingerprint"]
            .clone()
    };
    let near = |got: &serde_json::Value, hand: f64, what: &str| {
        let got = got.as_f64().unwrap();
        // The file's values are rounded to six decimals.
        assert!((got - hand).abs() <= 1e-6, "{what}: {got} against {hand}");
    };
    let pyramid = fingerprint("k0000001");
    near(&pyramid["volume"], 500.0, "the pyramid's volume");
    near(
        &pyramid["area"],
        100.0 + 20.0 * 250f64.sqrt(),
        "the pyramid's area",
    );
    for (axis, hand) in [0.0, 0.0, 3.75].into_iter().enumerate() {
        near(&pyramid["center"][axis], hand, "the pyramid's centre");
    }
    for (place, hand) in [-5.0, -5.0, 0.0, 5.0, 5.0, 15.0].into_iter().enumerate() {
        near(&pyramid["bbox"][place], hand, "the pyramid's box");
    }
    assert_eq!(
        (
            pyramid["faces"].as_u64(),
            pyramid["edges"].as_u64(),
            pyramid["vertices"].as_u64()
        ),
        (Some(5), Some(8), Some(5))
    );
    let ring = fingerprint("k0000002");
    near(&ring["volume"], 4833.246763043, "the ring's volume");
    near(&ring["area"], 2882.028847032, "the ring's area");
    for (axis, hand) in [-0.792401654, 0.0, 0.0].into_iter().enumerate() {
        near(&ring["center"][axis], hand, "the ring's centre");
    }
    let reach = 12.5 * 3f64.sqrt();
    for (place, hand) in [-12.5, -reach, -5.0, 25.0, reach, 5.0]
        .into_iter()
        .enumerate()
    {
        near(&ring["bbox"][place], hand, "the ring's box");
    }
    assert_eq!(
        (
            ring["faces"].as_u64(),
            ring["edges"].as_u64(),
            ring["vertices"].as_u64()
        ),
        (Some(15), Some(30), Some(15))
    );
    let double = fingerprint("k0000003");
    near(
        &double["volume"],
        2000.0 / 3.0,
        "the double pyramid's volume",
    );
    near(
        &double["area"],
        200.0 * 5f64.sqrt(),
        "the double pyramid's area",
    );
    for (axis, hand) in [40.0, 0.0, 10.0].into_iter().enumerate() {
        near(&double["center"][axis], hand, "the double pyramid's centre");
    }
    for (place, hand) in [35.0, -5.0, 0.0, 45.0, 5.0, 20.0].into_iter().enumerate() {
        near(&double["bbox"][place], hand, "the double pyramid's box");
    }
    assert_eq!(
        (
            double["faces"].as_u64(),
            double["edges"].as_u64(),
            double["vertices"].as_u64()
        ),
        (Some(8), Some(12), Some(6))
    );
    let lower_wall =
        "k0000003.loft.Face(G s0000006.sketch.Vertex.pp000001, G s0000007.sketch.Edge.na000001)";
    assert_eq!(
        committed
            .matches(&format!("\"plane\": {{\"face\": \"{lower_wall}\""))
            .count(),
        1
    );
    // The new solids' fingerprints, each by hand (above).
    let measured = |id: &str,
                    volume: f64,
                    area: f64,
                    center: [f64; 3],
                    bbox: [f64; 6],
                    counts: (u64, u64, u64)| {
        let held = fingerprint(id);
        near(&held["volume"], volume, &format!("{id}'s volume"));
        near(&held["area"], area, &format!("{id}'s area"));
        for (axis, hand) in center.into_iter().enumerate() {
            near(&held["center"][axis], hand, &format!("{id}'s centre"));
        }
        for (place, hand) in bbox.into_iter().enumerate() {
            near(&held["bbox"][place], hand, &format!("{id}'s box"));
        }
        assert_eq!(
            (
                held["faces"].as_u64(),
                held["edges"].as_u64(),
                held["vertices"].as_u64()
            ),
            (Some(counts.0), Some(counts.1), Some(counts.2)),
            "{id}"
        );
    };
    let cube_box = [-5.0, -45.0, 0.0, 5.0, -35.0, 10.0];
    measured(
        "k0000004",
        1000.0,
        600.0,
        [0.0, -40.0, 5.0],
        cube_box,
        (6, 12, 8),
    );
    measured(
        "c0000001",
        980.0,
        556.0 + 20.0 * 2f64.sqrt(),
        [13.0 / 147.0, -5867.0 / 147.0, 5.0],
        cube_box,
        (7, 15, 10),
    );
    measured(
        "k0000005",
        2000.0,
        1000.0,
        [-40.0, 0.0, 10.0],
        [-45.0, -5.0, 0.0, -35.0, 5.0, 20.0],
        (12, 25, 15),
    );
    // The double pyramid's chamfer: k = 3/sqrt 30, the cap 5 k^2 - k^3/6 off, its centre by
    // the moments of the three pyramids from the lower point (above).
    let k = 3.0 / 30f64.sqrt();
    let cap = 5.0 * k * k - k * k * k / 6.0;
    let over_hexagon = (10.0 - k / 2.0) * k * k / 3.0;
    let over_triangles = 2.0 * 2.5 * k * k / 3.0;
    let along = (450.0 - 7.5 * k - 0.75 * k * k) / (30.0 - 1.5 * k);
    let hexagon = [(2.0 * k - along) / 6.0, (k + along) / 3.0];
    let triangles = [-5.0 + k / 4.0, 10.0 + k / 6.0];
    let moment =
        |axis: usize| 0.75 * (over_hexagon * hexagon[axis] + over_triangles * triangles[axis]);
    let left = 2000.0 / 3.0 - cap;
    assert!((left - (2000.0 / 3.0 - 1.5 + 30f64.sqrt() / 200.0)).abs() < 1e-12);
    let across = -moment(0) / left;
    measured(
        "c0000002",
        left,
        200.0 * 5f64.sqrt() - 10.0 * 5f64.sqrt() * k + (60.0 - 3.0 * k) * k / 12f64.sqrt(),
        [
            40.0 + across,
            across,
            (2000.0 / 3.0 * 10.0 - moment(1)) / left,
        ],
        [35.0, -5.0, k / 2.0, 45.0, 5.0, 20.0],
        (9, 17, 10),
    );
    let pi = std::f64::consts::PI;
    measured(
        "k0000006",
        100.0 * pi,
        90.0 * pi,
        [-40.0, -40.0, 3.0],
        [-45.0, -45.0, 0.0, -35.0, -35.0, 12.0],
        (2, 3, 2),
    );
    // Each form held where it's stored, once: a wall between two face sections, its two
    // curves; the alike walls, each by its two causes in the walk's order and its curves; a
    // side edge from corner to corner, and one from an apex to a corner, the apex first.
    let cube_wall =
        "k0000004.loft.Face(G s0000010.sketch.Edge.na000001, G s0000011.sketch.Edge.na000001)";
    let lower_half = "k0000005.loft.Face(G s0000013.sketch.Vertex.pa000002, G s0000015.sketch.Vertex.pa000005, G s0000013.sketch.Edge.na000002, G s0000014.sketch.Edge.na000002)";
    let upper_half = "k0000005.loft.Face(G s0000015.sketch.Vertex.pa000005, G s0000013.sketch.Vertex.pa000003, G s0000013.sketch.Edge.na000002, G s0000014.sketch.Edge.na000002)";
    for face in [cube_wall, lower_half, upper_half] {
        assert_eq!(
            committed
                .matches(&format!("\"plane\": {{\"face\": \"{face}\""))
                .count(),
            1,
            "{face}"
        );
    }
    for (base, edge) in [
        (
            "k0000004",
            "k0000004.loft.Edge(G s0000010.sketch.Vertex.pa000001, G s0000011.sketch.Vertex.pa000001)",
        ),
        (
            "k0000003",
            "k0000003.loft.Edge(G s0000006.sketch.Vertex.pp000001, G s0000007.sketch.Vertex.pa000001)",
        ),
    ] {
        assert_eq!(
            committed
                .matches(&format!(
                    "\"base\": \"{base}\",\n      \"edges\": [\n        \"{edge}\"\n      ]"
                ))
                .count(),
            1,
            "{edge}"
        );
    }

    // The plane through three of the circle's cut points names each by its column's cause, the
    // earlier square's corner (its point ID ties with the later square's, so the least
    // sketch ID decides: N14, loft.md section 3), and the circle it cuts.
    let cut = |corner: &str| {
        format!(
            "k0000002.loft.Vertex(G s0000004.sketch.Vertex.{corner}, G s0000003.sketch.Edge.ca000001)"
        )
    };
    for corner in ["pa000001", "pa000002", "pa000003"] {
        assert_eq!(
            committed.matches(&format!("\"{}\"", cut(corner))).count(),
            1
        );
    }
    let forward = r#""sections": ["s0000003", "s0000004", "s0000005"]"#;
    assert_eq!(committed.matches(forward).count(), 1);
    let scratch = Scratch::new("naming-scheme-10");
    let file = scratch.0.join("naming-scheme-10.silico");
    // In either ring order: the causes need no section order, so the ring run the other way
    // finds every name, and rebuilds to the same fingerprint, byte for byte.
    let backward = committed.replacen(
        forward,
        r#""sections": ["s0000003", "s0000005", "s0000004"]"#,
        1,
    );
    for text in [&committed, &backward] {
        std::fs::write(&file, text).unwrap();
        let checked = silico(&scratch, &["check", "--json"], &file);
        let out = String::from_utf8_lossy(&checked.stdout);
        assert_eq!(
            checked.status.code(),
            Some(0),
            "{out}{}",
            String::from_utf8_lossy(&checked.stderr)
        );
        assert!(
            out.contains(r#""ok":true"#) && out.contains(r#""total":0"#),
            "{out}"
        );
        // Saved under 10 and read under 11, a strict superset of 10 (N15), it isn't in
        // canonical form until one `fmt` writes its `naming` line as 11, the only line that
        // changes: every feature rebuilt to the fingerprint stored.
        let canonical = silico(&scratch, &["fmt", "--check"], &file);
        assert_eq!(
            canonical.status.code(),
            Some(1),
            "{}",
            String::from_utf8_lossy(&canonical.stderr)
        );
        let saved = silico(&scratch, &["fmt"], &file);
        assert_eq!(saved.status.code(), Some(0));
        assert!(
            saved.stderr.is_empty(),
            "{}",
            String::from_utf8_lossy(&saved.stderr)
        );
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            text.replacen("\n  \"naming\": 10,\n", "\n  \"naming\": 11,\n", 1)
        );
        let again = silico(&scratch, &["fmt", "--check"], &file);
        assert_eq!(again.status.code(), Some(0));

        // And the check can fail: the same corner of the later square, which isn't its
        // column's cause, names nothing, in either order, a `reference_broken` of the plane.
        let wrong = text.replacen(
            &cut("pa000002"),
            "k0000002.loft.Vertex(G s0000005.sketch.Vertex.pa000002, G s0000003.sketch.Edge.ca000001)",
            1,
        );
        assert_ne!(&wrong, text);
        std::fs::write(&file, &wrong).unwrap();
        let broken = silico(&scratch, &["check", "--json"], &file);
        let out = String::from_utf8_lossy(&broken.stdout);
        assert_eq!(broken.status.code(), Some(1), "{out}");
        assert!(
            out.contains(r#""code":"reference_broken""#)
                && out.contains(r#""feature":"w0000006""#)
                && out.contains(r#""total":1"#),
            "{out}"
        );
    }
    // And the wall's name as a smooth loft would give it, its side alone, without the point
    // at its end, names nothing: a `reference_broken` of the sketch on it.
    let smooth = committed.replacen(
        lower_wall,
        "k0000003.loft.Face(G s0000007.sketch.Edge.na000001)",
        1,
    );
    assert_ne!(smooth, committed);
    std::fs::write(&file, &smooth).unwrap();
    let broken = silico(&scratch, &["check", "--json"], &file);
    let out = String::from_utf8_lossy(&broken.stdout);
    assert_eq!(broken.status.code(), Some(1), "{out}");
    assert!(
        out.contains(r#""code":"reference_broken""#)
            && out.contains(r#""feature":"s0000009""#)
            && out.contains(r#""total":1"#),
        "{out}"
    );
    // An alike wall's causes are written in the walk's order, not the builder's (by
    // section): the upper half's, the split's point on the top then the corner on the first
    // square, written the builder's way names nothing, a `reference_broken` of the sketch on
    // it.
    let builders = committed.replacen(
        upper_half,
        "k0000005.loft.Face(G s0000013.sketch.Vertex.pa000003, G s0000015.sketch.Vertex.pa000005, G s0000013.sketch.Edge.na000002, G s0000014.sketch.Edge.na000002)",
        1,
    );
    assert_ne!(builders, committed);
    std::fs::write(&file, &builders).unwrap();
    let broken = silico(&scratch, &["check", "--json"], &file);
    let out = String::from_utf8_lossy(&broken.stdout);
    assert_eq!(broken.status.code(), Some(1), "{out}");
    assert!(
        out.contains(r#""code":"reference_broken""#)
            && out.contains(r#""feature":"s0000017""#)
            && out.contains(r#""total":1"#),
        "{out}"
    );

    // The forms no feature can hold, in the element maps of the model rebuilt on the real
    // kernel and sketch workers: the box's two side edges at the split, and the degenerate
    // edge at the cone's apex, by the apex and its one wall, the wall's whole name a source,
    // with every other name the cone has, by hand (N14).
    let exe = Path::new(env!("CARGO_BIN_EXE_silico"));
    let kernel = KernelPool::start_workers(&exe.with_file_name("silico-kernel-worker"), 1).unwrap();
    let sketches = SketchWorker::start_worker(&exe.with_file_name("silico-sketch-worker")).unwrap();
    let engine = Recompute::new(kernel).with_sketches(sketches);
    let checked = silico_core::command::gate(committed.as_bytes()).unwrap();
    let model = match engine.start(checked).wait_timeout(run::left()) {
        Ok(Ok(RunOutcome::Published(model))) => model,
        Ok(other) => panic!("not published: {other:?}"),
        Err(_) => panic!("the rebuild didn't finish"),
    };
    let names_of = |id: &str| {
        let mut named: Vec<String> = model
            .element_map(&FeatureId::new(id).unwrap())
            .unwrap()
            .iter()
            .flat_map(|(_, names)| names.iter().map(|name| name.to_string()))
            .collect();
        named.sort();
        named
    };
    let boxed = names_of("k0000005");
    assert_eq!(boxed.len(), 12 + 25 + 15);
    for edge in [
        // Below the split, from cut point to cut point: its cause, the top's point, then the
        // two curves it cuts, by section.
        "k0000005.loft.Edge(G s0000015.sketch.Vertex.pa000005, G s0000013.sketch.Edge.na000002, G s0000014.sketch.Edge.na000002)",
        // Above it, from the middle square's cut curve to the top's point, the corner first.
        "k0000005.loft.Edge(G s0000015.sketch.Vertex.pa000005, G s0000014.sketch.Edge.na000002)",
    ] {
        assert_eq!(
            boxed.iter().filter(|name| *name == edge).count(),
            1,
            "{edge}: {boxed:#?}"
        );
    }
    let named = names_of("k0000006");
    let apex = "G s0000019.sketch.Vertex.pp000001";
    let circle = "G s0000018.sketch.Edge.ca000001";
    let vertex = "G s0000018.sketch.Vertex(U s0000018.sketch.Edge.ca000001)";
    let wall = format!("k0000006.loft.Face({apex}, {circle})");
    let degenerate = format!("k0000006.loft.Edge({apex}, G {wall})");
    let mut hand = vec![
        "k0000006.loft.Face(M s0000018.sketch.Face1)".to_owned(),
        wall.clone(),
        format!("k0000006.loft.Edge({circle})"),
        format!("k0000006.loft.Edge({apex}, {vertex})"),
        degenerate.clone(),
        format!("k0000006.loft.Vertex({apex})"),
        format!("k0000006.loft.Vertex({vertex})"),
    ];
    hand.sort();
    assert_eq!(named, hand);
    assert_eq!(
        degenerate,
        "k0000006.loft.Edge(G s0000019.sketch.Vertex.pp000001, G k0000006.loft.Face(G s0000019.sketch.Vertex.pp000001, G s0000018.sketch.Edge.ca000001))"
    );
}

#[test]
fn the_document_saved_under_naming_scheme_11_rebuilds_with_every_name_finding_its_element() {
    // silico-core's tests/contract/naming-scheme-11.silico (M6.S4, protected): saved by
    // `silico fmt` under scheme 11. On the real kernel every name finds its element and every
    // feature rebuilds to its fingerprint, worked by hand:
    // - the tube, a square of side 2 on XY swept along XZ's line from (0, 0, 0) up to
    //   (0, 0, 20), a quarter arc r 10 about (-10, 0, 20) to (-10, 0, 30), and a line to
    //   (-40, 0, 30): its volume the square's area times the path's length, by Pappus on the
    //   arc, 4 (20 + 5 pi + 30) = 4 (50 + 5 pi); its area the walls', the square's side times
    //   the path's length 4 x 2 (50 + 5 pi), and the two ends', 8: 8 (50 + 5 pi) + 8; its
    //   centre from each piece's: the lines' at (0, 0, 10), volume 80, and (-25, 0, 30),
    //   volume 120, and the arc's, the square at radii 9 to 11 turned a quarter, at
    //   (-10, 0, 20) + k (1, 0, 1) with k = (int r^2 dA) / ((int r dA) pi / 2), int r dA
    //   = 2 x 20 = 40, int r^2 dA = 2 (11^3 - 9^3) / 3 = 1204 / 3, volume 20 pi; its box
    //   [-40, -1, 0, 1, 1, 31]; 4 walls on each of 3 curves and 2 ends, 14 faces, 12 rails,
    //   8 section edges at the 2 joints and 8 at the ends, 28 edges, and 16 vertices;
    // - the fillet r 0.25 on the rail the corner (1, 1) sweeps along the arc, which runs
    //   tangent into the rails along both lines, so the whole rail is rounded: each length
    //   loses the spandrel r^2 (1 - pi / 4), along the lines 20 + 30, and along the arc by
    //   Pappus at its centroid's radius, the corner's 11 less r (10 - 3 pi) / (12 - 3 pi);
    // - the bore, a circle r 1 at (100, 0) on XY swept `fixed` along the line to (105, 0, 20)
    //   and cut from the block [95, 115] x [-5, 5] x [0, 10]: the circle moved without
    //   turning, so each slice of the block at height z loses the circle's area, pi, and the
    //   block 10 pi in all, its centre where the circle's at half height, x = 100 + 5 / 4;
    //   the block's 6 faces and the bore's wall, 7;
    // - the ring, a circle r 2 at (-60, 0) on XY swept round XZ's circle r 20 about
    //   (-80, 0, 0): a torus, volume 2 pi^2 x 20 x 2^2 = 160 pi^2 and area 4 pi^2 x 20 x 2
    //   = 160 pi^2, centre (-80, 0, 0), box [-102, -2, -22, -58, 2, 22], 1 face, 2 edges
    //   (its seams), 1 vertex.
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../silico-core/tests/contract/naming-scheme-11.silico");
    let committed = std::fs::read_to_string(&fixture).unwrap();
    assert_eq!(committed.matches("\n  \"naming\": 11,\n").count(), 1);
    let document: serde_json::Value = serde_json::from_str(&committed).unwrap();
    let fingerprint = |id: &str| {
        document["features"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["id"] == id)
            .unwrap()["fingerprint"]
            .clone()
    };
    let near = |got: &serde_json::Value, hand: f64, what: &str| {
        let got = got.as_f64().unwrap();
        // The file's values are rounded to six decimals.
        assert!((got - hand).abs() <= 1e-6, "{what}: {got} against {hand}");
    };
    let counts = |f: &serde_json::Value| {
        (
            f["faces"].as_u64(),
            f["edges"].as_u64(),
            f["vertices"].as_u64(),
        )
    };
    let pi = std::f64::consts::PI;
    let length = 50.0 + 5.0 * pi;
    let tube = fingerprint("e0000001");
    near(&tube["volume"], 4.0 * length, "the tube's volume");
    near(&tube["area"], 8.0 * length + 8.0, "the tube's area");
    let k = (1204.0 / 3.0) / (40.0 * pi / 2.0);
    let arc = 20.0 * pi;
    let volume = 4.0 * length;
    let centre = [
        (arc * (-10.0 + k) + 120.0 * -25.0) / volume,
        0.0,
        (80.0 * 10.0 + arc * (20.0 + k) + 120.0 * 30.0) / volume,
    ];
    for (axis, hand) in centre.into_iter().enumerate() {
        near(&tube["center"][axis], hand, "the tube's centre");
    }
    for (place, hand) in [-40.0, -1.0, 0.0, 1.0, 1.0, 31.0].into_iter().enumerate() {
        near(&tube["bbox"][place], hand, "the tube's box");
    }
    assert_eq!(counts(&tube), (Some(14), Some(28), Some(16)));
    let rounded = fingerprint("f0000001");
    let r: f64 = 0.25;
    let spandrel = r * r * (1.0 - pi / 4.0);
    let inward = r * (10.0 - 3.0 * pi) / (12.0 - 3.0 * pi);
    let lost = spandrel * (50.0 + (11.0 - inward) * pi / 2.0);
    near(
        &rounded["volume"],
        4.0 * length - lost,
        "the rounded tube's volume",
    );
    let block = fingerprint("e0000002");
    near(
        &block["volume"],
        2000.0 - 10.0 * pi,
        "the bored block's volume",
    );
    let x = (2000.0 * 105.0 - 10.0 * pi * 101.25) / (2000.0 - 10.0 * pi);
    for (axis, hand) in [x, 0.0, 5.0].into_iter().enumerate() {
        near(&block["center"][axis], hand, "the bored block's centre");
    }
    for (place, hand) in [95.0, -5.0, 0.0, 115.0, 5.0, 10.0].into_iter().enumerate() {
        near(&block["bbox"][place], hand, "the bored block's box");
    }
    assert_eq!(block["faces"].as_u64(), Some(7));
    let ring = fingerprint("e0000003");
    near(&ring["volume"], 160.0 * pi * pi, "the ring's volume");
    near(&ring["area"], 160.0 * pi * pi, "the ring's area");
    for (axis, hand) in [-80.0, 0.0, 0.0].into_iter().enumerate() {
        near(&ring["center"][axis], hand, "the ring's centre");
    }
    for (place, hand) in [-102.0, -2.0, -22.0, -58.0, 2.0, 22.0]
        .into_iter()
        .enumerate()
    {
        near(&ring["bbox"][place], hand, "the ring's box");
    }
    assert_eq!(counts(&ring), (Some(1), Some(2), Some(1)));

    let rail =
        "e0000001.sweep.Edge(G s0000001.sketch.Vertex.pa000003, G s0000002.sketch.Edge.ab000001)";
    assert_eq!(committed.matches(&format!("\"{rail}\"")).count(), 1);
    let scratch = Scratch::new("naming-scheme-11");
    let file = scratch.0.join("naming-scheme-11.silico");
    std::fs::write(&file, &committed).unwrap();
    let checked = silico(&scratch, &["check", "--json"], &file);
    let out = String::from_utf8_lossy(&checked.stdout);
    assert_eq!(
        checked.status.code(),
        Some(0),
        "{out}{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    assert!(
        out.contains(r#""ok":true"#) && out.contains(r#""total":0"#),
        "{out}"
    );
    // Saved under 11, the scheme written: in canonical form, every feature rebuilt to the
    // fingerprint stored.
    let canonical = silico(&scratch, &["fmt", "--check"], &file);
    assert_eq!(
        canonical.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&canonical.stderr)
    );

    // And the check can fail: the rail as FreeCAD's form gives it, by the profile's corner
    // alone (`Vertex3;:G;PSH`), and the rail along an arc the path hasn't, each name nothing,
    // a `reference_broken` of the fillet.
    for wrong_rail in [
        "e0000001.sweep.Edge(G s0000001.sketch.Vertex.pa000003)",
        "e0000001.sweep.Edge(G s0000001.sketch.Vertex.pa000003, G s0000002.sketch.Edge.ab000002)",
    ] {
        let wrong = committed.replacen(rail, wrong_rail, 1);
        assert_ne!(wrong, committed);
        std::fs::write(&file, &wrong).unwrap();
        let broken = silico(&scratch, &["check", "--json"], &file);
        let out = String::from_utf8_lossy(&broken.stdout);
        assert_eq!(broken.status.code(), Some(1), "{wrong_rail}: {out}");
        assert!(
            out.contains(r#""code":"reference_broken""#)
                && out.contains(r#""feature":"f0000001""#)
                && out.contains(r#""total":1"#),
            "{wrong_rail}: {out}"
        );
    }
}
