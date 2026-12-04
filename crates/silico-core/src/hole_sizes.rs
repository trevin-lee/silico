//! The standard sizes a hole is filled from (docs/ports/hole.md, section 3, decision 4):
//! ISO 273's clearance holes and ISO 2306's tap drills, as data the `hole_sizes` read gives
//! the hole dialog and agents. A rebuild never reads them: a hole holds its numbers, and no
//! standard, size, or fit is stored in the file. Each table is FreeCAD 1.1.3's
//! (`src/Mod/PartDesign/App/FeatureHole.cpp`), its rows cross-checked against a published
//! reproduction of the standard (hole.md, sections 3.1 and 3.2); a row that couldn't be is
//! left out.

/// A clearance hole's three series, ISO 273's fine, medium, and coarse (H12, H13, H14),
/// SolidWorks' and ASME B18.2.8's close, normal, and loose: diameters in millimetres, for the
/// screw of `size` (its nominal `thread` diameter).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clearance {
    pub size: &'static str,
    pub thread: f64,
    pub fine: f64,
    pub medium: f64,
    pub coarse: f64,
}

/// A tapped hole's drill for an ISO metric coarse thread of `size` (its nominal `thread`
/// diameter and its `pitch`): the hole's diameter where the thread isn't modelled, as
/// SolidWorks' tapped hole "cuts the hole at the tap drill diameter". Millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TapDrill {
    pub size: &'static str,
    pub thread: f64,
    pub pitch: f64,
    pub tap_drill: f64,
}

/// Where a table's values come from, for the read to cite: the standard, its title, the
/// table it was taken from, and the reproduction its rows were checked against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Source {
    pub standard: &'static str,
    pub title: &'static str,
    pub taken_from: &'static str,
    pub checked_against: &'static str,
}

/// ISO 273's source (hole.md, section 3.1).
pub const CLEARANCE_SOURCE: Source = Source {
    standard: "ISO 273:1979",
    title: "Fasteners - Clearance holes for bolts and screws",
    taken_from: "FreeCAD 1.1.3, src/Mod/PartDesign/App/FeatureHole.cpp, Hole::metricHoleDiameters",
    checked_against: "https://engineeringhardware.com/fastener/clearance-hole-sizes/ (Engineering Hardware, citing ISO 273 and DIN 406), read 2026-12-03",
};

/// ISO 2306's source (hole.md, section 3.2).
pub const TAP_DRILL_SOURCE: Source = Source {
    standard: "ISO 2306:1972",
    title: "Drills for use prior to tapping screw threads",
    taken_from: "FreeCAD 1.1.3, src/Mod/PartDesign/App/FeatureHole.cpp, Hole::threadDescription, ISO metric regular",
    checked_against: "https://drillsandcutters.com/metric-tap-and-drill-chart/ (Drills and Cutters), read 2026-12-03",
};

