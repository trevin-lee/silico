// Temporary, on a branch that's never merged: a boolean's own check of what it kept. OCCT has
// already cut every face of every solid into pieces; each piece lies wholly in another solid
// or wholly out of it, so one point of it says whether the result should have it.
#pragma once

#include <BOPAlgo_Builder.hxx>
#include <BOPTools_AlgoTools3D.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepBndLib.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <Bnd_Box.hxx>
#include <IntTools_Context.hxx>
#include <NCollection_List.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopTools_ListOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>

#include <chrono>
#include <memory>
#include <vector>

namespace probe {

struct Pieces {
  int pieces = 0; // every piece of every face of every solid
  int asked = 0;  // of those, near enough to another solid to classify a point of
  int wrong = 0;  // kept and shouldn't be, or left out and should be
  int unsure = 0; // no point found in it, or its point on a boundary that decides it
  int kept_wrong = 0;
  double seconds = 0;
};

// `op` is 'f' (fuse), 'k' (cut the tools from the arguments), or 'c' (common).
inline Pieces check_pieces(BRepAlgoAPI_BooleanOperation &maker,
                           const NCollection_List<TopoDS_Shape> &arguments,
                           const NCollection_List<TopoDS_Shape> &tools, char op) {
  Pieces c;
  const auto start = std::chrono::steady_clock::now();
  const double near = maker.FuzzyValue() + 1e-7;
  Handle(IntTools_Context) ctx = new IntTools_Context;
  TopTools_IndexedMapOfShape result;
  TopExp::MapShapes(maker.Shape(), TopAbs_FACE, result);
  const TopTools_DataMapOfShapeListOfShape &images = maker.Builder()->Images();
  std::vector<TopoDS_Shape> solids;
  for (const TopoDS_Shape &s : arguments) {
    solids.push_back(s);
  }
  const size_t base = solids.size();
  for (const TopoDS_Shape &s : tools) {
    solids.push_back(s);
  }
  std::vector<Bnd_Box> boxes(solids.size());
  std::vector<std::unique_ptr<BRepClass3d_SolidClassifier>> in(solids.size());
  for (size_t i = 0; i < solids.size(); ++i) {
    BRepBndLib::Add(solids[i], boxes[i], false);
  }
  for (size_t i = 0; i < solids.size(); ++i) {
    for (TopExp_Explorer e(solids[i], TopAbs_FACE); e.More(); e.Next()) {
      TopTools_ListOfShape pieces;
      if (images.IsBound(e.Current())) {
        pieces = images.Find(e.Current());
      } else {
        pieces.Append(e.Current());
      }
      for (const TopoDS_Shape &piece : pieces) {
        ++c.pieces;
        Bnd_Box own;
        BRepBndLib::Add(piece, own, false);
        gp_Pnt at;
        bool found = false, lost = false, boundary = false;
        int inside_tools = 0, inside_base = 0;
        for (size_t j = 0; j < solids.size() && !lost; ++j) {
          if (j == i || own.IsOut(boxes[j])) {
            continue;
          }
          if (!found) {
            ++c.asked;
            gp_Pnt2d uv;
            lost = BOPTools_AlgoTools3D::PointInFace(TopoDS::Face(piece), at, uv, ctx) != 0;
            found = !lost;
            if (lost) {
              break;
            }
          }
          if (!in[j]) {
            in[j] = std::make_unique<BRepClass3d_SolidClassifier>(solids[j]);
          }
          in[j]->Perform(at, near);
          const TopAbs_State state = in[j]->State();
          if (state == TopAbs_IN) {
            ++(j < base ? inside_base : inside_tools);
          } else if (state != TopAbs_OUT) {
            boundary = true;
          }
        }
        // Kept if it's outside every other solid (a fuse's, and a cut's base's), or inside the
        // base and outside the other tools (a cut's tool's), or inside the other (a common's).
        // A point on a boundary leaves it open unless another solid settles it.
        bool keep;
        bool settled = !lost && !boundary;
        if (op == 'f' || (op == 'k' && i < base)) {
          keep = inside_base + inside_tools == 0;
          settled = settled || (!lost && !keep);
        } else if (op == 'k') {
          keep = inside_base > 0 && inside_tools == 0;
          settled = settled || (!lost && inside_tools > 0);
        } else {
          keep = inside_base + inside_tools > 0;
        }
        if (!settled) {
          ++c.unsure;
          continue;
        }
        const bool kept = result.Contains(piece);
        if (keep != kept) {
          ++c.wrong;
          c.kept_wrong += kept ? 1 : 0;
        }
      }
    }
  }
  c.seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  return c;
}

inline Pieces check_pieces(BRepAlgoAPI_BooleanOperation &maker, const TopoDS_Shape &a,
                           const TopoDS_Shape &b, char op) {
  NCollection_List<TopoDS_Shape> arguments, tools;
  arguments.Append(a);
  tools.Append(b);
  return check_pieces(maker, arguments, tools, op);
}

// The volume the arguments and the tools share, by the middles of an `n`-sided grid's cells
// over the box they share: rough, and nothing of the boolean's.
inline double grid_overlap(const NCollection_List<TopoDS_Shape> &arguments,
                           const NCollection_List<TopoDS_Shape> &tools, int n) {
  const NCollection_List<TopoDS_Shape> *lists[2] = {&arguments, &tools};
  double low[2][3], high[2][3];
  std::vector<std::unique_ptr<BRepClass3d_SolidClassifier>> in[2];
  for (int k = 0; k < 2; ++k) {
    Bnd_Box box;
    for (const TopoDS_Shape &s : *lists[k]) {
      BRepBndLib::Add(s, box, false);
      in[k].push_back(std::make_unique<BRepClass3d_SolidClassifier>(s));
    }
    if (box.IsVoid()) {
      return 0;
    }
    box.Get(low[k][0], low[k][1], low[k][2], high[k][0], high[k][1], high[k][2]);
  }
  double from[3], step[3], cell = 1;
  for (int d = 0; d < 3; ++d) {
    from[d] = low[0][d] > low[1][d] ? low[0][d] : low[1][d];
    const double to = high[0][d] < high[1][d] ? high[0][d] : high[1][d];
    if (to <= from[d]) {
      return 0;
    }
    step[d] = (to - from[d]) / n;
    cell *= step[d];
  }
  long hits = 0;
  for (int x = 0; x < n; ++x) {
    for (int y = 0; y < n; ++y) {
      for (int z = 0; z < n; ++z) {
        const gp_Pnt at(from[0] + (x + 0.5) * step[0], from[1] + (y + 0.5) * step[1],
                        from[2] + (z + 0.5) * step[2]);
        bool both = true;
        for (int k = 0; k < 2 && both; ++k) {
          bool any = false;
          for (auto &c : in[k]) {
            c->Perform(at, 1e-7);
            if (c->State() == TopAbs_IN) {
              any = true;
              break;
            }
          }
          both = any;
        }
        hits += both ? 1 : 0;
      }
    }
  }
  return hits * cell;
}

} // namespace probe
