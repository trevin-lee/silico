# FreeCAD source map

Where to find FreeCAD's implementation of each Silico subsystem. Paths are relative to `~/Git/FreeCAD/`, the maintainer's clone of FreeCAD (a fork, kept outside this repository), which has full history. Baseline commit: `876271d660` (2026-10-04).

FreeCAD keeps tests in two places. Python tests are in `src/Mod/<Module>/<Module>Tests/` and C++ tests are in `tests/src/Mod/<Module>/`.

| Silico subsystem | FreeCAD code | Notes |
|---|---|---|
| Topological naming | `src/App/ElementMap.*`, `src/App/MappedName.*`, `src/App/MappedElement.*`, `src/App/StringHasher.*`, `src/Mod/Part/App/TopoShapeExpansion.cpp`, `src/Mod/Part/App/TopoShapeOpCode.h`, `src/Mod/Part/App/TopoShapeMapper.*` | `TopoShapeExpansion.cpp` builds names from OCCT history. This is the most important file to study. |
| Shape wrapper and cache | `src/Mod/Part/App/TopoShape.*`, `src/Mod/Part/App/TopoShapeCache.*` | |
| Document, objects, properties | `src/App/Document.*`, `src/App/DocumentObject.*`, `src/App/PropertyStandard.*`, `src/App/PropertyLinks.*`, `src/App/PropertyUnits.*` | Recompute and dependency graph logic live in `Document.cpp`. |
| Transactions and undo | `src/App/Transactions.*`, `src/App/TransactionalObject.*`, `src/App/AutoTransaction.*` | |
| Expressions | `src/App/Expression.*`, `src/App/ExpressionParser.h`, `src/App/Expression.y`, `src/App/PropertyExpressionEngine.*` | |
| Units and quantities | `src/Base/Unit.*`, `src/Base/Quantity.*`, `src/Base/UnitsSchema*` | |
| Spreadsheet parameters | `src/Mod/Spreadsheet/App/Sheet.cpp`, `Cell.cpp`, `PropertySheet.cpp` | |
| Sketch object and solving | `src/Mod/Sketcher/App/SketchObject.cpp` (recompute, the shape, restore), `SketchObjectConstraints.cpp` (solve, constraint edits), `SketchObjectGeometry.cpp`, `SketchObjectExternal.cpp`, `SketchObjectOperations.cpp` (editing tools), `Sketch.cpp`, `Constraint.cpp`, `SketchAnalysis.cpp` | On main, `SketchObject.cpp` was split into these in 2026; 1.1.3, the oracle's, has one `SketchObject.cpp`. They hold most of the edge cases. docs/ports/sketcher.md; editing (add, delete, split, trim, extend, merging ends): docs/ports/sketch-edit.md |
| Sketch tools' inferred relations | `src/Mod/Sketcher/Gui/DrawSketchHandler.cpp`, `DrawSketchDefaultHandler.h`, `Utils.cpp`, `DrawSketchHandler*.h` | Which inferred relations a drawing tool leaves out as the sketch already implies them: docs/ports/sketch-tools.md |
| Sketch solver (link, don't port) | `src/Mod/Sketcher/App/planegcs/` | |
| Sketch-to-face conversion | `src/Mod/Part/App/FaceMaker*.cpp` | Handles nested profiles, holes, and islands. |
| Attachment (sketch planes, datums) | `src/Mod/Part/App/Attacher.*` | |
| Feature-based modeling | `src/Mod/PartDesign/App/Feature*.cpp` | Pad, Pocket, Revolution, Groove, Fillet, Chamfer, Draft, Thickness, Hole, Loft, Pipe, Helix, patterns, Boolean |
| Primitives and booleans | `src/Mod/Part/App/PrimitiveFeature.*`, `FeaturePartBox.*`, `FeaturePartBoolean.*`, `FeaturePartFuse.*`, `FeaturePartCut.*`, `FeaturePartCommon.*` | Silico merges Part and PartDesign into one timeline, so check both modules for every feature. |
| Assembly | `src/Mod/Assembly/App/AssemblyObject.cpp`, `AssemblyUtils.cpp`, `AssemblyLink.cpp`, `src/Mod/Assembly/JointObject.py`, `UtilsAssembly.py` | Joint logic is partly in Python, and where a joint sits is all of it (`findPlacement`). The study is docs/ports/assembly.md. |
| Assembly solver (link, don't port) | `src/3rdParty/OndselSolver/` | A submodule: read it from github.com/FreeCAD/OndselSolver at the commit 1.1.3 pins (`30e9b64e`). |
| Measure and mass properties | `src/Mod/Measure/App/` | |
| Simulation (FEM, with CalculiX) | `src/Mod/Fem/femsolver/calculix/` (the deck), `src/Mod/Fem/femmesh/meshtools.py`, `meshsetsgetter.py` (faces to nodes, loads), `src/Mod/Fem/feminout/importCcxFrdResults.py`, `importCcxDatResults.py` (results), `src/Mod/Fem/femtools/ccxtools.py`, `checksanalysis.py`, `src/Mod/Fem/App/FemMesh.cpp` | Mostly Python. Two ways to run ccx share one deck writer. docs/ports/fem.md |
| STEP import and export | `src/Mod/Import/App/ReaderStep.*`, `WriterStep.*`, `ImportOCAF2.*`, `ExportOCAF2.*` | The `*2` versions are the current implementations. |
| FreeCAD file import (`.FCStd`) | `src/App/Document.cpp` (Save, Restore), `src/App/PropertyLinks.cpp`, `src/Mod/Part/App/PropertyTopoShape.cpp`, `src/Mod/Part/App/TopoShape.cpp`, `src/App/ElementMap.cpp`, `src/App/StringHasher.cpp`, `src/App/ComplexGeoData.cpp`, `src/App/PropertyGeo.cpp`, `src/App/DocumentObject.cpp`, `src/App/GeoFeature.cpp` | A zip of `Document.xml`, each feature's stored shape (text B-rep, or binary if saved so), and its element map; references keep their plain name (`Edge1`) beside the element-map name. See docs/roadmap/freecad-import.md. |
| STL and 3MF export | `src/Mod/Mesh/App/Core/MeshIO.*`, `src/Mod/MeshPart/App/Mesher.*` | |

## Mining the history

```bash
git -C ~/Git/FreeCAD log --oneline --follow -- <file>                       # history of a file
git -C ~/Git/FreeCAD log --oneline -i --grep='crash\|segfault\|hang' -- <file>  # bug fixes
git -C ~/Git/FreeCAD log --oneline -S'<symbol>'                             # when a symbol or condition was added
git -C ~/Git/FreeCAD show <hash>                                            # read a fix
```

## Running FreeCAD headless

```bash
.pixi/envs/oracle/bin/freecadcmd /tmp/script.py   # pixi run install-oracle, if it's missing
```

This is the FreeCAD the oracle tests use: 1.1.3, on OCCT 7.9.3, the release Silico pins. A FreeCAD app installed separately may link another OCCT release (the FreeCAD app in `/Applications` on the maintainer's Mac links 7.8.1), so a comparison with it can differ for OCCT's reasons.
