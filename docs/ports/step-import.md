# STEP import

A STEP file (ISO 10303-21) read as solids the timeline can build on: ARCHITECTURE.md's `import` feature, "**Imported geometry** is an `import` feature that references a STEP file committed next to the document". This note says how FreeCAD 1.1.3 imports STEP, what OCCT's reader does with good, odd, and hostile files, measured on both checked platforms, and how the feature fits Silico. The writer's half is docs/ports/step-export.md. What a document may do with the bodies it brings is docs/ports/bodies.md's. The steps that build both are docs/roadmap/import-and-bodies.md's.

**Status: the reader is built (I1 of docs/roadmap/import-and-bodies.md; *The worker*). The rest is a study:** no document holds an import, and no command reads a file. The questions it leaves were put to Fable (2026-12-24); the rulings are under *Decided*, with those that fix the file format marked for the maintainer's veto.

Citations are to FreeCAD 1.1.3 (tag `1.1.3`, commit `145529fe74`), or **main** (`876271d660`) where marked. OCCT citations are to 7.9.3 with Silico's patches, `src/<Package>/<file>:line`. The probes ran on GitHub's hosted runners, on a branch deleted since; each is listed under *Experiments*.

## What FreeCAD does

### Four paths, one reader

| Path | Code | Reader | What it makes |
|---|---|---|---|
| File > Open and File > Import (`ImportGui.open`, `ImportGui.insert`), and headless `Import.insert` | `src/Mod/Import/Gui/AppImportGuiPy.cpp:182-330`, `src/Mod/Import/App/AppImportPy.cpp:123-246`, `ReaderStep::read` (`ReaderStep.cpp:47-71`) | `STEPCAFControl_Reader` into an XCAF document, with colours, names, layers, and per-occurrence styles (SHUO) on | A tree of objects (below) |
| The same, when OCCT raises an `OSD_Exception` | `AppImportPy.cpp:172-181`: "Try to load STEP file without colors..." | `Part::ImportStepParts` (`src/Mod/Part/App/ImportStep.cpp:62-195`) on `STEPControl_Reader` | Each solid an object named by the file's stem, each shell in no solid another, and the rest one compound |
| `Part.read(file)`, `Shape.importStep(file)` | `TopoShape::importStep`, `src/Mod/Part/App/TopoShape.cpp:771-787` | `STEPControl_Reader`, `TransferRoots`, `OneShape` | One shape, a compound where the file has several roots. A null one isn't checked |
| `Part::ImportStep`, a feature with a `FileName` | `src/Mod/Part/App/FeaturePartImportStep.cpp:36-66` | As `Part.read`, at each execute | One shape, read again when the feature runs |

**Everything but the last is one-shot:** the shape is stored in the `.FCStd` and the file is never looked at again. `Part::ImportStep` is the nearest thing to Silico's feature, and no command of the GUI makes one. It runs again only when `FileName` is touched (`mustExecute`, `:44-50`), so a file changed on disk isn't noticed; one that's gone is "Cannot open file …" at the next run; and it holds no hash of what it read.

### The reader's settings

FreeCAD sets one of OCCT's read parameters, `read.surfacecurve.mode`, from the preference `General/ReadSurfaceCurveMode`, whose default is OCCT's own, 0 (`src/Mod/Part/App/OCAF/ImportExportSettings.cpp:68-69`). Everything else is OCCT's default (`DESTEP_Parameters.hxx`, `XSTEPResource/STEP`):

| Parameter | Value | Effect |
|---|---|---|
| `read.precision.mode`, `.val` | the file's own | Tolerances start from the file's `UNCERTAINTY_MEASURE_WITH_UNIT` |
| `read.maxprecision.mode`, `.val` | Preferred, 1 mm | Healing may loosen a tolerance as far as 1 mm |
| `read.step.product.mode` | on | Roots are the products no assembly uses |
| `read.step.tessellated` | on | Triangulated geometry is read beside B-rep |
| `read.step.nonmanifold`, `.shape.repr`, `ReadAllShapes` | off, all, off | |
| `xstep.cascade.unit` | mm | Each length is multiplied by its file's unit |
| `FromSTEP.exec.op` | `FixShape` | Healing is `ShapeFix_Shape`, by `DE_ShapeFixParameters.hxx`: tolerance 1e-6, at least 1e-7, at most 1 mm. **Always:** `AutoCorrectPrecision`, `ModifyGeometry`, `ClosedWire`, `PreferencePCurve`. **Never:** `CreateOpenSolid`, `ModifyTopology`, `FixEdgeSameParameter`, `FixTail` (and its angle), `FixVertexPosition`. Every other fix as needed |

**No import path checks what it read.** Nothing calls `BRepCheck_Analyzer`, so an invalid solid comes in as a valid one does, without a word.

The import dialog's own options, preferences under `Mod/Import/hSTEP` and `Mod/Part` (`ImportExportSettings.cpp:189-243`):

| Option | Default | Effect |
|---|---|---|
| Merge into one compound (`ReadShapeCompoundMode`) | off | Each product's solids, shells, edges, and vertices put in one compound |
| Use LinkGroup | **off** | The legacy importer (`ImportOCAF`) runs; on, `ImportOCAF2` makes `App::Link`s of repeated components and `App::LinkGroup`s of assemblies |
| Import hidden objects | on | |
| Reduce number of objects, Expand compound shape | off, off | `ImportOCAF2` alone |
| Mode | single document | Or one document an object, or an assembly, in one directory or several |
| Code page | UTF-8 | The page the file's strings are read in, passed among `ReadFile`'s parameters (`ReaderStep.cpp:60-63`, `STEPControl_Reader.cxx:136-151`) |

### Names, assemblies, colours, and what's left out

The default importer, `ImportOCAF` (`src/Mod/Import/App/ImportOCAF.cpp`), walks the XCAF document's free shapes:

- **An assembly** is an `App::Part` holding its components, each with its placement relative to its parent (`:253-267`, `2645b79db8`). A placement that isn't a rotation and a translation raises in `Rotation::setValue` and is dropped with a message (`d196f8c496`): the component comes in unplaced.
- **Names** are the products' and components' (`Label`, whole since `dce4086d64`; the internal `Name` in ASCII). An empty or blank one takes the file's stem (`:143-166`).
- **A product of several solids** is an `App::Part` too, each solid a `Part::Feature` of its own under it with the product's name (`:350-368`). Each shell in no solid is another.
- **Faces, wires, edges, and vertices inside a compound that holds a solid or a shell are dropped without a word:** the code counts solids and shells, and returns. A product with neither, a wire body or a sketch, makes no object at all. One that's a shape of its own, not in a compound, comes in (`:374-376`): 17 of NIST's files bring their views in as vertices and edges.
- **Colours** are kept per face (`:401-440`), headless as a list `Import.insert` returns.
- **A file that reads but doesn't transfer** gives an empty document and no error: `ReaderStep::read` ignores `Transfer`'s result (`ReaderStep.cpp:70`).

`ImportOCAF2` differs in the tree's types, warns of an empty shape and skips it (`ImportOCAF2.cpp:289-292`), and gives sub-shapes' colours in two passes (`:311-368`).

### Elements

**An imported shape has no element map.** Every shape that `Part.read`, `Import.insert`, and `Part::ImportStep` gave in the probe had `ElementMapSize` 0, so a sketch on an imported face, or a fillet of an imported edge, holds `Face12` or `Edge7`: the element's number in OCCT's walk of the shape. Features built on it carry names derived from those numbers. So a file exported again with its faces in another order re-points everything, silently, if `Part::ImportStep` is touched after it changes. File > Import's shapes can't change at all.

What `Part::ImportStep` does when its file changes, run headless on 1.1.3:

| Step | Result |
|---|---|
| Made on a file of a 6000 mm³ box, `recompute()` | Volume 6000 |
| The file replaced by a 3141.59 mm³ pin, `recompute()` | 0 objects recomputed; volume 6000; "Up-to-date" |
| The feature touched, `recompute()` | 3141.59 |
| The file deleted, `recompute()` | 0 objects; 3141.59; "Up-to-date" |
| Touched again | "Touched, Invalid", and the old shape is kept |

### From FreeCAD's history

All in 1.1.3 unless marked.

