//! The standard sizes a hole is filled from (docs/ports/hole.md, section 3, decision 4):
//! ISO 273's clearance holes and ISO 2306's tap drills, which fill a hole's `diameter`, and
//! the head cuts for ISO 4762's and ISO 10642's socket screws, which fill its `head`, as data
//! the `hole_sizes` read gives the hole dialog and agents. A rebuild never reads them: a hole
//! holds its numbers, and no standard, size, or fit is stored in the file. Each table is
//! FreeCAD 1.1.3's (`src/Mod/PartDesign/App/FeatureHole.cpp`, and the head cuts'
//! `src/Mod/PartDesign/Resources/Hole/*.json`), its rows cross-checked against a published
//! reproduction of the standard (hole.md, sections 3.1 to 3.3); a row that couldn't be is
//! left out.

use crate::document::{Angle, Length};

/// `n` hundredths of a millimetre: every value in the tables is one, written `6_40` for
/// 6.40 mm (and `75` for 0.75 mm).
const fn mm100(n: i64) -> Length {
    Length::from_nm(n * 10_000)
}

/// What a table's values fill in a hole, as `hole_sizes` says so a reader needn't infer it:
/// the clearance and tap-drill tables fill its `diameter`, the head-cut tables its `head`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fills {
    Diameter,
    Head,
}

impl Fills {
    /// Every value, so the schema's words are every word written.
    pub const ALL: [Fills; 2] = [Fills::Diameter, Fills::Head];

    /// The word `hole_sizes` writes.
    pub const fn word(self) -> &'static str {
        match self {
            Fills::Diameter => "diameter",
            Fills::Head => "head",
        }
    }
}

/// A clearance hole's three series, ISO 273's fine, medium, and coarse (H12, H13, H14),
/// SolidWorks' and ASME B18.2.8's close, normal, and loose: the hole's diameters, for the
/// screw of `size` (its nominal `thread` diameter).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clearance {
    pub size: &'static str,
    pub thread: Length,
    pub fine: Length,
    pub medium: Length,
    pub coarse: Length,
}

/// A tapped hole's drill for an ISO metric coarse thread of `size` (its nominal `thread`
/// diameter and its `pitch`): the hole's diameter where the thread isn't modelled, as
/// SolidWorks' tapped hole "cuts the hole at the tap drill diameter".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TapDrill {
    pub size: &'static str,
    pub thread: Length,
    pub pitch: Length,
    pub tap_drill: Length,
}

/// A counterbore for an ISO 4762 socket head cap screw of `size` (its nominal `thread`
/// diameter), as a hole's `head` of type `counterbore` takes it: its `diameter`, DIN 974-1's
/// series 1, and its `depth`, FreeCAD's: the head's greatest height (the thread's diameter)
/// and an allowance, so the head sits below the face (DIN 974-1 fixes no depth).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counterbore {
    pub size: &'static str,
    pub thread: Length,
    pub diameter: Length,
    pub depth: Length,
}

/// A countersink for an ISO 10642 countersunk socket screw of `size` (its nominal `thread`
/// diameter), as a hole's `head` of type `countersink` takes it: its `diameter`, ISO 10642's
/// theoretical greatest head diameter (dk) to a tenth of a millimetre, the screw's own head
/// and not a countersink standard's size, at [`COUNTERSINK_ANGLE`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Countersink {
    pub size: &'static str,
    pub thread: Length,
    pub diameter: Length,
}

/// What a table is, for the read to say: what its values fill in a hole, and where they
/// come from: the standard, its title, the table it was taken from, and the reproduction its
/// rows were checked against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Source {
    pub fills: Fills,
    pub standard: &'static str,
    pub title: &'static str,
    pub taken_from: &'static str,
    pub checked_against: &'static str,
}

/// ISO 273's source (hole.md, section 3.1).
pub const CLEARANCE_SOURCE: Source = Source {
    fills: Fills::Diameter,
    standard: "ISO 273:1979",
    title: "Fasteners - Clearance holes for bolts and screws",
    taken_from: "FreeCAD 1.1.3, src/Mod/PartDesign/App/FeatureHole.cpp, Hole::metricHoleDiameters",
    checked_against: "https://engineeringhardware.com/fastener/clearance-hole-sizes/ (Engineering Hardware, citing ISO 273 and DIN 406), read 2026-12-03",
};

