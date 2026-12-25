// A solid's faces that Gmsh can't mesh as they are, cut for it (docs/design/simulation.md, 5.3).
//
// - A face that's a torus all the way round both ways. Gmsh starts a face from its edges, and one
//   like that has only the two circles where the torus's own coordinates begin, each on both sides
//   of it: most, Gmsh refuses. So each is given two circles more, half way round from those, and is
//   cut along them into four. (OCCT's own ShapeUpgrade_ShapeDivideClosed cuts a torus into a copy
//   it then finds invalid.)
// - A wall that goes all the way round to a sharp point, as a cone's does. Laid flat, the wall
//   takes less than a turn round the point, and an even triangle takes 60° of what there is. Where
//   there's room for two, those two have the same three corners, and the skin is folded there. It's
//   the same at every size, since a point is. So the wall is cut near the point, by one circle
//   across and along its own lines from the point to that, into four parts round the point and the
//   rest.
//
// OCCT's general fuse cuts each such face by itself, and its pieces take its place in its shell.
// Nothing else of the solid is touched: a wall is left whole where the cut near its point would cut
// an edge it shares with another face. Any other cut that doesn't come out in the parts it should is
// said, and the solid isn't meshed. Which faces are cut is read from the shape alone, and what each
// piece was a piece of is OCCT's own answer, so a mesh of the copy is told as a mesh of the solid.
//
// Header only, so the mesh worker and the library's tests each compile it.

#pragma once

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BuilderAlgo.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_Line.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_DataMapOfShapeInteger.hxx>
#include <TopTools_IndexedDataMapOfShapeListOfShape.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopTools_ListOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <map>
#include <optional>
#include <tuple>
#include <vector>

namespace silico {

// The solid with those faces cut; and for each face and edge of it, the number of the solid's own
// it is or is a piece of, as TopExp::MapShapes numbers them. An edge a cut made has none.
struct Cut {
  TopoDS_Shape shape;
  TopTools_DataMapOfShapeInteger faces;
  TopTools_DataMapOfShapeInteger edges;
  // The faces OCCT couldn't cut as they should be. If there are any, the shape is the solid as it
  // was.
  std::vector<uint32_t> uncut;
};

// The two circles across a whole torus, half way round from its own, as four arcs between where
// they cross those and each other; none for any other face.
inline TopTools_ListOfShape across_torus(const TopoDS_Face &face) {
  if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Torus) {
    return {};
  }
  double u1, u2, v1, v2;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  const double round = 2 * M_PI - 1e-6;
  if (u2 - u1 < round || v2 - v1 < round) {
    return {};
  }
  const double u = (u1 + u2) / 2, v = (v1 + v2) / 2;
  const Handle(Geom_Surface) torus = BRep_Tool::Surface(face);
  const Handle(Geom_Curve) tube = torus->UIso(u), ring = torus->VIso(v);
  const std::tuple<Handle(Geom_Curve), double, double> halves[] = {
      {tube, v1, v}, {tube, v, v2}, {ring, u1, u}, {ring, u, u2}};
  TopTools_ListOfShape arcs;
  for (const auto &[circle, from, to] : halves) {
    arcs.Append(BRepBuilderAPI_MakeEdge(circle, from, to).Edge());
  }
  return arcs;
}

// ---- A wall round a sharp point -----------------------------------------------------------

// A point a face goes all the way round, by the face's own two coordinates: the wall is at the
// point where the second is `at`, all the way from `from` to `to` of the first, where it closes
// on itself along an edge that runs from the point to `far`.
struct Tip {
  double from, to, at, far;
};

// How many parts a wall is cut into round one point: this many arcs, and as many lines but one,
// since where the wall closes on itself is a line too.
constexpr int PartsRound = 4;

