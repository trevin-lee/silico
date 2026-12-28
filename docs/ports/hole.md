# Hole

The hole feature: holes drilled into a solid at the points of a sketch, each a simple hole, a counterbore, or a countersink, blind or through all, with a drill point or a flat end. ROADMAP.md puts it after the vertical slice, and docs/roadmap/m6-features.md makes it M6's place 3: this note is the study M6.12 starts from (*Study*, the hole.md bullet). It says what FreeCAD 1.1.3's PartDesign Hole does, its edge cases, the fixes in its history, the tests to port, where SolidWorks and Fusion differ, and the standard sizes, each number with its source. Section 7 is the `hole` type, its refusals, how it's built, and its names: M6.12's design. **It changes the document's format** (a new type, a naming form, and a naming scheme), and **its eight decisions are taken** (the maintainer and Fable, 2026-12-03; *Decisions*, at the end), section 7 written as they settle it.

## Sources

- **FreeCAD 1.1.3** (tag `1.1.3`, `145529fe74`), read from the maintainer's clone. Line numbers without a prefix are 1.1.3's `src/Mod/PartDesign/App/FeatureHole.cpp` (FH, 2,699 lines); `FeatureHole.h` is FHh; `src/Mod/PartDesign/PartDesignTests/TestHole.py` is TH; the head-cut tables are `src/Mod/PartDesign/Resources/Hole/*.json`.
- **FreeCAD's main** at `876271d660`, the history's baseline. 1.1 branched from main at `af2d42a4aa` (2025-11-13). Of the hole files' later commits, two were picked onto the 1.1 branch: `73f848a3d5` (as `01178dfd04`) and `c8efc26982` (as `b4612075b3`); a third branch commit, `a0f1434c43`, sets 1.1.3's `FuzzyTolerance` default to −1, automatic (`FeatureRefine.cpp` 52–53). The rest after 2025-11-13 is main's only (section 4).
- **The oracle, FreeCAD 1.1.3,** run headless on the CI VM (`.pixi/envs/oracle/bin/freecadcmd`), on a probe script of 2026-12-03 (PartDesign `AdditiveBox` bases, `Refine = False`, `BaseProfileType = 7`, threads off). A claim marked *(1.1.3)* was observed there; its numbers are in section 1's table.
- **SolidWorks' and Fusion's help,** read on 2026-12-03 into docs/ux/solidworks.md (§5, *Hole Wizard*) and docs/ux/fusion.md (*Hole*), with each page.
- **The standards,** through the tables FreeCAD ships, each cross-checked against a published reproduction (section 3). ISO's texts are paid for; neither was read.
- docs/ports/sketch-features.md and docs/design/m3.6-sketch-features.md (a pocket's fields, S4's names of a sweep, S5's one solid, S7's change of nothing, S8's no refine), docs/ports/patterns.md and docs/design/m6.0-patterns.md (the kernel's `Copies`, scheme 6, the warning), docs/design/m2.7-naming.md (N7's ranks, N9's sides, N10's copies), and docs/design/m3.2-sketch-format.md (shared points, IDs unique within a sketch).

## 1. What FreeCAD does

`Hole` is a `ProfileBased` (FHh:45), so it's an additive-or-subtractive feature with a `Profile` (a sketch, or a sketch's sub-elements, or a face), a `Reversed`, a `Refine`, and the base feature before it. It's subtractive: its tool is cut from the base.