/// ISO 2306's source (hole.md, section 3.2).
pub const TAP_DRILL_SOURCE: Source = Source {
    fills: Fills::Diameter,
    standard: "ISO 2306:1972",
    title: "Drills for use prior to tapping screw threads",
    taken_from: "FreeCAD 1.1.3, src/Mod/PartDesign/App/FeatureHole.cpp, Hole::threadDescription, ISO metric regular",
    checked_against: "https://drillsandcutters.com/metric-tap-and-drill-chart/ (Drills and Cutters), read 2026-12-03",
};

/// The counterbores' source (hole.md, section 3.3): DIN 974-1's for ISO 4762, the depths
/// FreeCAD's.
pub const COUNTERBORE_SOURCE: Source = Source {
    fills: Fills::Head,
    standard: "DIN 974-1:2008-02",
    title: "Diameters of counterbores - Manufacturing dimensions - Part 1: Hexagon socket head cap screws and screws with cheese head or pan head",
    taken_from: "FreeCAD 1.1.3, src/Mod/PartDesign/Resources/Hole/iso4762.json; M3's diameter is DIN 974-1's 6.5, where FreeCAD's is 6",
    checked_against: "https://api.pageplace.de/preview/DT0400.9783410231622_A34075842/preview-9783410231622_A34075842.pdf (DIN Media's table book of screws, nuts, and accessories, reproducing DIN 974-1:2008-02, table 1, series 1), for the diameter; https://schraube-mutter.de/bohrtabelle-fuer-zylinderschrauben/ (Schraube & Mutter, DIN 974-1's counterbore depths for ISO 4762), for the depth, and https://neue-physik.de/353.9_Senkungen.php (DIN 974-1's counterbores for ISO 4762: M3's 6.5 by 3.4), for M3's; read 2026-12-12",
};

/// The screw the counterbores are for.
pub const COUNTERBORE_SCREW: &str = "ISO 4762, hexagon socket head cap screws";

/// ISO 10642's countersinks (hole.md, section 3.3).
pub const COUNTERSINK_SOURCE: Source = Source {
    fills: Fills::Head,
    standard: "ISO 10642",
    title: "Hexagon socket countersunk head screws",
    taken_from: "FreeCAD 1.1.3, src/Mod/PartDesign/Resources/Hole/iso10642.json",
    checked_against: "https://www.westfieldfasteners.co.uk/Standards/ScrewBolt_SHCsk_M.html (Westfield Fasteners, ISO 10642's dimensions, M2 to M20: the head's theoretical greatest diameter), read 2026-12-12",
};

/// The screw the countersinks are for.
pub const COUNTERSINK_SCREW: &str = "ISO 10642, hexagon socket countersunk head screws";

/// Every countersink's included angle: ISO 10642's head is a 90° cone.
pub const COUNTERSINK_ANGLE: Angle = Angle::from_ndeg(90_000_000_000);