// The points `face`, one of a solid's or a piece of one, goes all the way round and no other face
// has (`joins`, each of the solid's vertices and the faces it's on).
inline std::vector<Tip> tips_of(const TopoDS_Face &face,
                                const TopTools_IndexedDataMapOfShapeListOfShape &joins) {
  const auto same = [](double a, double b) { return std::abs(a - b) < 1e-9; };
  std::vector<Tip> tips;
  for (TopExp_Explorer at(face, TopAbs_EDGE); at.More(); at.Next()) {
    const TopoDS_Edge &point = TopoDS::Edge(at.Current());
    if (!BRep_Tool::Degenerated(point)) {
      continue;
    }
    const TopoDS_Vertex vertex = TopExp::FirstVertex(point);
    if (!joins.Contains(vertex) || joins.FindFromKey(vertex).Extent() != 1) {
      continue;
    }
    gp_Pnt2d a, b;
    BRep_Tool::UVPoints(point, face, a, b);
    for (TopExp_Explorer other(face, TopAbs_EDGE); other.More(); other.Next()) {
      const TopoDS_Edge seam = TopoDS::Edge(other.Current().Oriented(TopAbs_FORWARD));
      if (BRep_Tool::Degenerated(seam) || !BRep_Tool::IsClosed(seam, face) ||
          !(TopExp::FirstVertex(seam).IsSame(vertex) || TopExp::LastVertex(seam).IsSame(vertex))) {
        continue;
      }
      // Its two sides: where the face begins and where it ends, a line of the face's own on both.
      gp_Pnt2d c, d, e, f;
      BRep_Tool::UVPoints(seam, face, c, d);
      BRep_Tool::UVPoints(TopoDS::Edge(seam.Reversed()), face, e, f);
      const auto [from, to] = std::minmax({a.X(), b.X()});
      const auto [first, last] = std::minmax({c.X(), e.X()});
      if (same(a.Y(), b.Y()) && same(c.X(), d.X()) && same(e.X(), f.X()) && same(from, first) &&
          same(to, last) && (same(c.Y(), a.Y()) || same(d.Y(), a.Y()))) {
        tips.push_back({from, to, a.Y(), same(c.Y(), a.Y()) ? d.Y() : c.Y()});
        break;
      }
    }
  }
  return tips;
}

// How many steps a wall's angle round its point, and its way round, are added up in.
constexpr int StepsRound = 360;

// The angle a wall takes round its point, laid flat, in radians: how far the direction it leaves
// the point in turns, all the way round. A cone's is a whole turn times the sine of half its angle,
// and a wall of any other shape is a cone where it's near enough to its point, so its directions
// there, which are its surface's own slopes, say it for them all. A whole turn, which is a smooth
// face's, where a slope is none. Square roots alone, of slopes OCCT works out on Silico's libm, so
// it's the same number on every platform.
inline double angle_round(const Geom_Surface &surface, const Tip &tip) {
  double angle = 0;
  gp_Vec before;
  for (int step = 0; step <= StepsRound; step++) {
    const double along = tip.from + (tip.to - tip.from) * step / StepsRound;
    gp_Pnt at;
    gp_Vec round, out;
    surface.D1(along, tip.at, at, round, out);
    const double length = out.Magnitude();
    if (length < 1e-12) {
      return 2 * M_PI;
    }
    out /= length;
    if (step > 0) {
      angle += (out - before).Magnitude();
    }
    before = out;
  }
  return angle;
}

// How long the way round a wall is where its second coordinate is `at`.
inline double way_round(const Geom_Surface &surface, const Tip &tip, double at) {
  double length = 0;
  gp_Pnt before = surface.Value(tip.from, at);
  for (int step = 1; step <= StepsRound; step++) {
    const double along = tip.from + (tip.to - tip.from) * step / StepsRound;
    const gp_Pnt next = surface.Value(along, at);
    length += next.Distance(before);
    before = next;
  }
  return length;
}

