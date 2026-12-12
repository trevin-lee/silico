//! `hole_sizes`'s wire types (docs/ports/hole.md, section 7.8, decision 4): its request, which
//! has no fields; its result, the standard tables a hole's `diameter` and `head` are filled from
//! ([`crate::hole_sizes`]); and the mirrors its snapshot, `commands/hole_sizes.json`, is
//! generated from.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator};

use super::{Json, RequestFields, ToWire, wire_shape, words};
use crate::command::Problems;
use crate::document::json::Node;
use crate::document::{Angle, Length};
use crate::hole_sizes::{
    CLEARANCE, CLEARANCE_SOURCE, COUNTERBORE, COUNTERBORE_SCREW, COUNTERBORE_SOURCE, COUNTERSINK,
    COUNTERSINK_ANGLE, COUNTERSINK_SCREW, COUNTERSINK_SOURCE, Fills, Source, TAP_DRILL,
    TAP_DRILL_SOURCE,
};

/// A `hole_sizes` request: it has no fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoleSizesRequest;

impl HoleSizesRequest {
    /// The request `node` holds, an object with no members, or every reason it's refused.
    pub fn read(node: &Node) -> Result<Self, Problems> {
        RequestFields::read(node, |_| Some(HoleSizesRequest))
    }
}

impl ToWire for HoleSizesRequest {
    /// `{}`.
    fn to_wire(&self) -> Json<'_> {
        Json::object([])
    }
}

/// `hole_sizes`'s answer: every table, as [`crate::hole_sizes`] holds them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoleSizes;

fn source(source: &'static Source) -> [(&'static str, Json<'static>); 5] {
    [
        ("fills", Json::str(source.fills.word())),
        ("standard", Json::str(source.standard)),
        ("title", Json::str(source.title)),
        ("taken_from", Json::str(source.taken_from)),
        ("checked_against", Json::str(source.checked_against)),
    ]
}

impl ToWire for HoleSizes {
    fn to_wire(&self) -> Json<'_> {
        let clearance = CLEARANCE.iter().map(|row| {
            Json::object([
                ("size", Json::str(row.size)),
                ("thread", Json::length(row.thread)),
                ("fine", Json::length(row.fine)),
                ("medium", Json::length(row.medium)),
                ("coarse", Json::length(row.coarse)),
            ])
        });
        let tap_drill = TAP_DRILL.iter().map(|row| {
            Json::object([
                ("size", Json::str(row.size)),
                ("thread", Json::length(row.thread)),
                ("pitch", Json::length(row.pitch)),
                ("tap_drill", Json::length(row.tap_drill)),
            ])
        });
        let counterbore = COUNTERBORE.iter().map(|row| {
            Json::object([
                ("size", Json::str(row.size)),
                ("thread", Json::length(row.thread)),
                ("diameter", Json::length(row.diameter)),
                ("depth", Json::length(row.depth)),
            ])
        });
        let countersink = COUNTERSINK.iter().map(|row| {
            Json::object([
                ("size", Json::str(row.size)),
                ("thread", Json::length(row.thread)),
                ("diameter", Json::length(row.diameter)),
            ])
        });
        let table = |cited: &'static Source, rows: Json<'static>| {
            Json::object(source(cited).into_iter().chain([("rows", rows)]))
        };
        // A head-cut table also names the screw it's for, and a countersink's its angle,
        // before its rows.
        let head_table = |cited: &'static Source,
                          screw: &'static str,
                          angle: Option<Angle>,
                          rows: Json<'static>| {
            Json::object(
                source(cited)
                    .into_iter()
                    .chain([("screw", Json::str(screw))])
                    .chain(angle.map(|angle| ("angle", Json::angle(angle))))
                    .chain([("rows", rows)]),
            )
        };
        Json::object([
            (
                "clearance",
                table(&CLEARANCE_SOURCE, Json::array(clearance)),
            ),
            (
                "tap_drill",
                table(&TAP_DRILL_SOURCE, Json::array(tap_drill)),
            ),
            (
                "counterbore",
                head_table(
                    &COUNTERBORE_SOURCE,
                    COUNTERBORE_SCREW,
                    None,
                    Json::array(counterbore),
                ),
            ),
            (
                "countersink",
                head_table(
                    &COUNTERSINK_SOURCE,
                    COUNTERSINK_SCREW,
                    Some(COUNTERSINK_ANGLE),
                    Json::array(countersink),
                ),
            ),
        ])
    }
}

