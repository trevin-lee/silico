# STEP import

A STEP file (ISO 10303-21) read as solids the timeline can build on: ARCHITECTURE.md's `import` feature, "**Imported geometry** is an `import` feature that references a STEP file committed next to the document". This note says how FreeCAD 1.1.3 imports STEP, what OCCT's reader does with good, odd, and hostile files, measured on both checked platforms, and how the feature fits Silico. The writer's half is docs/ports/step-export.md. What a document may do with the bodies it brings is docs/ports/bodies.md's. The steps that build both are docs/roadmap/import-and-bodies.md's.

**Status: a study. Nothing here is built.** The questions it leaves were put to Fable (2026-12-24); the rulings are under *Decided*, with those that fix the file format marked for the maintainer's veto.

Citations are to FreeCAD 1.1.3 (tag `1.1.3`, commit `145529fe74`), or **main** (`876271d660`) where marked. OCCT citations are to 7.9.3 with Silico's patches, `src/<Package>/<file>:line`. The probes ran on GitHub's hosted runners, on a branch deleted since; each is listed under *Experiments*.

## What FreeCAD does

### Four paths, one reader

| Path | Code | Reader | What it makes |
|---|---|---|---|
| File > Open and File > Import (`ImportGui.open`, `ImportGui.insert`), and headless `Import.insert` | `src/Mod/Import/Gui/AppImportGuiPy.cpp:182-330`, `src/Mod/Import/App/AppImportPy.cpp:123-246`, `ReaderStep::read` (`ReaderStep.cpp:47-71`) | `STEPCAFControl_Reader` into an XCAF document, with colours, names, layers, and per-occurrence styles (SHUO) on | A tree of objects (below) |
| The same, when OCCT raises an `OSD_Exception` | `AppImportPy.cpp:172-181`: "Try to load STEP file without colors..." | `Part::ImportStepParts` (`src/Mod/Part/App/ImportStep.cpp:62-195`) on `STEPControl_Reader` | Each solid an object named by the file's stem, each shell in no solid another, and the rest one compound |
| `Part.read(file)`, `Shape.importStep(file)` | `TopoShape::importStep`, `src/Mod/Part/App/TopoShape.cpp:771-787` | `STEPControl_Reader`, `TransferRoots`, `OneShape` | One shape, a compound where the file has several roots. A null one isn't checked |
| `Part::ImportStep`, a feature with a `FileName` | `src/Mod/Part/App/FeaturePartImportStep.cpp:36-66` | As `Part.read`, at each execute | One shape, read again when the feature runs |

