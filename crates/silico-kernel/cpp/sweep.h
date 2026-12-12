// How the kernel sweeps a profile along a path (docs/ports/sweep.md, decision 7): FreeCAD
// 1.1.3's PartDesign Pipe call, one BRepOffsetAPI_MakePipeShell for each of the profile's
// loops, set up as FeaturePipe.cpp's setupAlgorithm sets it, its ends faced on the wires
// the makers end on, and the solid assembled from those faces, nothing sewn. The kernel's
// sweep and the stress test's (tests/determinism/stress.cpp) both sweep here, so the stress
// test proves the kernel's own sweep step. Its loops and paths are built by wire.h, as the
// kernel's profiles are.
//
// Header only, so the stress harness compiles it without the bridge. It calls no platform
// math function.

#pragma once

#include "silico-kernel/cpp/wire.h"

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepFill_Edge3DLaw.hxx>
#include <BRepFill_LocationLaw.hxx>
#include <BRepFill_SectionPlacement.hxx>
#include <BRepOffsetAPI_MakePipeShell.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GeomFill_CorrectedFrenet.hxx>
#include <GeomFill_CurveAndTrihedron.hxx>
#include <GeomFill_Fixed.hxx>
#include <GeomFill_LocationLaw.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Plane.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedDataMapOfShapeListOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>

#include <cmath>
#include <cstdint>
#include <memory>
#include <vector>

namespace silico_sweep {

// The profile's orientation along the path: `Follow` keeps its angle to the path (FreeCAD's
// `Standard`, OCCT's corrected Frenet trihedron, set by nothing); `Fixed` keeps it parallel
// to where it starts (FreeCAD's `Fixed`, a constant trihedron on the global axes).
enum class Orientation { Follow, Fixed };

// FreeCAD's `Fixed` trihedron: the global axes, whatever the sketches (FeaturePipe.cpp's
// setupAlgorithm). A constant trihedron only translates the profile, so which axes they are
// changes nothing of the solid.
inline gp_Ax2 fixed_axes() { return gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)); }

// One curve of a path, in walking order (wire.h's): a line, an arc, or a whole circle, a path
// by itself, from its point at parameter 0.
using PathCurve = silico_wire::WireCurve;

// A path: its wire, and its curves' edges and its points' vertices in the request's order (an
// open path's last point too; a circle's one vertex, OCCT's at its parameter 0), as its
// history numbers them.
struct Path {
  TopoDS_Wire wire;
  std::vector<TopoDS_Edge> edges;
  std::vector<TopoDS_Vertex> vertices;
};

// The path as one wire: each point a vertex the curves meeting there share, each curve an
// edge walked forward, built by wire.h as a profile's loop is; closed when its last curve ends
// where its first starts, or it is a circle. Refused before OCCT sees it: no curve; a circle
// with others; a curve not starting where the one before ends (MakePipeShell would sweep up to
// it, drop the rest, and call the solid valid); a radius not finite or not past the tolerance
// (a whole circle of radius 0 crashes BRepFill_LocationLaw::TransformInG0Law); an arc's range
// not in (0, 2π) (OCCT would rewrite a turn or more as some other arc).
inline Path make_path(const std::vector<gp_Pnt> &points, const std::vector<PathCurve> &curves) {
  const double tolerance = Precision::Confusion();
  if (curves.empty()) {
    throw Standard_Failure("the path has no curve");
  }
  for (size_t i = 0; i < curves.size(); ++i) {
    const PathCurve &curve = curves[i];
    if (curve.kind != PathCurve::Line && curve.kind != PathCurve::Arc &&
        curve.kind != PathCurve::Circle) {
      throw Standard_Failure("a curve of the path of an unknown kind");
    }
    if (curve.kind == PathCurve::Circle && curves.size() != 1) {
      throw Standard_Failure("a circle of the path isn't the whole path");
    }
    if (curve.kind != PathCurve::Line &&
        (!std::isfinite(curve.radius) || curve.radius <= tolerance)) {
      throw Standard_Failure("a curve of the path has a radius not finite or too small");
    }
    if (curve.kind == PathCurve::Arc &&
        (!std::isfinite(curve.first) || !std::isfinite(curve.last) ||
         !(curve.last > curve.first) || curve.last - curve.first >= 6.283185307179586)) {
      throw Standard_Failure("an arc of the path has a range not in (0, 2 pi)");
    }
    if (i > 0 && curve.start != curves[i - 1].end) {
      throw Standard_Failure("a curve of the path doesn't start where the one before ends");
    }
  }
  Path path;
  path.vertices = silico_wire::make_vertices(points);
  for (const PathCurve &curve : curves) {
    path.edges.push_back(silico_wire::make_edge(curve, path.vertices, "the path"));
  }
  path.wire = silico_wire::make_wire(path.edges);
  if (curves.front().kind == PathCurve::Circle) {
    TopoDS_Vertex first, last;
    TopExp::Vertices(path.edges.front(), first, last);
    path.vertices = {first};
  }
  return path;
}