/// `hole_sizes`'s request: it has no fields. It takes no session, so its response's
/// `session` is null.
#[derive(JsonSchema)]
#[schemars(rename = "HoleSizesRequest", transform = wire_shape)]
pub struct HoleSizesRequestSchema {}

/// `hole_sizes`'s result: the standard sizes a hole is filled from, as the hole dialog fills
/// one (docs/ports/hole.md, section 3). A hole holds only the numbers (`diameter`, `head`):
/// no standard, size, or fit is stored, so a value taken from here may be changed freely.
#[derive(JsonSchema)]
#[schemars(rename = "HoleSizesResult", transform = wire_shape)]
pub struct HoleSizesResultSchema {
    /// ISO 273's clearance holes for metric screws: a hole's `diameter` for a screw that
    /// passes through, by size and fit.
    pub clearance: ClearanceTableSchema,
    /// ISO 2306's tap drills for ISO metric coarse threads: a tapped hole's `diameter`, the
    /// thread not modelled, by size.
    pub tap_drill: TapDrillTableSchema,
    /// DIN 974-1's counterbores for ISO 4762's socket head cap screws: a hole's `head` of type
    /// `counterbore`, its `diameter` and `depth`, by size.
    pub counterbore: CounterboreTableSchema,
    /// The 90° countersinks for ISO 10642's countersunk socket screws: a hole's `head` of
    /// type `countersink`, its `diameter` and `angle`, by size.
    pub countersink: CountersinkTableSchema,
}

/// What a table's values fill in a hole.
pub struct FillsSchema;

impl JsonSchema for FillsSchema {
    fn schema_name() -> Cow<'static, str> {
        "Fills".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        words(
            "What a table's values fill in a hole: `diameter`, its `diameter`. (The head-cut \
             tables, when they come, fill its `head`.)",
            Fills::ALL.map(Fills::word),
        )
    }
}

/// ISO 273's clearance holes, with where they come from.
#[derive(JsonSchema)]
#[schemars(rename = "ClearanceTable", transform = wire_shape)]
pub struct ClearanceTableSchema {
    /// What its values fill: `diameter`.
    pub fills: FillsSchema,
    /// The standard, `ISO 273:1979`.
    pub standard: String,
    /// The standard's title.
    pub title: String,
    /// The table the values were taken from: FreeCAD 1.1.3's.
    pub taken_from: String,
    /// The published reproduction of the standard each row was checked against, and when
    /// it was read. A row it doesn't list isn't given.
    pub checked_against: String,
    /// Each size, from the smallest.
    pub rows: Vec<ClearanceRowSchema>,
}

/// A clearance hole's diameters for one screw size, in each of ISO 273's three series:
/// fine (H12), medium (H13), and coarse (H14), SolidWorks' close, normal, and loose.
#[derive(JsonSchema)]
#[schemars(rename = "ClearanceRow", transform = wire_shape)]
pub struct ClearanceRowSchema {
    /// The screw's size, `M6`.
    pub size: String,
    /// The screw's nominal diameter.
    pub thread: Length,
    /// The fine series' hole diameter (close).
    pub fine: Length,
    /// The medium series' hole diameter (normal): the hole dialog's first fit.
    pub medium: Length,
    /// The coarse series' hole diameter (loose).
    pub coarse: Length,
}

/// ISO 2306's tap drills, with where they come from.
#[derive(JsonSchema)]
#[schemars(rename = "TapDrillTable", transform = wire_shape)]
pub struct TapDrillTableSchema {
    /// What its values fill: `diameter`.
    pub fills: FillsSchema,
    /// The standard, `ISO 2306:1972`.
    pub standard: String,
    /// The standard's title.
    pub title: String,
    /// The table the values were taken from: FreeCAD 1.1.3's.
    pub taken_from: String,
    /// The published reproduction of the standard each row was checked against, and when
    /// it was read. A row it doesn't list isn't given.
    pub checked_against: String,
    /// Each size, from the smallest.
    pub rows: Vec<TapDrillRowSchema>,
}

