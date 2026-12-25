// A solid's faces that are each a torus all the way round both ways, cut in four for the mesher
// (docs/design/simulation.md, 5.3). Gmsh starts a face from its edges, and one like that has only
// the two circles where the torus's own coordinates begin, each on both sides of it: most, Gmsh
// refuses. So each is given two circles more, half way round from those, and OCCT's general fuse
// cuts it along them into four, which take its place in its shell. Nothing else of the solid is
// touched, since no other face can share an edge with one that has none to share. (OCCT's own
// ShapeUpgrade_ShapeDivideClosed cuts a torus into a copy it then finds invalid.)
//
// Which faces are cut is read from the shape alone, and what each piece was a piece of is OCCT's
// own answer, so a mesh of the copy is told as a mesh of the solid.
//
// Header only, so the mesh worker and the library's tests each compile it.

#pragma once

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BuilderAlgo.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_DataMapOfShapeInteger.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopTools_ListOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shape.hxx>

#include <cmath>
#include <cstdint>
#include <map>
#include <tuple>
#include <vector>

namespace silico {

// The solid with its whole tori cut; and for each face and edge of it, the number of the solid's
// own it is or is a piece of, as TopExp::MapShapes numbers them. An edge a cut made has none.
struct CutTori {
  TopoDS_Shape shape;
  TopTools_DataMapOfShapeInteger faces;
  TopTools_DataMapOfShapeInteger edges;
  // The whole tori OCCT couldn't cut into four. If there are any, the shape is the solid as it was.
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

// `shape` again, each part of it as it was but for the faces cut, whose quarters are where they were.
inline TopoDS_Shape quartered(const TopoDS_Shape &shape, const TopTools_IndexedMapOfShape &faces,
                              const std::map<int, TopTools_ListOfShape> &quarters) {
  const BRep_Builder builder;
  TopoDS_Shape out = shape.EmptyCopied();
  for (TopoDS_Iterator part(shape); part.More(); part.Next()) {
    const TopoDS_Shape &was = part.Value();
    if (was.ShapeType() < TopAbs_FACE) {
      builder.Add(out, quartered(was, faces, quarters));
      continue;
    }
    const auto cut = quarters.find(faces.FindIndex(was));
    if (cut == quarters.end()) {
      builder.Add(out, was);
      continue;
    }
    for (const TopoDS_Shape &quarter : cut->second) {
      builder.Add(out, quarter.Oriented(was.Orientation()));
    }
  }
  out.Closed(shape.Closed());
  return out;
}

inline CutTori cut_tori(const TopoDS_Shape &solid) {
  TopTools_IndexedMapOfShape faces, edges;
  TopExp::MapShapes(solid, TopAbs_FACE, faces);
  TopExp::MapShapes(solid, TopAbs_EDGE, edges);
  CutTori out;
  for (int e = 1; e <= edges.Extent(); e++) {
    out.edges.Bind(edges(e), e);
  }
  std::map<int, TopTools_ListOfShape> quarters;
  for (int f = 1; f <= faces.Extent(); f++) {
    const TopoDS_Face face = TopoDS::Face(faces(f).Oriented(TopAbs_FORWARD));
    out.faces.Bind(face, f);
    TopTools_ListOfShape together = across_torus(face);
    if (together.IsEmpty()) {
      continue;
    }
    together.Prepend(face);
    BRepAlgoAPI_BuilderAlgo cut;
    cut.SetArguments(together);
    cut.SetNonDestructive(true);
    cut.SetRunParallel(false);
    cut.Build();
    if (cut.HasErrors() || cut.Modified(face).Extent() != 4) {
      out.uncut.push_back(uint32_t(f));
      continue;
    }
    quarters[f] = cut.Modified(face);
    for (const TopoDS_Shape &quarter : quarters[f]) {
      out.faces.Bind(quarter, f);
    }
    for (TopExp_Explorer edge(face, TopAbs_EDGE); edge.More(); edge.Next()) {
      for (const TopoDS_Shape &half : cut.Modified(edge.Current())) {
        out.edges.Bind(half, edges.FindIndex(edge.Current()));
      }
    }
  }
  out.shape = solid;
  if (quarters.empty() || !out.uncut.empty()) {
    return out;
  }
  out.shape = quartered(solid, faces, quarters);
  return out;
}

} // namespace silico