/// ISO 273's clearance holes, M1 to M64, by size: FreeCAD 1.1.3's rows that the
/// reproduction lists (it lists neither M1.8 nor M4.5, which are left out).
pub const CLEARANCE: [Clearance; 33] = [
    Clearance {
        size: "M1",
        thread: mm100(1_00),
        fine: mm100(1_10),
        medium: mm100(1_20),
        coarse: mm100(1_30),
    },
    Clearance {
        size: "M1.2",
        thread: mm100(1_20),
        fine: mm100(1_30),
        medium: mm100(1_40),
        coarse: mm100(1_50),
    },
    Clearance {
        size: "M1.4",
        thread: mm100(1_40),
        fine: mm100(1_50),
        medium: mm100(1_60),
        coarse: mm100(1_80),
    },
    Clearance {
        size: "M1.6",
        thread: mm100(1_60),
        fine: mm100(1_70),
        medium: mm100(1_80),
        coarse: mm100(2_00),
    },
    Clearance {
        size: "M2",
        thread: mm100(2_00),
        fine: mm100(2_20),
        medium: mm100(2_40),
        coarse: mm100(2_60),
    },
    Clearance {
        size: "M2.5",
        thread: mm100(2_50),
        fine: mm100(2_70),
        medium: mm100(2_90),
        coarse: mm100(3_10),
    },
    Clearance {
        size: "M3",
        thread: mm100(3_00),
        fine: mm100(3_20),
        medium: mm100(3_40),
        coarse: mm100(3_60),
    },
    Clearance {
        size: "M3.5",
        thread: mm100(3_50),
        fine: mm100(3_70),
        medium: mm100(3_90),
        coarse: mm100(4_20),
    },
    Clearance {
        size: "M4",
        thread: mm100(4_00),
        fine: mm100(4_30),
        medium: mm100(4_50),
        coarse: mm100(4_80),
    },
    Clearance {
        size: "M5",
        thread: mm100(5_00),
        fine: mm100(5_30),
        medium: mm100(5_50),
        coarse: mm100(5_80),
    },
    Clearance {
        size: "M6",
        thread: mm100(6_00),
        fine: mm100(6_40),
        medium: mm100(6_60),
        coarse: mm100(7_00),
    },
    Clearance {
        size: "M7",
        thread: mm100(7_00),
        fine: mm100(7_40),
        medium: mm100(7_60),
        coarse: mm100(8_00),
    },
    Clearance {
        size: "M8",
        thread: mm100(8_00),
        fine: mm100(8_40),
        medium: mm100(9_00),
        coarse: mm100(10_00),
    },
    Clearance {
        size: "M10",
        thread: mm100(10_00),
        fine: mm100(10_50),
        medium: mm100(11_00),
        coarse: mm100(12_00),
    },
    Clearance {
        size: "M12",
        thread: mm100(12_00),
        fine: mm100(13_00),
        medium: mm100(13_50),
        coarse: mm100(14_50),
    },
    Clearance {
        size: "M14",
        thread: mm100(14_00),
        fine: mm100(15_00),
        medium: mm100(15_50),
        coarse: mm100(16_50),
    },
    Clearance {
        size: "M16",
        thread: mm100(16_00),
        fine: mm100(17_00),
        medium: mm100(17_50),
        coarse: mm100(18_50),
    },
    Clearance {
        size: "M18",
        thread: mm100(18_00),
        fine: mm100(19_00),
        medium: mm100(20_00),
        coarse: mm100(21_00),
    },
    Clearance {
        size: "M20",
        thread: mm100(20_00),
        fine: mm100(21_00),
        medium: mm100(22_00),
        coarse: mm100(24_00),
    },
    Clearance {
        size: "M22",
        thread: mm100(22_00),
        fine: mm100(23_00),
        medium: mm100(24_00),
        coarse: mm100(26_00),
    },
    Clearance {
        size: "M24",
        thread: mm100(24_00),
        fine: mm100(25_00),
        medium: mm100(26_00),
        coarse: mm100(28_00),
    },
    Clearance {
        size: "M27",
        thread: mm100(27_00),
        fine: mm100(28_00),
        medium: mm100(30_00),
        coarse: mm100(32_00),
    },
    Clearance {
        size: "M30",
        thread: mm100(30_00),
        fine: mm100(31_00),
        medium: mm100(33_00),
        coarse: mm100(35_00),
    },
    Clearance {
        size: "M33",
        thread: mm100(33_00),
        fine: mm100(34_00),
        medium: mm100(36_00),
        coarse: mm100(38_00),
    },
    Clearance {
        size: "M36",
        thread: mm100(36_00),
        fine: mm100(37_00),
        medium: mm100(39_00),
        coarse: mm100(42_00),
    },
    Clearance {
        size: "M39",
        thread: mm100(39_00),
        fine: mm100(40_00),
        medium: mm100(42_00),
        coarse: mm100(45_00),
    },
    Clearance {
        size: "M42",
        thread: mm100(42_00),
        fine: mm100(43_00),
        medium: mm100(45_00),
        coarse: mm100(48_00),
    },
    Clearance {
        size: "M45",
        thread: mm100(45_00),
        fine: mm100(46_00),
        medium: mm100(48_00),
        coarse: mm100(52_00),
    },
    Clearance {
        size: "M48",
        thread: mm100(48_00),
        fine: mm100(50_00),
        medium: mm100(52_00),
        coarse: mm100(56_00),
    },
    Clearance {
        size: "M52",
        thread: mm100(52_00),
        fine: mm100(54_00),
        medium: mm100(56_00),
        coarse: mm100(62_00),
    },
    Clearance {
        size: "M56",
        thread: mm100(56_00),
        fine: mm100(58_00),
        medium: mm100(62_00),
        coarse: mm100(66_00),
    },
    Clearance {
        size: "M60",
        thread: mm100(60_00),
        fine: mm100(62_00),
        medium: mm100(66_00),
        coarse: mm100(70_00),
    },
    Clearance {
        size: "M64",
        thread: mm100(64_00),
        fine: mm100(66_00),
        medium: mm100(70_00),
        coarse: mm100(74_00),
    },
];

