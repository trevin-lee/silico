# STEP import

A STEP file (ISO 10303-21) read as solids the timeline can build on: ARCHITECTURE.md's `import` feature, "**Imported geometry** is an `import` feature that references a STEP file committed next to the document". This note says how FreeCAD 1.1.3 imports STEP, what OCCT's reader does with good, odd, and hostile files, measured on both checked platforms, and how the feature fits Silico. The writer's half is docs/ports/step-export.md. The steps that build it, and those for the bodies it brings (section *Bodies*), are docs/roadmap/import-and-bodies.md's.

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

DETERMINISM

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

### The same part, exported again

| From, to | Faces | With the same number, to 1 µm | Found by type, area, and centroid, to 1 nm | to 1 µm |
|---|---|---|---|---|
| `ctc_01` ap203, rd; `ctc_03` ap203, rc | 139; 139 | all | all | all |
| `ftc_08` rc, `stc_08` ap242 | 270 | all | 253 | all |
| `ctc_05` ap203, ap242 | 156 | 152 | 134 | 152 |
| `ftc_07` ap242, `stc_07` ap242 | 304 | 294 | 234 | 294 |
| `ftc_09` rd, ap242 | 158 | 1 | 71 | 76 |
| `ftc_10` rb, ap242 (faces split otherwise) | 214, 264 | 0 | 140 | 164 |
| `ctc_04` ap203, rd (faces split otherwise) | 405, 517 | 0 | 266 | 288 |
| `ftc_06` rd, `stc_06` ap242 (turned to another frame) | 144 | 0 | 0 | 0 |

Nothing was ever matched to two faces. The pairs above the line of `ftc_09` come from one CAD system each, as their numbers show; the ones from it down don't, and there a match finds half the faces, or none.

For a design that changed, a plate of 8 faces with two holes, written by OCCT:

| Change | Found as the same face | Found as the only face on the same surface | Not found |
|---|---|---|---|
| A hole moved | 5 | 2 more: the top and the bottom, whose centroids moved with the hole | the moved hole's wall |
| The plate made longer | 3 | 4 more | the end that moved |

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
| A coordinate of `NAN`, `INF`, or `1.E999` | HANGS |
| A coordinate of `1.E15` | **"Valid", 6000 mm³, with a vertex tolerance of 1e15 mm** |
| `.EXA.` for the unit's prefix | "Valid", 6e66 mm³ |
| An assembly that holds a box twice, that one twice, and so on, *n* deep, in 33 kB | n = 16: 65,536 solids in 0.8 s; 20: 1,048,576 in 9.4 s; 24: not done in 30 s. OCCT's **writer** ran past 600 s on 24 |
| External references, through the assembly-aware reader | It opened a file above the document's directory, one at an absolute path, `/dev/zero`, and `/etc/passwd` (refused as no STEP), and waited forever on a named pipe |
| The same, through the plain reader | None opened |

And 2,100 files damaged at random (bytes, numbers, references, and types, on 7 real files): 1,069 still gave valid solids, 931 gave none or weren't read, 98 gave an invalid or open one, and two made a surface that OCCT threw on when asked its area. CRASHES None was still running at 20 s; the slowest took 12.3 s.

**"Valid" isn't enough.** `BRepCheck_Analyzer` passes a solid whose vertex has a tolerance of 1e15 mm, and one 3e22 mm long. Silico's own limits (a kilometre; a largest tolerance) have to be checked too. And half the damaged files still make a valid solid, so what protects a document from a damaged file is the hash, not the reader.