**Its properties** (FHh:52–78; defaults from FH's constructor): `Diameter` (6), `DepthType` (`Dimension` or `ThroughAll`; `UpToFirst` is commented out, FH:74), `Depth` (25), `DrillPoint` (`Flat` or `Angled`, default `Angled`), `DrillPointAngle` (118°), `DrillForDepth` (false), `HoleCutType` (`None`, `Counterbore`, `Countersink`, `Counterdrill`, FH:99), `HoleCutDiameter`, `HoleCutDepth`, `HoleCutCountersinkAngle` (90°), `HoleCutCustomValues`, `Tapered` and `TaperedAngle` (90°), and the thread's: `Threaded`, `ModelThread`, `ThreadType` (None, ISO metric coarse and fine, UNC, UNF, UNEF, NPT, BSP, BSW, BSF, ISO tyre valve), `ThreadSize`, `ThreadClass`, `ThreadFit` (the clearance: Medium, Fine, Coarse for metric, FH:92), `ThreadDirection`, `ThreadDepthType`, `ThreadDepth`, `ThreadPitch`, `ThreadDiameter`, `UseCustomThreadClearance`, `CustomThreadClearance`; and `BaseProfileType`, which of points, circles, and arcs make holes (FHh:80–89, `774ec2cc93`).

**Two halves.** Most of the 2,699 lines are data and the dialog's state: the thread tables (FH:109–362), ISO 273's clearances (FH:364–420), ASME B18.2.8's (FH:422–450), the tolerance and run-out tables (FH:478–498), the head-cut tables read from JSON (FH:2589–2664), and `onChanged`'s web of which property sets which (FH:1272–1588). Changing `ThreadSize` or `ThreadFit` writes `Diameter`, and a standard head cut writes `HoleCutDiameter` and `HoleCutDepth`, unless `HoleCutCustomValues` is set. The geometry is `execute` (FH:1711–2104), about 400 lines, and reads only the numbers: `Diameter`, the head cut's three, the depth, the drill point, the taper, and the thread for a modelled one.

**How the result is built** (`execute`):

1. **The direction.** The hole's axis is the profile's normal (`getProfileNormal`), or a cylindrical face's axis when the profile is one (`guessNormalDirection`, FH:2166–2180), turned round by `Reversed` (FH:1754). Call it z. The hole goes from the profile's plane along −z, into the base, as a pocket does. x is any unit vector square to z (`computePerpendicular`, FH:2145–2164, normalized since `c2ada8eacd`).
2. **The length.** `Dimension` is `Depth`; `ThroughAll` is `getThroughAllLength()`, 2.02 times the diagonal of the box round the base and the profile (FH:1770). A length of 0 or less is "Hole error: Invalid hole depth" (FH:1780).
3. **The profile.** A closed wire in the plane of x and z, drawn from the axis's top (0, 0) outward, down, and back (FH:1797–1953), with R = `Diameter`/2:
   - **None:** to (R, 0).
   - **Counterbore,** Rc = `HoleCutDiameter`/2, dc = `HoleCutDepth`: to (Rc, 0), down to (Rc, −dc), and in to the wall. It's built by the countersink's code with a half-angle of 90° (FH:1818, `c7f64b12bd`).
   - **Countersink:** to (Rc, 0), then down a cone of half-angle `HoleCutCountersinkAngle`/2 to where it meets the wall, (R, −(Rc − R)/tan(α/2)) (`computeIntersection`, FH:1861–1868). `HoleCutDepth` is ignored (FH:1822): it's set to 0, and the dialog's value is a display.
   - **Counterdrill:** a counterbore, then the cone.
   - Refused: Rc < R, "Hole error: Hole cut diameter too small" (FH:1830); dc > the length (FH:1837) or dc < 0 (FH:1844); a cone meeting the wall below the length, "Hole error: Invalid countersink" (FH:1872). A counterbore of depth 0 is taken *(1.1.3: a plain hole's volume, 9 faces where the plain hole has 8)*; Rc = R fails in OCCT on its edge of no length, "BRep_API: command not done" *(1.1.3)*.
   - **The wall** runs down to the shoulder at (rb, −L), where rb = R − L/tan(taper) (FH:1795; R when not tapered, `e9aeef17ab`).
   - **Flat:** in to (0, −L). **Angled:** the cone of the drill point from the shoulder to the apex at (0, −L − R·tan((180° − a)/2)) (FH:1946), so `Depth` is the depth to the shoulder, the drilling convention (`7306ed28b0`). With `DrillForDepth` the apex is at −L, and the shoulder is where the drill's cone meets the wall (FH:1914–1931). The angle is in (0°, 180°) (FH:1906–1910 and the property's constraint, FH:536–540). The drill point is drawn for a hole through all too, past the base.
   - Back up the axis to (0, 0).
4. **The prototype.** The wire's face revolved a whole turn about z through the origin (`BRepPrimAPI_MakeRevol`, FH:1959), refused if it fails or is empty (FH:1962, 1969). A modelled thread is fused onto it (FH:1972–1986).
5. **The holes** (`findHoles`, FH:2182–2248). For each circle edge (and each arc, when `BaseProfileType` has them) of the profile, a hole at its centre; then for each vertex no edge holds (the sketch's lone points, `getSubTopoShapes(TopAbs_VERTEX, TopAbs_EDGE)`), a hole there. Each is the prototype, its faces mapped as `Modified` from the profile's edge or vertex (`ShapeMapper`, FH:2190–2197), moved to the centre (FH:2200). No duplicate is dropped (section 2). None found is "Hole error: Finding axis failed" (FH:1993).
6. **One cut.** The holes go in one compound (FH:2247), which is also the `AddSubShape` a pattern copies (FH:2000),, cut from the base in one boolean with `FuzzyTolerance` (FH:2023), which is −1, automatic, in 1.1.3. If that throws, each hole is cut in turn, the first failure "Boolean operation failed on profile Edge" and its number (FH:2040–2072).
7. `getSolid` (FH:2025) keeps the result's first solid while the body forbids compounds, and all of them while it allows them, the default; refined if `Refine` is on (FH:2074); the single-solid check after it (FH:2076–2081) then never sees two, as it never has since `883a726d52` added it. So 1.1.3 never refuses a hole that cuts its base in two *(1.1.3, the port review's probe: a bar cut in two keeps one piece silently with `AllowCompound` false, both with it true)*. With no base, the feature's shape is the holes themselves (FH:2002–2005): a positive solid.

**Observed** *(1.1.3)*, on a probe of 2026-12-03, unrefined, threads off:

| Case | Removed (mm³) | By hand | Faces, edges, vertices |
|---|---|---|---|
| ⌀6, 10 deep to the shoulder, 118° point, into a 20 mm cube | 299.732272582 | 9π(10 + 1/tan 59°) = 299.732272582 | 8, 17, 11 |
| ⌀6, 10 deep, flat | 282.743338823 | 90π | 8, 15, 10 |
| ⌀6.6 through a 10 mm plate, counterbore ⌀11 × 6.4 (custom values) | 731.375336126 | π(3.3² · 3.6 + 5.5² · 6.4) = 232.804π | 9, 18, 12 |
| ⌀6.6 through a 10 mm plate, countersink ⌀13.4 × 90° | 503.123969077 | π(3.4/3 · (6.7² + 6.7 · 3.3 + 3.3²) + 3.3² · 6.6) = 160.149333π | 8, 17, 11 |
| A circle and a lone point at its centre, ⌀6, 10 deep, flat | 282.743338823, one hole's | 90π | 8, 15, 10; `AddSubShape` holds 2 solids |
| Four lone points, ⌀6 through a 10 mm plate | 1130.973355292 | 360π | 10, 24, 16 |
| ⌀6, 10 deep, its sketch 5 above the cube's top | 141.371669412 | 45π: the hole starts at the sketch, so half of it is in the air | 8, 15, 10 |
| A line and a lone point, ⌀2 through | 31.415926536 | 10π: the line's ends make no holes | 7, 15, 10 |
| Countersink ⌀12 × 90° on a ⌀6 hole 2 deep | refused, "Hole error: Invalid countersink" | the cone meets the wall 3 down, past 2 | |

## 2. Edge cases

- **Duplicate centres.** A lone point at a circle's centre, or two concentric circles, give two holes at one place. `8cadc2294d` (#11773) dropped them, since a duplicate had left a face blocking a hole; `b2d6787571`, the element-map transfer of 2024-09, rewrote `findHoles` without it, and main hasn't put it back. 1.1.3 builds such a hole right *(1.1.3: one hole's volume, 8 faces)*, since `makeElementBoolean` passes each solid of the compound as a tool of its own, but two coincident tools name two holes' elements on one hole. Silico's shared points make one point one hole by ID, and refuse two points at one place (section 7).
- **The profile normal and x.** x wasn't unit length before `c2ada8eacd`, so a slanted sketch drew a wrong diameter. A sketch's frame is orthonormal in Silico by construction (`FaceFrame::check`).
- **Depth to the shoulder.** Since `7306ed28b0`, `Depth` is to the shoulder and the drill point is below it; files from before it reopen deeper, with no migration (as the history agent read the diff). `DrillForDepth` keeps the old rule.
- **A drill point through all** is drawn past the base, where it cuts nothing; a drill point's cone with `DrillForDepth` that lies above the head cut is refused, "Invalid drill point" (FH:1925).
- **The head cut's depth.** A countersink's depth is worked out from its diameter and angle and never read (FH:1822); its display value was wrong twice (`ff17eb611a`, then `3aabb826aa`). A counterbore of depth 0 doubles back along its own top, and is taken, a face more than the plain hole *(1.1.3)*; Rc = R draws an edge of no length, which OCCT refuses *(1.1.3)*.
- **A taper deeper than its radius** reaches the axis (rb ≤ 0) and makes a cone that crosses itself, invalid on OCCT 7.4; nothing refuses it, and `8be2c08141` moved the test to 60° to avoid it.
- **The hole starts at the sketch's plane,** wherever that is: a sketch above the base loses depth in the air *(1.1.3: half the hole)*. Main's start controls (`f394f1b669`) offset it or start it at a reference.
- **Which sketch elements make holes.** Circles' and arcs' centres and lone points; a line's ends never *(1.1.3)*; construction geometry never, since the profile's shape leaves it out. A circle's radius is ignored: the hole's diameter is the feature's.
- **A sub-element profile** (one circle of a sketch picked) makes holes at the picked elements only (`e56979e76e`, #21030, after `774ec2cc93` broke it).
- **No base:** the holes themselves are the shape, a positive solid (FH:2002–2005), as FreeCAD's pocket with no base.
- **Patterned holes** copy `AddSubShape`, the compound of every hole (FH:2000; `830caf34c0` stopped it being moved twice, #3547).
- **Several solids** were never refused by a hole: `883a726d52` (2018) added a check, but `getSolid`, which then returned the first solid, ran before it from the start, so the hole kept one piece silently (the port review's round 2, reading each commit). Since `f8c47b55cb` and `935bdf9a0f` (2024-05), a split base is kept whole as a compound while the body allows compounds (`AllowCompound`, true by default since `406c3ba42c`), or cut to its first solid silently while it doesn't, and the check is off *(1.1.3)*. Silico refuses it (S5), a deliberate departure.
- **The boolean's retry.** A compound cut that throws is retried hole by hole (`b2d6787571`), so a failure costs a second pass and reports the hole's number.
- **The fuzzy value.** 1.1.3's cut is automatic (`a0f1434c43`); main's default is 0, none (`73f848a3d5`), after `603fc4b341` found the automatic value could swallow the revolve under a modelled thread.
- **The tables' two-way state** is where most of the history's fixes are: a stored size and the diameter it wrote drifting apart, custom values overwritten on reopen (main's `32c8c3bf0e`, #32750, which 1.1.3 still has at FH:793–806 and 840–850), clamps on restore (`d232f17e23`), enum indices read past their tables (`770c9ce095`, `02bd57ac82`, `72c37f9b75`, `8f2e330a53`).

## 3. Standard sizes

Silico ships the tables, in the core, which `hole_sizes` reads and M6.13's dialog fills a hole from (section 7.8). The document holds the numbers (decision 4), so a table is data for the dialog and an agent, never read by a rebuild. Each table below is FreeCAD 1.1.3's, cross-checked row by row against a published reproduction; a row that couldn't be is marked.

### 3.1 Clearance holes, ISO 273

ISO 273:1979, *Fasteners — Clearance holes for bolts and screws*: three series, fine (H12), medium (H13), and coarse (H14). FreeCAD's table is FH:364–420 (`371c23a584`, completed to M150 by `db1b0c56bf`, which corrected M68's medium from 77 to 74). SolidWorks calls the series Close, Normal, and Loose, as ASME B18.2.8 does for the same metric values; Silico's dialog shows ISO's words and SolidWorks' in brackets, and writes the medium series for Normal (M6.13's done test: M6 normal is 6.6).

Cross-check: [Clearance Hole Sizes (ISO 273)](https://engineeringhardware.com/fastener/clearance-hole-sizes/), Engineering Hardware, citing ISO 273 / DIN 406, read 2026-12-03. Every row it lists (M1 to M64) agrees with FreeCAD's; † marks rows it doesn't list.

| Thread | Fine | Medium | Coarse |
|---|---|---|---|
| M1 | 1.1 | 1.2 | 1.3 |
| M1.2 | 1.3 | 1.4 | 1.5 |
| M1.4 | 1.5 | 1.6 | 1.8 |
| M1.6 | 1.7 | 1.8 | 2.0 |
| M1.8 † | 2.0 | 2.1 | 2.2 |
| M2 | 2.2 | 2.4 | 2.6 |
| M2.5 | 2.7 | 2.9 | 3.1 |
| M3 | 3.2 | 3.4 | 3.6 |
| M3.5 | 3.7 | 3.9 | 4.2 |
| M4 | 4.3 | 4.5 | 4.8 |
| M4.5 † | 4.8 | 5.0 | 5.3 |
| M5 | 5.3 | 5.5 | 5.8 |
| M6 | 6.4 | 6.6 | 7.0 |
| M7 | 7.4 | 7.6 | 8.0 |
| M8 | 8.4 | 9.0 | 10.0 |
| M10 | 10.5 | 11.0 | 12.0 |
| M12 | 13.0 | 13.5 | 14.5 |
| M14 | 15.0 | 15.5 | 16.5 |
| M16 | 17.0 | 17.5 | 18.5 |
| M18 | 19.0 | 20.0 | 21.0 |
| M20 | 21.0 | 22.0 | 24.0 |
| M22 | 23.0 | 24.0 | 26.0 |
| M24 | 25.0 | 26.0 | 28.0 |
| M27 | 28.0 | 30.0 | 32.0 |
| M30 | 31.0 | 33.0 | 35.0 |
| M33 | 34.0 | 36.0 | 38.0 |
| M36 | 37.0 | 39.0 | 42.0 |
| M39 | 40.0 | 42.0 | 45.0 |
| M42 | 43.0 | 45.0 | 48.0 |
| M45 | 46.0 | 48.0 | 52.0 |
| M48 | 50.0 | 52.0 | 56.0 |
| M52 | 54.0 | 56.0 | 62.0 |
| M56 | 58.0 | 62.0 | 66.0 |
| M60 | 62.0 | 66.0 | 70.0 |
| M64 | 66.0 | 70.0 | 74.0 |

FreeCAD's rows past M64 (M68 to M150, FH:404–419) and its ASME B18.2.8 inch clearances (FH:422–450) aren't cross-checked; M6.13 takes the metric rows above, and the rest once a source is read (*Not in M6.12*).

### 3.2 Tap drills, ISO 2306

ISO 2306:1972, *Drills for use prior to tapping screw threads*, for ISO metric coarse threads. FreeCAD's table is FH:114–139 (`5637c6a7a5`, which replaced the rule D − P). Its metric fine table (FH:141 on) is D − P by its own comment, not ISO 2306's, and isn't taken.

Cross-check: [Metric Tap Drill Size Chart](https://drillsandcutters.com/metric-tap-and-drill-chart/), Drills and Cutters, read 2026-12-03, which agrees on every row from M1 to M30 (it cites no standard; [mechsimulator](https://mechsimulator.com/tools/tap-drill-chart/) and the ISO sample's scope name ISO 2306 as these values' source). † marks FreeCAD's rows past M30, not cross-checked.

| Thread | Pitch | Tap drill | | Thread | Pitch | Tap drill |
|---|---|---|---|---|---|---|
| M1 | 0.25 | 0.75 | | M10 | 1.5 | 8.5 |
| M1.1 | 0.25 | 0.85 | | M11 | 1.5 | 9.5 |
| M1.2 | 0.25 | 0.95 | | M12 | 1.75 | 10.2 |
| M1.4 | 0.3 | 1.1 | | M14 | 2 | 12 |
| M1.6 | 0.35 | 1.25 | | M16 | 2 | 14 |
| M1.8 | 0.35 | 1.45 | | M18 | 2.5 | 15.5 |
| M2 | 0.4 | 1.6 | | M20 | 2.5 | 17.5 |
| M2.2 | 0.45 | 1.75 | | M22 | 2.5 | 19.5 |
| M2.5 | 0.45 | 2.05 | | M24 | 3 | 21 |
| M3 | 0.5 | 2.5 | | M27 | 3 | 24 |
| M3.5 | 0.6 | 2.9 | | M30 | 3.5 | 26.5 |
| M4 | 0.7 | 3.3 | | M33 † | 3.5 | 29.5 |
| M4.5 | 0.75 | 3.7 | | M36 † | 4 | 32 |
| M5 | 0.8 | 4.2 | | M39 † | 4 | 35 |
| M6 | 1 | 5 | | M42 † | 4.5 | 37.5 |
| M7 | 1 | 6 | | M45 † | 4.5 | 40.5 |
| M8 | 1.25 | 6.8 | | M48 † | 5 | 43 |
| M9 | 1.25 | 7.8 | | M52 † | 5 | 47 |

A tapped hole without a modelled thread is a hole of the tap drill's diameter (SolidWorks' "Cuts the hole at the tap drill diameter", docs/ux/solidworks.md, §5, *Hole Wizard*), so M6.13's *Tapped* writes this table's diameter and nothing else; the thread waits for helix (*Not in M6.12*).

### 3.3 Head cuts

FreeCAD's head-cut tables are JSON beside it, keyed by thread: `iso4762.json` (counterbores for ISO 4762 socket head cap screws; M6: ⌀11 × 6.4), `din7984.json` (low heads; M6: ⌀11 × 4.7), `iso4762_7089.json` (with an ISO 7089 washer; M6: ⌀15 × 8), `iso10642.json` (90° countersinks for ISO 10642 countersunk socket screws; M6: ⌀13.4; its M5 corrected from 12.2 to 11.2 by `22a107b775`, which also added M2 and M2.5, and the fine table's by `fc5e6dcf8b`), `iso7046.json` (90° countersinks for ISO 7046 countersunk slotted screws; M6: ⌀12.6, corrected by `4ab3c95552`), and others. None cites the standard its counterbore depths come from. **`hole_sizes` ships `iso4762.json` and `iso10642.json` (M6.13), each row cross-checked against a published reproduction; a row that couldn't be is left out.** They fill a hole's `head`.

**Counterbores, ISO 4762** (`counterbore`). One rule for every row (Fable, 2026-12-12): the diameter is DIN 974-1:2008-02's table 1, series 1 (screws to ISO 4762 and others, with no washer), as DIN Media's table book prints it; the depth is FreeCAD's, shipped only where a published table prints that depth beside the standard's diameter; everything else is left out, with its reason. DIN 974-1 fixes no depths: its publisher's summary says the standard gives a recommendation and a worked example for the depth, but "Werte sind jedoch nicht festgelegt, da diese dem jeweiligen Anwendungsfall entsprechend zu wählen sind". Its rule is the head's greatest height, any washer's, and an allowance (its table 2). ISO 4762's head is as high as the thread's diameter, and FreeCAD's depths are that height and 0.4 mm through M6, 0.6 mm over M6 to M20 (the two steps [Gewindeaufschneider](https://gewindeaufschneider.de/blog/senkwerkzeuge/) gives as DIN 974-1's), and 0.8 mm at M22 and M24.

Sources, each read 2026-12-12: the diameters, [DIN Media's table book of screws, nuts, and accessories](https://api.pageplace.de/preview/DT0400.9783410231622_A34075842/preview-9783410231622_A34075842.pdf) (its preview, pages 15–16, reproducing DIN 974-1:2008-02's table 1); the depths beside them, [Schraube & Mutter's DIN 974 table](https://schraube-mutter.de/bohrtabelle-fuer-zylinderschrauben/) (its ISO 4762, DIN 912, rows) and, for M3, [neue-physik.de's DIN 974-1 table](https://neue-physik.de/353.9_Senkungen.php) (M3: hole 3.4, ⌀6.5, 3.4 deep).

FreeCAD departs from DIN 974-1's diameters five times: M2 4.3, M2.5 5.0, M3 6.0, M56 90, and M64 103, where the standard has 4.4, 5.5, 6.5, 93, and 107 (Schraube & Mutter prints FreeCAD's three small ones). M3 ships at the standard's 6.5, its depth published beside it; the table's `taken_from` says so. The table that ships, 15 rows:

| Thread | ⌀ | Depth | | Thread | ⌀ | Depth |
|---|---|---|---|---|---|---|
| M3 | 6.5 | 3.4 | | M14 | 24 | 14.6 |
| M3.5 | 6.5 | 3.9 | | M16 | 26 | 16.6 |
| M4 | 8 | 4.4 | | M18 | 30 | 18.6 |
| M5 | 10 | 5.4 | | M20 | 33 | 20.6 |
| M6 | 11 | 6.4 | | M22 | 36 | 22.8 |
| M8 | 15 | 8.6 | | M24 | 40 | 24.8 |
| M10 | 18 | 10.6 | | M36 | 58 | 37 |
| M12 | 20 | 12.6 | | | | |

Left out, each with its reason (FreeCAD's ⌀ × depth):

- M1.6 (3.5 × 1.7), M42 (69 × 43), and M48 (78 × 49): no published table prints a depth for them.
- M2 (4.3 × 2.1) and M2.5 (5.0 × 3.0): no published depth beside DIN 974-1's 4.4 and 5.5; the one table that prints these depths prints them beside FreeCAD's diameters.
- M56 (90 × 57) and M64 (103 × 65): DIN 974-1 has 93 and 107, and no published depth beside them.
- M30 (50 × 31) and M33 (54 × 34): the published depths beside 50 and 54 are 34 and 36.

**Countersinks, ISO 10642** (`countersink`, every one 90°). Each diameter is ISO 10642's theoretical greatest head diameter, dk, to a tenth of a millimetre: the screw's own head at the face, as FreeCAD takes it, not a countersink standard's size, and the table says so. DIN 74's form F, the countersink drawn for ISO 10642 (⌀13.71 at M6, as DIN Media's table book reproduces it), isn't taken; it would be a later table, by addition.

Cross-check: [Westfield Fasteners' ISO 10642 table](https://www.westfieldfasteners.co.uk/Standards/ScrewBolt_SHCsk_M.html), which gives ISO 10642's sizes, M2 to M20, read 2026-12-12. Every row agrees.

| Thread | dk, theoretical max | ⌀ | | Thread | dk, theoretical max | ⌀ |
|---|---|---|---|---|---|---|
| M2 | 4.70 | 4.7 | | M8 | 17.92 | 17.9 |
| M2.5 | 5.88 | 5.9 | | M10 | 22.40 | 22.4 |
| M3 | 6.72 | 6.7 | | M12 | 26.88 | 26.9 |
| M4 | 8.96 | 9.0 | | M14 | 30.80 | 30.8 |
| M5 | 11.20 | 11.2 | | M16 | 33.60 | 33.6 |
| M6 | 13.44 | 13.4 | | M20 | 40.32 | 40.3 |

## 4. FreeCAD's history

`git log 876271d660 -- FeatureHole.cpp` gives 169 commits, 55 of whose subjects say fix, crash, regression, wrong, or fail (the plan counted 68 with the resource and test files' and other words). Every diff that changes behaviour was read (about 100, across `FeatureHole.cpp`, `.h`, the JSON tables, and `TestHole.py`); 65 are behavioural fixes, 61 of them in 1.1.3, of which `8cadc2294d` and `e05e17c954` were later dropped and `fe3f1b51b7` reverted. Formatting, includes, renames, translations, SPDX, and modernising are left out. "1.1.3?" is whether the commit is an ancestor of the tag; "picked" a main commit cherry-picked onto the branch.

**The geometry.**

| Commit | Date, issue | What it fixed or changed | 1.1.3? | In 1.1.3's code |
|---|---|---|---|---|
| `04b176ebfb` | 2017-07 | The feature: a half-profile revolved about the profile normal, copied to each circle centre, each copy cut. Through all was 1e4 mm; the drill point's apex at −Depth | yes | rewritten since |
| `c2ada8eacd` | 2018-07, #3541 | x wasn't unit length, so a slanted normal changed the radius; normalized | yes | FH:2161 |
| `564d41d835` | 2019-02, #3524 | `Reversed` honoured | yes | FH:1754–1756 |
| `e9aeef17ab` | 2020-03, #4286 | A taper's bottom radius was R − L·cos θ; now R − L/tan θ | yes | FH:1795 |
| `7306ed28b0` | 2020-12, #3818 | Blind depth to the shoulder, the drill point below it from the top radius; `DrillForDepth` keeps the apex at the depth. No migration | yes | FH:1898–1950 |
| `d3ddbe8549` | 2021-02 | Modelled threads; through all becomes 2.02 × the diagonal of base and profile | yes | FH:1770 |
| `c0de42335b`, `9a8e055cc6` | 2021-03, 2022-01 | Taper, drill point, and countersink angles in (0°, 180°) | yes | FH:536–540 |
| `8df64b7426` | 2022-01 | Diameter at least 10 × `Precision::Confusion` | yes | FH:541–543 |
| `c8efc26982` | 2026-03, #26296 | `execute` refuses a diameter under that ("Diameter too small"); a thread's custom clearance may be negative | picked (`b4612075b3`) | FH:1735–1739 |
| `c7f64b12bd` | 2022-10 | Counterbore drawn by the countersink's code at 90°, fixing tapered counterbores; a countersink's depth forced to 0; a counterbore of depth 0 no longer refused | yes | FH:1813–1880 |
| `60d7b1d834` | 2022-10 | Counterdrill: a counterbore, then the cone | yes | FH:1791, 1813 |
| `ff17eb611a`, `3aabb826aa` | 2025-05 | A countersink's displayed depth worked out, wrongly, then as (d/2)/tan(α/2); `execute` never reads it | yes | FH:1505–1531 |
| `07e7918baf` | 2025-05 | Head cuts no standard defines guessed: counterbore 1.5d + 1 by d, countersink 2.24d | yes | FH:2493–2513 |

**Where holes go.**

| Commit | Date, issue | What it fixed or changed | 1.1.3? | In 1.1.3's code |
|---|---|---|---|---|
| `830caf34c0` | 2018-09, #3547 | `AddSubShape` no longer moved twice, so a hole can be patterned | yes | FH:2000 |
| `8cadc2294d` | 2024-01, #11773 | Duplicate centres skipped: a duplicate left a face blocking one hole | dropped by `b2d6787571` | No |
| `e05e17c954` | 2024-04, #13446 | A crash on an edge with no 3D curve (a hole in a loft's face) | dropped by `b2d6787571` | No |
| `774ec2cc93` | 2025-04, #20583 | `BaseProfileType`: holes on lone points as well as circles and arcs; old files keep circles and arcs | yes | FH:2208–2246, 2666–2696 |
| `e56979e76e` | 2025-05, #21030 | A hole from one circle picked in a sketch works again | yes | FH:1713–1716 |
| `13e7952ccc` | 2025-05, #21257 | `DontSimplifyCompound`: a lone point beside a lone line was ignored | yes | FH:1713–1716 |
| `7481a5d8dd`, `af83b6883e` | 2025-07, 08, #22393 | A cylindrical face's axis as the direction; another face falls back to its normal | yes | FH:2166–2180 |
| `7a672a3207` | 2025-09, #23659 | No centre found is "Finding axis failed" | yes | FH:1991–1995 |

**The boolean.**

| Commit | Date, issue | What it fixed or changed | 1.1.3? | In 1.1.3's code |
|---|---|---|---|---|
| `883a726d52` | 2018-04, #3401 | Several solids to be refused, not the first kept silently | yes, but dead | No: the check (FH:2076–2081) has always run after `getSolid` (FH:2025), which keeps one solid or all, so it never fires |
| `80af82a4fe` | 2021-02 | Every hole in one compound, cut once: about 20% faster | yes | FH:2023, 2247 |
| `b2d6787571` | 2024-09 | The element map: each hole's faces `Modified` from its profile element, moved to its centre; a failed compound cut retried hole by hole; dropped the duplicate check, the null-curve guard, and the single-solid check | yes | FH:1988–2083, 2186–2206 |
| `c5ad54d5a8` | 2024-09 | The single-solid check back | yes | FH:2076 |
| `cf8ad66373` | 2024-10, #17119 | The thread's fuse through FreeCAD's boolean wrapper, with the automatic fuzzy value | yes | FH:1979 |
| `11f9c249e7`, `fe7bff5a9a` | 2020-06, 2024-12 | Refine after the cut; restored after the element-map transfer lost it | yes | FH:2074 |
| `73f848a3d5` (+ `a0f1434c43`) | 2026-02 | The cut takes `FuzzyTolerance`: automatic on the 1.1 branch, none on main | picked (`01178dfd04`) | FH:2023, 2045 |

**Threads and their tables** (none taken in M6; recorded for helix):

| Commit | Date, issue | What it fixed or changed | 1.1.3? |
|---|---|---|---|
| `770c9ce095`, `02bd57ac82`, `72c37f9b75`, `8f2e330a53` | 2017-09 to 2025-03 | Thread-type and size indices read past their tables (Coverity; a crash opening a metric hole) | yes |
| `30bc9fc6be` | 2020-08, #4367 | An out-of-range size on restore ignored, not thrown | yes |
| `5637c6a7a5` | 2020-11 | Tap drills from ISO 2306 and the UTS tables, not D − P | yes |
| `9770449be7`, `fa50122c33` | 2021-12 | The thread's depth used, and capped at the hole's; a helix no deeper than Depth + P/8 | yes |
| `6ea6b48c0e`, `ebe2ce1034` | 2021-02 | Thread depth modes: hole depth, dimension, tapped (DIN 76) | yes |
| `d232f17e23` | 2022-01 | No clamps on restore: stored values kept | yes |
| `599f100c4f`, `236c287f16` | 2025-01, 05 | Metric names carry the pitch (`M6x1.0`); the head-cut tables stopped matching, fixed | yes |
| `dc53d3dba2`, `601c0f9b09`, `0dc6cbd16f` | 2024-12 to 2025-09, #21015 | The closest size kept when the thread type changes | yes |
| `80d4185c09`, `df22f8060d`, `003e239daf` | 2024-08 | A new thread section, tapered threads (NPT, BSPT), a countersink's angle by standard (82° UTS, 100° BSW, 90° else) | yes |
| `4753b0232d` | 2022-02 | A modelled thread on a hole along −Z: a zero cross product | yes |
| `70b9305f2e`, `603fc4b341` | 2026-01 | The thread kept beside the hole in a compound, not fused; the cut's fuzzy value | main |

**The tables:** `371c23a584` (ISO 273's table, 2020-11), `db1b0c56bf` (ISO 273 to M150, M68's medium 77 → 74, 2024-07), `c676c07316` (UTS clearances from ASME B18.2.8, 2021-01), `4ab3c95552` and `cc3a30a221` (ISO 10642 and ISO 7046 corrected to the norms, and a JSON comma, 2021-01, 02), `22a107b775` and `fc5e6dcf8b` (ISO 10642's M5 12.2 → 11.2, coarse and fine, 2023-11, 2025-09), `e17a83fa1f` (1 3/16-16, 2025-06), all in 1.1.3. Main's `a784b23bea` (2025-12) adds `M26x1.5` and `M38x1.5` rows whose diameters (27, 39) look wrong; Silico doesn't take them.

**The dialog's state** (all in 1.1.3, none behaviour Silico ports): the head-cut tables loaded from JSON and keyed by thread and cut (`6d1b292280`, `04be99a2aa`, `68673c6ad1`), `HoleCutCustomValues` (`1c58c3b677`), deprecated cut types converted (`978642d03e`), read-only states (`5aac143e66`, `1b2f0063a1`, `7eb9b5ed42`), and the user's own tables' path (`d1439107df`, `145c3bf7c5`).

**Main only:** start controls, a hole started at an offset or a reference (`f394f1b669`, `9b2734c640`, with `testStartOffset`); a common for subtractive features (`4a71de647d`); cosmetic threads (`180c39709a`, `7a5dea9033`); custom head-cut values kept on reopen (`32c8c3bf0e`, #32750).

What it says: the geometry has been stable since 2022, and its bugs were a profile's arithmetic (x's length, the taper's formula, the counterbore's line); nearly every other fix is the size tables' two-way state or modelled threads. Silico's document holds numbers alone (decision 4), and leaves threads for helix, which avoids both families.

## 5. FreeCAD's tests

`TestHole.py` in 1.1.3: a 10 mm `AdditiveBox`, a sketch on the XY plane reversed (its normal −Z, so the hole goes up into the box) with a circle at its centre, and a hole there.

| Test | What it asserts | Port? |
|---|---|---|
| `testPlainHole` | ⌀6, 10 deep, flat: volume 1000 − 90π | Yes: 717.256661 |
| `testTaperedHole` | ⌀6, 5 deep, taper 60°: 8 faces | No: tapers wait (*Not in M6.12*) |
| `testAngledDrillHole` | ⌀6, 10 deep, 118°, `DrillForDepth`: 8 faces | Yes, unadapted, as `"depth_to": "tip"` (decision 3): the apex 10 deep, the shoulder 10 − 3/tan 59° = 8.197418 deep, removing 9π(10 − 2/tan 59°) = 248.765471: 1000 − 248.765471 = 751.234529, 8 faces |
| `testCounterboreHole` | ⌀6, 10 deep, counterbore ⌀8 × 5: 1000 − 45π − 80π | Yes: 607.300918 |
| `testCountersinkHole` | ⌀6, 10 deep, countersink ⌀9 × 90°: 1000 − 90π − 24.7400421 | Yes: the cone's extra by hand is π(1.5/3 · (4.5² + 4.5 · 3 + 3²) − 3² · 1.5) = 7.875π = 24.740042; 692.516619 |
| `testNoRefineHole` | A second box overlapping the first by 1, unrefined, then the hole: 15 faces | Yes, with FreeCAD as the oracle (its 15) |
| `testRefineHole` | The same refined: 7 faces | No: no refine (S8) |
| `testThreadEnums` | The thread tables' order, for saved files' indices | No: Silico's file stores no index. M6.13's table tests pin each row against section 3 instead |
| `TestSketcherSolver.py`'s `testRemovedExternalGeometryReference` (its hole half, 513–540) | A reversed ⌀6 hole 8 deep to the shoulder at 118° into a pad from below: 17 edges | Covered: section 1's cube case pins the same shape (8, 17, 11); its threads and external geometry aren't ported |

`TestTopologicalNamingProblem.py`'s `testPartDesignElementMapHole` (1.1.3, line 859) ports too: a sketch on the 10 mm box's top face (`Face6`, M5.9's face sketch), FreeCAD's default hole (⌀6, 25 deep, 118°), through the box: 1000 − 90π removed, and (7, 15, 10) faces, edges, and vertices. Its element-map sizes (32) are FreeCAD's names, not ported. Main's `testStartOffset` and `testStartReferenceOffsetForPointProfile` wait with start offsets. The four ported cases take the box as a box primitive at the origin (TestHole's `AdditiveBox`; its unrefined overlap pads two squares sketched on `xy`), each hole sketched on `xy` and `reversed`, so the oracle's harness needs no face attachment (docs/roadmap/m6-features.md, *What earlier milestones leave*).

## 6. SolidWorks and Fusion

Read into docs/ux/solidworks.md (§5, *Hole Wizard*) and docs/ux/fusion.md (*Hole*). What decides Silico's behaviour:

- **One type a feature** (SolidWorks: "add them as separate Hole Wizard features"), and a hole's positions a sketch of its own, its points the holes (the Wizard's Positions tab; Fusion's *From Sketch*).
- **Standard, size, and fit fill the values; Custom Sizing overrides them** (SolidWorks), which is why the document holds the numbers (decision 4).
- **The drill point:** 118° by default, and only on a hole with a bottom (SolidWorks' API: "valid only if EndType is *not* … swEndCondThroughAll"). FreeCAD draws one past the base for through all; Silico's through-all form has none.
- **Depth to Shoulder or Depth to Tip** (SolidWorks); FreeCAD's default is the shoulder, and `DrillForDepth` its tip. Silico takes both, `depth_to`, always written, the shoulder the dialog's first value (decision 3).
- **Which points:** SolidWorks can take "all endpoints, vertices, and points of the sketch geometry", optionally, and Fusion has the user pick points. FreeCAD takes centres and lone points. Silico takes SolidWorks' rule: every point of the sketch that isn't construction, and nothing else (decision 2).
- **Neither** says what a hole off the part, or one that cuts nothing, does (section 7.5's warning).
- **The layout** is Fusion's: *Placement*, *Extents*, *Hole Type*, *Hole Tap Type*, *Drill Point*, the diagram of dimensions, *Flip Direction*.

## 7. What Silico does

### 7.1 The document

**`hole`,** a feature that consumes its `base` (D2) and makes one solid. After `id`, `type`, `v`, `name`, and `suppressed` where it's true, it writes these, each required and always written (D6), then `note` and `fingerprint` where it has them:

| Field | What it holds | Rule |
|---|---|---|
| `base` | A feature's ID | Required: a hole needs a solid to cut (FreeCAD's hole with no base becomes its tool, a positive solid; Silico refuses it by the schema, as a pocket's). M2's base rules, consumed |
| `sketch` | A sketch feature's ID | A sketch before this one, used and not consumed (S2). Its hole points (section 7.2) are the holes. A sketch on a face (M5.9) places them on the face |
| `diameter` | A length | The hole's diameter: above 0, at most a kilometre. The tap drill of a tapped hole, the clearance of a clearance hole |
| `head` | `{"type": "none"}`, `{"type": "counterbore", "diameter": D, "depth": d}`, or `{"type": "countersink", "diameter": D, "angle": A}` | FreeCAD's head cut (`HoleCutType`); Fusion's *Hole Type* Simple, Counterbore, Countersink. A counterbore's diameter above `diameter`, its depth above 0; a countersink's diameter above `diameter`, its angle (the included angle, as FreeCAD's and SolidWorks') above 0° and below 180°. A countersink's depth isn't stored: its diameter and angle give it |
| `extent` | `{"type": "blind", "depth": L, "drill_point": P, "reversed": false}` or `{"type": "through_all", "reversed": false}` | `blind`: L above 0 and at most a kilometre, from the sketch's plane; P is `{"type": "angle", "angle": A, "depth_to": T}`, A above 0° and below 180° (118° is the dialog's first value, not a default in the file), T `"shoulder"` or `"tip"`, always written (decision 3): L is the depth to the shoulder, where the wall ends and the cone begins, or to the tip, the cone's apex (SolidWorks' Depth to Shoulder and Depth to Tip; FreeCAD's default and its `DrillForDepth`), the shoulder the dialog's first value; or P is `{"type": "flat"}`, L to the floor. `through_all`: through all of the base, flat, with no drill point (SolidWorks'). `reversed` as a pocket's: the hole goes against the sketch's normal, or along it when `true` |

- **`type` is the feature's,** so the hole's own kind is `head`'s: FreeCAD's word for it ("Head cut type", FH's property), the recess a fastener's head sits in, and `none` reads as "no head cut".
- **`extent` follows a pocket's,** a form of what it needs, `type` first, so an agent who knows a pocket knows a hole, and a drill point lives only where it means something. `blind` and `through_all` are SolidWorks' end conditions' words (a pocket's `one_side` is Fusion's extrude's; a hole has one side only, so it says what kind of hole it is).
- **Numbers only:** no standard, size, fit, or thread in the file (decision 4).
- **`depth_to` lives in the drill point,** the only form where the shoulder and the tip are apart: a flat end's depth is its floor's, and a through-all hole has neither. It's always written (D6), with no default in the file.
- **Canonical form** (D7): the feature holds objects, so its members are written one to a line, each object on its line.

A 10 mm plate's four corner holes, made a hole instead of a pocket and counterbored for M5 socket heads (clearance M5 medium, ISO 273, 5.5; counterbore `iso4762.json` M5, ⌀10 × 5.4), on a sketch of four points:

```json
{
  "id": "h0000001",
  "type": "hole",
  "v": 1,
  "name": "M5 counterbores",
  "base": "p0000001",
  "sketch": "s0000003",
  "diameter": 5.5,
  "head": {"type": "counterbore", "diameter": 10, "depth": 5.4},
  "extent": {"type": "through_all", "reversed": false}
}
```

A blind ⌀6 hole 10 deep to the shoulder with a 118° point:

```json
{
  "id": "h0000002",
  "type": "hole",
  "v": 1,
  "name": "Pin bore",
  "base": "h0000001",
  "sketch": "s0000004",
  "diameter": 6,
  "head": {"type": "none"},
  "extent": {"type": "blind", "depth": 10, "drill_point": {"type": "angle", "angle": 118, "depth_to": "shoulder"}, "reversed": false}
}
```

### 7.2 Hole points

**A hole point** is a point of the sketch whose own `construction` is `false`. Nothing else is read: not the curves it belongs to, nor whether they're construction (decision 2, SolidWorks' rule: the Hole Wizard's *Existing 2D Sketch* places a hole at "all endpoints, vertices, and points of the sketch geometry", docs/ux/solidworks.md, §5, *Hole Wizard*). So:

- a point on its own is one, as is a point held on a line by an `on` constraint, and so is a circle's or an arc's centre, if the point isn't construction;
- a line's ends and an arc's are too, if they aren't construction: a profile drawn in a hole's sketch drills its corners, where FreeCAD drills none *(1.1.3: a line's ends make none)*;
- a point that's construction is never one, whatever it belongs to: a bolt circle's centre, or a layout line's ends, make no hole once their points are construction;
- the curves themselves are never read: a circle's radius is not the hole's, and a construction circle about a point that isn't construction still has a hole at its centre.

It's decided from the document's structure alone, so the gate decides it. **Sketch mode's defaults follow** (no change to the document): a curve drawn as construction gets new points that are construction, so a construction circle's centre and a construction line's ends make no hole, and Construction, switching a selection, switches its points too. Until then every tool made every point `construction: false` (`sketch_tools/line.rs`, `circle.rs`) and Construction skipped points (silico-app's `construction_switch`); a document saved before then keeps its points as they're written, each read by this rule.

**Where FreeCAD differs,** on purpose: FreeCAD's set (`findHoles`, FH:2208–2246, every flag of `BaseProfileType`) is the centres of circles and arcs, and lone points, never a line's ends; its curves decide, since a FreeCAD circle has no centre point to mark construction. Silico's points carry their own `construction` flag, so the point alone decides, one rule with no exceptions, and a profile's corner, which FreeCAD drills only through a point geometry coincident there (`SketchObject::buildShape` keeps it a vertex of its own), is drilled by its own point. The oracle's cases (section 7.10) write their sketches so the two rules agree: lone points, circles about points that aren't construction, and construction lines with construction ends.

- **One point, one hole.** A point shared as two circles' centre is one hole, exactly, by its ID: FreeCAD's duplicate check (`8cadc2294d`, lost by `b2d6787571`) for free.
- **Two points at one place** (within 1e-7 mm once solved: two circles drawn about two separate centres that a constraint brings together) are refused at the rebuild, naming both: they'd cut one hole twice, each copy's elements named for a different point (section 7.5).
- **Order:** holes are taken in their points' ID order, the order the sketch writes them (M3.2's D5), so nothing depends on the order they were drawn.
- **At most 1,000 holes,** the pattern's cap and the kernel's (`MAX_INSTANCES`, section 7.4). A hole alone is bound first by its sketch, which holds at most 512 points (the sketch gate's 1,024 unknowns), so its own cap is reached only through a pattern's instances times its points (section 7.7).

### 7.3 The profile the core draws

The core draws each hole's half-section from the document's numbers (invariant 2: the kernel builds what it's told), as FreeCAD draws it (FH:1797–1953), in (r, s): r out from the axis, s along the hole's direction from the sketch's plane. R is `diameter`/2, L the blind depth (to the floor, the shoulder, or the tip, as `depth_to` says) or, through all, the through-all length (`through_all_length`: 2.02 times the diagonal of the box round the base, as its measure gives it, and the hole points, as a pocket's rule takes the base and the profile; FreeCAD's takes the profile's face, which a sketch of points has none of, so a hole sketched far from the base can stop short of it and cut nothing *(1.1.3)*; Silico's reaches it, a deliberate departure the oracle's cases stay clear of). Each point and curve has a **role**, which names it (section 7.6):

| Curve | From, to | When |
|---|---|---|
| `top` | `center` → `rim`, `bore_rim`, or `sink_rim` | always |
| `bore_wall` | `bore_rim` → `bore_corner` | counterbore |
| `bore_floor` | `bore_corner` → `bore_step` | counterbore |
| `sink` | `sink_rim` → `sink_step` | countersink |
| `wall` | `rim`, `bore_step`, or `sink_step` → `shoulder` or `tip_shoulder` | always |
| `floor` | `shoulder` → `bottom` | flat, or through all |
| `tip` | `tip_shoulder` → `apex` | a drill point |
| `axis` | `bottom` or `apex` → `center` | always |

| Point | (r, s) | Where two curves meet | When |
|---|---|---|---|
| `center` | (0, 0) | `axis`, `top` | always |
| `rim` | (R, 0) | `top`, `wall` | no head |
| `bore_rim` | (Dc/2, 0) | `top`, `bore_wall` | counterbore |
| `bore_corner` | (Dc/2, dc) | `bore_wall`, `bore_floor` | counterbore |
| `bore_step` | (R, dc) | `bore_floor`, `wall` | counterbore |
| `sink_rim` | (Dc/2, 0) | `top`, `sink` | countersink |
| `sink_step` | (R, (Dc/2 − R)/tan(A/2)) | `sink`, `wall` | countersink |
| `shoulder` | (R, L) | `wall`, `floor` | flat, or through all |
| `tip_shoulder` | (R, Ls): Ls = L to the shoulder, or L − R/tan(A/2) to the tip | `wall`, `tip` | a drill point |
| `bottom` | (0, L) | `floor`, `axis` | flat, or through all |
| `apex` | (0, Ls + R/tan(A/2)): L + R/tan(A/2) to the shoulder, or L to the tip | `tip`, `axis` | a drill point of angle A |

- **A point's role says both curves that meet there,** one role for each pair, so the circle a point makes (the edge between two faces) changes its name whenever either face beside it does: a simple hole's `rim` is no counterbore's `bore_rim`, and a flat hole's `shoulder` no drill point's `tip_shoulder`. A curve's role names its face, which keeps its name while that face is there, whatever its neighbours: the wall is `wall` under any head and over any end.

- **The drill point's height** is h = R/tan(A/2) = R·tan((180° − A)/2), FH:1946's: at 118°, R/tan 59°. To the shoulder (`7306ed28b0`, FreeCAD's default), the cone hangs h below L; to the tip (FreeCAD's `DrillForDepth`, FH:1914–1931, whose intersection of the cone and the wall is this one, the wall being straight), the apex is at L and the shoulder h above it. `depth_to` moves the two points and renames nothing: the roles, and so every name, are the same either way.
- **Which roles name anything** (decision 5): only those that some element of a hole carries on the real kernel, across every head, end, and drill point, and a hole whose sketch lies inside the base (a void, where `top` survives the cut). M6.12 settled the list by probing each case on the real kernel, and drops a role no element carries from the grammar (section 7.6), the list pinned by a test (silico-kernel's `hole_documents.rs`): three carry nothing. `axis`, as expected: an edge on the axis sweeps no face and leaves no edge. And `center` and `bottom`, the axis's ends at a flat face: OCCT's whole turn of a curve from the axis makes a flat disc with no vertex at its middle, so neither point leaves a vertex or an edge (a drill point's `apex` keeps both, a vertex and the degenerate edge where its cone closes). The void keeps `top`, not `center`.
- **Every length is checked as the kernel will check it.** The gate draws a blind hole's profile from the text and refuses what `Profile::check` would (a curve of 1e-7 mm or less: the countersink reaching within 1e-7 of the shoulder, a counterbore within 1e-7 of it, or a drill point to the tip whose cone is so tall that its shoulder is within 1e-7 of the head's bottom, or of the sketch's plane with no head, or above it, FreeCAD's "Invalid drill point", FH:1922), so every refusal of a blind hole's values is the gate's; a through-all hole's L is the rebuild's, and its head is checked again there.
- **Its plane in 3D** is a frame (`FaceFrame`): its origin the first hole point, in 3D on the sketch's plane (`Model::frame`); its x the sketch's x, in 3D; its y the hole's direction (−n, or n when `reversed`, n the sketch's normal). r is along x and s along y. The seam of every face then lies on the sketch's +x side, the same for every hole.
- `libm`'s `tan`, as every core calculation (ARCHITECTURE.md, *Numbers in the file*).

### 7.4 The kernel

No new request: three steps of requests the kernel has, one of them widened.

1. **`MakeFaces`** of the profile, on its frame (one region, one face).
2. **`Revolution`** of that face a whole turn about the frame's y axis through its origin: the tool, the first point's hole.
3. **`Copies`** of the tool, cut from the base, a translation for each other hole point (pₖ − p₁ in 3D), none for a hole of one point, **and the tool itself cut with them** (`with_tool`): one boolean, every hole a tool of its own (FreeCAD's compound, cut once, `80af82a4fe`, each solid a tool as `makeElementBoolean` passes it), under FreeCAD 1.1.3's automatic fuzzy value, as every boolean. A failure is refused; there's no hole-by-hole retry (FreeCAD's `b2d6787571`), which would build what the request didn't ask.

**The widening** (decision 6, taken): `Op::Copies` today assumes its tool is in the base already (a pattern's original), so it never cuts the tool, refuses a placement that leaves a copy on it, and refuses a request of no placements (`check_copies`). It gains `with_tool: bool`: when true, the tool is a tool of the boolean too, the history's input 1, and copy k input k + 1, and the request may have **no placements at all**, the tool alone cut or fused: a hole of one point. Each placement still has to move its copy (two hole points at one place are refused before the request, section 7.2), and `MAX_COPIES` (999) copies and the tool make the 1,000. A pattern's request sends `false`, and is unchanged: still one placement at least, the same history, and **the same step keys**, so the determinism references (`tests/determinism/`) come out byte for byte as before.

**Keys.** The faces' and the revolution's steps are keyed by the profile's values and its frame, so moving the first point rebuilds a revolve of a few milliseconds, and an edit to the other points rebuilds only the cut (through all, the faces' step is keyed by the base's step and the box round the hole points, whose length is all they decide, so a point moved inside that box rebuilds only the cut too); the cut's key holds the base's and the tool's keys, the translations, and `with_tool`, so a hole's cut can never share a key with a pattern's step of the same base, tool, and moves, whose history numbers its inputs otherwise (a pattern's key is unchanged: `with_tool` enters a key only when it's true); and its naming key the base's naming key and every hole point's ID.

**Refusals the core words, as for every boolean:** more than one solid (S5, "hole h0000001 cuts its base p0000001 in two"); a change of nothing (S7, by volume, "hole h0000001 leaves its base p0000001 no smaller"); OCCT's failure, an empty result, an invalid one (M2's booleans). A hole whose sketch lies inside the base, making a void, is one solid with an inner shell, and is built, as FreeCAD builds it.

**A hang kept.** The cut is a pattern's copies request, so a cut whose worker hangs (`worker_timeout` once it had started) is kept for the session as a pattern's copies step's is (docs/design/m6.0-patterns.md, section 4.2, *A hang kept*): an edit downstream of the hole doesn't hold a worker for the kernel's 60 seconds at every rebuild. Its advice says so, and its suggestion to check with fresh to ask again, and, if it hangs again, to change the hole's diameter or head or drill fewer points at once; it isn't kept on disk, since a hang isn't a fact about the shape (`cache::lasting`).

### 7.5 Refusals and the warning

No error code is added (`invalid_input`, `kernel_failed`, `invalid_result`, blocked), and one warning code is (decision 8). Each example is one member of an envelope's `errors`, in the error contract's shape (M4.1 section 2).

**The gate,** each `invalid_input` naming the feature and the field:

| Refusal | Parameter | Source |
|---|---|---|
| No `base`, or one that breaks M2's base rules | `base` | S1, as a pocket's |
| `sketch` not a sketch before this feature | `sketch` | S1 |
| More than 1,000 hole points | `sketch` | the kernel's cap |
| A diameter of 0 or less, or past a kilometre | `diameter` | FH:1735, `c8efc26982`: FreeCAD refuses under 10 × `Precision::Confusion`, 1e-6 mm, which at the file's nanometre resolution is exactly "above 0" |
| A head's diameter not above `diameter` | `head.diameter` | FH:1830 refuses one below; one equal fails in OCCT, "BRep_API: command not done" *(1.1.3)*, on its edge of no length |
| A counterbore's depth of 0 or less | `head.depth` | FH:1844, stricter: FreeCAD takes 0, which doubles the top back on itself |
| A countersink's or a drill point's angle not above 0° and below 180° | `head.angle`, `extent.drill_point.angle` | FH:536–540, 1906–1910 |
| A blind depth of 0 or less, or past a kilometre | `extent.depth` | FH:1780 |
| A blind hole's head reaching its depth: a counterbore's depth, or a countersink's cone, within 1e-7 mm of the shoulder or past it | `head.depth`, `head.diameter` | FH:1837, 1872, stricter by the tolerance |
| A drill point to the tip whose cone is as tall as the depth allows or taller: its shoulder, L − R/tan(A/2) down, within 1e-7 mm of the head's bottom (or of the sketch's plane, with no head) or above it | `extent.depth` | FH:1922, "Hole error: Invalid drill point", stricter by the tolerance |
| A drill point to the shoulder whose tip is past a kilometre down | `extent.drill_point.angle` | the faces request's reach (M6.12) |
| A drill point's or a countersink's cone so slender that OCCT would make it a cylinder: its side's length within 1e-7 mm of its length along the hole (OCCT's `GeomAdaptor_SurfaceOfRevolution`, which turns such a line into a cylinder: a ⌀0.002 drill point at 0.01° built that way, a valid solid of twice the cone's volume; FreeCAD 1.1.3's PartDesign Revolution of the same section builds it so too, valid, 2.946e-5 mm³ for the 1.514e-5 by hand, and only a bare `Part` revolve of its face throws, `BRep_API: command not done`; the revolve's and groove's rule too, docs/ports/sketch-features.md, *A line nearly along the axis*) | `extent.drill_point.angle`, `head.angle` | M6.12's break-it |

Not refused: a drill point's or countersink's cone so flat that its side rises 1e-7 mm or less along the hole (within about 2e-6° of 180° on a ⌀10 hole) is built as the flat floor OCCT makes of it, a plane at its first point's height: the shoulder's, for a drill point, which the hole's section walks from the shoulder to the apex, so the cone is missing, up to π · 1e-7 · r² / 3, about 2.6e-6 mm³ on a ⌀10 hole; a countersink's error grows with its diameter, by the whole-turn form (Fable for the maintainer, 2026-12-17; docs/ports/sketch-features.md, *A line nearly square to the axis*).

A counterbore as deep as the hole (the TestHole counterbore's 5 in a 10 hole is fine; this one isn't):

```json
{"code": "invalid_input", "message": "hole h0000002's counterbore is 10 mm deep, as deep as the hole's 10 mm: the counterbore must end above the hole's shoulder", "feature": "h0000002", "elements": [], "elements_total": 0, "parameter": "head.depth", "cause": null, "suggestion": "make the counterbore shallower than the hole, or the hole deeper", "candidates": [], "ranking": [], "advice": null}
```

A countersink too wide for its hole's depth, the probe's case (section 1):

```json
{"code": "invalid_input", "message": "hole h0000002's countersink, 12 mm across at 90°, meets the hole's wall 1.5 mm down, below the hole's 1 mm depth", "feature": "h0000002", "elements": [], "elements_total": 0, "parameter": "head.diameter", "cause": "a countersink's cone runs from its diameter down to the hole's at its angle, so its depth is (12 − 9) / 2 / tan 45° = 1.5 mm", "suggestion": "give the countersink a smaller diameter or a wider angle, or deepen the hole", "candidates": [], "ranking": [], "advice": null}
```

(For a ⌀9 hole 1 deep. FreeCAD's message is "Hole error: Invalid countersink".)

**The rebuild,** naming the feature; what uses a refused hole is blocked (M2.4):

| Refusal | Code | Parameter | Elements |
|---|---|---|---|
| The sketch fails to solve | blocked on the sketch | | |
| A sketch with no hole point: all of its points construction, or none | `invalid_input` | `sketch` | |
| Two hole points at one place, once solved (within 1e-7 mm) | `invalid_input` | `sketch` | both points' IDs |
| A hole point more than a kilometre from the first on an axis, past what a copy's move may be (or the first past a kilometre of the origin, where its axis can't be) | `invalid_input` | `sketch` | the first point's ID and the far one's |
| Through all of a base past half a kilometre (the through-all length past a kilometre) | `invalid_input` | `extent` | |
| A through-all hole's head as deep as the through-all length | `invalid_input` | `head.depth` | |
| More than one solid | `kernel_failed` | | |
| A change of nothing | `kernel_failed` | | |
| OCCT can't build it; an empty or invalid result | `kernel_failed`, `invalid_result` | | |

A sketch with no hole point is the rebuild's, not the gate's (Fable's ruling FQ1b, the M6 milestone review), so the sketch can be edited through a state with none (its one point switched to construction, or deleted and drawn again), the hole failing meanwhile, as a pad's profile sketch can, and as FreeCAD keeps that edit and fails the hole ("Finding axis failed", FH:1993). The rule: what a sketch lacks for a later feature is the rebuild's to say; a count past a cap (more than 1,000 hole points, or a pattern's instances times them, section 7.10) is the gate's. A construction rectangle only, its corners construction too ("…and it has none" where the sketch has no point at all):

```json
{"code": "invalid_input", "message": "sketch s0000004 has no point a hole goes at: a hole goes at each of its points that isn't construction, and all of its points are", "feature": "h0000002", "elements": [], "elements_total": 0, "parameter": "sketch", "cause": null, "suggestion": "add a point to the sketch where the hole goes, or switch a point that's construction to a point that isn't", "candidates": [], "ranking": [], "advice": null}
```

Two hole points at one place:

```json
{"code": "invalid_input", "message": "hole h0000001's sketch s0000003 puts points c0000001 and c0000002 at one place, (40, 20), so two holes would be cut there", "feature": "h0000001", "elements": ["c0000001", "c0000002"], "elements_total": 2, "parameter": "sketch", "cause": "the two points are 0 mm apart once the sketch is solved, within OCCT's 1e-7 mm", "suggestion": "merge the points into one (silico fmt --merge-touching, or Coincident in the sketch), or move one of them", "candidates": [], "ranking": [], "advice": null}
```

A hole that cuts its base in two (S5's words):

```json
{"code": "kernel_failed", "message": "hole h0000001 cuts its base p0000001 in two: the result is 2 solids", "feature": "h0000001", "elements": [], "elements_total": 0, "parameter": null, "cause": null, "suggestion": "move the sketch's points or make the holes smaller, so the base stays in one piece", "candidates": [], "ranking": [], "advice": null}
```

**The warning, `holes_changed_nothing`** (decision 8): a hole is named when none of its faces is in the result, by the history's fates, as a pattern's instance is (M6.0, section 4.3), or when each of its faces in the result is also the base's or an earlier hole's, one drilled exactly onto a hole already there, by that section's rule (Fable, 2026-12-03), in words of its own after any that missed. A hole whose every new face lies inside others though it cuts is never named: the boolean's cells show it removing a piece of the base no earlier hole holds (docs/ports/boolean-cells.md; patterns.md, decision 6). The order is section 4.3's: six ⌀6 holes on a circle of radius 2 round a seventh whose point comes first cover its disc between them, yet the seventh, first, cuts its disc, and each of the six its crescent outside it, so none is named (Fable, 2026-12-12). Its elements are the hole points' IDs, bare, as a sketch feature's errors list a sketch's members (`sketch_feature.rs`; M4.1's `ends_not_joined`), so they paste into a sketch command; the first 100 and their total; its parameter `sketch`. Five holes on a 100 mm plate, the fifth at x 110:

```json
{"code": "holes_changed_nothing", "message": "hole h0000001: the hole at point e0000005 of sketch s0000003 removes nothing (no face of it is in the result)", "feature": "h0000001", "elements": ["e0000005"], "elements_total": 1, "parameter": "sketch", "cause": null, "suggestion": "move the point onto the base, or make it construction if no hole is meant there", "candidates": [], "ranking": [], "advice": null}
```

### 7.6 Names

A hole's elements are named as a revolve's are (S4), from the profile the core drew, whose points and curves are named by their roles, at each hole point by its name: one level, exact, and the same in every hole.

**The form** (decision 5, taken): a source may carry a role, written between its letter and its name, under the type word `hole` only, its name a sketch's point:

```text
source = ( "M" | "G" | "I" ) [ place ] " " [ role " " ] name
role   = "top" | "bore_wall" | "bore_floor" | "sink" | "wall" | "floor" | "tip"          a profile curve's
       | "rim" | "bore_rim" | "bore_corner" | "bore_step" | "sink_rim" | "sink_step"
       | "shoulder" | "tip_shoulder" | "apex"                                              a profile point's
type   = … | "hole"
```

| Element of a hole at point `0a1b2c3d` of sketch `s0000003` | Name | From the revolve's history |
|---|---|---|
| the wall | `h0000001.hole.Face(G wall s0000003.sketch.Vertex.0a1b2c3d)` | the face the curve `wall` generates |
| a drill point's cone | `h0000001.hole.Face(G tip s0000003.sketch.Vertex.0a1b2c3d)` | `tip`'s |
| a flat floor | `h0000001.hole.Face(G floor s0000003.sketch.Vertex.0a1b2c3d)` | `floor`'s |
| a counterbore's wall and floor; a countersink's cone | `….Face(G bore_wall …)`, `….Face(G bore_floor …)`, `….Face(G sink …)` | theirs |
| the circle where a flat floor meets the wall; where a drill point does | `h0000001.hole.Edge(G shoulder s0000003.sketch.Vertex.0a1b2c3d)`; `….Edge(G tip_shoulder …)` | the edge the point generates |
| the rim, where the sketch lies in the base's face | `h0000001.hole.Edge(G rim s0000003.sketch.Vertex.0a1b2c3d)`; a counterbore's `….Edge(G bore_rim …)`, a countersink's `….Edge(G sink_rim …)` | the point's circle, modified one from one by the cut, which bites it (below), as a pocket's start edge is (S4) |
| the rim, where the hole passes through a face | `h0000001.hole.Edge(G p0000001.pad.Face(G s0000001.sketch.Face1), G h0000001.hole.Face(G wall s0000003.sketch.Vertex.0a1b2c3d))` | a section, as a pocket's |
| the wall's seam | `h0000001.hole.Edge(M wall s0000003.sketch.Vertex.0a1b2c3d)` | a whole turn's seam, its curve's start (S4) |
| the apex, a degenerate edge | `h0000001.hole.Edge(G apex s0000003.sketch.Vertex.0a1b2c3d)` | a point on the axis closing a face (S4) |

- **A role in place of a rank.** Every element of a hole comes from one point, so without roles they'd be told apart by N7's ranks (`G1/3`), which are OCCT's list order and change when a counterbore is added. With them, the wall is the wall whatever the head, the floor or tip, or the depth: a chamfer on a wall's rim keeps its name when the diameter changes (M6.12's done test), and breaks loudly when a counterbore replaces the rim it named, since the top edge is then `….Edge(G bore_rim …)`, between `top` and `bore_wall`, and the wall's top edge `….Edge(G bore_step …)`: neither is `rim`. The format review's round 1 found a first draft, which gave the rim one role with or without a head, re-pointing that chamfer silently; a role for each pair of curves is the fix.
- **The sketch's point by its full name,** `s0000003.sketch.Vertex.0a1b2c3d`, since point IDs are unique within a sketch only (M3.2's D5): a hole switched to another sketch breaks every name, as a pocket's do, even where the other sketch's IDs repeat.
- **The cut bites every input,** the base and every hole, as a pocket's cut bites its own sweep (S4, *The boolean*): a hole's element kept whole or modified one from one keeps its name, one split is ranked (`M1/2`), and no `I` appears.
- **The copies are named by point,** never by `C`: each hole's elements are the tool's, numbered as the tool's (`Copies`' history), named with that hole's point in place of the first's. M6.12 builds it beside `ElementMap::copy`.
- **Only roles some element carries** (decision 5): the grammar holds a role only if some element of some hole carries it on the real kernel (section 7.3's probe, pinned by a test that builds every head, end, and drill point, and a void, and collects the roles their names use). `axis` is left out above, as an edge on the axis sweeps no face and leaves no edge, and so are `center` and `bottom`, which the probe found no element carrying (a whole turn's flat disc has no vertex at its middle), so no name can be written that no hole has. The section's center point keeps its role in the core, spelled `center`, as Silico's documents spell a circle's (`center`), not `centre`; it names nothing.
- **The parser judges by the type word,** as N8 has it: a role under another word, a role on a source that isn't a sketch's point, a point role under `Face` or a curve role under `Vertex`, and an unknown role are refused at their column. A whole name that's a sketch's point is refused as a reference, as today.
- **FreeCAD's form** writes a role as Silico's text: FreeCAD's own numbers a hole's faces by their place in the prototype, each `M` from the profile's element (FH:2190–2197), which no Silico name holds. The form orders sources and isn't stored (N10, *FreeCAD's form*). M6.12 pins it, as M6.3 pinned the copies' op code.
- **The scheme is 8** (decision 5): the shell feature (M6.10) takes 7 first (the maintainer's decision of 2026-12-03 takes shell.md's decision 6 as (a), a scheme of its own), and the hole's role form is 8, a strict superset of 7, as 6 was of 5 (patterns.md decision 10): every scheme-7 name reads and writes byte for byte alike; a document's `naming` reads as 5, 6, 7, or 8; every save writes 8; an older Silico refuses a scheme-8 document, naming it. The hole's type merges only once shell's scheme 7 is on main, so the two bumps land in order. Should shell's word not take a scheme of its own after all, the hole takes the scheme after main's when it merges, and its one-line edits below are that number's (N → N + 1), which goes back to the maintainer first. (If symmetric patterns' negative offsets come later, they take the next scheme; M6.0 decision 6(a).)

### 7.7 Patterns

`copies.features` takes `hole` (M6.12): a hole is a cut, so its copies are cut, and N10's `C` takes a name whose inner type word is `hole`. The copy of the wall at point `0a1b2c3d` in instance 2 is `t0000001.polar_pattern.Face(C2 h0000001.hole.Face(G wall s0000003.sketch.Vertex.0a1b2c3d))`.

- **One step for the original, every hole in it** (decision 7, taken). A pattern's step copies an original's tool; a hole's is the first point's, and the others are placed from it. So each copy of hole k in instance i is the instance's placement after a move by pₖ − p₁: `Copies` gains that move, `before`, on each placement, applied first (a translation's and a turn's could be folded into the placement by the core, but a reflection after a move isn't a reflection, so the request says it). A pattern of a hole of n points then sends (instances − 1) × n copies, and the gate counts its instances times the hole's points against the 1,000 cap, naming both.
- **The pattern's warning** (`instances_changed_nothing`, M6.0, section 4.3) names an instance of a hole when **any** of its holes changes nothing, not only when all of them do: an instance of four holes, one of which lands off the base, is named, as `holes_changed_nothing` names the one hole of a hole feature; and one of whose holes lands exactly on a hole already there, by M6.0 section 4.3's rule (Fable, 2026-12-03), its message naming the hole's point (M6.0 section 4.3, Fable, 2026-12-04: "the copy of the hole at point pb000001 in instance 2 removes nothing …"); and never an inner hole whose wall lies wholly inside its neighbours though it cuts its core, which the boolean's cells show (docs/ports/boolean-cells.md).
- **The pattern's read** (M6.5) anchors a hole's instance at its hole points' mean, placed, as it anchors a pocket's at its profile's centre: a hole original counts as a circle of its `diameter` about each of its hole points (Fable, 2026-12-03), so alone it's at its points' mean, placed in 3D on its sketch's plane, and among several originals it enters Σ(areaᵢ · centreᵢ) / Σ areaᵢ with area n·π(d/2)² (n its points, d its bore's diameter, never its head's) at that mean, overlapping holes counted whole. By hand: a ⌀2 hole at (20, 0) patterned four times about z anchors at (20, 0) and its instances at (0, 20), (−20, 0), and (0, −20); a 10 × 10 pocket centred on the origin copied with a ⌀6 hole at (30, 0) and (50, 0) anchors at x = 40 · 18π / (100 + 18π) = 14.448840, y = 0.
- **The request** (M6.12): `Placement::Moved { before, then }`, the copy moved by `before` (pₖ − p₁) and then placed by `then` (the instance's own placement, a `Rigid`: never another moved one), sent for each instance's every hole but its first; a pattern's other placements are as they were, and a sweep's step's key is unchanged, a hole's holding the moves.
- **The plan's done test:** a hole at one point patterned in a bolt circle of four has its copies' walls named `C1` to `C3`, the seed's as above.

### 7.8 Sizes, in the app and over MCP

The tables (section 3) live in the core, each row with its source, as data no rebuild reads (decision 4, taken: no standard, size, or fit in the file). M6.13's dialog fills `diameter` and `head` from them (a *Hole Tap Type* of Clearance: ISO 273 by size and fit; Tapped: ISO 2306 by size; a standard's head cut by size), and the user may override any value, as SolidWorks' Custom Sizing; what's written is the numbers. Edit Feature on a hole reopens on Simple with its numbers, and offers the standard and size whose values the hole's are exactly, where one is (decision 4). The dialog also writes the hole's default `name` from the standard and size it filled the hole from (an M6 normal clearance hole named for M6 and its fit, as a Hole Wizard feature is named for its size), which the user may rename; once written, a name is only a name, and the rebuild never reads it.

**`hole_sizes`,** a new command (M6.12, not optional): the read the dialog and agents fill a hole from, so an agent over MCP fills one as the dialog does. It takes no session, as `schema` and `version` take none, is answered at once, and gives every table by name (`clearance`, `tap_drill`, `counterbore`, `countersink`): what it fills (`fills`: `diameter`, or, for the head-cut tables, `head`), its standard, its title, the table it was taken from, the published reproduction each row was cross-checked against (section 3), and its rows, each a size with its values in millimetres (a clearance row its three fits side by side, `fine`, `medium`, `coarse`; a tap drill's row its pitch and drill; a counterbore's its `diameter` and `depth`, a countersink's its `diameter`). A head-cut table also names the screw it's for (`screw`), and the countersinks their `angle`, 90, so a table's row and angle are a `head` as the hole writes it. It shipped in M6.12 with section 3.1's and 3.2's cross-checked rows; the head-cut tables (section 3.3) joined it for M6.13, an addition to its result. Its request, result, and errors are `commands/hole_sizes.json` with examples, and its tool is in `tools.json`, both protected and approved by addition (*Protected files*, below).

### 7.9 Not in M6.12

Each is a later form or field, additive, which a reader of today refuses (M2.1's D5): tapers; counterdrill (FreeCAD's alone); up-to modes (FreeCAD comments its `UpToFirst` out); a start offset or reference (main's); through all both ways; threads, cosmetic and modelled (after helix); far-side and under-head countersinks; slots; holes on a face picked without a sketch (Fusion's *At Point*); a cylindrical face as the profile (FreeCAD's); and refine (S8).

### 7.10 Tests and hand values for M6.12

All in mm and mm³. Each FreeCAD value in section 1 was observed; each below is by hand.

- **The plan's value:** a ⌀6 hole 10 deep with a 118° point removes 9π(10 + 1/tan 59°) = 299.732273 (FreeCAD 1.1.3: 299.732272582). Its tip is 3/tan 59° = 1.802582 deep below the shoulder, so the hole's lowest point is 11.802582 down. The same to the tip, its apex 10 down and its shoulder 8.197418: 9π(10 − 2/tan 59°) = 248.765471.
- **Flat:** the same flat, 90π = 282.743339.
- **Counterbore,** ⌀6.6 through a 10 mm plate, ⌀11 × 6.4 (an M6 socket head's, `iso4762.json`): π(3.3² · 3.6 + 5.5² · 6.4) = 232.804π = 731.375336 (FreeCAD: 731.375336126; 9 faces on a box).
- **Countersink,** ⌀6.6 through 10, ⌀13.4 × 90° (`iso10642.json`'s M6): the cone is 3.4 deep, a frustum of π · 3.4/3 · (6.7² + 6.7 · 3.3 + 3.3²) = 88.275333π, and the wall below it π · 3.3² · 6.6 = 71.874π: 160.149333π = 503.123969 (FreeCAD: 503.123969077).
- **The element-map test's,** a hole from a sketch on a 10 mm cube's top face, ⌀6, 25 deep, 118°: 90π removed, 7 faces, 15 edges, 10 vertices.
- **TestHole's,** a 10 mm cube with the hole at its centre from below: plain 1000 − 90π = 717.256661; counterbore 1000 − 125π = 607.300918; countersink 1000 − 97.875π = 692.516619; the drill point to the tip, 10 deep, 118° (`testAngledDrillHole` unadapted), 1000 − 9π(10 − 2/tan 59°) = 751.234529 with 8 faces; the unrefined overlap with FreeCAD's 15 faces, through the oracle.
- **One cut:** four points at (±10, ±10) on a 40 × 40 × 10 plate, ⌀6 through: 360π = 1130.973355 removed, 10 faces, in one cut step (FreeCAD: 1130.973355292, 10 faces); the step count read from the rebuild.
- **One point, one hole:** two circles about one shared centre make one hole, 90π (FreeCAD needs its dropped check for this, section 2); two circles about two points brought together by a coincidence are refused, naming both.
- **Positions** (decision 2): a construction line with construction ends and a lone point make one hole, at the point (FreeCAD's 10π for ⌀2 through 10); the same line and ends not construction make three, 30π, where FreeCAD makes one; a construction circle about a point that isn't construction makes a hole at its centre, and a circle about a construction point makes none; a sketch whose points are all construction is refused. **The tool defaults** (PR C's): a line, rectangle, circle, or arc drawn as construction gets construction points, and Construction on a selected point switches it.
- **Names:** on the real kernel, a hole at a point of a sketch on the plate's top face has its rim `h.hole.Edge(G rim …)`, and from a sketch below the plate, the section form (M3.6's two cases, measured as S4 measured them); the wall's name is the same for a simple hole, a counterbore, and a countersink, and no edge's is; the copies' names carry each point, none `C`; the roles the names use, across every head, end, drill point, and a void, are exactly the grammar's (decision 5).
- **References:** the plate's top rim of a ⌀6 hole through 10, chamfered 0.5 by name, removes π · 0.5² · (3 + 0.5/3) = 2.487094; with the diameter changed to 8 the chamfer is found again, π · 0.5² · (4 + 0.5/3) = 3.272492 (Pappus, as the plate's chamfer); with a counterbore added, it's `reference_broken`, with candidates, none taken; a fillet on a flat hole's `shoulder` is `reference_broken` once the hole has a drill point.
- **Patterns:** a ⌀2 hole through 10 at (20, 0) on a disc, patterned 4 about `z` over 360°: 4 × 10π removed, the copies' walls `C1`, `C2`, `C3` at 90°, 180°, 270°; a two-point hole patterned linearly by 3 is 6 holes in one step; a hole of 500 points patterned by 3 is refused at the gate, 1,500 against 1,000; an instance of a two-point hole with one hole off the base is named by `instances_changed_nothing` (decision 7).
- **One point:** a hole of one point is one `Copies` request of no placements, `with_tool` true (decision 6), and a pattern's request is byte for byte as before, its step keys and the determinism references unchanged.
- **The warning:** five holes, one past the plate's edge: 4 holes' volume, `holes_changed_nothing` naming that point only (decision 8).
- **Refusals:** each of section 7.5's, with its message, from the gate and the rebuild.
- **The oracle** (`tests/oracle/holes.silico`, protected, approved by addition, with its `oracle-reference.json` entries; `crates/silico-oracle/tests/hole_oracle.rs`), as built: each hole built by FreeCAD 1.1.3's `PartDesign::Hole` with `Refine = False`, `BaseProfileType = 7`, threads off and untapered, the head cut's values custom (`HoleCutCustomValues`), `DrillForDepth` as `depth_to` has it (false to the shoulder, true to the tip), through all as `DepthType = ThroughAll` with `DrillPoint = Flat`, and `reversed` as `Reversed`, every property it sets but the profile read back after the recompute; each pattern or mirror of a hole by `LinearPattern`, `PolarPattern`, or `Mirrored` of it. The harness gives a sketch's lone points to FreeCAD as points of their own (a construction one as construction), and refuses a hole whose sketch FreeCAD's set and Silico's rule (the core's own `hole::hole_points`) drill differently (a line's or an arc's ends that aren't construction, a construction circle or arc about a point that isn't, a circle about a construction point), naming both sets. A hole's cut, and a pattern's or mirror's of holes, is held to a curved shape's tolerance (1e-8 in volume and centre, 1e-7 in the box), not a curved boolean's 1e-5: its walls meet its base's planar faces in exact circles, and the looser one let a hole half a millimetre off pass (#647). The 29 cases, each volume by hand (cylinders, cones, and frusta), and every one built alike by FreeCAD and Silico, with the same faces, edges, and vertices (observed: the two sides to 3e-16, their hand values to 5e-11, nine decimals of every volume the same): TestHole.py's four on its 10 mm cube, drilled up (plain 1000 − 90π = 717.256661; to the tip 1000 − 9π(10 − 2/tan 59°) = 751.234529, 8 faces; counterbore 1000 − 125π = 607.300918; countersink 1000 − 97.875π = 692.516619) and its unrefined overlap (1100 − 90π, 15 faces, and its two pads, 14 faces fused); section 1's observed cases (to the shoulder 8000 − 9π(10 + 1/tan 59°), flat 8000 − 90π, the counterbore and countersink through 4000 − 232.804π and 4000 − 160.149333π, four lone points 16000 − 360π in one cut, two circles about one shared centre 8000 − 90π, the sketch 5 above the cube's top 8000 − 45π, a construction line with construction ends and a lone point 4000 − 10π); a 90° point to the tip, 8000 − 72π; a ⌀11 × 3 counterbore over a ⌀6 hole 10 deep at 118°, to the shoulder 8000 − π(153.75 + 9/tan 59°) and to the tip 8000 − π(153.75 − 18/tan 59°); a ⌀12 × 90° countersink over a ⌀6 hole 12 deep to the shoulder at 118°, 8000 − π(144 + 9/tan 59°); a hole through all reversed, 4000 − 90π; a hole sketched on `xz`, along +y, 8000 − 90π; a hole at an arc's centre, its ends and a lone point construction, 8000 − 90π; and a ⌀2 hole on a disc of radius 30 (8990π) in a bolt circle of four about z (8960π), a two-point ⌀4 hole stepped 20 along x three times (32000 − 240π), and a two-point hole mirrored in yz (32000 − 160π). `pixi run oracle`: every case agrees.
- **Determinism:** every case rebuilt twice, byte for byte, and in the oracle's determinism sweep (`every_oracle_case_builds_the_same_every_time_and_everywhere`, crates/silico-oracle/tests/determinism.rs).

## Decisions

All eight are taken (the maintainer and Fable, 2026-12-03); section 7 is written as they settle it. Each says what was taken, then what the draft recommended where it differs, and the alternatives weighed.

1. **The document's shape** (section 7.1). **Taken:** `base`, `sketch`, `diameter`, `head` (none, counterbore, countersink), and `extent` (blind with a drill point or flat, or through all, each with `reversed`), every field written, numbers only, and the drill point's `depth_to` (decision 3). *Alternatives:* FreeCAD's flat properties (a drill point and a head-cut depth that mean nothing in some modes, the source of its "Invalid countersink" and depth-display bugs); a hole type that's its own field beside `head` (two fields for one choice).
2. **Which points are holes** (section 7.2). **Taken: SolidWorks' rule,** a hole at every point of the sketch whose own `construction` is false, and nothing else read. Sketch mode's tools follow, with no change to the document: a curve drawn as construction gets construction points (a construction line's ends, a construction circle's centre), and Construction switches a selected point. *The draft recommended* FreeCAD's set on shared points (the centres of circles and arcs that aren't construction, and points that aren't construction and no such centre or line's or arc's end that isn't), which can't drill a profile's corner. *Alternatives:* (c) a `points` list in the hole (a point added to the sketch makes no hole until listed, as Fusion picks points; more to write, and a list to keep in step).
3. **The depth** (section 7.1). **Taken: both,** the angled drill point's `"depth_to": "shoulder" | "tip"`, always written, the shoulder the dialog's first value (SolidWorks' Depth to Shoulder and Depth to Tip; FreeCAD's default and its `DrillForDepth`). `testAngledDrillHole` then ports unadapted: ⌀6, 10 to the tip, 118°, removing 9π(10 − 2/tan 59°) = 248.765471. *The draft recommended* the shoulder alone, the tip later as a form of `drill_point`.
4. **Standards in the file** (sections 3, 7.8). **Taken:** numbers only. The tables live in the core, and `hole_sizes`, a new command, is the read for the dialog and agents, not optional; M6.13's dialog writes the hole's default `name` from the standard and size. FreeCAD's history (section 4) is mostly the bugs of a stored size and its diameter in two-way step. *Alternatives:* (b) numbers plus a `standard` label the gate checks against its table (a table corrected in a later Silico would refuse old documents); (c) the size alone, the numbers derived (every table correction moves geometry, a feature version each).
5. **Names** (section 7.6). **Taken:** roles in the source, `h.hole.Face(G wall s.sketch.Vertex.v)`, a curve's role naming its face and a point's role naming the two curves that meet there, so an edge's name changes with either face beside it. The center point's role is spelled `center`. Only roles that some element carries on the real kernel are kept. **The scheme is 8:** the shell feature (M6.10) takes 7 first, and the hole merges after it. *The draft recommended* scheme 7, and `centre`, with every role of the profile. *Alternatives:* N7's ranks, with no grammar change (a counterbore added renames the wall); the role as a kind (`h.hole.Wall(…)`), which breaks the rule that every name writes its kind.
6. **The kernel's cut** (section 7.4). **Taken:** `Op::Copies` gains `with_tool`, the tool cut beside its copies, and accepts no placements when it's true (a hole of one point). A pattern's request is unchanged, and its step keys and the determinism references come out byte for byte as before. *Alternatives:* a revolve for each hole and a request that makes their compound (a new request, n revolves); the prototype built at the frame's origin and a placement of none allowed when the tool isn't in the base (loosens a check every pattern relies on).
7. **Patterns of a hole** (section 7.7). **Taken:** one copies step per original, each copy moved to its point first (`before` on a placement), the 1,000 cap counting instances times points; a pattern's `instances_changed_nothing` names an instance when any of its holes changes nothing. *Alternative:* a copies step for each hole point, the tool moved by a `translate` step (n booleans, no protocol change).
8. **A hole that cuts nothing** (section 7.5). **Taken:** a new warning, `holes_changed_nothing`, as a pattern's instances (a new code in `warning-codes.txt`). *Alternatives:* refused (one stray point blocks the part); `instances_changed_nothing` reused, its elements points (one code, two meanings); nothing, as FreeCAD.

## Protected files the implementation touches

Approved for the hole's PRs by addition (the maintainer and Fable, 2026-12-03), and the scheme bump's one-line edits besides. Nothing else protected changes; a need beyond this list goes back to the maintainer.

- **The scheme bump's one-line edits** (7 → 8, once shell's 7 is on main): `"naming": 7` → `8` in the six documents of `tests/golden/` (`chamfered-box`, `example`, `fused-boxes`, `plate-with-boss`, `plate-with-holes`, `pointed-cone`); the scheme in `crates/silico-core/tests/contract/commands/examples/version/result.json` and in the `replace_text` examples (`commands/examples/replace_text/`); and the `NamingScheme` enum in `crates/silico-core/tests/contract/document-schema.json`.
- `crates/silico-core/tests/contract/document-schema.json`, by addition: the `hole` type (with `depth_to`); `copies.features` taking it; the `ElementName` description gaining the role.
- `crates/silico-core/tests/contract/naming-scheme-8.silico`, new: the scheme-8 proof, as `naming-scheme-6.silico` is 6's (beside it in the core's contract, not in `tests/golden/`), holding a simple hole, a counterbore, a countersink, a drill point to the tip, a patterned hole (with a chamfer on its copy's rim, `C1`), and a chamfer on a hole's rim, saved by `silico fmt` on the real kernel.
- `crates/silico-core/tests/contract/commands/add_feature.json` and `remove_feature.json`, the snapshots of the document's types their schemas hold: the `hole` type.
- `crates/silico-core/tests/contract/commands/check.json`: `holes_changed_nothing` in its warning enum; and its example, `commands/examples/warning/holes-changed-nothing.json`, new, beside `instances-changed-nothing.json`.
- `crates/silico-core/tests/contract/warning-codes.txt`: `holes_changed_nothing`.
- `crates/silico-core/tests/contract/commands/hole_sizes.json`, new, with its examples (`commands/examples/hole_sizes/`).
- The head-cut tables (section 3.3), by addition to `hole_sizes.json`, its result example, and `tools.json`'s `hole_sizes` tool: the `counterbore` and `countersink` tables and their definitions. `Fills` gains `head`; its description left byte for byte (Fable, 2026-12-12). The tool's description gains, after "Takes no session.", every old byte kept in order: "It also gives the head cuts for ISO 4762's socket head cap screws (counterbores, their diameters DIN 974-1's) and ISO 10642's countersunk socket screws (90° countersinks), by size: copy a row's values into the hole's `head`." (Fable, 2026-12-12)
- `crates/silico-core/tests/contract/commands/pattern.json` and `crates/silico-mcp/tests/contract/tools.json`: `InstanceState`'s description gains, its old text a byte-for-byte prefix, "A copy whose every face in the result is also the base's or an earlier copy's, one that lands exactly on what is already there, changes nothing too; and an instance of a hole of several points is changed_nothing when any one of its holes' copies is." (Fable, 2026-12-03)
- `crates/silico-mcp/tests/contract/tools.json`: the `pattern` tool's description gains, straight after "…and the pattern's problems.", every old byte kept in order, "An instance of a hole of several points is `changed_nothing` when any one of its holes' copies is." (Fable, 2026-12-04)
- `crates/silico-mcp/tests/contract/tools.json`: the `PATTERNS` tip, in `add_feature`'s and `pattern`'s descriptions, gains, straight after "…where each instance lies.", every old byte kept in order, "`copies` names a `hole` to copy as it names a pocket." (Fable, 2026-12-04)
- `crates/silico-mcp/tests/contract/tools.json`: the `check` tool's output schema (the warning), `add_feature`'s and `remove_feature`'s as the core's snapshots build them, and the `hole_sizes` tool.
- The `pattern` read's anchor (section 7.7): one sentence appended (Fable, 2026-12-03) to the result's `anchor` description in `crates/silico-core/tests/contract/commands/pattern.json`, and identically in `tools.json`'s `pattern` tool, as the core's snapshot builds it: "A `hole` original counts as a circle of its `diameter` about each of its hole points." Its old text a byte-for-byte prefix of the new; `PatternInstance.anchor` and the tool's description unchanged.
- `tests/oracle/holes.silico`, new, and `tests/determinism/oracle-reference.json`'s entries for it.
- Not protected, but pinned: `naming_scheme.rs`, re-pinned at scheme 8, every older document's names byte for byte.