| Commit | What it fixed | For Silico |
|---|---|---|
| `adc0052997` (2013, #0000948), `f46eb9fea2` (2012, #0000550), `dce4086d64` (2018, #0002908) | Component names: the assembly's given to every part, the instance's lost, non-ASCII ones reduced to ASCII | A body's name comes from its product, whole, in the test corpus's assembly |
| `e5a54d0791` (2014, #0001714) | A crash relabelling an object whose name in the file is empty or all digits | Any string is a name, as a test |
| `a53a239f2f` (2014, #1027), `78c6cc1362` (2020, #0004477), `98f57c9ecc` (2024) | Files whose paths aren't ASCII couldn't be opened | The worker is given bytes, never a path |
| `2645b79db8` (2017), `d196f8c496` (2023) | Components placed wrongly in nested assemblies; an exception on a placement that's no rotation | Each solid's placement is applied by the reader; the kernel's `from_brep` refuses mirrored and scaled locations (docs/roadmap/m1-kernel.md), so a placement with one is a case to test |
| `bcea759287` (2017) | A crash on null links and empty compounds | An empty product is refused as data |
| `52fe4cd2a7` (2017, #0003174) | A file of one plain shape came in as nothing, after the importer learned assemblies | A file with no assembly, one solid at its root, is the first test |
| `7ccd9a95d6`, `f10a436787`, `e9c782234b`, `6642022bea`, `5ef87acb70`, `c839a88110` (2017–2018) | A product of several solids: a tree, then one compound, then a preference between them, and its loose edges and vertices | Which solids a feature takes is said in the document, not in a preference |
| `32ad54c9ef` (2019), `f0a9b5ea01` (2025) | A second importer (`ImportOCAF2`), a preference between the two, and at last a deprecation warning | One reader |
| `bc1baa6808` (2022) | What the import does by default, changed: compounds merged, no `App::Part` | The document says what came in |
| `f403295ca7`, `312f2b686d`, `604088221d` (2012), `4095fdbb57` (2017), `02ab1c9424` (2018), `c19e1398f2` (2021), `b9a76cc8e4`, `329a682a8e`, `c01878c174` (2021), `0a5a1a5c32`, `e51eef2195`, `8d46ba6414`, `c29185075d` (2024–2025) | Colours and transparency: lost, on the wrong faces, in linear RGB read as sRGB, alpha turned round | For when Silico has colours: colours in the file are read as sRGB's |
| `bf8e8b9157`, `4d492c0b83` (2024, #14416) | A code page chosen for files whose names aren't UTF-8 | The format asks for ASCII with `\X2\` escapes; bytes past it are read as UTF-8, and one that isn't UTF-8 is a test |
| `f763425b4f` (2024, #16499) | Cancel in the options dialog imported anyway | An app test |
| `c3828d6225` (2022) | OCCT's text B-rep reader given a truncated file: the stream now raises | The FreeCAD import's (docs/roadmap/freecad-import.md); STEP's reader is measured below |
| `9074fccc99` (**main**, 2026-06) | A regression in OCCT 8's STEP export, worked round from 7.9 on | Not needed on 7.9.3 (docs/ports/step-export.md) |
| `5986d3145c` (**main**, 2026-09, #32301) | The edge picked on an imported STEP part was another's, where an edge has no polygon of its own | The viewport numbers edges by the core's meshes; a picked edge on an imported part is a test |
| `f218c5f25c` and its follow-ups, reverted by `7da646754a` (**main**, 2025) | Bodies' names in STEP | None |

### FreeCAD's tests

One covers import: `src/Mod/Import/TestImportGui.py`, `testSaveLoadStepFile`, in the GUI: a box with four red faces and two yellow is written and read back with six colours, one material a face. No test reads a STEP file for its geometry, its names, its units, or its assembly. The files in the tree are what's worth porting:

| File | What it is |
|---|---|
| `data/tests/Step/as1-ac-214.stp` | The AS1 assembly (AP214): 5 products of solids in three levels, 18 placed solids |
| `data/tests/Step/as1-ac-214_small.stp`, `geometry_out.stp` | A smaller AS1; a 2 KB AP214 file of construction geometry |
| `data/examples/Schenkel.stp` | A real part, 590 kB |
| `src/Mod/Idf/Idflibs/*.stp` | 28 electronic components from several exporters |


## What OCCT's reader does, measured

The probe is a small program on Silico's own OCCT build (7.9.3, its recipe and patches), which reads a file, transfers every root, and says what came: each solid's volume, area, counts, largest tolerance, and `BRepCheck_Analyzer`'s verdict; each face's surface, area, centroid, STEP entity, and name; and the SHA-256 of the whole shape's B-rep. Its files are NIST's 33 (the archive tests/corpus pins, `8fa78429…`), 11 of FreeCAD's, and 31 written for it, by OCCT's own writer or by hand.

### The same bytes every time

**On Linux, every file read to one result.** 71 of the 75 give a shape, and each gave one SHA-256 over six reads by the plain reader and one over three by the assembly-aware one, each read in a new process with its heap moved. The two readers' bytes differ, but every solid's elements come from both in the same order, with the same measures (70 files compared). The other four have no solid to give or never end.

**macOS ARM gives Linux's bytes.** All 71 hashes are the same on both, by either reader, and with healing off. So is everything else the probe recorded of the 75 files, of the 43 renumbered or shuffled, and of the 58 hostile reads, but for times, memory, and the runner's own paths.

The settings that made it so are the recipe's (ARCHITECTURE.md) and nothing more. Two were looked into because they could have broken it:

- **Numbers** in a STEP file are parsed by OCCT's own `Strtod` (`Standard_Strtod.cxx`, David Gay's), not the platform's.
- **Healing walks maps keyed by address** in several places (`ShapeFix_Shell.cxx`'s `CreateNonManifoldShells` and `CreateClosedShell`; `ShapeFix_Solid.cxx`'s `CollectSolids`, `:230`, `:249`; `ShapeFix_Wireframe.cxx:1639`). The files made to reach them, 27 voids in one block, the same voids turned inside out, eight cubes in one shell meeting at edges, and 27 cells in one shell, gave the same bytes too, with the heap moved between runs. That's evidence, not proof: a step that builds the import adds these files to the stress test.

### Healing is what makes a real file usable

All 33 NIST solids are invalid as read, and all but one (the triangulated `-e1-tg`) are valid once OCCT has healed them. Without healing even the volume is wrong:

| File | Volume the file states | Healed | As read |
|---|---|---|---|
| `nist_ctc_03_asme1_ap242-e2` | 332122.9076263 | 332122.907627 | 1993691.248 |
| `nist_ctc_04_asme1_ap242-e1` | 17519780.2203940004 | 17519780.2188 | 22435058.833 |
| `nist_ctc_02_asme1_ap242-e2` | 47106788.0321802 | 47106787.8002 | 342955297.323 |
| `nist_ftc_06_asme1_ap242-e2` | 3323556.50526143 | 3323557.22394 | −1153895.361 |
| `nist_stc_08_asme1_ap242-e3` | 503592.175239539 | 503592.177958 | −4784280.441 |

The volumes in the first column are the files' own validation properties, worked out by the CAD system that wrote each, so they're independent of OCCT. Of the 15 files that state one, 13 agree with the healed solid to better than 4 in a million. `nist_ctc_02_asme1_rc` is 2.1e-5 out. `nist_stc_09_asme1_ap242-e3` is 1.5e-4 out, and there the file's own number looks wrong: `nist_ftc_09_asme1_rd`, the same part, states 8.326391158987 in³ and is met to 1e-10.

- **Healing loosens tolerances.** The largest after it is 0.108 mm (`nist_ctc_02_asme1_rc`); six files pass 0.03 mm. A boolean on such a solid works at that tolerance.
- **It adds edges:** `nist_ctc_05_asme1_ap203` goes from 341 to 404: 49 edges the file didn't have, nearly all of them seams (OCCT says so 47 times), and 14 degenerate ones. So an edge's number depends on healing as well as on the file.
- **Silico's OCCT and FreeCAD 1.1.3's give the same solids:** in 62 files the volumes agree to 3e-12 (of each file's first four solids), and FreeCAD calls valid what Silico does.

### Numbers follow the file's order

"Found again, to *t*" is used below as Silico would use it. Two elements are the same when they're of one kind and one type of surface or curve, their centres (of an edge's length, of a face's area) are within *t*, and their sizes are within what moving a boundary by *t* does: a length within *t*, an area A within 2√A · *t* (a square whose side changes by *t*), and a volume V within 3V^⅔ · *t* (a cube's). Neither bound is ever less than *t* in the size's own unit. Degenerate edges, which have no length, aren't counted here.

| What was changed in the file | Files | Faces with the number they had | Faces found again, to 1 nm |
|---|---|---|---|
| Every entity renumbered and the statements shuffled, one solid | 37 | all | all |
| The same, several solids | 4 | all in one file; in `as1-ac-214`, its smaller sister, and `Product1` 0 of 160, 16 of 62, and 0 of 8, since the solids come in another order | all |
| The faces shuffled within each shell | 40 | 0 to 4 a file | all, but 2 of 214 in `nist_ftc_10_asme1_rb`, which healing moved by up to 0.1 µm |

**So a face's number means something for one file's bytes, and nothing for another's.** No NIST solid has two faces alike in type, area, and centroid to 0.01 mm.

**Edges** follow their faces: renumbering the file leaves every edge of a single solid its number; shuffling the faces leaves 82 of 22,818, and all but 26 are found again, to 1 nm. The 26 are edges where two of AS1's parts touch, alike because they coincide, so elements are matched within one solid, never across the file.

**Solids** are found by the same rule (volume, area, the centre of the area, and the counts of faces, edges, and vertices): in the four files of several, all 27 found again when the file is renumbered, each as one solid and no other, though 24 have another number, and no two solids in one file alike.

### The same part, exported again

| From, to | Faces | With the same number, to 1 µm | Found again, to 1 nm | to 1 µm |
|---|---|---|---|---|
| `ctc_01` ap203, rd; `ctc_03` ap203, rc | 139; 139 | all | all | all, and every edge |
| `ftc_08` rc, `stc_08` ap242 | 270 | all | 253 | all |
| `ctc_05` ap203, ap242 | 156 | 152 | 134 | 152 |
| `ftc_07` ap242, `stc_07` ap242 | 304 | 294 | 234 | 294 |
| `ftc_09` rd, ap242 | 158 | 1 | 71 | 76 |
| `ftc_10` rb, ap242 (faces split otherwise) | 214, 264 | 0 | 140 | 164 |
| `ctc_04` ap203, rd (faces split otherwise) | 405, 517 | 0 | 266 | 288 |
| `ftc_06` rd, `stc_06` ap242 (turned to another frame) | 144 | 0 | 0 | 0 |

Nothing was ever matched to two faces. By their numbering, the pairs above `ftc_09` come from one CAD system each, and the ones from it down don't.

**These are 9 of the 34 pairs of NIST files that show one part.** Of all 34, at 1 µm, 3 match whole and 2 all but a few faces; 21 match between 34 and 80 % of the faces; one 7 %; and seven none, four because the part stands in another frame and three because one file is triangles. Edges do worse than faces: 348 of 390 in `ctc_05`, 703 of 705 in `ftc_08`, 651 of 865 in `ftc_07` (another 196 are the same length in the same place, written as another type of curve), and half or fewer from another system, except `ctc_04`'s 667 of 998.

For a design that changed, a plate of 8 faces with two holes, written by OCCT:

| Change | Found as the same face | Found as the only face on the same surface | Not found |
|---|---|---|---|
| A hole moved | 5, and 15 of 18 edges | 2 more: the top and the bottom, whose centroids moved with the hole | the moved hole's wall |
| The plate made longer | 3, and 10 of 18 edges | 4 more | the end that moved |

The top and bottom are where sketches sit, so matching on the whole face alone would lose exactly the references that matter whenever a hole moves.

### What it loses or changes without a word

| In the file | What comes in |
|---|---|
| A placement by a `CARTESIAN_TRANSFORMATION_OPERATOR_3D` that scales by 2, by 0, or mirrors | The solid unscaled and unmirrored: a 6000 mm³ box stays 6000 mm³. `StepToGeom::MakeTransformation3d` makes the transformation from the operator's axes and origin and never reads its scale (`StepToGeom.cxx:2087-2137`). FreeCAD's import does the same |
| A "solid" with a face missing | A loose shell, and no solid: healing won't make an open one (`CreateOpenSolid`). OCCT says nothing, and the solids after it each move up a number |
| An assembly that holds itself (AS1 with one link turned round) | 5 of its 18 solids, all valid, with no warning, from either reader |
| Eight cubes in one shell, meeting at edges | Eight solids, with a warning |
| 27 cells sharing walls in one shell | No solid, 61 shells, each "valid" |
| No length unit | Millimetres. OCCT warns that the file gives no uncertainty for its lengths, and says nothing of the unit |
| `nist_ftc_08_asme1_ap242-e1-tg`: triangles only | One "solid", invalid and not closed, of −503280.8 mm³ |
| External references | Left out by the plain reader. The assembly-aware one opens whatever path the file names (below) |

### Hostile files

Each read in a process of its own, 6 GB at most, stopped at 20 s.

| File | What happened |
|---|---|
| Empty, header alone, cut short at 25 to 99 %, random bytes, 200,000 open brackets, a 20 MB string | Refused at once, in under 100 MB |
| A shell that holds itself, axes that refer to themselves, a missing or repeated face, an assembly that holds itself or runs in a ring | None loops. Each reads, with warnings or, as the table above says, without; or gives no solid |
| A coordinate of `NAN`, `INF`, or `1.E999` | **It never ends.** The file parses, and the transfer then loops, with healing on or off: three stacks, one from each taken 5 s in, are all in `BRep_Tool::CurveOnPlane`, trimming a line by a parameter that isn't finite. So a check of every real between the two stops it |
| A coordinate of `1.E15` | **"Valid", 6000 mm³, with a vertex tolerance of 1e15 mm** |
| `.EXA.` for the unit's prefix | "Valid", 6e66 mm³ |
| An assembly that holds a box twice, that one twice, and so on, *n* deep, in 39 to 51 kB | n = 16: 65,536 solids in 0.8 s; 20: 1,048,576 in 9.4 s; 24: read in 6.7 s, and its 16,777,216 solids not all walked in 30 |
| External references, through the assembly-aware reader | It opened a file above the document's directory, one at an absolute path, `/dev/zero`, and `/etc/passwd` (refused as no STEP), and waited forever on a named pipe |
| The same, through the plain reader | None opened |

And 2,100 files damaged at random (bytes, numbers, references, and types, on six real files and a box): 1,069 still gave valid solids, 929 gave none or weren't read, 98 gave an invalid or open one, and two made a surface that OCCT threw on when asked its area. The last two, both of AS1 with one number turned into 1.E300 or 12.99…e642, **crashed OCCT**: a segmentation fault under `BRep_Tool::CurveOnPlane` (`ProjLib_ProjectOnPlane::Load`, `AppParCurves_MultiCurve::Degree`), while the transfer healed one and finished the other. The probe had OCCT's signal handler on, which turned the fault into an exception that OCCT swallowed, so each file read "cleanly" and crashed again when a solid's volume and area were measured. Silico's workers don't install that handler, so there the first fault ends the worker. 1.E300 is finite, so a check that every real is finite passes it; one on how large a coordinate may be wouldn't. None was still running at 20 s; the slowest took 12.3 s.

**"Valid" isn't enough.** `BRepCheck_Analyzer` passes a solid whose vertex has a tolerance of 1e15 mm, and one 3e22 mm long. Silico's own limits (a kilometre; a largest tolerance) have to be checked too. And half the damaged files still make a valid solid, so what protects a document from a damaged file is the hash, not the reader.

## How it fits Silico

### In the document

```json
{
  "id": "m0000001",
  "type": "import",
  "v": 1,
  "name": "Motor",
  "file": "parts/motor.step",
  "sha256": "a3058f47323c7e0e24249eeaa19939867e66b243058805f67cd1b93c41f6c806",
  "read": "5c1e0b7d3f9a42688d70c2be91f4a6530e8b17cd64f2a9037be58d1c06a3f492",
  "solid": 1
}
```

- **`file`** is a path from the document's directory, its names separated by `/`, none of them empty, `.`, or `..`. The gate refuses, reading no disk, a path from the top, a backslash or a colon (each means something else in a Windows path, so one text would name two files), a control character, and anything not in Unicode's composed form (NFC), giving the composed spelling: a file has one spelling.
- **The walk** is `file::Workspace`'s, rooted at the document's directory for every client, so no link leads out of it, and under a server inside its workspace too. Each name matches its directory entry composed, case and all: a file found on a Mac's case-insensitive disk isn't missing on Linux, and one whose name the Mac keeps decomposed is still found, since git there records names composed. Two entries alike once composed are refused, naming both. Only a regular file is opened, which the handle says, so a named pipe can't hold Silico up as it held OCCT. An assembly names its part files by the same rule, but that a part's path may begin with `..`, and one function walks both, how far a path may lead its parameter (docs/roadmap/m8-assembly.md, not merged).
- **`sha256`** is of the file's bytes as they are. The bytes hashed are the bytes sent to the worker.
- **`read`** is a digest of what the reader made of the file (*Names*). The import command and `replace_import` write it, never a save.
- **`solid`** is which of the solids the file states this is, from 1, in the order the reader comes to them, one an assembly places twice being two. An `import` makes one solid (D2) and consumes nothing.
- **The step's key** holds the hash, the solid, and the STEP worker's identity; nothing of the path. One read of a file serves every feature that imports from it.
- **An untitled document takes no import,** over MCP too: it has no directory for the file to be beside, so it's saved first.

| Where the file could live | |
|---|---|
| **A path and a hash** | Taken. The model is a function of the document and of bytes the document names |
| A path alone | The model would change when the file does, with nothing in the document to show it. FreeCAD's `Part::ImportStep` holds only a path, and neither notices the change nor says so |
| The hash alone, in a store beside the document | Exact, but nobody can tell what `parts/a3058f47….step` is |
| Inside the document | A B-rep in the document, which invariant 6 forbids, and no diff worth reading |

### When the file changes, or goes

The rebuild reads and hashes the file, off the UI thread, even when the cache holds the step. **A file that's missing or another's bytes is an error on the import, and what depends on it is blocked**, so a part whose file was never committed doesn't look right on its author's machine alone. The disk watch covers imported files as it does the document.

- **A missing file** is `reference_broken` on each import that names it. The message says where it was looked for. Its candidates are the entry there whose name differs by case alone, then files of its name elsewhere under the document's directory, the scan capped; none is ever taken. With none, it says the file may have been renamed, moved, or never committed.
- **Another's bytes:** the message gives both hashes. If the file with its line endings converted has the stored hash, it says that git's `autocrlf` did it and gives the line for `.gitattributes`; the converted bytes are never used. If the file is a Git LFS pointer, it says that.
- **A read whose digest isn't the document's** is an error too: the file is the same and OCCT, or its healing, has changed.
- Going on takes a command, `replace_import`, never an edit made by the rebuild.
- **Undo gives back the document, never a file.** After a file was overwritten and `replace_import` run, undoing it leaves an import that fails, giving both hashes and saying to bring the old file back or redo.
- **A save to another directory copies the files,** each to the same relative path, before the document is written: never over a file of other bytes, and if one can't be copied, nothing is saved. An import that was failing already doesn't stop the save; the reply names it, and each file copied with its size.

### Names

An imported element has no history, so its name is its number, tied to the read it's a number in: `m0000001.import.Face(5c1e0b7d 12)`, the first eight digits of the feature's `read` and the element's place in the whole read. (The exact spelling is the design step's.)

- **The number.** Solids by their number; in each, faces, edges, and vertices each counted from 1 in the order Silico's element maps take them (`TopExp::MapShapes`), degenerate edges too; and a solid's first number follows the last of the solid before it. An element two solids share has a number in each. Loose shapes have none. `solid` changed from 1 to 2 must not find another solid's face 12, which is why the number counts the whole read.
- **The digest** (`read`) is over that whole table: each solid's topology in order, each element's kind and type, and its measures rounded as a fingerprint's are. The core works it out from what the worker returns.
- **Why it's in the name.** One branch replaces the file and rewrites its references. Another adds a fillet on the old file's `Edge7`. Git merges the two cleanly, and `m0000001.import.Edge7` is now a different edge. With the digest in the name, the fillet's reference breaks, with candidates.
- **Why a digest of the read, and not the file's hash.** The reader is part of what a number means: healing adds edges, so an OCCT upgrade can renumber a file whose hash hasn't changed, and the merge above would go wrong the same way. A name must change whenever the numbering can. And a file exported again with nothing changed but its date keeps every name.
- **What it costs.** A measure that sits on a rounding boundary may change the digest over nothing, and break names that were right: loud, and mended by `replace_import`. (Without the measures, two like sides of a box could change places in silence.)
- **What FreeCAD does:** the number alone (*Elements*).
- **The file's own names** can't do it. In 29 of NIST's 33 files some faces' names are empty or repeated, in 24 no face has a name of its own, and what's left are numbers private to one exporter (`'1581|2095354149'`). They may order candidates.
- **A name worked out from the geometry** can't either. The same part from two systems matches on a third to four fifths of its faces, and healing alone moves a face by 0.1 µm.

### Replacing the file

`replace_import` takes a file (the same path with new bytes, or another) and every import that reads the old one, or those listed, and in one undo step, all of them or none:

1. reads both, the old from the cache or from a file given as `from`. **An old read counts only if its digest is the one stored:** after an OCCT upgrade the same file reads otherwise, and matching the new read to itself would call every name found and point them all elsewhere. The cache keeps each read's table under its digest, so a machine that built before an upgrade can match after it. With no old read, the reply says so and nothing is matched: every reference breaks, with candidates. If the new read's digest is the stored one, only `sha256` changes;
2. finds which of the new file's solids each import becomes: the only one, where both files hold one; or the only one the same, both ways, to 1 µm (*Numbers follow the file's order* has the rule); or the one the request gives. Renumbering a file puts its solids in another order, so `solid` alone doesn't say. An import with none refuses the whole call, listing the new file's solids by number, product name, and measures, and the pairs already found; names are shown, never matched on;
3. matches elements by two rules in turn: **the same element,** to 1 µm; then, for faces, **the only face on the same surface in both files**. One candidate, both ways, or none. An edge or a vertex that the first rule doesn't find may be found as the only one between faces already matched;
4. rewrites each stored name that matched, however deep in another name, and leaves the rest as they are, to fail as `reference_broken` with candidates;
5. lists every name rewritten, by which rule, every one that wasn't, and every import of the old file it left alone, which fails if the file changed in place.

The tolerance is fixed and in the reply. SolidWorks does this as *Match faces and edges*, in *Edit Feature* on an imported body. Its 3D Interconnect can't update a STEP file at all.

### The worker

`silico-step-worker` gains a read beside its export: the file's bytes in, each solid's B-rep out, a fresh process for each read, as for each export. The kernel worker carries none of STEP's code.

Built as I1: `silico-kernel/cpp/step_read.h` reads the file and gives facts, `src/bin/step/rules.rs` decides from them whether it holds together, can be gone down, and is measured in known units, `src/bin/step/places.rs` works out from them where each solid stands, refusing a frame or a placement that doesn't say and a solid that came elsewhere, and the reply is `silico_protocol::StepRead`.

- **Bytes, never a path.** The plain `STEPControl_Reader` reads a stream and opens nothing else. The worker needs no file access at all, which leaves room to take it away from it (*For the maintainer*).
- **Healing on,** every parameter set in code to the value *The reader's settings* gives, nothing taken from an environment variable or a resource file, `read.step.tessellated` off so that triangles don't pose as a solid, and the code page fixed.
- **One list of what holds what,** as OCCT goes from a part to its solids (`STEPControl_ActorRead`), every check below made from it: a part holds the parts it uses, its own shapes, those a relationship ties to one of them, and those of its aspects; and a shape holds its solids, and those its items map, with what's tied to them. A plain relationship brings its other end, and a drawing's both, but only an end that's a `SHAPE_REPRESENTATION` of some kind: a saved view's `DRAUGHTING_MODEL` isn't, so OCCT never goes into it, and a view that maps the part it's tied to is good. Each link says how what's held stands in its holder. What OCCT comes to is what the file places below a part nothing uses, and a part it places for another: a use of a part goes to the part the use names and to the part whose shape its placement names, since OCCT places the second. A sheet's view of a part's shape that is in no part itself, and a part used and not placed, need no unit, and their placements and frames may be anything.
- **Checked between reading and transferring,** on OCCT's own entities, since the transfer is where it hangs, crashes, and guesses:
  - **A file that doesn't hold together:** a reference to an entity that isn't in it, a number two entities have, or a statement OCCT can't parse (and what it reads as something else and says nothing of: *Every use is accounted for*). OCCT notes each of the file as a whole and reads on. It takes a reference it can't find, #40, for the 40th entity of the file (`StepData_StepReaderData::SetEntityNumbers`), whichever that is, so a frame may be placed at another's point and nothing said; and it leaves a statement it can't parse out. Nobody can say what rests on it, so the file is refused. (Notes on the header alone are let by.)
  - **What a solid rests on that isn't written as its kind is.** Where a number should be and isn't, OCCT notes it and goes on with whatever its memory held (`StepData_StepReaderData::ReadReal` leaves the caller's variable unset); where a reference is missing or of another kind, with nothing; and where an SI unit's prefix or name is misspelt, with a metre (`RWStepBasic_RWSiUnitAndLengthUnit::ReadStep` returns before it sets either). So whatever a solid the file states is made of, placed by, or measured in is refused where OCCT notes a failure of it, naming the entity and OCCT's words. (Of a transformation it can't read OCCT makes none, and the part stands where it was drawn, with nothing said: `STEPControl_ActorRead::ComputeSRRWT`.) What leaves a solid whole is let by: a name that isn't text, which programs leave out, a whole number written with a point, a unit's dimensions, a unit of a kind OCCT doesn't know beside the lengths' and angles', and what kind of curve or surface a B-spline or its knots are said to be, of which OCCT makes nothing (`StepToGeom` only copies it). And what no solid rests on isn't looked at: a drawing's text, a tolerance, a measure in pascals, a style, a shape of a kind OCCT doesn't know tied to a part's. An item OCCT doesn't know in a plain `SHAPE_REPRESENTATION` doesn't refuse the file, since a drawing's items may stand there beside a part's: it's named with what's left out if it's a solid by its kind, and its kind is said if OCCT has no name for it (*Every use is accounted for*). One that isn't there at all is refused. None of NIST's 33 files or of the 34 in FreeCAD's tree is refused by any of these rules.
  - **A part placed by a shape that's no part's.** OCCT finds the part a use places by the representation its placement names, going by a `PRODUCT_DEFINITION_SHAPE` alone, and where that's no part's, places the last thing it finds tied to it, or nothing. **Or by one that something else's definition comes to first.** `SHAPE_DEFINITION_REPRESENTATION` may say outright that a shape is an aspect's, with no property between, and OCCT, looking through a shape's definitions for the part's, follows the property of each without asking whether there is one (`STEPConstruct_Assembly::CheckSRRReversesNAUO`, `STEPConstruct_Assembly.cxx:181` and `:194`), and crashes. That's refused wherever a use's place names such a shape, with a solid in it or none; where the part's own definition comes first, OCCT stops there and the file is read.
  - **A frame that doesn't say which way it faces,** where a solid stands by it: one whose reference direction is left out where its axis isn't z, runs within a millionth of the axis, or is no direction (fewer than three ratios, all 0, or one of 10¹⁰⁰). OCCT then takes an x of its own (`gp_Ax2`'s, which for an axis down z is −x) where ISO 10303-42 takes the global x, square to the axis; the two agree along z. And one whose origin is a point of two coordinates, on which OCCT crashes.
  - **A placement that isn't a turn and a move,** where a solid stands by it: by an operator that scales or mirrors, which OCCT leaves out, or that doesn't say which way each of its axes points (two whose angle has a sine of 10⁻⁶ or less don't), from which OCCT makes a turn where the file may mean a mirror; by an operator beside a map's origin that isn't the world's frame, since OCCT makes nothing of that origin and what the standard has the two mean isn't settled here; by a relationship's frame that other shapes list among their items and its own doesn't, which OCCT takes as it is, and only warns of (all 17,570 placements by two frames in others' files, of the 8,951, have each in its own shape's list; one in no list at all is read), or a mapped item's that others list in another length (an item says whose each of its frames is, so one the mapped shape alone lists, as 28 items of NIST's drawings go by, puts the shape there where both are in one length); or by anything but two frames or an operator, where OCCT warns "location ignored" and leaves the solid where it was drawn.
  - **Every point's coordinates** finite and within 10⁹ of the file's unit. The bound only keeps from OCCT the numbers it hangs or crashes on. It can't be the kilometre a solid is held to: `nist_stc_07_asme1_ap242-e3.stp` is good and has a line whose origin is 4.3 km out.
  - **No assembly or representation that holds itself, nor one of more than 100,000 parts, shapes, and solids,** each at each way down to it. OCCT goes down every way from the file's roots to its solids, so an assembly that doubles 63 deep would take years. It goes down a drawing that maps the shape it's tied to, where the drawing is a `SHAPE_REPRESENTATION` itself, until its stack is gone. The ways are counted first.
  - **A length unit** for each representation that holds a solid or places one, from 10⁻⁷ to 10⁷ mm, and an angle unit, up to 7 radians, for one that states an angle (a cone, or a circle, an ellipse, or a surface cut at one). OCCT keeps the units of the representation before it where one gives none. **One, and of metres or of radians:** where a context gives two lengths OCCT takes the last, so a cube in millimetres that lists the inch beside them comes 25.4 times too large; and of an inch it asks how many SI units it is and not which, so one of 25.4 radians is 25.4 m (`STEPConstruct_UnitContext::ComputeFactors`, whose status is only a warning). So the unit entities are looked at themselves. All 64,610 contexts of the 8,951 files give one length and one angle, each an SI unit or so many of the right one. **And one unit for what two representations' solids are both made of,** a solid or what bounds one, down to its edges' curves, and one of angle where something in it states one. OCCT keeps a solid, and an edge's curve, as it read it first (`StepToTopoDS_TranslateEdge.cxx:147-152`), so a solid that a part in millimetres and a part in inches both hold would be one size in both. It reads a vertex, a loop of one vertex or of points, and a surface again for each solid, so those may be shared. An edge, a loop of edges, a face, or a shell may not, nor a curve, though one with no size in it would be read right (a line through the origin is the same in any unit). What a solid shares with a loose shell isn't looked for. The shell's unit moves a line by as much as it scales the line's distance from the origin, so one further out than some 0.04 mm, between millimetres and inches, is off its edge's ends by more than 1 mm and fails the solid, and one nearer is within an edge's tolerance. No file at hand has two units.
  - **At most 1,000 solids** by the file's own places, two at one place counted once. 20,000 of one part take OCCT 39 s to transfer.
- **Checked once transferred, before any solid is measured:** at most 1,000 solids again, as they came, one a drawing brings again where it stands counted once; and **each solid where the file puts it.** `places.rs` goes down every way to each solid from the parts nothing uses, with each placement on the way worked out in Rust from its two frames or its operator, as ISO 10303-42 and -43 have them, and holds what OCCT placed to that: each entry of the turn to 10⁻⁹, and the move to 10⁻⁶ mm and 10⁻⁹ of the lengths that went into it, but never past 10⁻³ mm. A solid anywhere else refuses the file, naming it and both places, and so does one there more often than the file has it; one that didn't come to each of its places is named as left out. So whatever else in OCCT's going down a file puts a part elsewhere is loud. What it's known to catch, none of it in the 67 files:
  - A part moved from one frame to another where neither is the world's and one is turned. OCCT takes the two turns in the wrong order (`gp_Trsf::SetTransformation(ax3Targ, ax3Orig)`, `STEPControl_ActorRead.cxx:2193`, is the first frame undone after the second; ISO 10303-43 has the second after the first undone). They agree where either frame is the world's, where neither is turned, and where both turn about one axis through the origin. So a good file is refused here, and FreeCAD puts its part elsewhere and says nothing. In the text of 1,427 STEP files from eight systems, one of the two is always the world's. An OCCT patch, or the place worked out here, could read one right.
  - A mapped shape that others are tied to. OCCT moves the mapped one, then adds those tied to it unmoved (`STEPControl_ActorRead::TransferEntity`), and with a drawing brings the mapped one once more, even where it's moved nowhere. Shapes tied by a plain relationship and moved nowhere stay together, and are read.
  - A use whose place is said twice. OCCT takes the part whose shape the first names and the last's place. Where that part is another than the use's, it's refused; where it's the same, it's read at the last, and its solids are named as left out, since none came to the first.
  - A use of a kind OCCT doesn't go by (`ASSEMBLY_COMPONENT_USAGE`, `PRODUCT_DEFINITION_USAGE`, `PRODUCT_DEFINITION_RELATIONSHIP`: each a supertype of the usual one): the part is then one nothing uses, and stands where it was drawn. So too, besides its copy, where the assembly's items map it and the use, of such a kind or misspelt, says no place. An entity OCCT doesn't know is taken for a use if it refers to two parts itself, the assembly first; in the text of 8,672 STEP files nothing but a `NEXT_ASSEMBLY_USAGE_OCCURRENCE` refers to two, and each of those 5,925 says its place.
  - A part of two shapes tied, one of them with a frame of its own. OCCT moves the shape of a part nothing uses by the last frame among its items that isn't the world's (FreeCAD, on the same reader, so too), and nothing else of the part. Silico takes the part there, and refuses one that would come apart.
- **Where it follows FreeCAD and not the standard:** that last rule. A frame among a shape's items places nothing by ISO 10303-43, and an assembly by mapped items that lists their targets as items too is moved by the last of them, as FreeCAD has it. No file at hand lists one.
- **Checked of each solid, once however many places it's in:** one solid, closed, valid by `BRepCheck_Analyzer`, of a volume thicker over its faces' area than the kernel's tolerance (10⁻⁷ mm, as a boolean's result is judged), its largest tolerance at most 1 mm (healing's own bound). OCCT doesn't look for faces of one solid that cross: two cubes through each other in one shell are valid to it, of 5.7 × 10⁻¹⁴ mm³, one inside out of the other, and the volume is what refuses them. Two that cross and still have a volume come as FreeCAD takes them. Then each place: within a kilometre. These run in this worker, not the kernel's: both files that crashed OCCT crashed while a solid was being measured too.
- **Measured as it's sent.** A solid is written as its B-rep and read back, and what's checked and measured is that, since the kernel reads it so. Healing leaves an edge the tolerance it measured its curves apart by, to the last digit, and reading a B-rep back makes each direction a unit long again, a last digit off: in `nist_stc_07_asme1_ap242-e3.stp`, whose lines start kilometres away, three edges are then past their tolerances by 3 in 10⁵, and OCCT calls the solid invalid. So a solid that's invalid once read back is read back again with `ShapeFix::SameParameter`, which gives each such edge a tolerance it's within, and is valid from then on. NIST's other 31 solids need no such thing.
- **OCCT's signal handler stays off,** as in every worker, so a fault ends the process and isn't swallowed (*Hostile files*).
- **A crash or a hang** is `worker_crashed` or `worker_timeout` on the import, kept for the session, and changes nothing in the document.
- **Each solid the file states is held against what came of it.** One that came as a loose shell, as several solids, or not at all keeps its number and fails the feature that asks for it, so that those after it don't move up a number in silence. OCCT leaves no trace of where such a solid would have stood, so the file is then read again with an empty solid standing for each. One that came to not every place the file gives it, or that no part has, is named as left out (*Every use is accounted for*). A solid come to twice in one place (a drawing's model tied to its part's shape) is one, as FreeCAD's `Shape.Solids` has it.
- **Its product's name,** or its id where the name is blank, as OCCT's assembly-aware reader falls back (`STEPCAFControl_Reader::ReadNames`) and so FreeCAD's import does, in UTF-8 whatever the file's bytes were.

### Every use is accounted for

**What the reader promises. Every solid the file states is in, counted, or named. And every place that refers to one OCCT knows either brought a solid in or is named,** but for the four in *Places it says nothing of*, below. (A place is an item that a part's shape lists, or one tied to it or mapped into it; or a use that puts a part or a shape somewhere. What only a drawing or a style makes puts nothing anywhere, and nor does a relationship that ties a shape to what isn't one. The places of what's counted among the triangles, or of a solid OCCT doesn't know, are bare: that one is counted, or named, itself.)

**The rule for a use** (in the code, `src/bin/step/uses.rs`): a use is what a file says of where a shape goes, and none is passed by, or stood at a default, in silence. Each is one of these, or the file is refused:

- **placed:** the solids under it stand by it, where the file's own frames put them (*The worker*);
- **shown:** only a drawing or a style makes it, or it says something else of two parts, or ties a shape to what isn't one, and it puts nothing anywhere;
- **bare:** nothing that OCCT goes through under it is a solid. A solid it doesn't know, or makes nothing of, is named by itself, and so is an item it doesn't go through that refers to one (below);
- **left out,** and named by its number in the file.

`StepRead::uses` counts the four, and `StepRead::left_out` names what was left out: those uses, a solid that didn't come to each place the file gives it or that no part has, a solid OCCT doesn't know or makes nothing of, an item of a shape's that refers to a solid and brings none in, a closed shell that a shape lists by itself, and what a part has for its shape that isn't one; all of them counted, and the first 100 named. It's nothing for a whole file. Otherwise it's not how many solids were lost: a misspelt item is named, and so is the use it was for, and a difference is named with the block and the ball it's made of.

**The uses are found twice, and the two must agree.** One count is the reader's: what became of each use on the way down to each solid (`places.rs`), and of each the way down doesn't come to (`uses()` in `step_read.h`). The other is a plain scan of the file's bytes (`uses.rs`), in Rust, which shares nothing with OCCT's parser, its model, its graph, or the way down. A use the scan finds and the reader has no account of refuses the file, naming it, and so does one the reader places or leaves out and the scan doesn't find. The scan takes for a use:

- a statement of a kind that is one: a part used in another (`PRODUCT_DEFINITION_RELATIONSHIP`, all it's the general kind of, and `NEXT_ASSEMBLY_USAGE_OCCURRENCE` among them), a `MAPPED_ITEM`, a `SHAPE_REPRESENTATION_RELATIONSHIP`, one with a transformation, and the transformation itself (`ITEM_DEFINED_TRANSFORMATION`);
- one of any other kind that refers to what only a use does: a map, a transformation between frames, two parts, or two shapes. So a misspelt one is found, and one of a kind OCCT doesn't know;
- a map that nothing refers to, whose item is gone.

In the text of 8,951 different STEP files from many systems, nothing refers to those but the uses: to two parts, 6,194 `NEXT_ASSEMBLY_USAGE_OCCURRENCE` and one `SUPPLIED_PART_RELATIONSHIP`; to a map, 474 `MAPPED_ITEM` and 150 images by a camera; to each of the 17,573 transformations, in 651 of the files, one relationship and nothing else; and no map has nothing that refers to it.

**Each solid comes in, is counted among the triangles, or is named, whatever holds it.** OCCT passes by an item of a kind it doesn't know, as a rod along a curve is (`SWEPT_DISK_SOLID`), with a note that says nothing of what it was; and it reads a `BLOCK`, a `SPHERE`, or a `BOOLEAN_RESULT` that's an item by itself with no note at all and has no case for it (`STEPControl_ActorRead::TransferEntity`), since its classes don't have them for solids. Neither is on the way down, so the scan looks for them, and it asks one thing alone: **does a statement write the kind of a solid,** a word with a parenthesis after it that isn't in a text or a comment, by itself, among several kinds, or inside another's parameters? If so, and the statement isn't a solid OCCT knows, it's named; and if it is one and came nowhere, or not to each of its places, it's named by the way down. Where it stands isn't asked, nor what else it is: in a shape or a drawing, under a style, a mapped item too, made into another, or held by nothing. Every way it can end:

| What the file states | How it ends | Where the reply says so |
|---|---|---|
| A solid OCCT knows for one (its class is a `StepShape_SolidModel`) that came to a place | It comes in, sound or with what's wrong with it | `shapes`, `solids` |
| One OCCT knows that came to none of the places the file gives it, or not to each, or that no part has | Named: the solid, or the use of it that was lost, or both | `left_out` |
| Any other that writes one of the 97 kinds below, whatever else its statement is and whatever holds it | Named: the statement that writes it (and its kind is said, where OCCT has no name for it) | `left_out` (and `unknown`) |
| A `TESSELLATED_SOLID` or a `TESSELLATED_SHELL`, set elsewhere (`REPOSITIONED_TESSELLATED_ITEM`) or not | Counted among the triangles | `triangulated` |
| A solid of a kind on no list: misspelt, a program's own, a later edition's | Its kind is said, with how many statements are of it | `unknown` |
| Any, in a file that puts one elsewhere, by what doesn't say where, or that doesn't hold together (*The worker*) | The file is refused, saying why | the error |

No kind falls between the third row and the fifth: of the 706 kinds OCCT has a name for, 21 are among the 97, two are the triangles', and no other is a solid's.

- **The list** (`SOLIDS`, 97 kinds) is the schemas' own, read from the EXPRESS long forms of AP203 (edition 2, WG3 N2635), AP214 (edition 3, ISO/DIS 10303-214:2007), and AP242 (WG12 N11521) by their `SUBTYPE OF`: `solid_model`, with the B-reps, the swept, faceted, CSG, and modified solids under it; what a boolean may be of (`boolean_operand`: a half space and a `BOOLEAN_RESULT` too) and a CSG solid's primitives (`csg_primitive`), and what's under those; and `volume`, AP242's regions by three parameters, and what's under it. AP242's list has the other two's whole. Ten of AP242's kinds are left out since they're flat, and enclose nothing: `AREA_WITH_OUTER_BOUNDARY`, `BOOLEAN_RESULT_2D`, `CIRCULAR_AREA`, `CSG_PRIMITIVE_SOLID_2D`, `CSG_SOLID_2D`, `ELLIPTIC_AREA`, `HALF_SPACE_2D`, `PATH_AREA_WITH_PARAMETERS`, `POLYGONAL_AREA`, and `RECTANGULAR_AREA`. A kind that a later edition adds is to be added here, and until then its kind is said. In 8,949 files two of the 97 are stated, `MANIFOLD_SOLID_BREP` (26,311 times) and `BREP_WITH_VOIDS` (407), and OCCT knows both.
- **The kinds OCCT has no name for** (`StepRead::unknown`) are each said once, with how many statements are of it, by name, the first 20 of them, with how many there are in all. OCCT is asked of each kind the scan finds (`CaseStep`). They're a note beside the solids: no reason to refuse a file, and no part of what's left out, since nearly all have nothing to do with a solid. Of the 8,949 files 651 have one: 304 are catalogues of cutting tools in another schema, of some 35 kinds each, 327 have a drawing's `PRE_DEFINED_POINT_MARKER_SYMBOL`, and none is a solid. Nothing is guessed of what one is. (An earlier reader named each item of a shape that wasn't of a kind known to be no solid. It took lists of representations, of what an item can be, and of what was gone through, and each let something by.)
- **A closed shell that a shape lists by itself** is named too, though it's no kind of solid: it bounds one, and OCCT makes nothing of it there. **And what a definition gives a part for its shape that's of no shape's kind,** a saved view or a plain `REPRESENTATION`, whatever it holds: OCCT makes nothing of it (all 23,887 in the 8,951 files are of five kinds of shape).

**Each place that refers to a solid brings one in or is named.** A solid that came once may be put elsewhere too, by an item OCCT doesn't go through: a `STYLED_ITEM` or a `COMPOUND_REPRESENTATION_ITEM` of the solid in another part's shape, or a drawing of it that an assembly's item maps. So the scan keeps what each statement refers to, and walks up from the solids OCCT knows to all that refers to one, however far, each statement gone through once (`Stated::over`). What a shape lists that's among those, and is neither a solid OCCT knows nor a use, is named; and so is a use of what isn't a shape, by a mapped item or by a relationship with a transformation, where that's among them. No kind is asked for. The walk doesn't go past a statement that's counted among the triangles, since that may name the solid it was made from (`geometric_link`). It's by the file's text and not by OCCT's graph, which hasn't what a compound item is made of (`RWStepRepr_RWCompoundRepresentationItem::ReadStep` reads none of a list written `SET_REPRESENTATION_ITEM((…))`). In 8,949 files shapes list 26,877 solids, 8 mapped items, and 57,665 other items, none of which refers to a solid; and the 150 maps of what isn't a shape are of views with none.

**What a use says it's called, or is held by, tells what became of it:**

- An item in a shape's list is placed where the shape is. One that only a drawing, a saved view, or a presentation holds is shown, and so is a camera's image and a text. One that a representation of any other kind holds, or an entity OCCT doesn't know with a context for its items, is left out whatever else shows it: that's what a misspelt shape is. One that a style alone holds, or nothing does, is left out too, but for one a style holds that maps the shape of a part nothing uses onto itself, which is where that shape is anyway: Autodesk's files say how a whole assembly looks so, in 5 of the 8,951.
- A use with no place of its own is placed by an item in the assembly's shapes that maps one of the part's, each item for one use. A shape of either is its own, an aspect's, or one tied to its own. With no such item left, it's left out.
- A relationship with a transformation is placed where a use's place names it, and left out where none does; and a transformation is what became of each relationship that goes by it, or left out where none does. A relationship written as that one kind alone (`REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION`, not the three at once that every file has) is one OCCT knows and doesn't move by (`STEPControl_ActorRead::ComputeSRRWT`), so the solid it puts elsewhere refuses the file. A relationship without a transformation is placed where OCCT goes by it, from a part's shape or a mapped one. One between a drawing and a shape is shown.
- A use's place says where its part's shape stands in its assembly's. Where the end that should be a shape of the assembly's (its own, an aspect's, or one tied to either) is another part's, or no part's though the assembly has a shape, the file says two things, and there's no telling which it means, so the use is left out, and a solid that comes by it alone refuses the file. OCCT takes it for a place in the assembly the use names. In 1,159 of the files, every one of the 3,171 places agrees with its use at both ends.
- A use of a kind OCCT doesn't go by is left out: `ASSEMBLY_COMPONENT_USAGE` and the kinds more general, any it doesn't know that's between two parts, and any statement of several kinds that it doesn't know and one of which is a use's (a drawing's symbol is one, and shown, being the drawing's; one that a style holds, and the drawing only by that, is left out, as is a relationship to a saved view of a kind OCCT doesn't know: neither is in any file here, nor is a mechanism's joint written as several kinds at once, `REVOLUTE_PAIR` among them, whose transformation is left out too). Three say something else of two parts, and are shown: which of an assembly's a use further down is (`SPECIFIED_HIGHER_USAGE_OCCURRENCE`), and what a part was made or bought from (`MAKE_FROM_USAGE_OPTION`, `SUPPLIED_PART_RELATIONSHIP`).
- What's in a use that's left out is left out with it, and its own uses are named too.
- One of a kind OCCT knows that isn't written as that kind is (a reference missing or of another kind, too few parameters or too many) is left out whatever its kind is taken for, since what it says isn't known. Where a solid rests on it, it refuses the file (*The worker*).

**Five spellings refuse the file,** since OCCT reads each as something else, or as what the scan doesn't know, and says nothing. The scan and the reader would agree on a file that isn't this one, so it's refused, the first four before OCCT has it:

- **A number no entity can have:** 0, or past 2³¹−1, on a statement or in a reference to one. OCCT passes over a statement of `#0` with no note, and takes a number past the end modulo 2³², which may be another entity's, so the file is refused (`Damaged`). None of 8,957 files has one.
- **A scope** (`#7 = &SCOPE … ENDSCOPE …`), which ISO 10303-21 has had none of since its edition of 2002. OCCT's check that no two entities have one number stops at the first scope between them (`StepData_StepReaderData::SetEntityNumbers`), so a use that's lost and one that's placed could be one number to both counts; and on one with nothing in it, OCCT crashes as it parses the file (`StepFile_ReadData::FinalOfScope`). None of the 8,951 has one.
- **A text that OCCT ends elsewhere than the standard does.** By ISO 10303-21 a text ends at the first apostrophe by itself: two together are one in the text, and one after `\S\` is a letter of an alphabet's upper half (`§`). OCCT ends it at the first of any, two together or not, with a comma or a closing parenthesis after it and nothing but spaces, line ends, or quotation marks between (`step.lex`). So where a comment comes after a text (`'a' /* b */,`), or a tab or another control character, or a directive to a printer (`\N\`), each good STEP, or anything else that ends none (`'5' wide'`), it goes on to a later one, past the statements between; and where two come before a comma (`'5'',…'`), or `\S\'` does, it stops short, and reads what's in the text for the statement's own. Where nothing refers to what's lost, a frame stands at another's point with nothing missed. The scan goes by the standard, a control character saying nothing wherever it is, and refuses a file with one such text, naming its statement. In the 8,951 files, of 102 million texts, every one ends in one place for both.
- **A comment whose end a control character splits.** A line end says nothing to the standard, so a `*`, a line end, and a `/` end a comment; but OCCT ends one only where the two are side by side, and goes on past any other to a later one's, through the statements between. None of the 8,951 has one.
- **STEP's short names** (`NAUO` for `NEXT_ASSEMBLY_USAGE_OCCURRENCE`), of which OCCT reads 449 beside the long ones, and the scan knows none. A use or a solid called by one would be in one count and not the other. So OCCT is asked of each kind the file names (`CaseStep`, `StepType`), and a file that has one is refused, naming it. One that OCCT doesn't know is a kind it has no name for, and is said. An application protocol may allow them; none of 8,957 files has one.

**And OCCT must have read the statements the file has.** The scan takes the file apart by the standard's own grammar, its texts, its comments, and its brackets, and the numbers of OCCT's entities, in order, have to be those of the scan's statements; if not, the file is refused, naming the first that isn't. (How many there are wouldn't do: a text that ends early can hide one statement and make another. Nor would their numbers by themselves, where what's hidden is in the text of one that's there, so each text has to end in one place for both as well.) So whatever makes OCCT pass a statement by, run two into one, or make one of what isn't, is loud, though no rule here knows of it, unless it leaves every statement's number as it was. It reads nothing past the first `END-ISO-10303-21;`, and says nothing of what's there: two files run together are refused by this, where the second's parts would be missing in silence. None of the 8,951 has anything there.

**What the scan can't tell:**

- One use with two faults at once: its kind misspelt, and what it refers to misspelt or gone. The scan then has nothing to know it by. OCCT's note of a reference to nothing refuses most of these.
- That a use is placed *right*. The scan says it was accounted for, and each solid held to the place the file's own frames give it says where. A use that says something else and agrees with itself (another part, or a transformation from or to another frame of the same shapes, or one that no shape lists) is another file, and read as one.
- An item a style holds that's gone from the shape of an assembly that's moved, and maps a part nothing else uses onto itself. It then says what Autodesk's do, and is shown.
- That a unit is the file's, among those OCCT doesn't know. A context that gives millimetres and, beside them, a length of a kind OCCT can't read is read in millimetres.
- Surfaces that are lost. An open shell or a set of faces that a shape lists by itself comes to nothing, and isn't counted among the shells left out; nor is a closed shell that only what's no shape lists.
- Whether a kind OCCT has no name for is a solid's. Its name is said, and who reads it can tell. A program's own that's spelled as one OCCT knows (`!PLANE`) isn't said, since the scan reads past the mark.
- A solid that a part's shape is tied to by a relationship and that no shape lists, a drawing's or a plain representation's. The relationship is taken to put nothing anywhere, since that's how a drawing is tied to its part. The solid comes in where its own part has it, and is named if none does.
- What isn't a use. A `SHAPE_DEFINITION_REPRESENTATION` says what a part's shape is. With one lost, a solid of that shape is named, or its part's use refuses the file, unless another part has the shape too.

**Places it says nothing of.** Each is a second place of a solid that came in by a first, in a file that STEP allows and no exporter is known to write. None of the 8,949 is one.

- **Of a shape that has the solid by a relationship, and doesn't list it,** where an item puts that shape in an assembly and OCCT doesn't make a copy by it: an item of several kinds at once (`( GEOMETRIC_REPRESENTATION_ITEM() MAPPED_ITEM(…) REPRESENTATION_ITEM('') )`), one that maps a drawing of the shape, or one that maps an assembly whose parts are put in it by uses. The relationship refers to both of its shapes, and neither to it, so the walk up from the solid doesn't come to the first. With a use of the part beside the item, it's named or refused.
- **Of a part whose shape is `( DEFINITIONAL_REPRESENTATION() REPRESENTATION(…) SHAPE_REPRESENTATION() )`:** a shape by its kinds, and none to OCCT.
- **Of a part whose shape is tied to a second, and that to a third, which lists the solid.** OCCT goes one relationship from a part's shape.
- **Of an item that's a use of a shape with nothing in it, and refers to the solid by another of its kinds** (`( MAPPED_ITEM(…) REPRESENTATION_ITEM('') STYLED_ITEM(…) )`, which AP242 forbids).

**Good files it refuses or names, though loudly.** None of the 8,951 is one:

- a unit that's so many of another that is itself so many of an SI unit, as a foot of 12 inches is: OCCT gives up on it, so the lengths have no unit;
- a name with an apostrophe before a comma or a bracket (`'Plate (5'')'`), a comment or a tab right after a text, or a comment whose `*` and `/` a line end splits, where OCCT ends the text or the comment elsewhere (above);
- one that calls a kind by STEP's short name (above);
- one that maps a shape by two frames each of which the other's shape lists: a map and its item say whose each is, but OCCT goes by the lists (`STEPControl_ActorRead::ComputeTransformation`), and puts the shape back by as much as the file puts it on. It's refused as a solid that isn't where the file puts it;
- AP242's `MULTI_LEVEL_REFERENCE_DESIGNATOR`, which says which of an assembly's a use further down is, as `SPECIFIED_HIGHER_USAGE_OCCURRENCE` does: OCCT doesn't know it, so it's named as a use left out;
- one whose shape lists a solid's closed shell, or an item of it (a style's), beside the solid: that's named, and the solid comes in;
- one that writes a flat kind among several with the solid's kind it's under (`( BOOLEAN_RESULT(…) BOOLEAN_RESULT_2D() … )`): it's named as a solid;
- one with a relationship with a transformation between two drawings of solids: it's named, though it puts nothing anywhere;
- one with a solid whose outer shell is AP242's `TESSELLATED_CLOSED_SHELL`, which OCCT has no name for: it's refused;
- a mechanism's joint that's driven (`ACTUATED_KINEMATIC_PAIR` and its transformation in one statement of eight kinds, which OCCT knows as a joint): the scan takes it for a use, by `ITEM_DEFINED_TRANSFORMATION` among its kinds, and the reader has no account of it, so the file is refused.

### How long a file takes

Most of it is OCCT's healing and measuring, and it grows with what the solids are, not with the file. Measured on a 32-core x86 machine, a release build, one file at a time, each solid measured too:

| File | Size | Time | Worker's memory |
|---|---|---|---|
| `nist_ctc_02_asme1_rc.stp`, 663 faces | 1.2 MB | 1.5 s | 68 MiB |
| `nist_ftc_09_asme1_ap242-e1.stp`, 158 faces | 6.1 MB | 0.3 s | 95 MiB |
| 1,000 blocks | 8.8 MB | 2.6 s | 118 MiB |
| A block, and a million points nothing uses | 90 MB | 2.6 s | 528 MiB |
| One prism of 500 sides | 0.9 MB | 0.4 s | 60 MiB |
| One prism of 2,000 sides | 3.8 MB | 10 s | 122 MiB |
| One prism of 4,000 sides, its transfer alone | 7.8 MB | 69 s | not measured |
| One prism of 8,000 sides | 15.8 MB | more than 600 s | not measured |
| A block with 1,000 voids, 6,006 faces | 8.8 MB | 14 s | 228 MiB |
| A block with 3,375 voids, 20,256 faces | 30 MB | 130 s | 667 MiB |

- **Healing goes with the cube of the edges round one face,** and checking a solid with the square of its shells. A solid of 20,000 faces is read; a face of 8,000 edges isn't.
- **The core waits 600 s** (`STEP_READ_TIMEOUT`), then ends the worker, and the error says what to do of the file. Ten minutes takes every file here but the last prism.
- **Memory** is at most some 20 times the file's size, so the cap of 256 MiB on a file is one of about 5 GiB on the worker.
- **An assembly is refused in seconds** when it's too many places or too many solids: one part used 20,000 times in one assembly in 0.4 s, and 100,000 times (53 MB) in 2.3 s and 369 MiB. Used 1,000 times, it's read in 0.1 s; one 3,000 levels deep in 0.3 s. Ten thousand levels overflow OCCT's stack, which ends the worker and nothing else.
- **Silico's own checks go through a file a few times at most,** whatever it holds: 5 MB with 150,000 entities of a kind OCCT doesn't know round one shell is read in 0.6 s. OCCT's transfer has walks that grow with the square, which only the 600 s end: 20,000 aspects of one part, each stating the same shape of 20,000 frames and nothing else (3.8 MB), take it 25 s, and Silico's checks of that file 0.1 s. One of Silico's does too: whether a use's place is in a shape of its assembly's goes through all that's tied to that shape, for each assembly, so 30,000 assemblies whose places are all in one shape tied to 30,000 others are 10⁹ to look up (not measured).
- **What the worker still hangs or crashes on.** Of 2,840 files, each a real one with one number of its geometry changed, 35 hung it and 11 crashed it: all but 6 a number of 10³⁰⁰ or more, and those a torus's radius of 10¹⁰⁰, in a spline, a circle, an ellipse, a torus, or a vector. A point's coordinates, which hang it from far smaller numbers, are refused before the transfer. An edge that's its own part (`#5 = ORIENTED_EDGE('',*,*,#5,.T.)`) overflows the stack as the file is parsed; and so, by OCCT's source, would a frame whose origin is a point of two coordinates crash it in the shape of an assembly nothing uses, where no solid stands by it, or in a use's place that's in no shape of its assembly's. And one statement of very many kinds at once, 200,000 of them in a few megabytes, holds it until the 600 s are up: OCCT sorts them by their names, each against each other, before it asks how many there are (`RWStepAP214_ReadWriteModule::CaseStep`; by its source, not run). None is worth a rule of its own: the worker is let go, and the session, the document, and the next file are untouched.


### What comes in, and what's left out

- **A solid.** A file with none is refused, saying what it holds ("2 shells and 14 curves, and no solid"). A solid whose shell isn't closed fails its own feature, and no other, by the count above.
- **Several solids:** a feature for each, added in one undo step, named from the file's products. An assembly's placements are applied; its tree isn't kept.
- **An invalid solid is refused,** `invalid_result`, as every feature's is. A boolean doesn't check its inputs (docs/ports/booleans.md), so nothing after the import would stop one.
- **Everything else** (loose shells, faces, curves, and points; triangles; colours, layers, dimensions, and tolerances) is left out, and the reply counts it.
- **Units** are the file's, converted to millimetres. A file whose solids have no length unit is refused, naming the entity. That's judged by the file's unit entities, never a unit's name: `nist_ctc_05_asme1_ap242-e1.stp` reports an empty name and reads right, in inches.

### Where Silico differs on purpose

| | FreeCAD 1.1.3 | Silico |
|---|---|---|
| The file | Read once and forgotten, or a path watched by nothing | A path, its hash, and its read's digest, checked at every rebuild |
| Elements | A number | A number tied to its read |
| A new file | Import again, and redo what was built on it | `replace_import` |
| An invalid solid, an open one, triangles as a solid | In, with no word | Refused |
| A scaled or mirrored placement | In, unscaled and unmirrored | Refused |
| Loose faces, curves, points | Dropped with no word, or objects of their own | Left out and counted |
| Files the file names | Opened, wherever they are | Never opened; the reply says it names some |
| No length unit | Millimetres | Refused |
| Two length units, or one that isn't of metres | The last, whatever it's of | Refused |
| A placement by a frame only another shape lists, but a mapped item's in the same length | In, by that frame | Refused |
| A solid of a kind OCCT has no case for (`BLOCK`, `SWEPT_DISK_SOLID`) | Dropped with no word | Named as left out |
| A statement of a kind OCCT has no name for, a solid misspelt among them | Dropped with no word | Its kind said, and how many there are |
| No angle unit, where a solid states an angle | Degrees | Refused |
| A placement by neither two frames nor an operator, or by a frame that doesn't say which way it faces | In, where it was drawn, or turned as OCCT's default is | Refused |
| A solid the reader puts elsewhere than the file: in a mapped shape's ties, between two frames neither of them the world's | In, wherever it came | Refused |
| A use given two places | In, at the last | In, at the last, and the other counted |
| A solid, or what bounds it, in parts of two units | In, in the first's for both | Refused |
| What OCCT notes it couldn't read | In, built of whatever came | Refused, where a solid rests on it or it can't be told |
| One stated solid that comes as several, or as none | In as they come | Fails by its number, and the rest keep theirs |
| More than 1,000 solids | In | Refused |

## Tests to write

Each with a value from outside Silico:

- **By hand:** `box.stp` (10 × 20 × 30, 6000 mm³) in millimetres, and the same box in inches, centimetres, and metres; three cubes, 1000, 8000, and 27000; a ⌀20 × 10 pin, 1000π; a ball of radius 5, 500π/3; a 100 mm cube with 27 voids of 5 mm, 996,625; the plate of 8 faces, 24000 − 180π.
- **The files' own numbers:** the 13 NIST files whose stated volume and area healing meets, to the bound measured here; and the two that miss, recorded with their differences.
- **FreeCAD 1.1.3:** AS1's 18 solids, each volume, placement, and count; the 11 FreeCAD files; every NIST solid's validity.
- **Determinism:** the reads, by hash, in the stress reference on both platforms, the four healing files among them. The reference is protected.
- **Names:** a fillet on an imported edge holds through a rebuild; the same file renumbered, shuffled, and re-exported, each reference found or broken as the tables above say; the merge above, by `git merge` in a test.
- **Hostile:** every row of *Hostile files*, each with the error it must give; the worker opening nothing, by a named pipe that would hang it; environment variables that name other healing parameters, changing nothing.
- **FreeCAD's own:** `testSaveLoadStepFile`'s box, for its geometry; its colours when Silico has them.

## Decided

Fable, 2026-12-24, on the maintainer's behalf; his veto is open on each. Logged in the decisions log. **FORMAT** marks what fixes the file or its names.

1. **A relative path and the whole SHA-256** (*In the document*). FORMAT. How the path is spelled and matched was ruled again the same day, one rule with an assembly's part files: composed (NFC), case and all, in place of byte for byte; never `..` here, and the limit the document's own directory for every client.
2. **A missing or changed file is an error at every rebuild,** cached or not. A missing one is `reference_broken` with candidates. The code when the bytes differ, `io_failed` or `reference_broken` with the found hash as its candidate, is the design step's.
3. **Names carry the first digits of the read's digest and the number in the whole read.** FORMAT, and the next naming scheme, which the digest's definition belongs to. (Ruled first as the file's hash; the review showed that an OCCT upgrade then points names elsewhere in silence, and Fable ruled again the same day.) ARCHITECTURE.md says of names "No opaque hashes"; the digits are the start of a digest the feature states in full, but the maintainer should see it. The human-readable alternative is a count of the reads (`…Face(r3 12)`), which two branches can both raise to the same number.
4. **`replace_import`** by the two rules above, 1 µm, listed. A rebuild never matches. One call takes every import of a file, all or none, in one undo step; a solid is paired with the one alike or as the request says, never with the best match (Fable's follow-up of the same day).
5. **An invalid solid is refused.** Accepting one by an explicit field is a later, additive way back, once a census of vendors' files says it's needed: NIST's are clean test files.
6. **Healing on,** its parameters Silico's.
7. **One feature a solid,** `solid` counted from 1 in the read's order. FORMAT.
8. **What isn't a solid is left out and counted;** a file with no solid is refused. **So is one with no length unit:** none of the 44 real files lacks one, and millimetres would be a guess. A `unit` field that says it is a later, additive way back.
9. **`silico-step-worker` reads,** as *The worker* has it.
10. **The feature states its read's digest,** `read`, whole. FORMAT. A rebuild that reads otherwise fails. An old read is matched against only if its digest is the stored one.
11. **A save elsewhere copies the files; an untitled document takes none** (*When the file changes, or goes*).

Had macOS read a file otherwise than Linux, numbers couldn't have been names, and the import would have stopped after its worker, healing kept and OCCT patched. It didn't (*The same bytes every time*).

## For the maintainer

- **Opening a document would run OCCT's STEP parser on bytes from its repository.** Today a cloned document runs no parser but Silico's own; the cache is sealed so that a stranger's shapes aren't taken. The read worker needs nothing but its socket, so it can be shut in (no files, no network) on each platform. Whether that must be there before the feature ships is his to say.
- **Repositories grow.** Every replaced STEP file stays in git's history. "No LFS" (invariant 6) was written of documents; NIST's files are 8 kB to 6 MB, and a vendor's assembly can be a hundred.
- **The `import` in the app copies the file beside the document,** never over a different one; an untitled document has no directory, so it's saved first.

## Experiments

All on 2026-12-24, on GitHub's hosted runners, from two temporary branches since deleted; the probe's source is in this note's pull request.

- **The reads:** `ubuntu-24.04` (x86-64) and `macos-15` (ARM), Silico's OCCT 7.9.3 by its recipe: 75 files, each read 6 times by the plain reader, 3 by the assembly-aware one, and once with healing off, each in a new process with its heap moved; 43 files renumbered and shuffled; 58 hostile reads, and stacks by gdb of the three that hung and the two that crashed; 2,100 damaged ones on Linux (300 on each of 7 files) and 420 on macOS (the first 60 of each file's 300; none crashed).
- **FreeCAD 1.1.3** (OCCT 7.9.3) headless on the same Linux runner: `Part.read` and `Import.insert` of every file but the deepest assemblies, and `Part::ImportStep` through its file's change and loss.
- **Files:** NIST's 33 (`NIST-PMI-STEP-Files.zip`, the archive tests/corpus pins), 11 from FreeCAD's tree at `1.1.3`, and 31 made by the probe.

## Not verified

- **Vendors' files.** Every real file here is NIST's or FreeCAD's. How many from vendors' libraries are valid after healing, whole, and of one solid isn't known, and it decides how often rule 5 refuses.
- **Address-keyed maps in healing** (*The same bytes every time*) were exercised, not ruled out.
- **The assembly-aware reader's names** for each solid: that a product's name reaches the solid it's for, by the plain reader and `STEPConstruct`'s product links, is the commands' step to show.
- **Which CAD system** wrote each NIST file, beyond its header.
- **SolidWorks' *Match faces and edges*:** what it matches by isn't said in its help.