// Whether the path is closed, as BRepFill_PipeShell finds it: its two ends one vertex.
inline bool is_closed(const TopoDS_Wire &path) {
  if (path.Closed()) {
    return true;
  }
  TopoDS_Vertex first, last;
  TopExp::Vertices(path, first, last);
  return !first.IsNull() && first.IsSame(last);
}

// The location law a MakePipeShell of `path` sweeps by, built from OCCT's public classes as
// BRepFill_PipeShell::Prepare builds it for one section: the orientation's trihedron along
// each of the path's edges (BRepFill_Edge3DLaw), made G0 as the default transition
// (`Transformed`, BRepFill_Modified) makes it; and measured, which the pipe does only for
// several sections: on a law not yet measured, AbscissaOnPath adds the length of the
// placement's own edge again past the path's first (BRepFill_LocationLaw::Abscissa,
// docs/ports/sweep.md, section 7). `length` is set to the path's length, as the law measures
// it.
inline Handle(BRepFill_LocationLaw) location_law(const TopoDS_Wire &path, Orientation orientation,
                                                 double &length) {
  Handle(GeomFill_TrihedronLaw) trihedron;
  if (orientation == Orientation::Follow) {
    trihedron = new GeomFill_CorrectedFrenet();
  } else {
    const gp_Ax2 axes = fixed_axes();
    trihedron = new GeomFill_Fixed(gp_Vec(axes.Direction()), gp_Vec(axes.XDirection()));
  }
  TopoDS_Wire spine = path;
  spine.Closed(is_closed(path));
  Handle(BRepFill_LocationLaw) law =
      new BRepFill_Edge3DLaw(spine, new GeomFill_CurveAndTrihedron(trihedron));
  law->DeleteTransform();
  law->TransformInG0Law();
  double first = 0;
  double last = 0;
  law->CurvilinearBounds(law->NbLaw(), first, last);
  length = last;
  return law;
}

// Where OCCT would place `loop` on the path, as its distance along it from the path's first
// point: BRepFill_SectionPlacement asked as BRepFill_PipeShell::Place asks it, without
// contact or correction, at `start` if it isn't null (an open path's first vertex, which
// OCCT takes as given), or where OCCT finds for itself (a closed path). The kernel compares
// it with where the core says the loop crosses (docs/ports/sweep.md, decision 6), and never
// works the crossing out itself.
inline double placement(const Handle(BRepFill_LocationLaw) &law, const TopoDS_Wire &loop,
                        const TopoDS_Vertex &start) {
  if (start.IsNull()) {
    BRepFill_SectionPlacement place(law, loop, false, false);
    return place.AbscissaOnPath();
  }
  BRepFill_SectionPlacement place(law, loop, start, false, false);
  return place.AbscissaOnPath();
}

// The path's direction where it is `abscissa` along: its curve's own derivative there, each
// curve walked forward.
inline gp_Vec tangent_at(const Handle(BRepFill_LocationLaw) &law, double abscissa) {
  int index = 0;
  double parameter = 0;
  law->Parameter(abscissa, index, parameter);
  if (index < 1) {
    throw Standard_Failure("the profile's place isn't on the path");
  }
  gp_Pnt point;
  gp_Vec tangent;
  law->Law(index)->GetCurve()->D1(parameter, point, tangent);
  return tangent;
}

// A swept solid and what built it, for its history.
struct Swept {
  // One maker for each of the profile's loops, its outer first, then its holes in the face's
  // order; the loops as each was swept (reversed when the path leaves the profile's plane
  // against its normal, so the walls face outward).
  std::vector<std::unique_ptr<BRepOffsetAPI_MakePipeShell>> makers;
  std::vector<TopoDS_Wire> loops;
  // Where OCCT placed each loop, along the path from its first point.
  std::vector<double> placements;
  // The path's length, as the location law measures it.
  double length = 0;
  // Whether the loops were reversed.
  bool reversed = false;
  // The end faces, on the wires the makers start and end on; null on a closed path.
  TopoDS_Face first;
  TopoDS_Face last;
  // The solid, null if a maker wasn't done.
  TopoDS_Shape solid;
  // The loop a maker wasn't done for, from 0, or -1; and the maker's status.
  int not_done = -1;
  BRepBuilderAPI_PipeError status = BRepBuilderAPI_PipeDone;
};

// The profile's loops, its outer first, as the face holds them.
inline std::vector<TopoDS_Wire> loops_of(const TopoDS_Face &face) {
  std::vector<TopoDS_Wire> loops;
  for (TopoDS_Iterator it(face, false, false); it.More(); it.Next()) {
    if (it.Value().ShapeType() == TopAbs_WIRE) {
      loops.push_back(TopoDS::Wire(it.Value()));
    }
  }
  return loops;
}

