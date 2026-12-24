// How the kernel sets up a boolean (docs/ports/booleans.md): FreeCAD 1.1.3's automatic fuzzy
// value, the inputs left as they were, one thread. The bridge's booleans and the stress
// test's helices (tests/determinism/stress.cpp) both set theirs up here, so the stress test
// proves the kernel's own recipe.
//
// Header only, so the stress harness compiles it without the bridge. It calls no platform
// math function but the exact one, sqrt.

#pragma once

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepBndLib.hxx>
#include <Bnd_Box.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <TopoDS_Shape.hxx>

#include <cmath>
#include <cstdlib>
#include <cstring>

namespace silico_boolean {

// FreeCAD 1.1.3's `BooleanFuzzy` preference, its default (AppPart.cpp): a boolean's fuzzy
// value is this many times Precision::Confusion() for each millimetre of its box's diagonal.
constexpr double BooleanFuzzy = 10.0;

// Gives `maker` its arguments and tools, and FreeCAD 1.1.3's automatic fuzzy value
// (FCBRepAlgoAPIHelper::setAutoFuzzy): 1e-6 of the diagonal of the box round every
// argument and tool, in list order, without triangulation, so the box is the geometry's
// alone. Non-destructive, so history reports changed elements as modified; single-threaded,
// so the result is deterministic. The caller builds it.
inline void set_up(BRepAlgoAPI_BooleanOperation &maker,
                   const NCollection_List<TopoDS_Shape> &arguments,
                   const NCollection_List<TopoDS_Shape> &tools) {
  maker.SetArguments(arguments);
  maker.SetTools(tools);
  Bnd_Box box;
  for (const NCollection_List<TopoDS_Shape> *list : {&arguments, &tools}) {
    for (const TopoDS_Shape &shape : *list) {
      BRepBndLib::Add(shape, box, false);
    }
  }
  const char *probe = std::getenv("SILICO_PROBE");
  const bool none = probe != nullptr && std::strstr(probe, "none") != nullptr;
  maker.SetFuzzyValue(none ? 0.0
                           : BooleanFuzzy * std::sqrt(box.SquareExtent()) * Precision::Confusion());
  maker.SetNonDestructive(true);
  maker.SetRunParallel(false);
}

} // namespace silico_boolean
