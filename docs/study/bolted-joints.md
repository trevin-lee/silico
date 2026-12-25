# Bolted joints as one thing

A study for the design, docs/design/bolted-joints.md, which has since been written: it decides, and where the two differ it's the one that holds. Trevin, the maintainer, said on 2026-12-24: "I want bolted joints to be native to the silico". Nothing more has been said. This note reads it so, and the reading is ours to test, not his words: a bolted joint is one object. You say which holes it goes through and which screw it uses, and that one statement gives the holes, the screw, washers, and nut in the model, the joint in an assembly, the preloaded bolt in a simulation, and the strength numbers, for people and agents through the same commands.

It gives the evidence, the options, and a recommendation for each.

**In brief**

- **Neither SolidWorks nor Fusion has this.** Each holds a joint's facts in several places that mostly don't read one another: the hole, the fastener part, the simulation's connector, and the contact between the plates (section 1).
- **Most of a joint's worth needs no mesh.** Preload, load share, separation, slip, thread stripping, and pressure under the head are arithmetic on the holes, the plates' thickness, and a screw's size, and some of it on the materials. Section 3 works two published joints and two new ones to full numbers, to be a test's expected values.
- **Where a load acts matters more than all the rest.** One hung at one side of the screw, or out from the plates, pulls by its lever, several times itself; and one along the screw puts anything from nothing to half of itself on the same M10, by where it comes in and how big it is (*Joints meshed*, in section 5). No model of the parts can tell, so a load has to say.
- **After that, the two biggest unknowns are friction and where the head bears, not the mesh.** A torque wrench leaves ±25 to 35% of preload unknown [5020b]; in the M10 joint of section 3 that's ±8,400 N, where three ways of working out the plates' stiffness differ by 150 N.
- **The smallest joint worth shipping** is between two bodies of one part. Silico can already hold two bodies, and one sketch can drill both. The joint names the holes, reads its grip from the model, and gives its numbers. It waits for no assembly, no contact, and no simulation (section 7).
- **It needs two things no document has yet: forces, and materials.** The simulation workspace needs both too, so they should be designed once.

## Sources

Read on 2026-12-24 unless said. VDI 2230, Shigley's *Mechanical Engineering Design*, and ISO's texts are paid for, and none was read: their formulas and numbers come through the public documents below, which cite them.