/// ISO 2306's tap drills for ISO metric coarse threads, M1 to M30, by size: FreeCAD
/// 1.1.3's rows the reproduction agrees on (its rows past M30 aren't cross-checked).
pub const TAP_DRILL: [TapDrill; 29] = [
    TapDrill {
        size: "M1",
        thread: mm100(1_00),
        pitch: mm100(25),
        tap_drill: mm100(75),
    },
    TapDrill {
        size: "M1.1",
        thread: mm100(1_10),
        pitch: mm100(25),
        tap_drill: mm100(85),
    },
    TapDrill {
        size: "M1.2",
        thread: mm100(1_20),
        pitch: mm100(25),
        tap_drill: mm100(95),
    },
    TapDrill {
        size: "M1.4",
        thread: mm100(1_40),
        pitch: mm100(30),
        tap_drill: mm100(1_10),
    },
    TapDrill {
        size: "M1.6",
        thread: mm100(1_60),
        pitch: mm100(35),
        tap_drill: mm100(1_25),
    },
    TapDrill {
        size: "M1.8",
        thread: mm100(1_80),
        pitch: mm100(35),
        tap_drill: mm100(1_45),
    },
    TapDrill {
        size: "M2",
        thread: mm100(2_00),
        pitch: mm100(40),
        tap_drill: mm100(1_60),
    },
    TapDrill {
        size: "M2.2",
        thread: mm100(2_20),
        pitch: mm100(45),
        tap_drill: mm100(1_75),
    },
    TapDrill {
        size: "M2.5",
        thread: mm100(2_50),
        pitch: mm100(45),
        tap_drill: mm100(2_05),
    },
    TapDrill {
        size: "M3",
        thread: mm100(3_00),
        pitch: mm100(50),
        tap_drill: mm100(2_50),
    },
    TapDrill {
        size: "M3.5",
        thread: mm100(3_50),
        pitch: mm100(60),
        tap_drill: mm100(2_90),
    },
    TapDrill {
        size: "M4",
        thread: mm100(4_00),
        pitch: mm100(70),
        tap_drill: mm100(3_30),
    },
    TapDrill {
        size: "M4.5",
        thread: mm100(4_50),
        pitch: mm100(75),
        tap_drill: mm100(3_70),
    },
    TapDrill {
        size: "M5",
        thread: mm100(5_00),
        pitch: mm100(80),
        tap_drill: mm100(4_20),
    },
    TapDrill {
        size: "M6",
        thread: mm100(6_00),
        pitch: mm100(1_00),
        tap_drill: mm100(5_00),
    },
    TapDrill {
        size: "M7",
        thread: mm100(7_00),
        pitch: mm100(1_00),
        tap_drill: mm100(6_00),
    },
    TapDrill {
        size: "M8",
        thread: mm100(8_00),
        pitch: mm100(1_25),
        tap_drill: mm100(6_80),
    },
    TapDrill {
        size: "M9",
        thread: mm100(9_00),
        pitch: mm100(1_25),
        tap_drill: mm100(7_80),
    },
    TapDrill {
        size: "M10",
        thread: mm100(10_00),
        pitch: mm100(1_50),
        tap_drill: mm100(8_50),
    },
    TapDrill {
        size: "M11",
        thread: mm100(11_00),
        pitch: mm100(1_50),
        tap_drill: mm100(9_50),
    },
    TapDrill {
        size: "M12",
        thread: mm100(12_00),
        pitch: mm100(1_75),
        tap_drill: mm100(10_20),
    },
    TapDrill {
        size: "M14",
        thread: mm100(14_00),
        pitch: mm100(2_00),
        tap_drill: mm100(12_00),
    },
    TapDrill {
        size: "M16",
        thread: mm100(16_00),
        pitch: mm100(2_00),
        tap_drill: mm100(14_00),
    },
    TapDrill {
        size: "M18",
        thread: mm100(18_00),
        pitch: mm100(2_50),
        tap_drill: mm100(15_50),
    },
    TapDrill {
        size: "M20",
        thread: mm100(20_00),
        pitch: mm100(2_50),
        tap_drill: mm100(17_50),
    },
    TapDrill {
        size: "M22",
        thread: mm100(22_00),
        pitch: mm100(2_50),
        tap_drill: mm100(19_50),
    },
    TapDrill {
        size: "M24",
        thread: mm100(24_00),
        pitch: mm100(3_00),
        tap_drill: mm100(21_00),
    },
    TapDrill {
        size: "M27",
        thread: mm100(27_00),
        pitch: mm100(3_00),
        tap_drill: mm100(24_00),
    },
    TapDrill {
        size: "M30",
        thread: mm100(30_00),
        pitch: mm100(3_50),
        tap_drill: mm100(26_50),
    },
];

