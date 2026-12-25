// A solid's faces that are each a torus all the way round both ways, cut in four for the mesher
// (docs/design/simulation.md, 5.3). Gmsh starts a face from its edges, and one like that has only
// the two circles where the torus's own coordinates begin, each on both sides of it: most, Gmsh
// refuses. So each is given two circles more, half way round from those, and OCCT's general fuse
// cuts it along them into four, the solid's other elements left as they are. (OCCT's own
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
#include <TopoDS_Shape.hxx>

#include <cmath>
#include <cstdint>
#include <tuple>
#include <vector>

namespace silico {

// The solid with its whole tori cut; and for each face and edge of it, the number of the solid's
// own it is or is a piece of, as TopExp::MapShapes numbers them. An edge a cut made has none.
struct CutTori {
  TopoDS_Shape shape;
  TopTools_DataMapOfShapeInteger faces;
  TopTools_DataMapOfShapeInteger edges;
  // The whole tori OCCT couldn't cut into four. If there are any, there's nothing else here.
  std::vector<uint32_t> uncut;
};

// The two circles across a whole torus, half way round from its own, as four arcs between where
// they cross those and each other; none for any other face.
inline std::vector<TopoDS_Shape> across_torus(const TopoDS_Face &face) {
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
  std::vector<TopoDS_Shape> arcs;
  for (const auto &[circle, from, to] : halves) {
    arcs.push_back(BRepBuilderAPI_MakeEdge(circle, from, to).Edge());
  }
  return arcs;
}

inline CutTori cut_tori(const TopoDS_Shape &solid) {
  TopTools_IndexedMapOfShape faces, edges;
  TopExp::MapShapes(solid, TopAbs_FACE, faces);
  TopExp::MapShapes(solid, TopAbs_EDGE, edges);
  std::vector<uint32_t> tori;
  TopTools_ListOfShape together;
  together.Append(solid);
  for (int f = 1; f <= faces.Extent(); f++) {
    const std::vector<TopoDS_Shape> arcs = across_torus(TopoDS::Face(faces(f)));
    if (!arcs.empty()) {
      tori.push_back(uint32_t(f));
    }
    for (const TopoDS_Shape &arc : arcs) {
      together.Append(arc);
    }
  }
  CutTori out;
  if (tori.empty()) {
    out.shape = solid;
    for (int f = 1; f <= faces.Extent(); f++) {
      out.faces.Bind(faces(f), f);
    }
    for (int e = 1; e <= edges.Extent(); e++) {
      out.edges.Bind(edges(e), e);
    }
    return out;
  }
  const auto refused = [](const std::vector<uint32_t> &uncut) {
    CutTori none;
    none.uncut = uncut;
    return none;
  };
  BRepAlgoAPI_BuilderAlgo cut;
  cut.SetArguments(together);
  cut.SetNonDestructive(true);
  cut.SetRunParallel(false);
  cut.Build();
  if (cut.HasErrors() || cut.Modified(solid).Extent() != 1) {
    return refused(tori);
  }
  out.shape = cut.Modified(solid).First();
  std::vector<uint32_t> uncut;
  for (uint32_t torus : tori) {
    if (cut.Modified(faces(int(torus))).Extent() != 4) {
      uncut.push_back(torus);
    }
  }
  if (!uncut.empty()) {
    return refused(uncut);
  }
  // Whose each piece is. A piece of two, or a face of none, would have its facets told as
  // another's.
  const auto name = [&cut](const TopTools_IndexedMapOfShape &own,
                           TopTools_DataMapOfShapeInteger &names) {
    for (int number = 1; number <= own.Extent(); number++) {
      TopTools_ListOfShape pieces = cut.Modified(own(number));
      if (pieces.IsEmpty()) {
        pieces.Append(own(number));
      }
      for (const TopoDS_Shape &piece : pieces) {
        if (!names.Bind(piece, number) && names.Find(piece) != number) {
          return false;
        }
      }
    }
    return true;
  };
  bool named = name(faces, out.faces) && name(edges, out.edges);
  for (TopExp_Explorer face(out.shape, TopAbs_FACE); face.More(); face.Next()) {
    named = named && out.faces.IsBound(face.Current());
  }
  return named ? out : refused(tori);
}

} // namespace silico