// The unit normal of the profile's face, its plane's (sweep refuses a face reversed or moved,
// whose loops, read as they are stored, would disagree with it).
inline gp_Dir normal_of(const TopoDS_Face &face) {
  Handle(Geom_Plane) plane = Handle(Geom_Plane)::DownCast(BRep_Tool::Surface(face));
  if (plane.IsNull()) {
    throw Standard_Failure("the profile isn't a planar face");
  }
  return plane->Axis().Direction();
}

// Whether `face` meets `shell` the right way round: an edge they share runs opposite ways in
// each (BRepFill_PipeShell.cxx's IsSameOriented).
inline bool same_oriented(const TopoDS_Shape &face, const TopoDS_Shape &shell) {
  TopExp_Explorer edges(face, TopAbs_EDGE);
  if (!edges.More()) {
    throw Standard_Failure("an end face has no edge");
  }
  const TopoDS_Shape edge = edges.Current();
  TopTools_IndexedDataMapOfShapeListOfShape faces;
  TopExp::MapShapesAndAncestors(shell, TopAbs_EDGE, TopAbs_FACE, faces);
  const int index = faces.FindIndex(edge);
  if (index < 1 || faces(index).IsEmpty()) {
    throw Standard_Failure("an end face doesn't meet the sweep's walls");
  }
  for (TopExp_Explorer it(faces(index).First(), TopAbs_EDGE); it.More(); it.Next()) {
    if (it.Current().IsSame(edge)) {
      return it.Current().Orientation() != edge.Orientation();
    }
  }
  throw Standard_Failure("an end face doesn't meet the sweep's walls");
}

// An end face on the wires the makers end on: the outer loop's and each hole's, as one
// planar face, turned to meet the walls the right way round.
inline TopoDS_Face end_face(const std::vector<TopoDS_Shape> &wires, const TopoDS_Shape &walls) {
  BRepBuilderAPI_MakeFace face(TopoDS::Wire(wires.front()), true);
  for (size_t i = 1; i < wires.size() && face.IsDone(); ++i) {
    face.Add(TopoDS::Wire(wires[i]));
  }
  if (!face.IsDone()) {
    throw Standard_Failure("an end of the sweep isn't a planar face");
  }
  TopoDS_Face result = face.Face();
  if (!same_oriented(result, walls)) {
    result.Reverse();
  }
  return result;
}

// Where OCCT places each of `face`'s loops on `path` (make_path's), its outer first, as
// sweep places them: the profile's face and loops checked, the path's location law built,
// and each loop put to BRepFill_SectionPlacement (placement, above). The kernel's caller
// compares these with where the core says each loop crosses the path, and refuses a loop
// placed elsewhere before anything is swept (docs/ports/sweep.md, decision 6).
struct Placed {
  std::vector<TopoDS_Wire> loops;
  // An open path's first vertex, null on a closed path.
  TopoDS_Vertex start;
  Handle(BRepFill_LocationLaw) law;
  // Where OCCT places each loop, along the path from its first point.
  std::vector<double> placements;
  // The path's length, as the location law measures it.
  double length = 0;
};

// The loops of `face` placed on `path`, open as `open` says, turning as `orientation` says
// (Placed). The face is taken as make_faces builds it: a face reversed or moved, or without
// a loop or with an empty one, and a path closed or not as `open` doesn't say, throw.
inline Placed place(const TopoDS_Face &face, const TopoDS_Wire &path, bool open,
                    Orientation orientation) {
  Placed placed;
  if (face.IsNull()) {
    throw Standard_Failure("the profile has no face");
  }
  // The face's own orientation and location; its loops are taken as make_faces builds them,
  // plain (a loop reversed or moved inside the face, which make_faces never builds and the
  // core never sends, is unchecked: M6.S2's port review).
  if (face.Orientation() != TopAbs_FORWARD || !face.Location().IsIdentity()) {
    throw Standard_Failure("the profile's face is reversed or moved");
  }
  placed.loops = loops_of(face);
  if (placed.loops.empty()) {
    throw Standard_Failure("the profile has no loop");
  }
  for (const TopoDS_Wire &loop : placed.loops) {
    if (!TopoDS_Iterator(loop).More()) {
      throw Standard_Failure("a loop of the profile has no edge");
    }
  }
  if (open == is_closed(path)) {
    throw Standard_Failure(open ? "the path is closed" : "the path isn't closed");
  }
  if (open) {
    TopoDS_Vertex end;
    TopExp::Vertices(path, placed.start, end);
  }
  placed.law = location_law(path, orientation, placed.length);
  for (const TopoDS_Wire &loop : placed.loops) {
    placed.placements.push_back(placement(placed.law, loop, placed.start));
  }
  return placed;
}