/// The counterbores for ISO 4762's socket head cap screws, by size: each diameter DIN
/// 974-1:2008's series 1, as DIN Media's table book prints it, and each depth FreeCAD
/// 1.1.3's, where a published table prints it beside that diameter. FreeCAD's M3 is 6 across,
/// so M3's diameter is DIN 974-1's 6.5. Its M1.6, M42, and M48 (no depth published), M2,
/// M2.5, M56, and M64 (no depth published beside DIN 974-1's diameter), and M30 and M33
/// (the published depth not FreeCAD's) are left out (hole.md, section 3.3).
pub const COUNTERBORE: [Counterbore; 15] = [
    Counterbore {
        size: "M3",
        thread: mm100(3_00),
        diameter: mm100(6_50),
        depth: mm100(3_40),
    },
    Counterbore {
        size: "M3.5",
        thread: mm100(3_50),
        diameter: mm100(6_50),
        depth: mm100(3_90),
    },
    Counterbore {
        size: "M4",
        thread: mm100(4_00),
        diameter: mm100(8_00),
        depth: mm100(4_40),
    },
    Counterbore {
        size: "M5",
        thread: mm100(5_00),
        diameter: mm100(10_00),
        depth: mm100(5_40),
    },
    Counterbore {
        size: "M6",
        thread: mm100(6_00),
        diameter: mm100(11_00),
        depth: mm100(6_40),
    },
    Counterbore {
        size: "M8",
        thread: mm100(8_00),
        diameter: mm100(15_00),
        depth: mm100(8_60),
    },
    Counterbore {
        size: "M10",
        thread: mm100(10_00),
        diameter: mm100(18_00),
        depth: mm100(10_60),
    },
    Counterbore {
        size: "M12",
        thread: mm100(12_00),
        diameter: mm100(20_00),
        depth: mm100(12_60),
    },
    Counterbore {
        size: "M14",
        thread: mm100(14_00),
        diameter: mm100(24_00),
        depth: mm100(14_60),
    },
    Counterbore {
        size: "M16",
        thread: mm100(16_00),
        diameter: mm100(26_00),
        depth: mm100(16_60),
    },
    Counterbore {
        size: "M18",
        thread: mm100(18_00),
        diameter: mm100(30_00),
        depth: mm100(18_60),
    },
    Counterbore {
        size: "M20",
        thread: mm100(20_00),
        diameter: mm100(33_00),
        depth: mm100(20_60),
    },
    Counterbore {
        size: "M22",
        thread: mm100(22_00),
        diameter: mm100(36_00),
        depth: mm100(22_80),
    },
    Counterbore {
        size: "M24",
        thread: mm100(24_00),
        diameter: mm100(40_00),
        depth: mm100(24_80),
    },
    Counterbore {
        size: "M36",
        thread: mm100(36_00),
        diameter: mm100(58_00),
        depth: mm100(37_00),
    },
];

/// The 90° countersinks for ISO 10642's countersunk socket screws, M2 to M20, by size:
/// FreeCAD 1.1.3's rows, each ISO 10642's theoretical greatest head diameter to a tenth of a
/// millimetre (its M5 corrected from 12.2 to 11.2 by FreeCAD's `22a107b775`).
pub const COUNTERSINK: [Countersink; 12] = [
    Countersink {
        size: "M2",
        thread: mm100(2_00),
        diameter: mm100(4_70),
    },
    Countersink {
        size: "M2.5",
        thread: mm100(2_50),
        diameter: mm100(5_90),
    },
    Countersink {
        size: "M3",
        thread: mm100(3_00),
        diameter: mm100(6_70),
    },
    Countersink {
        size: "M4",
        thread: mm100(4_00),
        diameter: mm100(9_00),
    },
    Countersink {
        size: "M5",
        thread: mm100(5_00),
        diameter: mm100(11_20),
    },
    Countersink {
        size: "M6",
        thread: mm100(6_00),
        diameter: mm100(13_40),
    },
    Countersink {
        size: "M8",
        thread: mm100(8_00),
        diameter: mm100(17_90),
    },
    Countersink {
        size: "M10",
        thread: mm100(10_00),
        diameter: mm100(22_40),
    },
    Countersink {
        size: "M12",
        thread: mm100(12_00),
        diameter: mm100(26_90),
    },
    Countersink {
        size: "M14",
        thread: mm100(14_00),
        diameter: mm100(30_80),
    },
    Countersink {
        size: "M16",
        thread: mm100(16_00),
        diameter: mm100(33_60),
    },
    Countersink {
        size: "M20",
        thread: mm100(20_00),
        diameter: mm100(40_30),
    },
];