/// ISO 273's clearance holes, M1 to M64, by size: FreeCAD 1.1.3's rows that the
/// reproduction lists (it lists neither M1.8 nor M4.5, which are left out).
pub const CLEARANCE: [Clearance; 33] = [
    Clearance {
        size: "M1",
        thread: 1.0,
        fine: 1.1,
        medium: 1.2,
        coarse: 1.3,
    },
    Clearance {
        size: "M1.2",
        thread: 1.2,
        fine: 1.3,
        medium: 1.4,
        coarse: 1.5,
    },
    Clearance {
        size: "M1.4",
        thread: 1.4,
        fine: 1.5,
        medium: 1.6,
        coarse: 1.8,
    },
    Clearance {
        size: "M1.6",
        thread: 1.6,
        fine: 1.7,
        medium: 1.8,
        coarse: 2.0,
    },
    Clearance {
        size: "M2",
        thread: 2.0,
        fine: 2.2,
        medium: 2.4,
        coarse: 2.6,
    },
    Clearance {
        size: "M2.5",
        thread: 2.5,
        fine: 2.7,
        medium: 2.9,
        coarse: 3.1,
    },
    Clearance {
        size: "M3",
        thread: 3.0,
        fine: 3.2,
        medium: 3.4,
        coarse: 3.6,
    },
    Clearance {
        size: "M3.5",
        thread: 3.5,
        fine: 3.7,
        medium: 3.9,
        coarse: 4.2,
    },
    Clearance {
        size: "M4",
        thread: 4.0,
        fine: 4.3,
        medium: 4.5,
        coarse: 4.8,
    },
    Clearance {
        size: "M5",
        thread: 5.0,
        fine: 5.3,
        medium: 5.5,
        coarse: 5.8,
    },
    Clearance {
        size: "M6",
        thread: 6.0,
        fine: 6.4,
        medium: 6.6,
        coarse: 7.0,
    },
    Clearance {
        size: "M7",
        thread: 7.0,
        fine: 7.4,
        medium: 7.6,
        coarse: 8.0,
    },
    Clearance {
        size: "M8",
        thread: 8.0,
        fine: 8.4,
        medium: 9.0,
        coarse: 10.0,
    },
    Clearance {
        size: "M10",
        thread: 10.0,
        fine: 10.5,
        medium: 11.0,
        coarse: 12.0,
    },
    Clearance {
        size: "M12",
        thread: 12.0,
        fine: 13.0,
        medium: 13.5,
        coarse: 14.5,
    },
    Clearance {
        size: "M14",
        thread: 14.0,
        fine: 15.0,
        medium: 15.5,
        coarse: 16.5,
    },
    Clearance {
        size: "M16",
        thread: 16.0,
        fine: 17.0,
        medium: 17.5,
        coarse: 18.5,
    },
    Clearance {
        size: "M18",
        thread: 18.0,
        fine: 19.0,
        medium: 20.0,
        coarse: 21.0,
    },
    Clearance {
        size: "M20",
        thread: 20.0,
        fine: 21.0,
        medium: 22.0,
        coarse: 24.0,
    },
    Clearance {
        size: "M22",
        thread: 22.0,
        fine: 23.0,
        medium: 24.0,
        coarse: 26.0,
    },
    Clearance {
        size: "M24",
        thread: 24.0,
        fine: 25.0,
        medium: 26.0,
        coarse: 28.0,
    },
    Clearance {
        size: "M27",
        thread: 27.0,
        fine: 28.0,
        medium: 30.0,
        coarse: 32.0,
    },
    Clearance {
        size: "M30",
        thread: 30.0,
        fine: 31.0,
        medium: 33.0,
        coarse: 35.0,
    },
    Clearance {
        size: "M33",
        thread: 33.0,
        fine: 34.0,
        medium: 36.0,
        coarse: 38.0,
    },
    Clearance {
        size: "M36",
        thread: 36.0,
        fine: 37.0,
        medium: 39.0,
        coarse: 42.0,
    },
    Clearance {
        size: "M39",
        thread: 39.0,
        fine: 40.0,
        medium: 42.0,
        coarse: 45.0,
    },
    Clearance {
        size: "M42",
        thread: 42.0,
        fine: 43.0,
        medium: 45.0,
        coarse: 48.0,
    },
    Clearance {
        size: "M45",
        thread: 45.0,
        fine: 46.0,
        medium: 48.0,
        coarse: 52.0,
    },
    Clearance {
        size: "M48",
        thread: 48.0,
        fine: 50.0,
        medium: 52.0,
        coarse: 56.0,
    },
    Clearance {
        size: "M52",
        thread: 52.0,
        fine: 54.0,
        medium: 56.0,
        coarse: 62.0,
    },
    Clearance {
        size: "M56",
        thread: 56.0,
        fine: 58.0,
        medium: 62.0,
        coarse: 66.0,
    },
    Clearance {
        size: "M60",
        thread: 60.0,
        fine: 62.0,
        medium: 66.0,
        coarse: 70.0,
    },
    Clearance {
        size: "M64",
        thread: 64.0,
        fine: 66.0,
        medium: 70.0,
        coarse: 74.0,
    },
];

