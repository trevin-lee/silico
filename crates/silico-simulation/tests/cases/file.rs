//! `cases.json` (tests/simulation): the answers by hand, as by_hand.py works and writes them.
//! What its `about` says of each part is what's done with it here. A key this doesn't know
//! refuses the file, so nothing in it goes unread.

use std::collections::BTreeMap;

use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct File {
    #[serde(rename = "about")]
    _about: BTreeMap<String, String>,
    pub shapes: BTreeMap<String, Shape>,
    pub cases: Vec<Case>,
}

pub fn read() -> File {
    let text = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/simulation/cases.json"
    ));
    serde_json::from_str(text).unwrap()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shape {
    pub pads: Vec<Pad>,
    pub volume: f64,
    pub area: f64,
    pub automatic_size: f64,
    /// A normal for each plane a load's direction names.
    #[serde(default)]
    pub planes: BTreeMap<String, [f64; 3]>,
    pub faces: BTreeMap<String, Face>,
}

/// A sketch's pad: the outline's plane, and how far it's drawn out.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pad {
    pub origin: [f64; 3],
    pub x: [f64; 3],
    pub y: [f64; 3],
    pub outline: Vec<Step>,
    pub vector: [f64; 3],
}

/// A step along an outline, anticlockwise about its plane's normal, from where the last ended:
/// a line to a corner, or an arc to one; or a circle, the whole of it.
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Step {
    To([f64; 2]),
    Arc {
        arc_about: [f64; 2],
        clockwise: bool,
        to: [f64; 2],
    },
    Circle {
        circle_about: [f64; 2],
        radius: f64,
    },
}

/// What the kernel's face is found by: a flat one's normal, or a cylinder's radius.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Face {
    pub normal: Option<[f64; 3]>,
    pub radius: Option<f64>,
    pub area: f64,
    pub centre: [f64; 3],
    /// Its two far corners, where others are in its plane. No shape of the file's has such.
    #[serde(skip)]
    pub ends: Option<[[f64; 3]; 2]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub name: String,
    /// The design's row.
    pub row: String,
    pub kind: Kind,
    /// None, with no fixtures and no loads, for the one below the road.
    pub shape: Option<String>,
    pub material: Material,
    pub fixtures: Option<Vec<Fixture>>,
    pub loads: Option<Vec<Load>>,
    pub size: Option<f64>,
    /// What its error says, where it's to be refused.
    pub refused: Option<String>,
    pub in_turn: Option<InTurn>,
    pub expected: Vec<Expected>,
    #[serde(rename = "note")]
    _note: String,
}

impl Case {
    /// How `row` is judged: as the case is, unless it says otherwise.
    pub fn kind_of(&self, row: &Expected) -> Kind {
        row.kind.unwrap_or(self.kind)
    }

    /// Whether it takes two meshes, as one with a smooth value does.
    pub fn is_smooth(&self) -> bool {
        self.expected
            .iter()
            .any(|row| self.kind_of(row) == Kind::Smooth)
    }
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Exact,
    Smooth,
    Theory,
    Published,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Material {
    pub density: Option<f64>,
    pub elastic_modulus: f64,
    pub poisson_ratio: f64,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Fixture {
    Fixed { faces: Vec<String> },
    Roller { faces: Vec<String> },
}

impl Fixture {
    pub fn faces(&self) -> &[String] {
        let (Self::Fixed { faces } | Self::Roller { faces }) = self;
        faces
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Load {
    Force {
        force: f64,
        share: Share,
        faces: Vec<String>,
        along: Along,
        reversed: bool,
    },
    Pressure {
        pressure: f64,
        faces: Vec<String>,
        reversed: bool,
    },
    Gravity {
        acceleration: f64,
        along: Along,
        reversed: bool,
    },
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Share {
    Each,
    Total,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Along {
    Normal,
    X,
    Y,
    Z,
    Face(String),
    Plane(String),
}

/// One load at a time, and what holds the body against each.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InTurn {
    pub about: [f64; 3],
    pub formula: String,
    pub source: String,
    pub bound: f64,
    /// What each row's own is.
    #[serde(rename = "of")]
    _of: String,
    pub rows: Vec<Row>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub name: String,
    pub load: Load,
    pub force: [f64; 3],
    pub moment: [f64; 3],
    pub moment_about: [f64; 3],
    /// The size of a force and of a moment that `bound` is a share of.
    pub of: [f64; 2],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expected {
    pub what: What,
    /// The direction, for a part along one.
    pub along: Option<[f64; 3]>,
    #[serde(rename = "where")]
    pub at: Where,
    pub value: Value,
    pub unit: String,
    /// The size that `bound` is a share of, where the value has none of its own, and why.
    pub of: Option<(f64, String)>,
    pub formula: String,
    pub source: String,
    pub kind: Option<Kind>,
    pub floor: Option<f64>,
    pub bound: f64,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum What {
    VonMises,
    /// All six parts: xx, yy, zz, xy, yz, zx.
    Stress,
    /// Its part square to a cut that faces along `along`.
    StressAlong,
    /// The same round z, and out from it.
    HoopStress,
    RadialStress,
    Movement,
    MovementAlong,
    /// Out from z.
    MovementOutward,
    HighestStress,
    GreatestMovement,
    /// A fixture's reaction.
    Force,
    /// The same, about the origin.
    Moment,
    /// What a face takes of the case's one force.
    Share,
}

impl What {
    pub fn unit(self) -> &'static str {
        match self {
            Self::VonMises
            | Self::Stress
            | Self::StressAlong
            | Self::HoopStress
            | Self::RadialStress
            | Self::HighestStress => "MPa",
            Self::Movement
            | Self::MovementAlong
            | Self::MovementOutward
            | Self::GreatestMovement => "mm",
            Self::Force | Self::Share => "N",
            Self::Moment => "N m",
        }
    }
}

#[derive(Deserialize, Debug)]
pub enum Where {
    #[serde(rename = "every node")]
    EveryNode,
    /// The nodes on every face of any one list.
    #[serde(rename = "on")]
    On(Vec<Vec<String>>),
    #[serde(rename = "at")]
    At([f64; 3]),
    /// The fixture that holds this face.
    #[serde(rename = "fixture")]
    Fixture(String),
    #[serde(rename = "every fixture")]
    EveryFixture,
    #[serde(rename = "face")]
    Face(String),
}

/// A number, or a few that are one value.
#[derive(Deserialize)]
#[serde(untagged)]
pub enum Value {
    One(f64),
    Parts(Vec<f64>),
}

impl Value {
    pub fn parts(&self) -> &[f64] {
        match self {
            Self::One(one) => std::slice::from_ref(one),
            Self::Parts(parts) => parts,
        }
    }
}

#[test]
fn a_key_no_step_has_is_refused() {
    let circle = r#"{"circle_about": [0, 0], "radius": 10}"#;
    let clockwise = r#"{"circle_about": [0, 0], "radius": 10, "clockwise": true}"#;
    assert!(serde_json::from_str::<Step>(circle).is_ok());
    assert!(serde_json::from_str::<Step>(clockwise).is_err());
}
