//! A bolted joint's plates from documents, on the real kernel: one sketch on the tapped
//! plate's own face, the tapped hole down from it and the clearance hole up from it through
//! the plate above, so the upper plate can grow and the lower hole doesn't move
//! (docs/design/bolted-joints.md, section 7.1); and the screws read off what the rebuilt model
//! keeps of its bodies. Every volume and length by hand.

use super::close::assert_close;
use super::holes::{NONE, at, hole, pointed, through};
use super::pattern_docs::summary;
use super::rebuilt::{built, id};

use silico_core::bolted::hole::{Bodies, Body, Hole, Wall};
use silico_core::bolted::reach::{Edges, neighbours};
use silico_core::bolted::stack::{Entry, Foot, HoleEnd, Holes, Stack, stacks};
use silico_core::document::Length;
use silico_core::recompute::{FeatureOutcome, Model};
use silico_protocol::Surface;

fn mm(mm: f64) -> Length {
    Length::rounded(mm).unwrap()
}

/// A plate 60 × 40 and `thick`, its bottom `low` up.
fn plate(id: &str, low: f64, thick: f64) -> String {
    format!(
        r#"{{"id": "{id}", "type": "box", "v": 1, "name": "Plate", "position": [0, 0, {low}], "length": 60, "width": 40, "height": {thick}}}"#
    )
}

/// A cover on a base `under` thick, an M8's holes at (15, 20) and (45, 20) from one sketch on
/// the base's top: ⌀9 up through the cover, and ⌀6.8 down `depth` to a drill's shoulder.
fn plates(cover: f64, under: f64, depth: &str) -> Vec<String> {
    let on_top = r#""plane": {"face": "b0000002.box.Face6", "x": "+x", "reversed": false}"#;
    let screws = at("s0000001", "xy", &[[15.0, 20.0], [45.0, 20.0]]);
    let up = through(true);
    let down = pointed(depth, "118", "shoulder", false);
    vec![
        plate("b0000001", under, cover),
        plate("b0000002", 0.0, under),
        screws.replace(r#""plane": "xy""#, on_top),
        hole("h0000001", "b0000001", "s0000001", "9", NONE, &up),
        hole("h0000002", "b0000002", "s0000001", "6.8", NONE, &down),
    ]
}

/// What `model` keeps of each of `features`' bodies.
fn bodies<'m, const N: usize>(model: &'m Model, features: [&str; N]) -> [Body<'m>; N] {
    features.map(|feature| {
        let Some(FeatureOutcome::Built { built, .. }) = model.outcome(&id(feature)) else {
            panic!("{feature}: {:?}", model.outcome(&id(feature)))
        };
        Body {
            description: built.description().unwrap(),
            topology: &built.history.as_ref().unwrap().topology,
        }
    })
}

/// The screws through `cover`'s ⌀9 holes and into `base`'s ⌀6.8 ones, read off the model, by x.
fn screws(model: &Model, cover: &str, base: &str) -> Vec<Stack> {
    let bodies = bodies(model, [cover, base]);
    let walls = |body: usize| {
        let faces = (1u32..).zip(&bodies[body].description.faces);
        let walls = faces
            .filter(|(_, face)| matches!(face.surface, Surface::Cylinder { .. }))
            .map(|(face, _)| Wall { body, face });
        Entry::Feature(walls.collect())
    };
    let entries = [walls(0), walls(1)];
    let holes = Holes {
        entries: &entries,
        diameter: mm(8.0),
        head: mm(13.0),
        nut: None,
    };
    let reading = stacks(&Bodies::of(bodies), &holes);
    assert_eq!(reading.faults, []);
    let mut screws: Vec<Stack> = reading.stacks.into_iter().flatten().collect();
    screws.sort_by(|a, b| a.head.center[0].total_cmp(&b.head.center[0]));
    screws
}

#[test]
fn a_cover_grows_and_the_tapped_holes_under_it_stay() {
    // The base: 48000 − 2(π·3.4²·16 + π·3.4²·(3.4 / tan 59°)/3). The cover, 10 thick:
    // 24000 − 2π·4.5²·10; and 15: 36000 − 2π·4.5²·15.
    for (cover, volume) in [(10.0, 22_727.654_975), (15.0, 34_091.482_463)] {
        let model = built(&plates(cover, 20.0, "16"));
        assert_close("cover", summary(&model, "h0000001").volume, volume, 1e-10);
        assert_close(
            "base",
            summary(&model, "h0000002").volume,
            46_788.400_338,
            1e-10,
        );
        let screws = screws(&model, "h0000001", "h0000002");
        assert_eq!(screws.len(), 2);
        let bodies = Bodies::of(bodies(&model, ["h0000001", "h0000002"]));
        let holes: Vec<&Hole> = screws.iter().flat_map(Stack::holes).collect();
        for (screw, x) in screws.iter().zip([15.0, 45.0]) {
            assert_close("where it is", screw.head.center[0], x, 1e-9);
            assert_close("its head", screw.head.center[2], 20.0 + cover, 1e-9);
            assert_eq!(screw.plates.len(), 1);
            assert_eq!(screw.plates[0].thickness, mm(cover));
            let Foot::Tapped(tapped) = &screw.foot else {
                panic!("{:?}", screw.foot)
            };
            assert_eq!((tapped.from, tapped.to), (mm(0.0), Some(mm(16.0))));
            assert_eq!(tapped.end(&[]), Some(HoleEnd::Closed { at: mm(16.0) }));
            // Each is 15 from its end of the base, and 20 from its sides.
            let beside = neighbours(&tapped.hole, holes.iter().copied());
            let edges = Edges::of(&bodies, tapped, &beside).unwrap();
            assert_eq!(edges.reach(&[]).unwrap().edge, mm(15.0));
            // An M8 × 25 and a washer 1.6 thick: 13.4 in under 10, 8.4 under 15.
            let engaged = screw.engaged(mm(16.0), mm(25.0), mm(25.0), mm(1.6));
            assert_eq!(engaged, Some(mm(23.4 - cover)));
        }
    }
}

#[test]
fn the_plates_of_the_bodies_note_are_drawn_the_same_way() {
    // docs/ports/bodies.md's two plates, the lower 15 thick and tapped 12 deep: 36000 −
    // 2(π·3.4²·12 + π·3.4²·(3.4 / tan 59°)/3); the upper from 10 to 12 thick, 28800 −
    // 2π·4.5²·12.
    for (cover, volume) in [(10.0, 22_727.654_975), (12.0, 27_273.185_970)] {
        let model = built(&plates(cover, 15.0, "12"));
        assert_close("upper", summary(&model, "h0000001").volume, volume, 1e-10);
        assert_close(
            "lower",
            summary(&model, "h0000002").volume,
            35_078.934_827,
            1e-10,
        );
        for screw in screws(&model, "h0000001", "h0000002") {
            assert_eq!(screw.plates[0].thickness, mm(cover));
        }
    }
}