/// ISO 2306's tap drills for ISO metric coarse threads, M1 to M30, by size: FreeCAD
/// 1.1.3's rows the reproduction agrees on (its rows past M30 aren't cross-checked).
pub const TAP_DRILL: [TapDrill; 29] = [
    TapDrill {
        size: "M1",
        thread: 1.0,
        pitch: 0.25,
        tap_drill: 0.75,
    },
    TapDrill {
        size: "M1.1",
        thread: 1.1,
        pitch: 0.25,
        tap_drill: 0.85,
    },
    TapDrill {
        size: "M1.2",
        thread: 1.2,
        pitch: 0.25,
        tap_drill: 0.95,
    },
    TapDrill {
        size: "M1.4",
        thread: 1.4,
        pitch: 0.3,
        tap_drill: 1.1,
    },
    TapDrill {
        size: "M1.6",
        thread: 1.6,
        pitch: 0.35,
        tap_drill: 1.25,
    },
    TapDrill {
        size: "M1.8",
        thread: 1.8,
        pitch: 0.35,
        tap_drill: 1.45,
    },
    TapDrill {
        size: "M2",
        thread: 2.0,
        pitch: 0.4,
        tap_drill: 1.6,
    },
    TapDrill {
        size: "M2.2",
        thread: 2.2,
        pitch: 0.45,
        tap_drill: 1.75,
    },
    TapDrill {
        size: "M2.5",
        thread: 2.5,
        pitch: 0.45,
        tap_drill: 2.05,
    },
    TapDrill {
        size: "M3",
        thread: 3.0,
        pitch: 0.5,
        tap_drill: 2.5,
    },
    TapDrill {
        size: "M3.5",
        thread: 3.5,
        pitch: 0.6,
        tap_drill: 2.9,
    },
    TapDrill {
        size: "M4",
        thread: 4.0,
        pitch: 0.7,
        tap_drill: 3.3,
    },
    TapDrill {
        size: "M4.5",
        thread: 4.5,
        pitch: 0.75,
        tap_drill: 3.7,
    },
    TapDrill {
        size: "M5",
        thread: 5.0,
        pitch: 0.8,
        tap_drill: 4.2,
    },
    TapDrill {
        size: "M6",
        thread: 6.0,
        pitch: 1.0,
        tap_drill: 5.0,
    },
    TapDrill {
        size: "M7",
        thread: 7.0,
        pitch: 1.0,
        tap_drill: 6.0,
    },
    TapDrill {
        size: "M8",
        thread: 8.0,
        pitch: 1.25,
        tap_drill: 6.8,
    },
    TapDrill {
        size: "M9",
        thread: 9.0,
        pitch: 1.25,
        tap_drill: 7.8,
    },
    TapDrill {
        size: "M10",
        thread: 10.0,
        pitch: 1.5,
        tap_drill: 8.5,
    },
    TapDrill {
        size: "M11",
        thread: 11.0,
        pitch: 1.5,
        tap_drill: 9.5,
    },
    TapDrill {
        size: "M12",
        thread: 12.0,
        pitch: 1.75,
        tap_drill: 10.2,
    },
    TapDrill {
        size: "M14",
        thread: 14.0,
        pitch: 2.0,
        tap_drill: 12.0,
    },
    TapDrill {
        size: "M16",
        thread: 16.0,
        pitch: 2.0,
        tap_drill: 14.0,
    },
    TapDrill {
        size: "M18",
        thread: 18.0,
        pitch: 2.5,
        tap_drill: 15.5,
    },
    TapDrill {
        size: "M20",
        thread: 20.0,
        pitch: 2.5,
        tap_drill: 17.5,
    },
    TapDrill {
        size: "M22",
        thread: 22.0,
        pitch: 2.5,
        tap_drill: 19.5,
    },
    TapDrill {
        size: "M24",
        thread: 24.0,
        pitch: 3.0,
        tap_drill: 21.0,
    },
    TapDrill {
        size: "M27",
        thread: 27.0,
        pitch: 3.0,
        tap_drill: 24.0,
    },
    TapDrill {
        size: "M30",
        thread: 30.0,
        pitch: 3.5,
        tap_drill: 26.5,
    },
];