// The angle under which a wall is cut: four even triangles' worth. Gmsh puts its first two nodes
// beside the line where a wall closes on itself 60° in from it, one from either side, so what's
// left between them is the angle less 120°; and it puts no two nodes nearer than half their size,
// 29° apart. So under about 150° the second is mostly left out, and up to 180° it sometimes is. The
// study has how often (docs/study/simulation-mesher.md, section 4).
constexpr double SharpAngle = 4 * M_PI / 3;

// What cuts `face` near `tip`: the circle across it where it's `round` long, or half way to its far
// end if that's nearer the point, in four; and three of its own lines from the point to that.
inline TopTools_ListOfShape round_point(const TopoDS_Face &face, const Tip &tip, double round) {
  TopLoc_Location placed;
  const Handle(Geom_Surface) own = BRep_Tool::Surface(face, placed);
  const Handle(Geom_Surface) surface = BRep_Tool::Surface(face);
  double in = tip.at, out = (tip.at + tip.far) / 2;
  if (way_round(*surface, tip, out) > round) {
    for (int half = 0; half < 50; half++) {
      const double middle = (in + out) / 2;
      (way_round(*surface, tip, middle) < round ? in : out) = middle;
    }
  }
  // Each with its place on the face, which OCCT can't work out at the point, where every line is.
  TopTools_ListOfShape cuts;
  const auto cut = [&](const Handle(Geom_Curve) &curve, double from, double to,
                       const gp_Pnt2d &zero, const gp_Dir2d &way) {
    const auto [low, high] = std::minmax({from, to});
    const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(curve, low, high).Edge();
    const Handle(Geom2d_Curve) line = new Geom2d_Line(zero, way);
    BRep_Builder().UpdateEdge(edge, line, own, placed, BRep_Tool::Tolerance(edge));
    cuts.Append(edge);
  };
  const Handle(Geom_Curve) circle = surface->VIso(out);
  const auto turned = [&](int part) {
    return tip.from + (tip.to - tip.from) * part / PartsRound;
  };
  for (int part = 0; part < PartsRound; part++) {
    cut(circle, turned(part), turned(part + 1), gp_Pnt2d(0, out), gp_Dir2d(1, 0));
    if (part > 0) {
      const double at = turned(part);
      cut(surface->UIso(at), tip.at, out, gp_Pnt2d(at, 0), gp_Dir2d(0, 1));
    }
  }
  return cuts;
}

// ---- The solid ----------------------------------------------------------------------------

// `shape` again, each part of it as it was but for the faces cut, whose pieces are where they were.
inline TopoDS_Shape pieced(const TopoDS_Shape &shape, const TopTools_IndexedMapOfShape &faces,
                           const std::map<int, TopTools_ListOfShape> &pieces) {
  const BRep_Builder builder;
  TopoDS_Shape out = shape.EmptyCopied();
  for (TopoDS_Iterator part(shape); part.More(); part.Next()) {
    const TopoDS_Shape &was = part.Value();
    if (was.ShapeType() < TopAbs_FACE) {
      builder.Add(out, pieced(was, faces, pieces));
      continue;
    }
    const auto cut = pieces.find(faces.FindIndex(was));
    if (cut == pieces.end()) {
      builder.Add(out, was);
      continue;
    }
    for (const TopoDS_Shape &piece : cut->second) {
      builder.Add(out, piece.Oriented(was.Orientation()));
    }
  }
  out.Closed(shape.Closed());
  return out;
}

// What became of a face that was to be cut.
enum class Cutting {
  Done,
  // It would have cut an edge that's another face's too.
  Shared,
  // OCCT failed, or gave other pieces than it should.
  Failed,
};