**Everything but the last is one-shot:** the shape is stored in the `.FCStd` and the file is never looked at again. `Part::ImportStep` is the nearest thing to Silico's feature, and no command of the GUI makes one. It runs again only when `FileName` is touched (`mustExecute`, `:41-47`), so a file changed on disk isn't noticed; one that's gone is "Cannot open file …" at the next run; and it holds no hash of what it read.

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
| `FromSTEP.exec.op` | `FixShape` | Healing is `ShapeFix_Shape`, every fix "as needed" but SameParameter, the wire tail, and vertex positions, which are off (`DE_ShapeFixParameters.hxx`) |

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
- **A product of several solids** is an `App::Part` too, each solid a `Part::Feature` of its own under it with the product's name (`:334-355`). Each shell in no solid is another.
- **Faces, wires, edges, and vertices beside a solid or a shell are dropped without a word:** the code counts solids and shells, and returns. A product with neither, a wire body or a sketch, makes no object at all.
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
| `7ccd9a95d6`, `f10a436787`, `e9c782234b`, `6642022bea`, `5ef87acb70`, `c839a88110`, `02ab1c9424` (2017–2018) | A product of several solids: a tree, then one compound, then a preference between them, and its loose edges and vertices | Which solids a feature takes is said in the document, not in a preference |
| `f0a9b5ea01`, `52fe4cd2a7` | The older importer kept beside the new for what the new one missed | One reader |
| `f403295ca7`, `312f2b686d`, `604088221d` (2012), `4095fdbb57` (2017), `c19e1398f2` (2021), `b9a76cc8e4`, `329a682a8e`, `c01878c174` (2021), `0a5a1a5c32`, `e51eef2195`, `8d46ba6414`, `c29185075d`, `be3acac53a` (2024–2025) | Colours and transparency: lost, on the wrong faces, in linear RGB read as sRGB, alpha turned round | For when Silico has colours: colours in the file are read as sRGB's |
| `bf8e8b9157`, `4d492c0b83` (2024, #14416) | A code page chosen for files whose names aren't UTF-8 | The format asks for ASCII with `\X2\` escapes; bytes past it are read as UTF-8, and one that isn't UTF-8 is a test |
| `f763425b4f` (2024, #16499) | Cancel in the options dialog imported anyway | An app test |
| `c3828d6225` (2022) | OCCT's text B-rep reader looping on a truncated file | The FreeCAD import's (docs/roadmap/freecad-import.md); STEP's reader is measured below |
| `9074fccc99` (**main**, 2026-06) | A regression in OCCT 8's STEP export | Another reason to stay on 7.9.3 |
| `5986d3145c` (**main**, 2026-09, #32301) | The edge picked on an imported STEP part was another's, where an edge has no polygon of its own | The viewport numbers edges by the core's meshes; a picked edge on an imported part is a test |
| `f218c5f25c` and its follow-ups, reverted by `7da646754a` (**main**, 2025) | Bodies' names in STEP | None |

### FreeCAD's tests

One covers import: `src/Mod/Import/TestImportGui.py`, `testSaveLoadStepFile`, in the GUI: a box with four red faces and two yellow is written and read back with six colours, one material a face. No test reads a STEP file for its geometry, its names, its units, or its assembly. The files in the tree are what's worth porting:

| File | What it is |
|---|---|
| `data/tests/Step/as1-ac-214.stp` | The AS1 assembly (AP214): 5 products of solids in three levels, 18 placed solids |
| `data/tests/Step/as1-ac-214_small.stp`, `geometry_out.stp` | A smaller AS1; a 2 KB AP214 file of construction geometry |
| `data/examples/Schenkel.stp` | A real part, 590 kB |
| `src/Mod/Idf/Idflibs/*.stp` | 32 electronic components from several exporters |


## What OCCT's reader does, measured

The probe is a small program on Silico's own OCCT build (7.9.3, its recipe and patches), which reads a file, transfers every root, and says what came: each solid's volume, area, counts, largest tolerance, and `BRepCheck_Analyzer`'s verdict; each face's surface, area, centroid, STEP entity, and name; and the SHA-256 of the whole shape's B-rep. Its files are NIST's 33 (the archive tests/corpus pins, `8fa78429…`), 11 of FreeCAD's, and 31 written for it, by OCCT's own writer or by hand.

### The same bytes every time

**On Linux, every file read to one result.** Each of the 75 gave one SHA-256 over its nine healed reads (six by the plain reader, three by the assembly-aware one), each read in a new process with its heap moved. MACDET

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
- **It adds edges:** `nist_ctc_02_asme1_ap242-e2` goes from 1,410 to 1,586, seams and splits the file didn't have, so an edge's number depends on healing as well as on the file.
- **Silico's OCCT and FreeCAD 1.1.3's give the same solids:** 62 files' volumes agree to 3e-12, and FreeCAD calls valid what Silico does.

### Numbers follow the file's order

| What was changed in the file | Files | Faces with the number they had | Faces found again by surface type, area, and centroid, to 1 nm |
|---|---|---|---|
| Every entity renumbered and the statements shuffled, one solid | 37 | all | all |
| The same, several solids | 4 | all in one file; in `as1-ac-214`, its smaller sister, and `Product1` 0 of 160, 16 of 62, and 0 of 8, since the solids come in another order | all |
| The faces shuffled within each shell | 40 | 0 to 4 a file | all, but 2 of 214 in `nist_ftc_10_asme1_rb`, which healing moved by up to 0.1 µm |

**So a face's number means something for one file's bytes, and nothing for another's.** No NIST solid has two faces alike in type, area, and centroid to 0.01 mm.

**Edges** follow their faces: renumbering the file leaves every edge of a single solid its number; shuffling the faces leaves 82 of 22,818, and all but 26 are found again by type of curve, length, and midpoint, to 1 nm. The 26 are edges where two of AS1's parts touch, alike because they coincide, so elements are matched within one solid, never across the file.

### The same part, exported again

| From, to | Faces | With the same number, to 1 µm | Found by type, area, and centroid, to 1 nm | to 1 µm |
|---|---|---|---|---|
| `ctc_01` ap203, rd; `ctc_03` ap203, rc | 139; 139 | all | all | all, and every edge |
| `ftc_08` rc, `stc_08` ap242 | 270 | all | 253 | all |
| `ctc_05` ap203, ap242 | 156 | 152 | 134 | 152 |
| `ftc_07` ap242, `stc_07` ap242 | 304 | 294 | 234 | 294 |
| `ftc_09` rd, ap242 | 158 | 1 | 71 | 76 |
| `ftc_10` rb, ap242 (faces split otherwise) | 214, 264 | 0 | 140 | 164 |
| `ctc_04` ap203, rd (faces split otherwise) | 405, 517 | 0 | 266 | 288 |
| `ftc_06` rd, `stc_06` ap242 (turned to another frame) | 144 | 0 | 0 | 0 |

Nothing was ever matched to two faces. By their numbering, the pairs above `ftc_09` come from one CAD system each, and the ones from it down don't; there a match finds half the faces, or none. Edges do worse than faces: 348 of 390 in `ctc_05`, 703 of 705 in `ftc_08`, 651 of 865 in `ftc_07` (another 196 are the same length in the same place, written as another type of curve), and half or fewer from another system, except `ctc_04`'s 667 of 998.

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
| A "solid" with a face missing | A shell, and no solid. OCCT says nothing |
| Eight cubes in one shell, meeting at edges | Eight solids, with a warning |
| 27 cells sharing walls in one shell | No solid, 61 shells, each "valid" |
| No length unit | Millimetres, with a warning |
| `nist_ftc_08_asme1_ap242-e1-tg`: triangles only | One "solid", invalid and not closed, of −503280.8 mm³ |
| External references | Left out by the plain reader. The assembly-aware one opens whatever path the file names (below) |

### Hostile files

Each read in a process of its own, 6 GB at most, stopped at 20 s.

| File | What happened |
|---|---|
| Empty, header alone, cut short at 25 to 99 %, random bytes, 200,000 open brackets, a 20 MB string | Refused at once, in under 100 MB |
| A shell that holds itself, axes that refer to themselves, a missing or repeated face, an assembly that holds itself or runs in a ring | Read, with warnings, or no solid. None loops |
| A coordinate of `NAN`, `INF`, or `1.E999` | **It never ends.** The file parses, and the transfer then loops, with healing on or off: three stacks, one from each taken 5 s in, are all in `BRep_Tool::CurveOnPlane`, trimming a line by a parameter that isn't finite. So a check of every real between the two stops it |
| A coordinate of `1.E15` | **"Valid", 6000 mm³, with a vertex tolerance of 1e15 mm** |
| `.EXA.` for the unit's prefix | "Valid", 6e66 mm³ |
| An assembly that holds a box twice, that one twice, and so on, *n* deep, in 33 kB | n = 16: 65,536 solids in 0.8 s; 20: 1,048,576 in 9.4 s; 24: not done in 30 s. OCCT's **writer** ran past 600 s on 24 |
| External references, through the assembly-aware reader | It opened a file above the document's directory, one at an absolute path, `/dev/zero`, and `/etc/passwd` (refused as no STEP), and waited forever on a named pipe |
| The same, through the plain reader | None opened |

And 2,100 files damaged at random (bytes, numbers, references, and types, on 7 real files): 1,069 still gave valid solids, 931 gave none or weren't read, 98 gave an invalid or open one, and two made a surface that OCCT threw on when asked its area. Two more, both of AS1 with one number turned into 1.E300 or 12.99…e642, **crashed OCCT**: a segmentation fault under `BRep_Tool::CurveOnPlane` (`ProjLib_ProjectOnPlane::Load`, `AppParCurves_MultiCurve::Degree`), while the transfer healed one and finished the other. The probe had OCCT's signal handler on, which turned the fault into an exception that OCCT swallowed, so each file read "cleanly" and crashed again when its solids were checked. Silico's workers don't install that handler, so there the first fault ends the worker. 1.E300 is finite, so a check that every real is finite passes it; one on how large a coordinate may be wouldn't. None was still running at 20 s; the slowest took 12.3 s.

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
  "solid": 1
}
```

- **`file`** is a path from the document's directory, its parts separated by `/`, none of them empty, `.`, or `..`. The walk is `file::Workspace`'s, rooted at the document's directory, so no link leads out of it, and each part matches its directory entry byte for byte, so a file found on a Mac's case-insensitive disk isn't missing on Linux. Only a regular file is opened, which the handle says, so a named pipe can't hold Silico up as it held OCCT. An assembly will refer to part files by path too: one function walks both, with how far a path may lead its parameter, since a part may lie above its assembly's directory (docs/roadmap/m8-assembly.md, not merged).
- **`sha256`** is of the file's bytes as they are. The bytes hashed are the bytes sent to the worker.
- **`solid`** is which of the file's solids this is, from 1, in the order the reader gives them. An `import` makes one solid (D2) and consumes nothing.
- **The step's key** holds the hash, the solid, and the STEP worker's identity; nothing of the path. One read of a file serves every feature that imports from it.

| Where the file could live | |
|---|---|
| **A path and a hash** | Taken. The model is a function of the document and of bytes the document names |
| A path alone | The model would change when the file does, with nothing in the document to show it. FreeCAD's `Part::ImportStep` holds only a path, and neither notices the change nor says so |
| The hash alone, in a store beside the document | Exact, but nobody can tell what `parts/a3058f47….step` is |
| Inside the document | A B-rep in the document, which invariant 6 forbids, and no diff worth reading |

### When the file changes, or goes

The rebuild reads and hashes the file, off the UI thread, even when the cache holds the step. **A file that's missing or another's bytes is an error on the import, and what depends on it is blocked**, so a part whose file was never committed doesn't look right on its author's machine alone. The disk watch covers imported files as it does the document.

- The message gives both hashes. If the file with its line endings converted has the stored hash, it says that git's `autocrlf` did it and gives the line for `.gitattributes`; the converted bytes are never used. If the file is a Git LFS pointer, it says that.
- Going on takes a command, `replace_import`, never an edit made by the rebuild.

### Names

An imported element has no history, so its name is its number, tied to the file it's a number in: `m0000001.import.Face(a3058f47 12)`, the first digits of the hash and the element's place in the whole read. (The exact spelling is the design step's.)

- **Why the file is in the name.** One branch replaces the file and rewrites its references. Another adds a fillet on the old file's `Edge7`. Git merges the two cleanly, and `m0000001.import.Edge7` is now a different edge. With the file in the name, the fillet's reference breaks, with candidates.
- **Why the number counts the whole read:** `solid` changed from 1 to 2 must not find another solid's face 12.
- **What FreeCAD does:** the number alone (*Elements*).
- **The file's own names** can't do it. In 24 of NIST's 33 files the faces' names are empty or repeated, and what's left are numbers private to one exporter (`'1581|2095354149'`). They may order candidates.
- **A name worked out from the geometry** can't either. The same part from two systems matches on half its faces, and healing alone moves a face by 0.1 µm.
- **The reader is part of what a number means.** Healing adds edges, so an OCCT upgrade can renumber a file whose hash hasn't changed. The import's fingerprint therefore gains a digest of the read's ordered elements (kind, type, and measures, rounded as a fingerprint rounds), and a digest that differs is drift that only `replace_import`'s matching clears, never a plain save.

### Replacing the file

`replace_import` takes a file (the same path with new bytes, or another) and every import that reads the old one, or those listed, and in one undo step, all of them or none:

1. reads both, the old from the cache or from a file given as `from`; with neither, it says so and matches nothing. Which of the new file's solids each import becomes: the only one, where both files hold one; or the only one alike both ways, by volume, area, and centroid within 1 µm and by counts; or the one the request gives. Renumbering a file puts its solids in another order (*Numbers follow the file's order*), so `solid` alone doesn't say. An import with none refuses the whole call, listing the new file's solids by number, product name, and measures, and the pairs already found; names are shown, never matched on;
2. matches elements by two rules in turn: **the same element** (kind, type of surface or curve, area or length, and centroid within 1 µm); then, for faces, **the only face on the same surface in both files**. One candidate, both ways, or none. An edge or a vertex that the first rule doesn't find may be found as the only one between faces already matched;
3. rewrites each stored name that matched, however deep in another name, and leaves the rest as they are, to fail as `reference_broken` with candidates;
4. lists every name rewritten, by which rule, every one that wasn't, and every import of the old file it left alone, which fails if the file changed in place.

The tolerance is fixed and in the reply. SolidWorks does this as *Match faces and edges*, in *Edit Feature* on an imported body. Its 3D Interconnect can't update a STEP file at all.

### The worker

`silico-step-worker` gains a read beside its export: the file's bytes in, each solid's B-rep out, a fresh process for each read, as for each export. The kernel worker carries none of STEP's code.

- **Bytes, never a path.** The plain `STEPControl_Reader` reads a stream and opens nothing else. The worker needs no file access at all, which leaves room to take it away from it (*For the maintainer*).
- **Healing on,** every parameter set in code, nothing taken from an environment variable or a resource file, `read.step.tessellated` off so that triangles don't pose as a solid, and the code page fixed.
- **Checked between reading and transferring,** on OCCT's own entities: every real finite and no coordinate past a kilometre in the file's units, how many solids the assembly's occurrences come to, and no placement that scales or mirrors. The worker answers in data, and the core words the refusal.
- **Checked after:** each solid closed, valid by `BRepCheck_Analyzer`, of volume above 0, within a kilometre, its largest tolerance at most 1 mm (healing's own bound). These run in this worker, not the kernel's: both files that crashed OCCT crashed in the check too.
- **OCCT's signal handler stays off,** as in every worker, so a fault ends the process and isn't swallowed (*Hostile files*).
- **A crash or a hang** is `worker_crashed` or `worker_timeout` on the import, kept for the session, and changes nothing in the document.
- **Caps** on the file's size, its solids, and a solid's faces are measured by the worker's step and given by `version`.

### What comes in, and what's left out

- **A solid.** A file with none is refused, saying what it holds ("2 shells and 14 curves, and no solid"). A "solid" whose shell isn't closed fails its own feature.
- **Several solids:** a feature for each, added in one undo step, named from the file's products. An assembly's placements are applied; its tree isn't kept.
- **An invalid solid is refused,** `invalid_result`, as every feature's is. A boolean doesn't check its inputs (docs/ports/booleans.md, FreeCAD's `3f5a2ae6b8`), so nothing after the import would stop one.
- **Everything else** (loose shells, faces, curves, and points; triangles; colours, layers, dimensions, and tolerances) is left out, and the reply counts it.
- **Units** are the file's, converted to millimetres. A file whose solids have no length unit is refused, naming the entity. That's judged by the file's unit entities, never a unit's name: `nist_ctc_05_asme1_ap242-e1.stp` reports an empty name and reads right, in inches.

### Where Silico differs on purpose

| | FreeCAD 1.1.3 | Silico |
|---|---|---|
| The file | Read once and forgotten, or a path watched by nothing | A path and a hash, checked at every rebuild |
| Elements | A number | A number tied to its file |
| A new file | Import again, and redo what was built on it | `replace_import` |
| An invalid solid, an open one, triangles as a solid | In, with no word | Refused |
| A scaled or mirrored placement | In, unscaled and unmirrored | Refused |
| Loose faces, curves, points | Dropped with no word | Left out and counted |
| Files the file names | Opened, wherever they are | Never opened; the reply says it names some |
| No unit | Millimetres | Refused |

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

1. **A relative path and the whole SHA-256** (*In the document*). FORMAT.
2. **A missing or changed file is an error at every rebuild,** cached or not. Its code when the bytes differ, `io_failed` or `reference_broken` with the found hash as its candidate, is the design step's.
3. **Names carry the file's first digits and the number in the whole read.** FORMAT, and the next naming scheme. ARCHITECTURE.md says of names "No opaque hashes"; the digits are the start of a hash the feature states in full, but the maintainer should see it. The human-readable alternative is a count of the reads (`…Face(r3 12)`), which two branches can both raise to the same number.
4. **`replace_import`** by the two rules above, 1 µm, listed. A rebuild never matches. One call takes every import of a file, all or none, in one undo step; a solid is paired with the one alike or as the request says, never with the best match (Fable's follow-up of the same day).
5. **An invalid solid is refused.** Accepting one by an explicit field is a later, additive way back, once a census of vendors' files says it's needed: NIST's are clean test files.
6. **Healing on,** its parameters Silico's.
7. **One feature a solid,** `solid` counted from 1 in the read's order. FORMAT.
8. **What isn't a solid is left out and counted;** a file with no solid is refused. **So is one with no length unit:** none of the 44 real files lacks one, and millimetres would be a guess. A `unit` field that says it is a later, additive way back.
9. **`silico-step-worker` reads,** as *The worker* has it.
10. **The import's fingerprint pins the reader's numbering** by a digest (*Names*). FORMAT. Fable's lean, to be settled before the naming scheme freezes.

If macOS had read a file otherwise than Linux: numbers couldn't be names and the import would have stopped after its worker, with healing kept and OCCT patched.

## For the maintainer

- **Opening a document would run OCCT's STEP parser on bytes from its repository.** Today a cloned document runs no parser but Silico's own; the cache is sealed so that a stranger's shapes aren't taken. The read worker needs nothing but its socket, so it can be shut in (no files, no network) on each platform. Whether that must be there before the feature ships is his to say.
- **Repositories grow.** Every replaced STEP file stays in git's history. "No LFS" (invariant 6) was written of documents; NIST's files are 8 kB to 6 MB, and a vendor's assembly can be a hundred.
- **The `import` in the app copies the file beside the document,** never over a different one; an untitled document has no directory, so it's saved first.

## Experiments

All on 2026-12-24, on GitHub's hosted runners, from two temporary branches since deleted; the probe's source is in this note's pull request.

- **The reads:** `ubuntu-24.04` (x86-64) and `macos-15` (ARM), Silico's OCCT 7.9.3 by its recipe: 75 files, each read 6 times by the plain reader, 3 by the assembly-aware one, and once with healing off, each in a new process with its heap moved; 43 files renumbered and shuffled; 58 hostile reads, and stacks by gdb of the three that hung and the two that crashed; 2,100 damaged ones on Linux (300 on each of 7 files) and MACMUT on macOS.
- **FreeCAD 1.1.3** (OCCT 7.9.3) headless on the same Linux runner: `Part.read` and `Import.insert` of every file but the deepest assemblies, and `Part::ImportStep` through its file's change and loss.
- **Files:** NIST's 33 (`NIST-PMI-STEP-Files.zip`, the archive tests/corpus pins), 11 from FreeCAD's tree at `1.1.3`, and 31 made by the probe.

## Not verified

- **A file with no plane-angle unit:** what OCCT takes, and so what a cone's half-angle becomes. The worker's step says, and refuses it as one with no length unit if anything transferred reads an angle.
- **Vendors' files.** Every real file here is NIST's or FreeCAD's. How many from vendors' libraries are valid after healing, whole, and of one solid isn't known, and it decides how often rule 5 refuses.
- **Address-keyed maps in healing** (*The same bytes every time*) were exercised, not ruled out.
- **The assembly-aware reader's names** for each solid: that a product's name reaches the solid it's for, by the plain reader and `STEPConstruct`'s product links, is the commands' step to show.
- **Which CAD system** wrote each NIST file, beyond its header.
- **SolidWorks' *Match faces and edges*:** what it matches by isn't said in its help.
