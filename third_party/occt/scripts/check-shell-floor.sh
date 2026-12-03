#!/usr/bin/env bash
# Fails unless OCCT shells away a blind hole's floor as a valid solid of the right volume, the
# same bytes on every fresh copy of the input (docs/ports/shell.md, section 0). Patch 0001's
# fixed order of the arc join's faces made this invalid every time, until patch 0006 (OCCT PR
# #1718) oriented a cap's pieces against the offset faces; stock OCCT fails it about one copy
# in ten, by memory address.
# Usage: check-shell-floor.sh [OCCT lib dir searched first]
# Reads the recipe from $SILICO_RECIPE (default: the installed recipe.env).
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)
occt=$root/target/occt/install
# shellcheck disable=SC1090
. "${SILICO_RECIPE:-$root/target/occt/recipe.env}"
first=${1:-$occt/lib}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cat > "$tmp/floor.cpp" <<'CPP'
// The reproducer posted on OCCT PR #1600 (issuecomment-6161368612), at FreeCAD's tolerance:
// a 57.5 x 40 x 27.5 block with two blind holes of radius 0.75, 40 deep along x (their
// floors at x = 11.25), shelled 1.95 inward with the arc join, on 100 fresh copies each.
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BinTools.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ListOfShape.hxx>
#include <cmath>
#include <cstdio>
#include <sstream>
#include <string>
#include <vector>

static const double kPi = 3.14159265358979323846;

int main()
{
  TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-28.75, -20, 0), 57.5, 40, 27.5).Shape();
  for (const gp_Pnt& yz : {gp_Pnt(0, 5, 16.25), gp_Pnt(0, 10, 21.25)})
  {
    const gp_Ax2 axis(gp_Pnt(-28.75, yz.Y(), yz.Z()), gp::DX());
    block = BRepAlgoAPI_Cut(block, BRepPrimAPI_MakeCylinder(axis, 0.75, 40).Shape()).Shape();
  }
  const gp_Pnt floor1(11.25, 5, 16.25), floor2(11.25, 10, 21.25), top(0, 0, 27.5);
  struct Case
  {
    const char*         what;
    std::vector<gp_Pnt> removed;
    double              volume;
  };
  // By hand (docs/ports/shell.md, section 0): the shell is the block (63,250) less its
  // cavity, the block shrunk by 1.95 on each side kept (53.6 x 36.1 x 23.6, or 25.55 tall with
  // the top removed), less each hole, but for what lies within 1.95 of a hole inside the
  // cavity, 38.05 long: where the floor is removed, an annulus from r 0.75 to 2.7, ending flat
  // at the floor; where it's kept, a cylinder r 2.7, its end rounded by Pappus (a quarter disc
  // r 1.95 swept round r 0.75), less the hole. For hole 2's floor that's
  // 63,250 - 45,665.056 + 277.3845 pi + 6.040125 pi + 1.4259375 pi^2 + 255.981375 pi
  //   - 22.5 pi - 1.096875 pi.
  const Case cases[] = {
    {"the floor of hole 2",
     {floor2},
     17584.944 + 515.809125 * kPi + 1.4259375 * kPi * kPi},
    // Every removed face a cap the offset faces extend: no cap trimmed inside its boundary.
    {"both floors", {floor1, floor2}, 17584.944 + 509.769 * kPi},
    // Inside out with 0001's order alone, and OCCT's check passed it.
    {"both floors and the top",
     {floor1, floor2, top},
     63250.0 - 53.6 * 36.1 * 25.55 + 2 * kPi * (2.7 * 2.7 - 0.75 * 0.75) * 38.05
       - 2 * kPi * 0.5625 * 1.95},
  };
  int failed = 0;
  for (const Case& c : cases)
  {
    std::string first;
    for (int copy = 0; copy < 100; ++copy)
    {
      // A new copy gives the shapes new addresses.
      const TopoDS_Shape   shape = BRepBuilderAPI_Copy(block, false).Shape();
      TopTools_ListOfShape remove;
      for (TopExp_Explorer e(shape, TopAbs_FACE); e.More(); e.Next())
      {
        GProp_GProps g;
        BRepGProp::SurfaceProperties(e.Current(), g);
        for (const gp_Pnt& p : c.removed)
        {
          if (g.CentreOfMass().Distance(p) < 1e-3)
          {
            remove.Append(e.Current());
          }
        }
      }
      if (remove.Extent() != static_cast<int>(c.removed.size()))
      {
        std::fprintf(stderr, "%s: found %d of the faces to remove\n", c.what, remove.Extent());
        return 1;
      }
      BRepOffsetAPI_MakeThickSolid maker;
      maker.MakeThickSolidByJoin(shape, remove, -1.95, 1e-7, BRepOffset_Skin, false, false,
                                 GeomAbs_Arc);
      if (!maker.IsDone())
      {
        std::fprintf(stderr, "%s, copy %d: not done\n", c.what, copy);
        ++failed;
        break;
      }
      GProp_GProps g;
      BRepGProp::VolumeProperties(maker.Shape(), g);
      const bool valid = BRepCheck_Analyzer(maker.Shape()).IsValid();
      int        solids = 0;
      for (TopExp_Explorer e(maker.Shape(), TopAbs_SOLID); e.More(); e.Next())
      {
        ++solids;
      }
      // Written so a volume that isn't a number fails too.
      const bool by_hand = std::fabs(g.Mass() - c.volume) <= 1e-6;
      if (!valid || solids != 1 || !by_hand)
      {
        std::fprintf(stderr, "%s, copy %d: %s, %d solids, volume %.9f, by hand %.9f\n", c.what,
                     copy, valid ? "valid" : "invalid", solids, g.Mass(), c.volume);
        ++failed;
        break;
      }
      std::ostringstream dump;
      BinTools::Write(maker.Shape(), dump);
      if (copy == 0)
      {
        first = dump.str();
      }
      else if (dump.str() != first)
      {
        std::fprintf(stderr, "%s, copy %d: other bytes than copy 0's\n", c.what, copy);
        ++failed;
        break;
      }
    }
  }
  return failed == 0 ? 0 : 1;
}
CPP
libs=(-L"$first" -Wl,-rpath,"$first")
[ "$first" = "$occt/lib" ] || libs+=(-L"$occt/lib" -Wl,-rpath,"$occt/lib")
# shellcheck disable=SC2086
"$SILICO_CXX" -std=c++17 -O2 $SILICO_CXXFLAGS $SILICO_LDFLAGS -I"$occt/include/opencascade" \
  "$tmp/floor.cpp" "$SILICO_LIBM_SHIM" -o "$tmp/floor" "${libs[@]}" \
  -lTKOffset -lTKBO -lTKPrim -lTKTopAlgo -lTKBRep -lTKGeomAlgo -lTKGeomBase -lTKG3d -lTKG2d \
  -lTKMath -lTKernel \
  -Wl,-rpath,"$(dirname "$(dirname "$SILICO_CXX")")/lib"
if ! "$tmp/floor"; then
  echo "FAIL: OCCT shells away a blind hole's floor wrongly (patch 0006 missing?)" >&2
  exit 1
fi
echo "OK: OCCT shells away a blind hole's floor as a valid solid, by hand, on 100 copies each"