/// The drill for one ISO metric coarse thread: a tapped hole's diameter, the thread not
/// modelled (SolidWorks' tapped hole "cuts the hole at the tap drill diameter").
#[derive(JsonSchema)]
#[schemars(rename = "TapDrillRow", transform = wire_shape)]
pub struct TapDrillRowSchema {
    /// The thread's size, `M6`.
    pub size: String,
    /// The thread's nominal diameter.
    pub thread: Length,
    /// The thread's pitch, coarse.
    pub pitch: Length,
    /// The tap drill's diameter.
    pub tap_drill: Length,
}

/// DIN 974-1's counterbores for ISO 4762's screws, with where they come from.
#[derive(JsonSchema)]
#[schemars(rename = "CounterboreTable", transform = wire_shape)]
pub struct CounterboreTableSchema {
    /// What its values fill: `head`.
    pub fills: FillsSchema,
    /// The standard the counterbores' diameters are from, `DIN 974-1:2008-02`.
    pub standard: String,
    /// The standard's title.
    pub title: String,
    /// The table the values were taken from, FreeCAD 1.1.3's, and each value that isn't its.
    pub taken_from: String,
    /// The published reproductions each row's diameter and depth were checked against, and
    /// when they were read. A row they don't agree on isn't given.
    pub checked_against: String,
    /// The screw the counterbores are for: ISO 4762's socket head cap screws.
    pub screw: String,
    /// Each size, from the smallest.
    pub rows: Vec<CounterboreRowSchema>,
}

/// A counterbore for one ISO 4762 screw size, which sinks the screw's head below the face:
/// a hole's `head` of type `counterbore`.
#[derive(JsonSchema)]
#[schemars(rename = "CounterboreRow", transform = wire_shape)]
pub struct CounterboreRowSchema {
    /// The screw's size, `M6`.
    pub size: String,
    /// The screw's nominal diameter.
    pub thread: Length,
    /// The counterbore's diameter, DIN 974-1's series 1 (no washer): the head's `diameter`.
    pub diameter: Length,
    /// The counterbore's depth, the screw head's greatest height and an allowance (DIN 974-1
    /// fixes no depth): the head's `depth`.
    pub depth: Length,
}

/// The countersinks for ISO 10642's screws, with where they come from.
#[derive(JsonSchema)]
#[schemars(rename = "CountersinkTable", transform = wire_shape)]
pub struct CountersinkTableSchema {
    /// What its values fill: `head`.
    pub fills: FillsSchema,
    /// The standard, `ISO 10642`.
    pub standard: String,
    /// The standard's title.
    pub title: String,
    /// The table the values were taken from: FreeCAD 1.1.3's.
    pub taken_from: String,
    /// The published reproduction of the standard each row was checked against, and when
    /// it was read. A row it doesn't agree with isn't given.
    pub checked_against: String,
    /// The screw the countersinks are for: ISO 10642's countersunk socket screws.
    pub screw: String,
    /// Every countersink's included angle, 90: the head's `angle`.
    pub angle: Angle,
    /// Each size, from the smallest.
    pub rows: Vec<CountersinkRowSchema>,
}

/// A countersink for one ISO 10642 screw size: a hole's `head` of type `countersink`, at the
/// table's `angle`.
#[derive(JsonSchema)]
#[schemars(rename = "CountersinkRow", transform = wire_shape)]
pub struct CountersinkRowSchema {
    /// The screw's size, `M6`.
    pub size: String,
    /// The screw's nominal diameter.
    pub thread: Length,
    /// The countersink's diameter at the face: ISO 10642's theoretical greatest head
    /// diameter (dk) to a tenth of a millimetre, the screw's own head and not a countersink
    /// standard's size. The head's `diameter`.
    pub diameter: Length,
}