// `face` cut by `cuts` into `into` pieces, and what each of its edges came to in `cut`.
inline Cutting cut_into(int into, const TopoDS_Face &face, TopTools_ListOfShape cuts,
                        BRepAlgoAPI_BuilderAlgo &cut) {
  cuts.Prepend(face);
  cut.SetArguments(cuts);
  cut.SetNonDestructive(true);
  cut.SetRunParallel(false);
  cut.Build();
  if (cut.HasErrors()) {
    return Cutting::Failed;
  }
  for (TopExp_Explorer edge(face, TopAbs_EDGE); edge.More(); edge.Next()) {
    const TopoDS_Edge &at = TopoDS::Edge(edge.Current());
    // An edge where the face closes on itself, or that's a point of it, is no other face's.
    if (!BRep_Tool::Degenerated(at) && !BRep_Tool::IsClosed(at, face) &&
        (!cut.Modified(at).IsEmpty() || cut.IsDeleted(at))) {
      return Cutting::Shared;
    }
  }
  return cut.Modified(face).Extent() == into ? Cutting::Done : Cutting::Failed;
}

// `solid` for a mesh whose elements are `least` or more: a circle that cuts a point off is where
// the wall is four of those round, so each of its four parts ends in one, no shorter than what's
// beside it, and past it there's room for four all the way.
inline Cut cut_for_mesher(const TopoDS_Shape &solid, double least) {
  TopTools_IndexedMapOfShape faces, edges;
  TopExp::MapShapes(solid, TopAbs_FACE, faces);
  TopExp::MapShapes(solid, TopAbs_EDGE, edges);
  TopTools_IndexedDataMapOfShapeListOfShape joins;
  TopExp::MapShapesAndUniqueAncestors(solid, TopAbs_VERTEX, TopAbs_FACE, joins);
  Cut out;
  for (int e = 1; e <= edges.Extent(); e++) {
    out.edges.Bind(edges(e), e);
  }
  std::map<int, TopTools_ListOfShape> pieces;
  for (int f = 1; f <= faces.Extent(); f++) {
    const TopoDS_Face whole = TopoDS::Face(faces(f).Oriented(TopAbs_FORWARD));
    out.faces.Bind(whole, f);
    // Cut by cut: what's left of the face may have another point.
    std::vector<TopoDS_Face> left = {whole};
    while (!left.empty()) {
      const TopoDS_Face face = left.back();
      left.pop_back();
      std::optional<BRepAlgoAPI_BuilderAlgo> cut;
      bool done = false;
      const auto tried = [&](Cutting how) {
        done = how == Cutting::Done;
        if (how == Cutting::Failed && (out.uncut.empty() || out.uncut.back() != uint32_t(f))) {
          out.uncut.push_back(uint32_t(f));
        }
      };
      if (const TopTools_ListOfShape across = across_torus(face); !across.IsEmpty()) {
        tried(cut_into(4, face, across, cut.emplace()));
      }
      const Handle(Geom_Surface) surface = BRep_Tool::Surface(face);
      for (const Tip &tip : tips_of(face, joins)) {
        if (!done && angle_round(*surface, tip) < SharpAngle) {
          const TopTools_ListOfShape near = round_point(face, tip, PartsRound * least);
          tried(cut_into(PartsRound + 1, face, near, cut.emplace()));
        }
      }
      if (!done) {
        pieces[f].Append(face);
        continue;
      }
      const auto next = left.end() - left.begin();
      for (const TopoDS_Shape &piece : cut->Modified(face)) {
        out.faces.Bind(piece, f);
        left.push_back(TopoDS::Face(piece.Oriented(TopAbs_FORWARD)));
      }
      // The first of them next, so they stay in OCCT's order.
      std::reverse(left.begin() + next, left.end());
      for (TopExp_Explorer edge(face, TopAbs_EDGE); edge.More(); edge.Next()) {
        int number;
        if (out.edges.Find(edge.Current(), number)) {
          for (const TopoDS_Shape &piece : cut->Modified(edge.Current())) {
            out.edges.Bind(piece, number);
          }
        }
      }
    }
    if (pieces[f].Extent() == 1) {
      pieces.erase(f);
    }
  }
  out.shape = solid;
  if (pieces.empty() || !out.uncut.empty()) {
    return out;
  }
  out.shape = pieced(solid, faces, pieces);
  return out;
}

} // namespace silico