| Mark | Source |
|---|---|
| [ecss] | ECSS-E-HB-32-23A Rev.1, *Threaded fasteners handbook*, 6 February 2023: [PDF](https://ecss.nl/wp-content/uploads/2023/02/ECSS-E-HB-32-23A-Rev.1(6February2023).pdf). Europe's space agencies' handbook; it carries VDI 2230's method in public, with a worked example. A number after it, such as 7.5.5, is its equation or section |
| [5020b] | NASA-STD-5020B, *Requirements for Threaded Fastening Systems in Spaceflight Hardware*, 2021: [PDF](https://standards.nasa.gov/sites/default/files/standards/NASA/B/0/2021-08-06-nasa-std-5020b_final.pdf) |
| [sandia] | SAND2008-0371, *Guideline for Bolted Joint Design and Analysis: Version 1.0*, 2008: [PDF](https://digital.library.unt.edu/ark:/67531/metadc899202/m2/1/high_res_d/929124.pdf). Works Shigley's Example 8-5 |
| [wileman] | Wileman, Choudhury, and Green, *Computation of Member Stiffness in Bolted Connections*, 1991: [the author's copy](https://itzhak.green.gatech.edu/rotordynamics/Computation_of_Member_Stiffness_in_Bolted_Connections.pdf) |
| [marten] | *Fatigue Resistance of High Strength Bolts with Large Diameters*, Leibniz University Hannover, 2009: [PDF](https://www.stahlbau.uni-hannover.de/fileadmin/stahlbau/publications/2009-03-12_Marten.pdf). Quotes VDI 2230's fatigue limit and tests it |
| [aiaa] | *Simulating the Structural Response of a Preloaded Bolted Joint*, NASA Langley, 2008: [PDF](https://ntrs.nasa.gov/api/citations/20080015659/downloads/20080015659.pdf) |
| [kim] | Kim, Yoon, and Kang, *Finite element analysis and modeling of structure with bolted joints*, Applied Mathematical Modelling 31 (2007), 895–911: [the publisher's page](https://www.sciencedirect.com/science/article/pii/S0307904X0600062X). **Not read:** both copies refused us, and its numbers here are a search engine's excerpts |
| [ccx] | CalculiX CrunchiX 2.24: [the manual](https://www.dhondt.de/ccx_2.24.pdf) and [the source](https://www.dhondt.de/ccx_2.24.src.tar.bz2), both read here, and run on joints by *the solver study* (docs/study/simulation-bolted-joint.md) |

SolidWorks' pages are its 2027 help's, under `https://help.solidworks.com/2027/english/SolidWorks/`, and linked where they're used. Fusion's bolt connector is in docs/study/simulation-ux.md, section 13 (#772), and isn't repeated here.

NASA's older manuals, [RP-1228](https://ntrs.nasa.gov/api/citations/19900009424/downloads/19900009424.pdf) and [TM-106943](https://ntrs.nasa.gov/api/citations/19960012183/downloads/19960012183.pdf), were found but not worked through; 5020B is the later one.

## 1. What others have

### SolidWorks

Four tools, each with its own copy of the joint.

- **[Hole Series](https://help.solidworks.com/2027/english/SolidWorks/sldworks/c_Hole_Series_Overview.htm)** drills one hole through every part on an axis, in an assembly. The holes live in the part files, as features that refer back to the assembly, so editing the series rewrites the parts. It can also [place the fastener](https://help.solidworks.com/2027/english/SolidWorks/sldworks/r_hole_series_smart_fastener_pm.htm), size it from the first hole, and change its length with its washers. A part added later between two others isn't drilled until the series is edited.
- **[Smart Fasteners](https://help.solidworks.com/2027/english/SolidWorks/sldworks/c_Smart_Fasteners_Overview.htm)** fills holes with Toolbox parts: the size from the hole, the length from the thickness, a pattern of holes giving a pattern of fasteners. The [length](https://help.solidworks.com/2027/english/SolidWorks/sldworks/HIDD_NEW_SMARTFASTENER_DLG.htm) is the next standard one down in a blind hole and up in a through hole, changed if need be to leave some [threads past a nut, or some diameters in a tapped hole](https://help.solidworks.com/2027/english/SolidWorks/toolbox/HIDD_TOOLBOX_SMART_FASTENERS.htm). An option, *Auto size to hole diameter*, keeps the size following the hole. It reads features, so it doesn't "recognize holes in derived or imported bodies".
- When a hole changes after, the fastener is [flagged](https://help.solidworks.com/2027/english/SolidWorks/sldworks/t_Mark_Up-to-date.htm) "Hole series has changed. Please verify that current fastener is correct." until the user marks it up to date.
- **[The Bolt connector](https://help.solidworks.com/2027/english/SolidWorks/cworks/r_connector_bolt.htm)**, in Simulation, is a third statement of the joint. Its types and what each asks for:

| Type | Picked |
|---|---|
| *Standard or Counterbore with Nut* | The head hole's circular edge, and the nut hole's |
| *Countersink with Nut* | The conical face, and the nut hole's edge |
| *Standard or Counterbore Screw* | The head hole's edge, and the *Thread Face(s)* |
| *Countersink Screw* | The conical face, and the thread faces |
| *Foundation Bolt* | The nut hole's edge, and a plane, which must be a *Virtual Wall*: a bolt to ground |

It then asks for the shank's diameter, typed; the head's and nut's, 1.5 times it unless typed; the material, *Alloy Steel* unless changed; the stress area, or the threads to work it out from; the strength; a safety factor; the preload, as a force, or a torque and a friction factor; and, past two parts, each middle part's hole. A bolt made from a Hole Series spreads to the whole series.
- **What it is:** [a beam for the shank and rigid bars for the head and nut](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_Bolt_Connectors_Formulation.htm), taking tension only. The rigid bars [leave hot spots](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_distributed_coupling_bolts.htm), so linear studies can spread the load instead.
- **What it checks:** [one combined ratio](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_Pin_Bolt_Safety_Check.htm) of tension, bending, and shear in the shank, (Ra + Rb)² + Rs³ ≤ 1. That page has no separation, slip, thread stripping, pressure under the head, or fatigue.
- **Its preload is corrected for it.** A static study [runs twice](https://help.solidworks.com/2027/english/SolidWorks/cworks/r_Bolt_Connector_PreLoad.htm) by itself: once with the preload alone, to see what each bolt is left with, then with every load and each preload adjusted by the difference. CalculiX's lock (section 5) does the same thing in steps.
- **The one bridge** is that a study can [turn Toolbox fasteners into connectors](https://help.solidworks.com/2027/english/SolidWorks/cworks/c_wn2014_automatic_conversion_fasteners.htm). The strength and material may come with them. The preload is guessed, 0.75 × area × 0.20 × yield: for an M10 10.9 screw that's 8,177 N, where 75% of its proof load is 36,099 N. And "You still need to define a contact interaction".

### Fusion

- **[Its fastener library](https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-INSERT-FASTENER.htm)** places screws, nuts, and washers, each its own insert, on edges, cylinders, or sketch points, several at once. Size and length [can be *Auto*](https://help.autodesk.com/cloudhelp/ENU/Fusion-Model/files/SLD-FASTENERS.htm). Then, when a hole or a plate changes, Fusion says the fastener no longer fits, and the user updates it, one or all, by hand.
- **Its bolt connector** (simulation-ux.md, section 13) shares nothing with the library that we could find: it asks for the hole edges again, and names no size or grade. The contact between the plates starts bonded, which its own help says is usually wrong for a bolt.

### FreeCAD 1.1.3

No bolted joint, and no fastener in its core; screws come from an [add-on](https://github.com/shaise/FreeCAD_FastenersWB). Searched at the tag: its FEM writes contact, ties, and rigid bodies for CalculiX, and never a pre-tension section (nor does its main branch at `876271d660`). Its Assembly has general joints; the word *fastener* is there only in comments, and in its bill of materials, which leaves them out of a list of *only parts*.

### What the user says more than once

| Fact | SolidWorks | Fusion | Silico could |
|---|---|---|---|
| Which holes go together | Series; fastener's mates; connector's edges | Fastener's place; connector's edges | Say once |
| Size | Hole; fastener, unless told to follow it; connector's diameter | Hole; fastener, or *Auto*; the connector shows none | Say once; the holes sized with it |
| Length | Fastener, checked by hand after a change | Fastener, updated by hand | Read the grip, and say when it doesn't fit |
| Strength | Connector, unless converted | Nowhere we found | From the screw's class |
| Preload | Connector | Connector | Say once, as the torque or the force |
| The plates touch, not glued | A contact, by hand | A contact, by hand | Follow from the joint |
| Friction | Torque factor; contact | Contact | One for the thread, one for the plates |

## 2. The engineering

A tightened screw is a stretched spring, the plates under it a squeezed one. What matters is how a load on the joint splits between the two, and what tightening really leaves.

Symbols, in N, mm, and MPa: d and p, the thread's diameter and pitch; d2 and d3, the screw's pitch and root diameters; D1 and D2, the tapped thread's least and pitch diameters, with no tolerance d − 1.082532p and d2; As, the stress area; Anom = πd²/4 and A3 = πd3²/4; E, a stiffness (Young's modulus); δb and δc, the screw's and the plates' stretch per newton; F, the preload; FA and FQ, the load along and across the screw; μ, a friction coefficient; τ, a shear strength.

| # | What | Formula | From |
|---|---|---|---|
| 1 | Thread | d2 = d − 0.649519p; d3 = d − 1.226869p; As = π/4·((d2 + d3)/2)² | ISO's basic profile; As as ISO 898-1 has it |
| 2 | Screw's compliance | δb = (1/E)·(0.4d/Anom for a cylinder head, 0.5d for a hex + 0.5d/A3 in the thread + each free length over its area) + (0.4d for a nut, 0.33d for a tapped hole)/(E of that part · Anom) | [ecss] 7.5.5, Table 7-1 |
| 3 | Plates' compliance, VDI's cone | From the head's bearing diameter D, widening by tan φ a side: tan φ = 0.362 + 0.032 ln(x/2) + 0.153 ln y with a nut, 0.348 + 0.013 ln x + 0.193 ln y in a tapped hole; x = grip/D, y = the width there is/D. A cone from diameter a to b, hole h: δ = ln[(a + h)(b − h)/((a − h)(b + h))]/(E·π·h·tan φ), layer by layer where E or h changes. Two cones meet halfway with a nut; one runs to the thread without. **Where the plate is narrower than the cone would get, the cone stops at the plate's width b,** and a sleeve takes the rest, δ = 4·length/(E·π(b² − h²)) | [ecss] 7.6.5–7.6.16 |
| 4 | The same, Shigley's | tan φ = tan 30° | [sandia] eq. 18 |
| 5 | The same, fitted to finite elements | 1/δc = E·h·0.78715·e^(0.62873 h/L), h the hole and L the grip; one steel, wide plates | [wileman] eq. 9 |
| 6 | Load share | φ = δc/(δb + δc); a load brought in partway through the plates takes n·φ, n from 0 to 1 | [ecss] 7.4.2; [5020b] eqs 8, 9 |
| 7 | Under load | Screw: F + nφFA. Plates: F − (1 − nφ)FA | the same |
| 8 | Separation | By the springs, FA = F/(1 − nφ); past it, the screw takes all of FA. **Judged at FA = F,** the least F, since a stiffness that's safe for the screw isn't for the plates | [5020b] eq. 11; A.11 |
| 9 | Torque | T = F·[d2/2·(p/(πd2) + μ_thread/cos 30°) + μ_head·Dm/2], Dm the mean bearing diameter; or T = K·F·d | [ecss] 6.3.14; [5020b] eq. 24 |
| 10 | Scatter | F between c(1 − Γ) and c(1 + Γ) of nominal, c the wrench's own tolerance (0.95 and 1.05 for ±5%, 1 in this note). Γ with a torque wrench: at least 25% lubricated and 35% not, and only where parting isn't critical, else from tests. For N screws holding a slip together, the least is c(1 − Γ/√N) | [5020b] 4.3.3, Table 3, eqs 3 to 5 |
| 11 | Settling | F lost = f/(δb + δc), f the surfaces' flattening: 3 µm in the thread, 2.5 to 6.5 under each head or nut, 1.5 to 3.5 at each joint of plates. Or 5% of F | [ecss] 6.4.2, Table 6-3 |
| 12 | Warming | F gains (Σ α·L of the plates − α·L of the screw)·ΔT/(δb + δc) | [ecss] 6.3.27, 6.3.28 |
| 13 | Slip | Holds while μ·(plates' force) ≥ FQ, for each pair of faces. The plates' force is row 7's by [ecss], and the least F less all of FA by [5020b] | [ecss] 9.2.6; [5020b] A.10 |
| 14 | Tightening | σ = F/As with τ = (the torque less the head's friction)/W: √(σ² + 3τ²) against yield. W = π·ds³/16, ds the stress area's diameter, says when the surface yields; π·ds³/12, when the whole section has. Joint A is worked with the second, B and C with the first | [ecss] 6.5.1–6.5.5 |
| 15 | Screw under load | (F + nφFA) against proof load, As × the class's proof stress | ISO 898-1's proof stress, as section 4 has it |
| 16 | Thread stripping | Nut or tapped thread: τ·A·c1·c3, A = π·d·(m/p)·(p/2 + (d − D2) tan 30°), m the engagement less two pitches. Screw's thread: τ·A·c1·c2, A = π·D1·(m/p)·(p/2 + (d2 − D1) tan 30°). R = the first τ·A over the second. c1 = 1 in a tapped hole, and 3.8(s/d) − (s/d)² − 2.61 in a nut s across flats, for s/d from 1.4 to 1.9. c3 = 0.897 for R ≥ 1, else 0.728 + 1.769R − 2.896R² + 1.296R³, with R no less than 0.4. c2, where R > 1, is 1.187 from 2.2 up, else 5.594 − 13.682R + 14.107R² − 6.057R³ + 0.9353R⁴ | [ecss] 7.10.1–7.10.14 |
| 17 | Pressure under the head | (F + nφFA)/bearing area against what the plate takes | [ecss] 7.11 |
| 18 | Fatigue | Amplitude nφ·ΔFA/(2As), against 0.85(150/d + 45) MPa for threads rolled before heat treatment | [ecss] 7.13; [marten] eq. 1 |
| 19 | A group of screws | An in-plane load V at a distance e from the group's middle: V/N each, plus V·e·r/Σr² square to each screw's radius r | Statics, the plate rigid |

Four cautions the design should keep:

- **Formulas 3 to 5 are fits.** On the one joint we found with a measured stiffness (a 25 mm hole, 50 mm grip, 100 mm plates: 5.11 and 5.54 × 10⁶ N/mm [wileman]) they give 5.32, 5.74, and 5.57. (Its bearing diameter is taken as 1.5 times the hole, [wileman]'s own model; the test's isn't said.) So they're good to 10% or so where they apply, and a test against them can't ask for more. The last doesn't know the head's width or the plates': on joint B below it's 41% stiffer than VDI's cone, where Shigley's is 8%.
- **n is a judgement, and it matters more than anything else in formula 6.** 0.5 is the usual first guess. Meshed (*Joints meshed*, in section 5), joint B's screw takes 0.28 of 8,000 N on its head and nut, 0.20 of it under them, 0.075 of it on its washers' rims, and 0.002 of it on the plates 10 to 20 mm out; and at 36,000 N on the washers' rims, 0.50. In doubt take 1, the load coming in under the head and nut. With washers even that's low, 0.135 for 0.168 meshed, the thread's give in both, and a load on the head itself puts more on the screw still. [ecss] 7.7 has a table for six simple shapes and a long formula, neither worked here; past those, a mesh finds it.
- **The fatigue limit is generous.** [marten] finds VDI's line above what tests gave, its own on M48 and Darmstadt's on M16 and M36.
- **A load off the axis, or hung out from the plates, pulls the screw by far more than itself.** Formulas 6 to 8 are for a load along the screw, all round it. One at the side tips the plates open there, and they press on their far side alone, so the screw holds the load and that press: a load L, a way e off the axis, over plates that press a way h behind it, pulls L·(1 + e/h). The same goes for a load across the screw that acts some way out from the faces that meet. *Joints meshed* has how far out they press. [ecss] section 8 has formulas for a clamped joint's compact interface, and they aren't worked here.
- **Thin plates bend and lever on the screw,** and no formula above says so. *Joints meshed* has from what load.

## 3. Joints worked by hand

Four joints, two of them published. Every number was worked by a script of ours, then again by this note's reviewer from the formulas and the sources alone, and both agree. They're meant to be a test's expected values, to the figures shown.

### A. Published: an M6 in aluminium ([ecss] 7.14 and 9.5.1)

M6 × 14 in A-286 steel (yield 950, ultimate 1,100, shear 655 MPa, E 201,000), an anchor nut, two 7075 plates of 2 and 3 mm (E 71,000), holes 6.5, head 10 across, 24 mm of width. FA = FQ = 1,000 N, n = 0.5. Friction 0.086 to 0.176 in the thread and 0.179 to 0.296 under the head, on a mean 8.25 across; the locking nut takes 400 to 2,000 N·mm of the torque; expansion 16.8 (screw) and 22 × 10⁻⁶ from 21 °C; factors 1.4375 on yield and 2.3 on ultimate, 548 MPa the shear yield. *Ours* is from formula 1's areas, not the source's rounded ones.

| Quantity | Published | Ours |
|---|---|---|
| δb | 3.0689 × 10⁻⁶ mm/N | 3.06892 × 10⁻⁶ |
| tan φ; the cone's widest | 0.4516; 12.2579 | 0.451585; 12.2579 |
| δc | 1.1289 × 10⁻⁶ | 1.12889 × 10⁻⁶ |
| φ; nφ | 0.2689; 0.1345 | 0.268923; 0.134462 |
| Preload at 80% of yield; settled at 5% | 15,294; 764.7 N | 15,293.8; 764.69 |
| Warmed 29 K; cooled 17 K | +179.6; −105.3 N | +179.62; −105.29 |
| Preload at most (14.3 N·m) and least (13.0) | 12,129; 4,848 N | 12,129.5; 4,847.8 |
| Stress while tightening, W = π·ds³/12 | 656.3 MPa | 656.26 |
| Nut thread's, screw thread's area | 49.48; 34.77 mm² | 49.480; 34.760 |
| Force to strip each | 16.8; 14.1 kN | 16,789; 14,100 N |
| Margin on slip (μ 0.3, factor 1.25) | −0.04 | −0.0443 |
| Combined use, yield and ultimate | 0.658; 0.588 | 0.65764; 0.58840 |

It all reproduces. A test's author should know five things about it: the stress takes the whole section as yielded, where π·ds³/16 would give 700.99 MPa; 14.3 and 13.0 are 13.65 ± 5% rounded, and unrounded give 12,157 and 4,831 N; the screw thread's area is printed with D1 = 4.92 but worked with 4.917 (4.92 gives 34.71); c1 is used at a width of 1.25d, outside the 1.4 to 1.9 its own text allows; and the text says the narrower edge is the upper plate's, where its data give it to the lower.

### B. New: an M10 through two steel plates

ISO 4762 M10 × 40, class 10.9, threaded all along; an ISO 4032 nut; an ISO 7089 washer at each end, 20 across, 10.5 inside, 2 thick; two 12 mm steel plates, 40 wide, holes 11. E 210,000 throughout. Bearing diameters 15.33 (head), 14.6 (nut). Tightened at the head to 55 N·m, μ 0.12 at thread and head, Γ 25%. FA 8,000 N, FQ 2,000 N, n 0.5, μ 0.2 between the plates.

- **Thread.** d2 = 9.025721, d3 = 8.159696, A3 = 52.2923, As = 57.9896, Anom = 78.5398 mm². Proof load 830 × 57.9896 = 48,131 N.
- **Screw.** Grip 2 + 12 + 12 + 2 = 28. δb = (0.8 × 10/78.5398 + (5 + 28)/52.2923)/210,000 = **3.49013 × 10⁻⁶** mm/N.
- **Plates.** D = 14.6, the smaller. x = 1.91781, y = 2.73973, tan φ = 0.514859. The cone is 14.6 across at the washer's face, 14.6 + 4 × 0.514859 = 16.6594 at the plate's, and 14.6 + 28 × 0.514859 = 29.0161 at its widest, inside 40. From each end, the washer, on 10.5: 9.20056 × 10⁻⁸; the plate, on 11: 2.11067 × 10⁻⁷. Twice both, δc = **6.06145 × 10⁻⁷**.
- **Share.** φ = 0.606145/4.096274 = **0.147975**; nφ = 0.0739874. (By 30°, 0.1390; by [wileman], 0.1096.)
- **Preload.** 55,000/(4.512861 × (0.0529005 + 0.1385641) + 0.12 × 12.915/2) = 55,000/(0.864053 + 0.7749) = **33,558 N**, so K = 0.16390. Between 25,169 and 41,948 N.
- **Tightening.** σ = 578.69, τ = 28,995.9/124.572 = 232.76, together 705.28 MPa: **0.750** of yield, 940. At the top of the scatter, 0.938 if both stresses grow with the preload, and 0.889 if the torque is exact and only the friction is lower.
- **Settling.** 3 + 2 × 3 + 3 × 2 = 15 µm (the table's row for a load across, surfaces under 10 µm): 0.015/4.096274 × 10⁶ = **3,662 N**, 11% of nominal, over twice the usual 5%, since the joint is short and has five interfaces. [5020b] (Table 1) warns of just that.
- **Separation.** Least preload, 25,169 − 3,662 = **21,507 N**, 2.69 times the load. By the springs the plates part at 21,507/(1 − 0.073987) = 23,225 N.
- **Slip.** With all the load off them, the plates keep 13,507 N and hold 0.2 of it: **2,701 N**, 1.35 times the load. By the springs, 14,099 and 2,820 N.
- **Screw at most.** 41,948 + 591.9 = **42,539 N**, 0.884 of proof.
- **Pressure.** On the plate under a washer's whole face, 42,539/219.126 = 194 MPa (at least; a washer bends). On the washer under the nut, 42,539/80.825 = 526 MPa.
- **Fatigue.** 0.073987 × 8,000/(2 × 57.9896) = 5.10 MPa, where the limit is 0.85 × 60 = 51.

**Four of them,** 80 mm apart both ways, holding 4,000 N in the plates' plane, 100 mm off the group's middle: 1,000 N each, and 400,000 × 56.5685/12,800 = 1,767.8 N round the middle, 1,250 along each axis. The worst two screws carry √(1,250² + 2,250²) = **2,573.9 N**, and the other two 1,274.8. A joint that split the load evenly would say 1,000.

**The plates grow** to 15 mm each: the grip is 34, 6 mm of screw is left, and the nut is 8.4 deep. The M10 × 40 no longer fits. A 45 reaches with 1.7 threads past the nut; two are asked of locking nuts [5020b], and then it's a 50.

### C. New: an M8 into tapped aluminium

ISO 4762 M8 × 25, class 8.8, threaded all along, and an ISO 7089 washer, through 10 mm of 6082-T6 (hole 9, 30 wide) into a tapped hole of the same. E 210,000 and 70,000; shear strength 180 MPa for the aluminium, 480 for the screw; expansion 23.4 and 11.5 × 10⁻⁶. 21 N·m, μ 0.12, Γ 25%. FA 2,000, FQ 300, n 0.5, μ 0.15. Warmed 60 K, cooled 40 K.

- **Thread.** d2 = 7.188101, d3 = 6.466413, D1 = 6.646835, A3 = 32.8410, As = 36.6085, Anom = 50.2655. Proof 580 × 36.6085 = 21,233 N; breaks at 800 × 36.6085 = 29,287 N.
- **Screw.** Grip 11.6. δb = (3.2/50.2655 + (4 + 11.6)/32.8410)/210,000 + 2.64/(50.2655 × 70,000) = **3.31543 × 10⁻⁶**.
- **Plates.** One cone, D = 12.33, tan φ = 0.348 + 0.013 ln 0.940795 + 0.193 ln 2.433090 = 0.518815. The washer, 12.33 to 13.9902 on its 8.4 hole, 9.57637 × 10⁻⁸; the plate, to 24.3665 on 9, 7.32566 × 10⁻⁷. δc = **8.28330 × 10⁻⁷**.
- **Share.** φ = **0.199898**, nφ = 0.0999490.
- **Preload.** 21,000/(0.696950 + 0.6219) = **15,923 N**, 75% of proof, the usual aim. Between 11,942 and 19,904.
- **Tightening.** σ = 434.95, τ = 177.61, together 532.74 MPa: 0.832 of yield, 640. At the top of the scatter, **1.04** if both stresses grow with the preload, and 0.986 if only the friction is lower. So 21 N·m can already make this screw yield.
- **Settling and heat.** 3 + 3 + 2 × 2 = 10 µm: 2,413 N. Warm +1,723, cold −1,149.
- **Least,** cold: **8,380 N**, 4.19 times the load; by the springs it parts at 9,311. With all the load off the plates it holds 0.15 × 6,380 = **957 N** across, 3.19 times; by the springs, 987.
- **Most,** warm and loaded: 19,904 + 1,723 + 200 = **21,827 N**, past the proof load: 1.028 of it. The usual 75%, a torque wrench, and a warm day are together too much, and no single number says so.
- **Pressure.** With the washer, 21,827/137.445 = 159 MPa. Without, 21,827/55.786 = **391 MPa**, where 6082-T6 is usually given a yield of about 250. Here the washer is the joint.
- **Thread.** Engaged 25 − 11.6 = 13.4, of which 10.9 counts. Its area is 239.704 mm²; R = 0.526566, c3 = 1.045735: it strips at 180 × 239.704 × 1.045735 = **45,120 N**, so the screw breaks first.
- **The plate grows** from 10 to 15: 8.4 engaged, 129.748 mm², **24,423 N**, under the screw's 29,287. Now the thread goes first, unseen. It takes 9.575 mm, 1.2d, to be sure of the screw.

### D. Published: Shigley's Example 8-5, as [sandia] works it

A 5/8-11 cap screw, a 1/16 in washer and 5/8 in steel plate (E 30 × 10⁶ psi) on tapped cast iron (16 × 10⁶), preload 14,400 lb, load 5,000 lb. Shigley's 30° cone, 0.9375 in at the head, the hole taken as 0.625 in, the screw's own size; a grip of 1.0 in, half the iron's thread counted; the screw's stiffness As·E/grip, with As 0.226 in², not formula 2.

| | Published | Ours |
|---|---|---|
| Screw's stiffness, lb/in | 6.78 × 10⁶ | 6.780 × 10⁶ |
| Plates' stiffness | 1.741 × 10⁷ | 1.7406 × 10⁷ |
| Share | 0.28 | 0.28033 |
| Parts at, over the load | 4.002 | 4.0018 |
| The same, at the least preload, 8,388 lb | 2.331 | 2.3311 |

That least preload is 0.65 × 14,400 less 5% of the most, 19,440. Its yield and ultimate margins weren't worked: it doesn't say how its safety factors enter.

### The scatter, from data

[5020b]'s Table 6 lists 30 preloads, ten 3/8 in fasteners tightened three times each to 450 in·lb, as received, from 3,054 to 7,760 lb. Their mean is 4,720.6 and their standard deviation 1,097.0, so K = 0.25420. **Eight of the 30 fall outside ±25%, and three outside ±35%.** [5020b] calls that unusually high. It's a good test case for whatever Silico says about scatter, and a reason to say a range and never one force.

## 4. Fastener data

**Start with** what one metric joint needs, coarse thread, M5 to M12, then M3 to M24:

| Standard | What | Columns a joint reads |
|---|---|---|
| ISO 4762 | Socket head screws | head's width, height, bearing; thread length |
| ISO 4014, 4017 | Hex screws, part and fully threaded | across flats, height, bearing; thread length |
| ISO 10642 | Countersunk socket screws | head's cone |
| ISO 4032 | Nuts | height, across flats, bearing |
| ISO 7089 | Washers | the two diameters, thickness |
| ISO 898-1 | Classes 8.8, 10.9, 12.9 | proof, yield, tensile, by size |
| | Standard lengths | the list, by standard and size |

**Each row is checked against a second published table before it ships,** as docs/ports/hole.md section 3 does. We tried it, by script where noted:

| Rows | Sources | Found |
|---|---|---|
| ISO 7089, M3 to M24 | FreeCAD's fastener add-on (LGPL-2.1), [MechaHandbook](https://mechahandbook.com/en/tools/standard-components/washers/plain-washer-normal/), and [Westfield](https://www.westfieldfasteners.co.uk/Standards/Washer_FormA_M.html), whose table is DIN 125's and says ISO 7089 has the same sizes | All agree (script) |
| ISO 4762 | The add-on and [Westfield](https://www.westfieldfasteners.co.uk/Standards/ScrewBolt_SHCap_M.html) | Agree on 7 columns, but for M36's least shank (35.61, 35.67) (script). Westfield's own table has two slips, M8's least head width and M1.6's least height |
| ISO 4014, 4017 | The add-on, [MechaHandbook](https://mechahandbook.com/en/tools/standard-components/bolts/hex-bolt/), [MechCodex](https://mechcodex.com/reference/hex-bolt-dimensions-metric) | Height agrees. **M14's width across flats is 22 in the add-on and 21 in the others.** The add-on's two tables disagree with each other on M6's bearing diameter, 9.5 for ISO 4017 and 8.9 for ISO 4014, against MechaHandbook's 8.88 (script). MechCodex gives none |
| ISO 4032 | The same three: [1](https://mechahandbook.com/en/tools/standard-components/nuts/hex-nut/), [2](https://mechcodex.com/reference/hex-nut-dimensions-metric) | The same: heights agree, but M14's width and most bearing diameters don't (script) |
| ISO 10642 | The add-on, MechaHandbook, Westfield | Head width agrees for M3 to M20 in the first two (script); Westfield differs at M2 and M2.5 |
| ISO 898-1 | [biopdi](https://biopdi.com/iso-898-1-mechanical-properties-of-bolts/), [MechCodex](https://mechcodex.com/reference/metric-bolt-property-classes) | The three classes agree: proof 580 (600 past M16), 830, 970 MPa |

So one library isn't enough. A bearing diameter 7% too wide is 32% more bearing area on an M6 (hole 6.6). **A second trap:** a DIN 934 nut isn't an ISO 4032 one (M10's is 17 across, not 16), and suppliers' pages mix them.

**Still to settle:** each length's thread. MechaHandbook gives an M10 × 40 32 mm of thread, by the 2d + 12 rule; short ISO 4762 screws are threaded up to the head, as we recall it, and we found no public table that says where that ends. It moves δb, not whether the joint fits. ISO 10642's screws can't be loaded to their class's full strength either, and need their own numbers.

**Should a rebuild read these tables?** No, as with holes (docs/ports/hole.md, decision 4), but the reason to keep a name is stronger. A hole's standard only explains its numbers; a screw is a thing you buy, so its designation is part of the design, and a parts list needs it. So the file holds **both: the designation, and the numbers taken from its row.** The model and the checks read the numbers alone. `check` compares the two and warns where they differ, so a corrected table shows up as a warning on old files and never as a silently different part. A special screw has numbers and no designation.

**Inch fasteners, later,** add ASME B18.2.1, B18.2.2, and B18.3 for the parts, B18.2.8 for the holes, B1.1's threads, and SAE J429's grades. They also add one trap for the format: 25.4/11 mm, a 5/8-11's pitch, isn't a whole number of nanometres, so an inch thread should be stored as threads per inch.

## 5. In CalculiX

Read from 2.24's manual and source [ccx]. The solver study has since run a preloaded joint. What it found is said here where it differs, and its numbers stand over this section's.

**Preload.** `*PRE-TENSION SECTION` cuts the shank at a set of element faces and gives a node whose first movement is the overlap of the two sides. A force on it is the preload.

1. Pull: `*CLOAD` on that node.
2. Lock: `*BOUNDARY, FIXED` on it, and `*CLOAD, OP=NEW` to drop the force.
3. Load. The screw's force is now an answer.

What we'd not have guessed:

- **Don't take the screw's force from the locked node.** The source works reactions out only for nodes of an element (`resultsforc.c`), and this node may not be one. Run, it gave the right force in every sound model of solid elements; but where the cut went through tetrahedra it gave the force asked for, and the shank carried none of it. Read the force from `*SECTION PRINT` with `SOF` on the cut, and again from the shank's own stress.
- **The cut's two faces stay parallel.** The manual says their mean force is held; the source ties every pair of nodes to the same gap and the same sideways movement (`pretensionsections.f`).
- **A one-beam bolt has no stiffness.** With `ELEMENT=`, the beam is deleted. Run, the load on it vanishes, with no error. Of several in line the cut one is left out, and the bolt is as stiff as the rest.
- **`*COUPLING` with `*DISTRIBUTING` doesn't join anything.** It spreads a load given at its node, which never moves. Joining a beam to a plate takes `*DISTRIBUTING COUPLING` (translations only, and best under 50 nodes), `*KINEMATIC`, or `*RIGID BODY`, which by the manual refuses a beam's nodes, and took them when it was run.
- **Contact** between second-order elements should be face to face (`TYPE=SURFACE TO SURFACE`) or mortar, and one deck can use only one kind. Its spring slope is ours to pick: at 50 times E, it adds 0.03% to joint B's δc; at 5 times, 0.3%.
- **The cut wants a layer of its own.** The manual says it mustn't lie next to second-order elements whose faces are in contact, nor hold an edge or a corner of an element that has no face on it. The source shows why: it splits only the elements with a face on the cut, so any other that touches it stays joined across. A plane through tetrahedra nearly always has such elements, so the shank needs a layer of wedges or bricks there. Run through tetrahedra, it was so: the preload never reached the shank, with no warning.

**The levels,** cheapest first. The first three are at most one linear solve; levels 3 to 5 iterate on contact. The solver study measured that at 2 to 5 times a linear solve for each step on its narrow collars, and at 4 to 16 times for plates whose edges can lift, which are what these levels are for:

| Level | The deck | Finds | Misses |
|---|---|---|---|
| 0. By hand | None | Section 3, for a load given on each joint | How the load splits between joints; prying |
| 1. Held at the holes | One body, linear, its holes fixed; each hole's reaction taken to level 0 | That split, against something stiff | The other plate |
| 2. Joined around each screw | Two bodies tied over each screw's cone, linear, the force through each tie taken to level 0 | The split, both plates bending | Opening, slip. Wrong once a joint parts, which level 0 says |
| 3. A screw of beams | Beams, coupled heads, contact, preload | Opening, slip, prying | Stress near the head; and CalculiX's beams fight it, as above |
| 4. A solid screw | Shank and heads meshed, thread tied, contact with friction, preload | All of it, and stress under the head | The thread's own stress |
| 5. Real threads | Helices in contact | The first thread's stress | Nothing a designer of the plates needs |

What's published on cost and accuracy: [kim] has the solid screw nearest to its tests, with 62% less time for heads coupled to the plates and 49% for spokes, by the excerpts we saw. [aiaa], with beams and coupled washers, found "by far, the most significant parameter" to be how wide the washer's bearing was taken to be. That's a number the joint knows, and today's connectors ask for or guess.

**Ship 0, then 1, 2, and 4, and skip 3.** Levels 1 and 2 are linear and need only what the first simulation release has, or that and a second body. Level 4 is the check on them. Beams earn their keep in shell models and hundreds of bolts, which Silico has neither of yet.

**Loads and scatter.** Each study wants two preloads: the most, for the screw and the pressure under it, and the least, for separation and slip. Settling is taken off the least. At level 4 that's two nonlinear runs a load case. At levels 1 and 2 one linear run serves both, since the preload isn't in it.

**For the solver's tests.**

- **The appendix's deck** has six elements and exact answers, contact springs included: 30,000 N of preload, then 35,003.33 N in the screw and 20,003.33 between the plates for 15,000 N at the head; 32,504.17 and 17,504.17 with the load halfway into each plate; 50,000 and 0 past separation; and back to 30,000. A small solver of our own that reads the deck gives the same five steps, and CalculiX gives every one, on Linux and on macOS.
- **Joint B, meshed:** hold it to the screw's force, and to the share only with the load said exactly. This note first had 0.11 to 0.18 for a load on the washers' outer faces, round the head and nut, and that was wrong: the washers bend over the head's edge, and the share there goes from 0.08 to 0.48 as the load grows. With a plain shank 8.160 across, faces with no friction, and the load **under** the head and nut, CalculiX and our own model both have 0.196 at 8,000 N. Tied, the faces that part held shut, they have 0.151 to 0.153, inside the band. *Joints meshed* has the rest.
- **The solver study's own wide joint** (a 10 mm screw, 11 mm holes, a 17 mm head, two 12 mm steel plates 60 across): φ is 0.168 by the cone, 0.164 by 30°, and 0.175 by [wileman], with 0.4d of screw counted in each head. Its loads come in at the rims, and there no n fits: run, the screw took 0.003 of them with the plates tied, and from −0.030 to 0.078 with them touching, as they grew.

### Joints meshed

CalculiX's joint B took a share this note hadn't foreseen, so we meshed joints of our own, to learn where formulas 6 to 8 hold and which way they fail. The script is [bolted-joints.py](bolted-joints.py), which prints every table here but one row, and has CalculiX's brackets in it to print beside its own. It's two small elastic models with dry contact between the parts and an M10 pulled up to B's 33,558 N. In these tables, but the counterbores', the formula's cone starts from the head's 15.33 at both ends; the design starts it from the lesser, a nut's 14.6, which gives the screw 0.009 to 0.023 more of a load:

- **One all round:** the joint and its load the same all round the axis.
- **One cut along a bracket:** two equal steel plates and the screw, seen from the side, in plane stress, each part as wide as it is at each place. It has the screw's bending right, and nothing of how the force spreads across the plate.

**Against CalculiX,** on B, at 8, 16, 24, 32, and 36 kN (the solver study's section 4, whole models of 23,505 nodes, no friction):

| The load comes in | Ours | CalculiX |
|---|---|---|
| Under the head and nut | 0.196, 0.196, 0.196, 0.198, 0.203 | 0.196, 0.195, 0.196, 0.197, 0.203 |
| On the washers, round the head and nut | 0.075, 0.121, 0.261, 0.432, 0.497 | 0.078, 0.115, 0.211, 0.405, 0.483 |
| On the head's and nut's outer faces | 0.279 at each | 0.272 at each |
| On the plates, 10 to 20 mm out | 0.002, 0.008, 0.020, 0.043, 0.068 | 0.003, 0.009, 0.021, 0.044, 0.069 |
| Tied, the first load: under; washers; heads | 0.151; 0.075; 0.217 | 0.153; 0.078; 0.214 |

The screw's force agrees to 0.6%, but for the load on the washers from 24,000 N up, where ours is up to 3.1% over.

**Two 5 mm steel plates** 80 across, loaded 20 to 40 out, the same all round, on a finer mesh (C3D8I, 11,443 nodes). **Ours is under, the unsafe side** for the line drawn below:

| The load, of the preload | 0.5 | 0.75 | 1 |
|---|---|---|---|
| CalculiX: the screw, N | 37,489 | 44,170 | 51,645 |
| Its share | 0.234 | 0.422 | 0.539 |
| Its share with every force a tenth | 0.225 | 0.401 | 0.513 |
| Ours | 0.209 | 0.377 | 0.481 |

Ours is on elements of 0.6 mm, a sixth of that at the edges the parts press on. The script's are 1.2 throughout, wider than the ring the plates press on there, and give 0.209, 0.347, and 0.479.

At 0.095 of the preload, just under the line below, its screw has 33,132 N, 921 less than the formula with n = 1 gives; ours has 33,053. At 0.2, twice the line, it's still 1,189 less.

At the last that's 4% of the screw's force. Nearly half of it is the plates turning as they bend, which ours leaves out and which a tenth of every force hardly has. The other half we can't explain. In aluminium CalculiX has run coarse meshes alone, and ours is 7 and 8% under them.

**Brackets:** two equal steel plates 40 across, reaching 20 behind the screw, and the load a line across them, free to turn. The screw's force over its preload, CalculiX's whole models and then the rule below at n = 1:

| Plates, and the load's way off, mm | | 0.1 of the preload | 0.25 | 0.5 | 0.75 | 1 |
|---|---|---|---|---|---|---|
| 5, 20 | CalculiX | 1.011 | 1.162 | 1.673 | 2.313 | 2.902 |
| | the rule | 1.055 | 1.138 | 1.833 | 2.750 | 3.667 |
| 5, 40 | CalculiX | 0.995 | 1.573 | 2.692 | 3.709 | 4.722 |
| | the rule | 1.096 | 1.583 | 3.167 | 4.750 | 6.333 |
| 10, 20 | CalculiX | 0.998 | 1.027 | 1.270 | 1.651 | 2.064 |
| | the rule | 1.033 | 1.082 | 1.167 | 1.750 | 2.333 |
| 10, 40 | CalculiX | 1.007 | 1.176 | 1.747 | 2.397 | 3.077 |
| | the rule | 1.052 | 1.129 | 1.833 | 2.750 | 3.667 |
| 10, 40, reaching 60 behind | CalculiX | 1.007 | 1.174 | 1.727 | 2.335 | 2.960 |
| | the rule | 1.052 | 1.129 | 1.833 | 2.750 | 3.667 |
| 15, 20 | CalculiX | 0.999 | 1.009 | 1.135 | 1.523 | 1.997 |
| | the rule | 1.025 | 1.063 | 1.126 | 1.500 | 2.000 |
| 15, 40 | CalculiX | 1.002 | 1.065 | 1.554 | 2.276 | 2.979 |
| | the rule | 1.038 | 1.095 | 1.500 | 2.250 | 3.000 |

- **The rule holds to 9%.** The screw has at most 8.9% more than it (10 mm plates, the load 20 off, at half the preload), and 4.1% where the pull is still under the preload.
- **On 5 mm plates it's the pull that's over,** by 26 and 34% at a load of the preload: they press farther back than the rule's heel, 10.5 and 10.8 mm behind the axis.
- **Under a moment alone,** on the 10 mm plates, the screw has 1.002, 1.047, 1.155, 1.301, and 1.998 times its preload at pulls of 0.25, 0.5, 0.75, 1, and 2 times it, where the rule has 1.035, 1.070, 1.106, 1.141, and 2.000. So it's 14% low at worst, where the pull reaches the preload.
- **Our own bracket model** is within 3% of CalculiX's from 10 mm up. On 5 mm plates it's up to 20% over, since the slice can't bend across its width.

**The load under the heads: the formula is right without washers, and 12 to 24% low with them.** Fourteen joints, steel and aluminium plates of 4 to 25 mm:

- Without washers, formula 6 and the mesh agree to 0.015 of the load (0.144 and 0.148 on two 12 mm steel plates).
- With them the screw has more than the formula gives, by up to 0.05 of the load (0.135 and 0.168): a washer bends, and the formula takes it as a ring that's only squeezed.
- On the heads themselves, 0.16 to 0.44, where the formula with the heads' own give in it has 0.18 to 0.51: above the mesh in every joint but one, which it matches to 0.001.

**A load on the plates, all round the screw.** Far out on thick plates it hardly touches the screw, and a small one even eases it, by up to 0.037 of the preload (7 and 8.5 mm of aluminium; 0.032 from 12 mm up). On plates thinner than the screw's diameter it's the other way: the plate bends over the edge of the hole and levers on the screw. From this load, up to one of the preload, the screw has more than formula 7 gives at n = 1, as parts of the preload, by the ring the load is on (mm from the axis; the two outer rings on plates 200 across):

| Each plate, over the screw's diameter | | 12 to 16 | 28 to 32 | 58 to 62 | 93 to 97 |
|---|---|---|---|---|---|
| 0.1 | steel | 0.225 | 0.080 | 0.050 | 0.040 |
| | aluminium | 0.190 | 0.060 | 0.040 | 0.030 |
| 0.2 | steel | 0.275 | 0.140 | 0.100 | 0.080 |
| | aluminium | 0.300 | 0.140 | 0.100 | 0.080 |
| 0.4 | steel | 0.550 | 0.275 | 0.190 | 0.160 |
| | aluminium | 0.475 | 0.225 | 0.160 | 0.130 |
| 0.6 | steel | never | 0.675 | 0.475 | 0.400 |
| | aluminium | 0.950 | 0.500 | 0.350 | 0.275 |
| 0.85 | steel | never | never | 0.975 | 0.875 |
| | aluminium | never | never | 0.800 | 0.675 |
| 1 | steel | never | never | never | never |
| | aluminium | never | never | never | 0.975 |

- **A line under all of them, and under the same at n = 0.5:** the most preload × the plate's thickness ÷ (5 × the screw's diameter). The nearest load is a quarter over it, on a 4 mm plastic plate between two of 12, and in the table's joints half as much again. It was tried to 97 mm out, and the load it's drawn under goes on falling as the ring goes out. It's drawn, not derived, and no standard's.
- **What counts is the plate the load is on.** A 4 mm plate between two of 12 levers when the load is on it, and later than the line says. One the load isn't on never did, up to the preload. Against the formula's own one cone for a tapped hole, a tapped plate of 4 mm under one of 12 never did at n = 1, nor at 0.5 in steel; in aluminium at 0.5 it did from 0.975, the plates nearly parted.
- **A counterbore's plate is thick while enough is left under the head.** Two like plates 80 across, one sunk under a head bearing 15.33 across, no washer, the nut 14.6 across on its own; so the formula's cone starts from 14.6, the lesser. The load as above; the screw's force in N, CalculiX's at its finest bricks:

  | Plates; what's left; across, mm | CalculiX at 0.5 of the preload | 0.75 | 1 | Ours at 1 | The formula's most at 1 |
  |---|---|---|---|---|---|
  | 15; 6.4; 18 | 33,465 | 33,981 | 35,326 | 35,286 | 38,364 |
  | 15; 4; 22.995 | 33,905 | 34,978 | 37,079 | 36,980 | 38,507 |
  | 15; 2.5; 18 | 34,168 | 35,271 | 37,554 | 37,436 | 38,594 |
  | 10; 4; 22.995 | 33,795 | 35,497 | 38,382 | 38,130 | 38,777 |
  | 10; 2.5; 18 | 34,013 | 35,593 | 38,704 | 38,527 | 38,839 |
  | 15; 1.5; 18 | 34,422 | 35,776 | 39,854 | 39,716 | 38,650 |
  | 15; 2.5; 22.995 | 34,372 | 36,664 | 40,778 | 40,478 | 38,594 |

  So a thin web is **over the formula, by up to 5.7%, at a load of the whole preload,** and under it at three quarters. Ours was solved before each of them but the first, and is within 0.8% of all; at the whole preload it's always under, by 0.1 to 0.7%.

  The design's line is drawn from these (its section 4.4): the depth counts as plate where the recess is no wider than 1.5 times what the head bears on and at least 0.4 of the screw's diameter is left under it. Past either, the plate is as thick as the web, and is flagged like any thin one. The fourth row is on both limits at once, 1.0% under the formula; the last two are past them, 3.1% and 5.7% over. It's no standard's, and it's drawn in steel, under a load all round, with no washer. Aluminium, a load to one side, and a recess where the plates meet aren't meshed yet.

- Past it the screw's force leaves the formula's behind, and nothing in section 2 bounds it.

**A load at one side, or a moment.** **The heel** is how far behind the axis the plates would press at one line to balance the load and the screw, its bending with it. With the load equal to the preload:

| Plate, mm | Across | Behind the screw | The load's way off | The heel | Over its thickness |
|---|---|---|---|---|---|
| 2 | 40 | 60 | 40 | 4.2 | 2.11 |
| 3 | 40 | 60 | 40 | 5.5 | 1.83 |
| 5 | 24; 40; 80 | 60 | 40 | 7.0; 8.6; 11.0 | 1.41; 1.71; 2.19 |
| 10 | 24; 40; 80 | 60 | 40 | 15.8; 19.5; 25.0 | 1.58; 1.95; 2.50 |
| 10 | 40 | 60 | 10; 80 | 19.3; 19.6 | 1.93; 1.96 |
| 10 | 40 | 20 | 40 | 18.4 | 1.84, its edge at 20 |
| 15 | 40; 80 | 60 | 40 | 32.3; 40.8 | 2.15; 2.72 |
| 15 | 40 | 20 | 40 | 19.6 | its edge at 20 |
| 20 | 40 | 60 | 40 | 45.9 | 2.29 |

- **The plate's thickness sets it most, and how wide it is, or its edge where that's nearer;** hardly how far off the load is. **The lesser of 1.5 thicknesses and the edge** is under all of them but the 5 mm plate 24 across (7.0 for 7.5), and the 15 mm one that presses at its edge (19.6 for 20). The 1.5 is drawn, not derived, and no standard's.
- **That's a heel once the joint is open.** The loads in that table put 1.5 to 10.5 times the preload in the screw, past its proof load, which is 1.43 times. As the plates begin to part they press nearer: on 10 mm plates with the load 40 off, 10.5 mm behind the axis at a quarter of the preload, and 15.7 at a half. So a rule with one heel is low there, and the next numbers say by how much.
- **A load's pull is its part along the screw plus its moment over the heel,** and the screw's most is the preload's most plus φ·(n × the part along it + the moment's pull), or the whole pull if that's more. Against eleven brackets and six moments, on plates of 10 to 20 mm, at n of a half and 1, the edge being the nearest any way round, the screw has at most **3% more than that at a pull of 0.6 of the preload, 18% as the pull reaches it, and 28% just past it.** At twice the preload it's within 13%, and at three times within 8. At three times the preload, where the plates reach farther behind the screw than the rule's heel, it's the pull that's over, by up to a third, and by three quarters for 20 mm plates that reach 60. Nearer the preload it isn't: 10 mm plates that reach 60 have up to 24% more in the screw than the rule gives.
- **The moment's part takes no n.** Under a moment alone the screw has more than even n = 1 gives from a pull of about half the preload in plates of 10 and 12 mm and 0.68 of it at 15, and in 20 mm ones at none we tried, up to three times the preload. On 10 mm, 1.075 times the preload for 1.070, then 1.191 for 1.106 at three quarters. Its heel is nearer too, 1.3 thicknesses at 5 mm and 1.47 at 10, just under the rule's 1.5, with the pull twice the preload.
- Under 10 mm the plates bend as well, and all of it is worse: two 5 mm plates with the load 40 off put 1.79 times the preload in the screw at a load of a quarter of it.

**What none of this has:** friction, more than one size of screw but a few M6 rows, a row of screws, a bracket more or less than 40 across as anything but a slice, plates of two thicknesses at one side, or a plate thick at its hole and thin beside it.

## 6. How it could live in Silico

### 6.1 What the object is

A feature in the timeline that makes no body, as a sketch or a construction plane does. It comes after the holes it joins, so a hole that breaks breaks it, `suppress_feature` and the timeline's edits work on it, and it has its own errors.

**It should read the bodies as finished,** not as they stood at its place in the timeline. A pocket cut later where a head sits, or a plate thinned later, changes the joint, and a joint that read only what came before it would go on giving the old grip. Nothing is built from a joint, so nothing can go round in a circle. The cost is that a later feature can break a joint before it, which is what's wanted here and new to the timeline.

The fields, as a sketch of the form (the IDs are written to be read, not in the file's own form):

```json
{
  "id": "cover_bolts", "type": "bolted_joint", "v": 1, "name": "Cover bolts",
  "holes": ["cover_holes", "base_holes"],
  "screw": {
    "standard": "ISO 4762", "class": "8.8",
    "diameter": 8, "pitch": 1.25, "length": 25, "thread_length": 25,
    "head": {"diameter": 13, "height": 8, "bearing": 12.33},
    "proof": 580, "yield": 640, "tensile": 800
  },
  "head_washer": {"standard": "ISO 7089", "inner": 8.4, "outer": 16, "thickness": 1.6},
  "nut": null, "nut_washer": null,
  "least_thread": 12,
  "tightening": {"torque": 21, "thread_friction": 0.12, "head_friction": 0.12, "scatter": 25},
  "face_friction": 0.15,
  "loads": [{"name": "lifting", "axial": 2000, "shear": 300, "entry": 0.5}]
}
```

- **`holes`** go from the head to the nut or the thread, one entry a plate: a `hole` feature, a pattern or mirror of one, or, for a hole no `hole` made (an import's, a pocket's), its wall by stable name.
- **Still missing from it:** how hard a load tips the joint, the temperatures, how rough the faces are, for settling, and a nut's class. The design has them (docs/design/bolted-joints.md), and doesn't take 0.5 for `entry` unsaid.
- **`least_thread`** is the thread the design asks for: engaged in a tapped hole, or sticking out past a nut. The command fills it (question 12), and the file holds the number.
- **`loads`** are what the joint is designed for, on one screw, `entry` being section 2's n. Once there's a study, it gives each screw's load itself, and the numbers are worked out for both.
- **Worked out and never stored:** the grip and each plate's part of it, the thread engaged, what sticks out, the washers' seats, the preload's range, and section 2's numbers.
- **In its fingerprint:** how many screws, the grip, and the thread engaged. Then a `git diff` of a thicker plate shows what it did to the screws.
- **Each screw's name** is its head-side hole's: `cover_holes.hole.Face(G wall s.sketch.Vertex.p1)`, a pattern's copies `C1`, `C2`. That's stable already, so no naming scheme changes.

### 6.2 In one part, or an assembly?

| Option | For | Against |
|---|---|---|
| Between bodies of one part | Works now | Most real joints are between parts |
| In an assembly | Where bolts mostly are | Waits for M8 |
| **Both, one object** | The same fields, numbers, and dialog | A hole is named by its feature in a part, and by its instance and feature in an assembly |

**Both, the part first.** In an assembly the joint is in the assembly's file and names holes in others. It writes nothing into them, so a part is never changed by an assembly it's used in, which is SolidWorks' Hole Series' trouble. A part edited later is read again, and the joint finds its holes or fails naming them, as docs/roadmap/m8-assembly.md has every joint do.

There, it should also hold the parts together. A tightened joint lets nothing move, so it solves as M8's *fixed* joint, its frames the first screw's axis and the faces that meet. Those two leave the parts free to turn about that axis, so a second hole settles it, or, for a single screw, a stored axis, as that plan (decision 12) asks of this design. A second statement that the parts are fixed would be one of the repeats section 1 counts.

### 6.3 Does it make its holes?

| Option | For | Against |
|---|---|---|
| It owns them: one timeline step drills every plate | One thing, wholly | One feature changing two bodies, where each feature makes exactly one solid (docs/design/m3.6-sketch-features.md, S5). Can't reach another file. Can't use a hole that's there |
| It joins holes that are there | Fits everything built; imports and assemblies work | Alone, the user drills first, then joins |
| **It joins them, and one command makes both** | One step to do, undo, and redo. The file shows plain holes | The size is in the joint and in each hole |

**The third,** within one part for now: a command that drills two parts' files and joins them edits several files at once, and no session can yet. In an assembly the joint joins holes that are there. `add_bolted_joint`, given points and plates in place of `holes`, writes a sketch's holes and the joint in one transaction: clearance in all but the last, and clearance or the tap drill there. Changing the screw from M8 to M10 through the joint rewrites its holes in the same step and reports each change, as `remove_feature` reports what it rewired. A hole changed by hand so that the screw no longer goes in is an error on the joint, not a guess.

**A cost to settle first.** A hole's depth is measured from its sketch's plane, not from the body it's in (docs/ports/bodies.md, decision 2). So with one sketch on top of both plates, thickening the upper one makes the tapped hole in the lower one shallower by as much. Until a hole can start at its own body's face, which that note leaves for later, the command has to write the depth as an expression that adds what lies above, such as `"=top_t + 12"`, or put the lower hole on a sketch of its own. The first needs the plate's thickness to be a parameter.

**A pattern of holes is a pattern of screws.** The joint takes every hole its features make. Holes drilled from one sketch meet exactly. Holes from two are paired by their axes, and the test is the real one: a straight screw d across passes two clearance holes H₁ and H₂ across while their axes are no further apart than (H₁ − d)/2 + (H₂ − d)/2, and passes more than two if some one place is inside them all. A tapped hole holds the screw on its own axis, so its term is 0, and each clearance hole must take the screw there. SolidWorks' connector allows a tenth of the smallest radius, whatever the clearance.

### 6.4 When a plate's thickness changes

Joints B and C both fail on it, C without anything looking wrong.

| Option | What happens |
|---|---|
| It follows | The screw becomes the next length by itself. Nothing breaks; what you've bought is no longer what's drawn |
| It warns | The model stays built with a screw that can't hold |
| **It fails, and says the length** | The joint alone is in error: 34 mm of grip, and the M10 × 40 ends 2.4 mm short of the nut's far face; 50 fits. Joint C's too: 8.4 mm of thread, where the file asks for 12; 30 fits. One command sets it, for one joint or every joint |

**The third.** Nothing is built from a joint, so its failure stops nothing. Both other products come close to it: they flag the screw, and the user updates it. A length that still holds but isn't the shortest standard one is said, not failed.

### 6.5 Threads, and the screw's body

**Threads are never modelled.** The bore is the tap drill's, the screw a plain cylinder, and the thread a pattern drawn on them. Real threads cost the kernel and the mesh a great deal, and no number in section 2 wants them. Someone printing a thread can cut one with `helix_cut`, which is built.

**The screw is drawn, weighed, listed, and checked for room, but isn't one of the part's bodies.** A part's bodies are what's made from it (docs/design/m2.1-document-format.md, D2). If screws were bodies, a 3MF would print them and a study would mesh them. So the joint has its hardware apart: shown in the viewport and `render`, measured by `mass_properties` when asked, exported to STEP when asked, and part of `interference` once that read exists. It's built by the kernel from the file's numbers, a few cylinders and cones revolved. docs/ports/bodies.md (decision 3) takes the same direction, and leaves the names, the fingerprint, and the exports' default to this design.

### 6.6 What goes wrong, as data

Every one names the joint as its feature, with ARCHITECTURE.md invariant 9's fields. The existing codes are enough.

| Problem | Code | Parameter | Elements | Suggestion |
|---|---|---|---|---|
| A hole is gone | `reference_broken` | `holes.0` | its name | the candidates |
| A hole has no partner on its axis, or is too far off it | `invalid_input` | `holes.1` | the two walls | the distance, and what the clearances allow |
| The shank won't go through | `invalid_input` | `screw.diameter` | the wall | the hole's size for this screw |
| Too short: not through the nut, or less thread than `least_thread` | `invalid_input` | `screw.length` | the last wall | the shortest standard length that does |
| Too long: it meets a blind hole's end | `invalid_input` | `screw.length` | the hole's floor | the longest that clears it |
| The last hole can't be tapped for this thread: not between its least and pitch diameters, D1 and D2 | `invalid_input` | `holes.1` | the wall | the tap drill's size |
| The plates don't meet | `invalid_input` | `holes` | the two faces | the gap |
| The head has no flat, whole seat | `invalid_input` | `screw.head`, or `head_washer` | the face | the seat it needs |

What decides an error is the file and the model. Only its suggestion may read the tables, for a standard length or a drill.

**New warnings,** which fail nothing: the file's numbers differ from the named standard's row; a longer screw than needed; a load past one of the joint's limits, with which and by how much; a number left out for want of a material.

**The reads.** `bolted_joint` gives each screw's holes, grip, engagement, preload range, and each of section 2's numbers with its limit and the ratio, smallest first. A number that can't be worked out is `null`, with why, as `plane` and `sketch` do. It says which limit is nearest, and never that a joint is safe, as docs/study/simulation-ux.md's U12 has it for studies. `bill_of_materials` counts screws, nuts, and washers by designation, and stores nothing.

**What goes stale.** Nothing in the joint does: it's worked out from the model each time. A study's loads on it are as old as the study, and say so by the study's own rule.

### 6.7 ARCHITECTURE.md

No invariant has to change. The ones it leans on:

- **2, dumb workers.** The kernel measures; the arithmetic is the core's.
- **3, one command API.** A dialog and an agent make the same call.
- **5, bit-identical.** The arithmetic uses `libm`, as M7's expressions do. A contact solve isn't bit-identical on several threads or between platforms: the solver study has its stresses up to 10⁻⁵ of the peak apart, and its forces the same to seven digits.
- **7, a feature can target any body.** A joint reads two or more, and changes none.

Outside the invariants, two changes to the format are needed, and the maintainer should hear of them, since both are hard to undo: **force, torque, and stress as kinds of number,** beside length and angle (N, N·m, MPa), in the file and in M7's expressions alike, and **a body's material,** which docs/study/simulation-ux.md (U3) puts on the body too, and docs/design/manufacturability.md (#653) leaves for later. The joint itself adds a feature type and a fingerprint of its own, which are format too, but touch no document that has no joint.

## 7. The order

| | Step | Waits for | Gives |
|---|---|---|---|
| 1 | **The arithmetic:** a module of the core with no document in it: threads, stiffness, torque, scatter, and each limit | Nothing | Section 3's joints as tests, two of them published |
| 2 | **The data:** M5 to M12, each row cross-checked, and a read of it beside `hole_sizes` | Nothing | A screw by name |
| 3 | **The joint between bodies of one part:** the document, its holes paired, its fit and its errors, and the read | 1, 2, the design; forces in the format, and materials for half its numbers | **The smallest useful bolted joint** |
| 4 | **The command that drills and joins,** and a size changed through the joint | 3 | One definition |
| 5 | **The hardware** drawn, weighed, listed, and in STEP | 3 | A screw you can see |
| 6 | **The dialog,** drawn in the prototype first for the maintainer's approval | 4, 5 | The app |
| 7 | **A study's reactions into the joint,** level 1, then ties around each screw, level 2 | 3; the first simulation release; then two bodies in one study | Loads found, not typed |
| 8 | **In an assembly** | 3; M8's document and its joints (M8.4 to M8.6) | Joints between files |
| 9 | **Solid screws with contact and preload,** level 4 | 7; contact | The full answer |
| 10 | Countersunk and hex screws, M3 to M24, tables for inch, bolts to ground, and a force for plates too thin for the formulas, which until then are only said to be so | 3 | Breadth |

**Why step 3 comes so early.** Two bodies in one part are possible today: a pad with no `base` starts a second one, and any number of `hole` features can drill from one sketch. (docs/ports/bodies.md has the detail, and ran it.) The facts it needs from bodies are there, by that note: each hole's wall by name, with its axis and its two ends, so the walls in order along an axis give the plates, the grip, and any gap between them at the screw. Working that out is the joint's, and part of step 3. How much of two faces touch, further out, nothing says yet; bodies.md plans it as a read, `interference`, and only level 2 and up want it.

If materials are late, the joint can still give what doesn't need them: the fit, the preload and its range, the stress while tightening, and separation and slip, judged with all of the load off the plates (rows 8 and 13). Those two then leave out warming and take settling at 5%, which can be too little: joint B would keep 23,491 N where section 3 has 21,507, and C 11,146 where it has 8,380. So they should say which they are. The load share would be `null` for want of a material, and with it the screw's load, the pressure, and fatigue; so would stripping and warming, and settling worked from the surfaces.

**What it adds to the simulation plan** (docs/ports/fem.md, #777; docs/study/simulation-ux.md, #772):

- Nothing to the first release, one body in linear statics, but one thing to keep: the reaction at each fixed face, as a number an agent can read.
- Then, in order: two bodies in one mesh, a tie over part of a face, contact with friction, a pre-tension section, and steps.
- The contact between plates that a joint clamps follows from the joint, so it's never bonded by default.

**What it adds to the assembly plan** (docs/roadmap/m8-assembly.md):

- A kind of joint that solves as *fixed* and names holes for its sides.
- `interference` told that a screw in its own tapped hole overlaps it on purpose.
- A bill of materials, which that plan leaves for later.

## 8. Questions for the design

**Three are Trevin's,** since they say what *native* means:

1. **Does the joint own its holes, or join holes that stand on their own?** Recommended: join them, with one command that drills and joins in one step, and a change of size that carries to the holes. Owning them is one object fewer to see, but it can't use a hole that's already there, or reach a part in another file.
2. **When a plate gets thicker, does the screw change by itself?** Recommended: no. The joint says it no longer fits and which length does, and one command sets it. A screw is a thing you've bought.
3. **Are the screws in the model?** Recommended: seen, weighed, listed, and checked for room, but not among the part's bodies, so a print or a study of the part never has them by accident.

**The rest are for Fable,** when the design is written:

4. A feature in the timeline, in both parts and assemblies: **yes, parts first** (6.1, 6.2).
5. In an assembly, does it hold the parts together? **Yes, as a fixed joint** (6.2).
6. The designation and its numbers both stored, the numbers read: **yes** (section 4).
7. Holes from different sketches: **paired by axis, and by whether a straight screw passes** (6.3).
8. The design loads in the joint: **yes, on one screw, and optional** (6.1). For a group, the split of section 2's row 19 as a read, later.
9. The stiffness formula: **VDI's cone,** since it takes narrow plates, layers, and tapped holes. Shigley's is a check on it, within 10% on this note's joints; the fitted one is for wide plates only.
10. Preload: **a torque or a force, always with a scatter,** 25% unless said, and every limit judged at its worse end, tightening too, with both its stresses growing with the preload. Separation and slip with **all of the load off the plates** (rows 8 and 13): simpler, safer, and the load's part then needs no stiffness (settling and warming still do).
11. Settling: **worked from the surfaces when they're given, else 5%,** and said which.
12. What `least_thread` is filled with: in a tapped hole, **what makes the screw break before the thread,** from the materials, or 1.5d without them, said to be a rule of thumb; past a nut, **two threads.**
13. Verdicts: **ratios and the nearest limit, never "safe"** (6.6).
14. Threads: **never geometry** (6.5).
15. New error codes: **none.** New warnings: 6.6's four.
16. Simulation levels: **0, 1, 2, then 4** (section 5).
17. Forces and materials in the format: **designed with the simulation workspace, once** (6.7). As changes to the format they're the maintainer's to veto, but they don't say what *native* means, so they aren't among his three.
18. Which model does it read, the finished one or the one at its place in the timeline? **The finished one** (6.1).
19. What keeps a tapped hole's depth when the plate above it grows? **A hole that starts at its own body's face,** and an expression until there is one (6.3).

## 9. What this note doesn't settle

- **Four numbers in *Joints meshed* are nobody's standard.** The heel's 1.5 CalculiX's brackets now bear out, to 9%, and to 14% under a moment alone. The thin plate's 5 its 5 mm plates bear out: at 0.095 of the preload, just under their line, and at twice it the screw is still under the formula. The counterbore's 0.4 and 1.5 are drawn from CalculiX's own, in steel alone.
- VDI 2230, Shigley, and the ISO standards were read only through others. No row of section 4 was checked against ISO's own text.
- [ecss] section 8's formulas for an off-centre load, shear past slip, screws in bending, and a joint's fatigue life beyond one limit weren't worked.
- [kim] wasn't read, NASA's two older manuals weren't worked through, and roymech.co.uk and fasteners.eu, both often cited, couldn't be reached.
- Where along the screw a load enters, n, and how hard it tips the joint, are left as numbers the user gives.

## Appendix: a deck with exact answers

A bolt and two plates as plain bars, joined at the head. Poisson's ratio is 0 and nothing moves sideways, so every element is evenly loaded.

- Bolt: 10 × 10 × 40, E 200,000. δb = 40/(100 × 200,000) = 2 × 10⁻⁶ mm/N.
- Plates: 20 × 20, each 20 long, E 100,000, with contact springs of 2.5 × 10⁶ MPa/mm between them. δc = 40/(400 × 100,000) + 1/(400 × 2.5 × 10⁶) = 1.001 × 10⁻⁶.
- Load at the head: φ = 1.001/3.001 = 0.333555. Load halfway into each plate: only 20 mm and the contact are unloaded by it, so it takes 0.501/3.001 = 0.166944.
- It parts at 30,000 × 3.001/2 = 45,015 N at the head.

| Step | Bolt, N | Between the plates, N | Node 99, mm | Node 9 up, mm |
|---|---|---|---|---|
| 1. Preload 30,000 | 30,000 | 30,000 | 0.09003 | −0.03003 |
| 2. Locked; 15,000 at the head | 35,003.332 | 20,003.332 | 0.09003 | −0.020023336 |
| 3. 15,000 halfway into the plates | 32,504.165 | 17,504.165 | 0.09003 | −0.025021669 |
| 4. 50,000 at the head | 50,000 | 0 | 0.09003 | 0.00997 |
| 5. Unloaded | 30,000 | 30,000 | 0.09003 | −0.03003 |

<details><summary>The deck</summary>

```
** A bolt and two plates as bars, every answer exact. N, mm, MPa.
** Bolt 10 x 10 x 40, E 200000; plates 20 x 20 x 20 each, E 100000; Poisson's ratio 0.
*NODE, NSET=NALL
1, 0, 0, 0
2, 10, 0, 0
3, 10, 10, 0
4, 0, 10, 0
5, 0, 0, 20
6, 10, 0, 20
7, 10, 10, 20
8, 0, 10, 20
9, 0, 0, 40
10, 10, 0, 40
11, 10, 10, 40
12, 0, 10, 40
21, 20, 0, 0
22, 40, 0, 0
23, 40, 20, 0
24, 20, 20, 0
25, 20, 0, 10
26, 40, 0, 10
27, 40, 20, 10
28, 20, 20, 10
29, 20, 0, 20
30, 40, 0, 20
31, 40, 20, 20
32, 20, 20, 20
41, 20, 0, 20
42, 40, 0, 20
43, 40, 20, 20
44, 20, 20, 20
45, 20, 0, 30
46, 40, 0, 30
47, 40, 20, 30
48, 20, 20, 30
49, 20, 0, 40
50, 40, 0, 40
51, 40, 20, 40
52, 20, 20, 40
*NODE, NSET=HOLD
99, 0, 0, 0
*ELEMENT, TYPE=C3D8, ELSET=BOLT
1, 1, 2, 3, 4, 5, 6, 7, 8
2, 5, 6, 7, 8, 9, 10, 11, 12
*ELEMENT, TYPE=C3D8, ELSET=PLATES
3, 21, 22, 23, 24, 25, 26, 27, 28
4, 25, 26, 27, 28, 29, 30, 31, 32
5, 41, 42, 43, 44, 45, 46, 47, 48
6, 45, 46, 47, 48, 49, 50, 51, 52
*MATERIAL, NAME=STEEL
*ELASTIC
200000, 0
*MATERIAL, NAME=PLATE
*ELASTIC
100000, 0
*SOLID SECTION, ELSET=BOLT, MATERIAL=STEEL
*SOLID SECTION, ELSET=PLATES, MATERIAL=PLATE
*SURFACE, NAME=CUT
1, S2
*SURFACE, NAME=LOWER
4, S2
*SURFACE, NAME=UPPER
5, S1
*PRE-TENSION SECTION, SURFACE=CUT, NODE=99
0, 0, 1
*SURFACE INTERACTION, NAME=DRY
*SURFACE BEHAVIOR, PRESSURE-OVERCLOSURE=LINEAR
2500000
*CONTACT PAIR, INTERACTION=DRY, TYPE=SURFACE TO SURFACE
UPPER, LOWER
** The head: the bolt's top and the upper plate's top move up and down as one.
*EQUATION
2
10, 3, 1, 9, 3, -1
2
11, 3, 1, 9, 3, -1
2
12, 3, 1, 9, 3, -1
2
49, 3, 1, 9, 3, -1
2
50, 3, 1, 9, 3, -1
2
51, 3, 1, 9, 3, -1
2
52, 3, 1, 9, 3, -1
*BOUNDARY
NALL, 1, 2
1, 3, 3
2, 3, 3
3, 3, 3
4, 3, 3
21, 3, 3
22, 3, 3
23, 3, 3
24, 3, 3
** 1. Preload.
*STEP
*STATIC
*CLOAD
99, 1, 30000
*NODE PRINT, NSET=NALL
U
*NODE PRINT, NSET=HOLD
U
*EL PRINT, ELSET=BOLT
S
*SECTION PRINT, SURFACE=CUT, NAME=FORCE
SOF
*CONTACT PRINT, SLAVE=UPPER, MASTER=LOWER
CF
*END STEP
** 2. The bolt's length locked, and 15000 N at the head.
*STEP
*STATIC
*BOUNDARY, FIXED
99, 1, 1
*CLOAD, OP=NEW
9, 3, 15000
*END STEP
** 3. The same load halfway into each plate instead.
*STEP
*STATIC
*CLOAD, OP=NEW
45, 3, 3750
46, 3, 3750
47, 3, 3750
48, 3, 3750
25, 3, -3750
26, 3, -3750
27, 3, -3750
28, 3, -3750
*END STEP
** 4. Past separation: 50000 N at the head.
*STEP
*STATIC
*CLOAD, OP=NEW
9, 3, 50000
*END STEP
** 5. Unloaded again.
*STEP
*STATIC
*CLOAD, OP=NEW
9, 3, 0
*END STEP
```

</details>
