// Temporary, on a branch that's never merged: a boolean's own check of what it kept. OCCT has
// already cut every face of both solids into pieces; each piece lies wholly in the other
// solid or wholly out of it, so one point of it says whether the result should have it.
#pragma once

#include <BOPAlgo_Builder.hxx>
#include <BOPTools_AlgoTools3D.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepBndLib.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <Bnd_Box.hxx>
#include <IntTools_Context.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopTools_ListOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>

#include <chrono>

namespace probe {

struct Pieces {
  int pieces = 0; // every piece of every face of both solids
  int asked = 0;  // of those, near enough to the other solid to classify a point of
  int wrong = 0;  // kept and shouldn't be, or left out and should be
  int unsure = 0; // no point found in it, or its point on the other solid's boundary
  int kept_wrong = 0;
  double seconds = 0;
};

// `op` is 'f' (fuse), 'k' (cut b from a), or 'c' (common).
inline Pieces check_pieces(BRepAlgoAPI_BooleanOperation &maker, const TopoDS_Shape &a,
                           const TopoDS_Shape &b, char op) {
  Pieces c;
  const auto start = std::chrono::steady_clock::now();
  const double near = maker.FuzzyValue() + 1e-7;
  Handle(IntTools_Context) ctx = new IntTools_Context;
  TopTools_IndexedMapOfShape result;
  TopExp::MapShapes(maker.Shape(), TopAbs_FACE, result);
  const TopTools_DataMapOfShapeListOfShape &images = maker.Builder()->Images();
  const TopoDS_Shape *solid[2] = {&a, &b};
  for (int i = 0; i < 2; ++i) {
    Bnd_Box around;
    BRepBndLib::Add(*solid[1 - i], around, false);
    BRepClass3d_SolidClassifier other(*solid[1 - i]);
    for (TopExp_Explorer e(*solid[i], TopAbs_FACE); e.More(); e.Next()) {
      TopTools_ListOfShape pieces;
      if (images.IsBound(e.Current())) {
        pieces = images.Find(e.Current());
      } else {
        pieces.Append(e.Current());
      }
      for (const TopoDS_Shape &piece : pieces) {
        ++c.pieces;
        TopAbs_State state = TopAbs_OUT;
        Bnd_Box own;
        BRepBndLib::Add(piece, own, false);
        if (!own.IsOut(around)) {
          ++c.asked;
          gp_Pnt at;
          gp_Pnt2d uv;
          if (BOPTools_AlgoTools3D::PointInFace(TopoDS::Face(piece), at, uv, ctx) != 0) {
            ++c.unsure;
            continue;
          }
          other.Perform(at, near);
          state = other.State();
        }
        if (state != TopAbs_IN && state != TopAbs_OUT) {
          ++c.unsure;
          continue;
        }
        const TopAbs_State keep = op == 'f' || (op == 'k' && i == 0) ? TopAbs_OUT : TopAbs_IN;
        const bool kept = result.Contains(piece);
        if ((state == keep) != kept) {
          ++c.wrong;
          c.kept_wrong += kept;
        }
      }
    }
  }
  c.seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  return c;
}

} // namespace probe