// Sweeps `face` (a profile's, as MakeFaces builds it: its outer loop counter-clockwise about
// its normal, its holes clockwise) along `path` (make_path's), each loop by a MakePipeShell
// set up as FreeCAD sets it: at FreeCAD's tolerance, the default transition, the
// orientation's trihedron, and the loop added where it lies, without contact or correction,
// at the path's first vertex if `open`, or where OCCT places it on a closed path (place,
// above, whose placements the caller has compared with the core's before asking for the
// sweep). A wall faces outward when its loop runs counter-clockwise about the path where the
// loop is placed, so the loops are reversed when the path leaves the plane against the face's
// normal there; then nothing is turned to face outward after, and a solid that comes out
// inside out crossed itself. Nothing here checks that the solid doesn't overlap itself:
// BRepAlgoAPI_Check's self-interference test finds it, but costs hundreds of times the sweep
// (docs/ports/sweep.md, decision 6), so the core's exact rules stand in for it. On an open
// path the ends are faced on the makers' first and last wires; on a closed path the outer
// loop's shell bounds the solid and each hole's is a void in it.
// OCCT's exceptions pass through.
inline Swept sweep(const TopoDS_Face &face, const TopoDS_Wire &path, bool open,
                   Orientation orientation) {
  Swept swept;
  const Placed placed = place(face, path, open, orientation);
  const std::vector<TopoDS_Wire> &loops = placed.loops;
  const TopoDS_Vertex &start = placed.start;
  const Handle(BRepFill_LocationLaw) &law = placed.law;
  swept.placements = placed.placements;
  swept.length = placed.length;
  swept.reversed = tangent_at(law, swept.placements.front()).Dot(gp_Vec(normal_of(face))) < 0;
  for (size_t i = 0; i < loops.size(); ++i) {
    TopoDS_Wire loop = loops[i];
    if (swept.reversed) {
      loop.Reverse();
    }
    swept.loops.push_back(loop);
    auto maker = std::make_unique<BRepOffsetAPI_MakePipeShell>(path);
    maker->SetTolerance(Precision::Confusion());
    maker->SetTransitionMode(BRepBuilderAPI_Transformed);
    if (orientation == Orientation::Fixed) {
      maker->SetMode(fixed_axes());
    }
    if (open) {
      maker->Add(loop, start, false, false);
    } else {
      maker->Add(loop, false, false);
    }
    maker->Build();
    if (!maker->IsDone()) {
      swept.not_done = static_cast<int>(i);
      swept.status = maker->GetStatus();
      swept.makers.push_back(std::move(maker));
      return swept;
    }
    swept.makers.push_back(std::move(maker));
  }
  BRep_Builder builder;
  if (open) {
    TopoDS_Shell shell;
    builder.MakeShell(shell);
    TopoDS_Compound walls;
    builder.MakeCompound(walls);
    std::vector<TopoDS_Shape> firsts, lasts;
    for (const auto &maker : swept.makers) {
      for (TopExp_Explorer it(maker->Shape(), TopAbs_FACE); it.More(); it.Next()) {
        builder.Add(shell, it.Current());
        builder.Add(walls, it.Current());
      }
      firsts.push_back(maker->FirstShape());
      lasts.push_back(maker->LastShape());
    }
    swept.first = end_face(firsts, walls);
    swept.last = end_face(lasts, walls);
    builder.Add(shell, swept.first);
    builder.Add(shell, swept.last);
    shell.Closed(true);
    TopoDS_Solid solid;
    builder.MakeSolid(solid);
    builder.Add(solid, shell);
    swept.solid = solid;
  } else {
    TopoDS_Solid solid;
    builder.MakeSolid(solid);
    for (const auto &maker : swept.makers) {
      TopoDS_Shell shell;
      builder.MakeShell(shell);
      for (TopExp_Explorer it(maker->Shape(), TopAbs_FACE); it.More(); it.Next()) {
        builder.Add(shell, it.Current());
      }
      shell.Closed(true);
      builder.Add(solid, shell);
    }
    swept.solid = solid;
  }
  return swept;
}

// OCCT's name for a maker's status.
inline const char *status_name(BRepBuilderAPI_PipeError status) {
  switch (status) {
  case BRepBuilderAPI_PipeDone:
    return "PipeDone";
  case BRepBuilderAPI_PipeNotDone:
    return "PipeNotDone";
  case BRepBuilderAPI_PlaneNotIntersectGuide:
    return "PlaneNotIntersectGuide";
  case BRepBuilderAPI_ImpossibleContact:
    return "ImpossibleContact";
  }
  return "unknown";
}

} // namespace silico_sweep
