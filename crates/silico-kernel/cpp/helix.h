// A helix's sweep: FreeCAD 1.1.3's angle-0 AdditiveHelix (FeatureHelix.cpp's execute and
// generateHelixPath, TopoShape::makeSpiralHelix), step for step but for two departures:
// the axis's point is moved along the axis to the profile's height, so FreeCAD's start
// offset, 10000 times the profile's height above the axis's point, is 0 and costs no
// digits (docs/ports/helix.md, section 7.3, decision 8); and the axis's direction is a
// unit one, where FreeCAD's is its sketch line's end less its start, so its path's radius,
// start offset, and tolerances grow with the line's length (section 7.3, the axis's
// length). The stress test's helices
// (tests/determinism/stress.cpp) build through this, and the kernel's request (Helix 2) will
// too, so the stress test proves the kernel's own recipe.
//
// Header only, so the stress harness compiles it without the bridge. It calls no
// platform math function but the exact ones (sqrt, fabs): OCCT's own calls go through the
// libm shim, and the harness's are checked by check-math-imports.sh.

#pragma once

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_MakePipe.hxx>
#include <Bnd_Box.hxx>
#include <GCE2d_MakeSegment.hxx>
#include <GeomAbs_Shape.hxx>
#include <GeomFill_Trihedron.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <Geom2d_TrimmedCurve.hxx>
#include <Precision.hxx>
#include <ShapeBuild_ReShape.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <ShapeFix_Solid.hxx>
#include <Standard_Failure.hxx>
#include <TColgp_Array1OfPnt.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

#include <cmath>
#include <cstdint>
#include <memory>

namespace silico_helix {

// pi, as C++20's std::numbers::pi, the nearest double.
constexpr double Pi = 3.14159265358979323846;

// FreeCAD 1.1.3's helix `Tolerance`, its default and its least value (`7680872e41`): the
// swept solid's tolerances are raised to this many times Precision::Confusion() for each
// millimetre of the path's box diagonal.
constexpr double FusionTolerance = 0.1;

// What a helix sweeps: a planar face about an axis in its plane, `whole` turns and then
// `part` of one (0 <= part < 1), each turn advancing `pitch` along the axis, against its
// direction when `reversed`. Right-handed (`left` false) turns counter-clockwise about the
// direction it advances in, seen with that direction toward the eye, as FreeCAD's
// `LeftHanded = False` does. The core will work `whole` and `part` out of the document's
// integers and check every value before it asks (docs/ports/helix.md, section 7.2): the cap
// on turns, a profile touching or crossing its axis, turns that meet, and a sliver of a last turn
// (FreeCAD drops a part of 1e-7 of a turn or less; this builds any part above 0, so the
// caller refuses one). What build_helix refuses itself is only what would make OCCT's
// calls meaningless: values not finite, no turn, a face not planar, an axis leaning out of
// the face's plane, and a profile centred on its axis.
struct HelixInput {
  TopoDS_Face face;
  gp_Pnt axis_point;
  gp_Dir axis_direction;
  double pitch;
  uint32_t whole;
  double part;
  bool left;
  bool reversed;
};

// The sweep and what made it, kept for its history: the path, the pipe (its BRepFill_Pipe
// maps each face and edge to the path's edge and the profile's element it came from), the
// pipe's solid as it was swept (turned outside out if it came inside out), and
// ShapeFix_Solid's reshape where it changed anything (null where it didn't).
struct HelixBuild {
  TopoDS_Wire path;
  std::unique_ptr<BRepOffsetAPI_MakePipe> pipe;
  TopoDS_Shape swept;
  Handle(ShapeBuild_ReShape) fixed;
  TopoDS_Shape solid;
};

// The profile's centre as FreeCAD takes it (Helix::getProfileCenterPoint): its face's box
// centre, the box without its tolerance gap.
inline gp_Pnt profile_centre(const TopoDS_Face &face) {
  Bnd_Box box;
  BRepBndLib::Add(face, box);
  box.SetGap(0.0);
  double xmin, ymin, zmin, xmax, ymax, zmax;
  box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
  return gp_Pnt(0.5 * (xmin + xmax), 0.5 * (ymin + ymax), 0.5 * (zmin + zmax));
}

// TopoShape::makeSpiralHelix for a cylinder (its top radius its bottom's) broken at each
// turn (FreeCAD's angle-0 path, `ffb2ebe4c6`): on a surface of revolution of a straight
// Bezier meridian from (radius, 0, 0) to (radius, 0, height) about Z, one 2D segment a
// turn, then one for the part turn where there is one, each edge's 3D curve built by
// BRepLib::BuildCurves3d at FreeCAD's tolerance (`7680872e41`). `whole` and `part` stand
// for FreeCAD's floor and remainder of the turns, so no floating-point division decides
// how many edges there are.
inline TopoDS_Wire spiral_path(double radius, double height, uint32_t whole, double part,
                               bool left) {
  const double turns = double(whole) + part;
  TColgp_Array1OfPnt poles(1, 2);
  poles(1) = gp_Pnt(radius, 0, 0);
  poles(2) = gp_Pnt(radius, 0, height);
  Handle(Geom_BezierCurve) meridian = new Geom_BezierCurve(poles);
  Handle(Geom_Surface) surface =
      new Geom_SurfaceOfRevolution(meridian, gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp::DZ()));

  gp_Pnt2d begin(0, 0);
  gp_Pnt2d end(0, 0);
  gp_Vec2d step(2.0 * Pi, 1 / turns);
  if (left) {
    step = gp_Vec2d(-2.0 * Pi, 1 / turns);
  }
  BRepBuilderAPI_MakeWire wire;
  for (uint32_t i = 0; i < whole; i++) {
    end = begin.Translated(step);
    Handle(Geom2d_TrimmedCurve) segment = GCE2d_MakeSegment(begin, end);
    wire.Add(BRepBuilderAPI_MakeEdge(segment, surface));
    begin = end;
  }
  // FreeCAD builds the part turn's edge only where it's more than Precision::Confusion() of
  // a turn; the caller refuses such a sliver (HelixInput), so any part above 0 is built.
  if (part > 0) {
    step.Scale(part);
    end = begin.Translated(step);
    Handle(Geom2d_TrimmedCurve) segment = GCE2d_MakeSegment(begin, end);
    wire.Add(BRepBuilderAPI_MakeEdge(segment, surface));
  }
  TopoDS_Wire path = wire.Wire();
  BRepLib::BuildCurves3d(path, Precision::Confusion() * 1e-6 * (radius + radius),
                         GeomAbs_C1, 14, 10000);
  return path;
}

// Builds the helix. Throws Standard_Failure where OCCT does, and where the input can't make
// one (see HelixInput). It doesn't check the result: the caller checks it valid, as every
// result is.
inline HelixBuild build_helix(const HelixInput &input) {
  if (!(std::isfinite(input.pitch) && input.pitch > 0) || !(input.part >= 0 && input.part < 1) ||
      (input.whole == 0 && !(input.part > 0))) {
    throw Standard_Failure("a helix needs a finite pitch above 0 and turns above 0");
  }
  const gp_XYZ point = input.axis_point.XYZ();
  if (!(std::isfinite(point.X()) && std::isfinite(point.Y()) && std::isfinite(point.Z()))) {
    throw Standard_Failure("the helix's axis point isn't finite");
  }
  BRepAdaptor_Surface plane(input.face);
  if (plane.GetType() != GeomAbs_Plane) {
    throw Standard_Failure("Face must be planar");
  }
  gp_Dir normal = plane.Plane().Axis().Direction();
  if (input.face.Orientation() == TopAbs_REVERSED) {
    normal.Reverse();
  }
  const gp_Dir &dir = input.axis_direction;
  // The axis lies in the profile's plane (FreeCAD's twisted extrusion, an axis along the
  // normal, and any axis between, are out: docs/ports/helix.md, decision 5).
  if (!(std::fabs(gp_Vec(dir).Dot(gp_Vec(normal))) <= Precision::Angular())) {
    throw Standard_Failure("the helix's axis doesn't lie in its profile's plane");
  }
  // FreeCAD's `start = axis x normal`: toward where the helix starts, square to the axis in
  // the profile's plane.
  const gp_Vec start = gp_Vec(dir).Crossed(gp_Vec(normal));
  const gp_Dir start_dir(start);

  const gp_Pnt centre = profile_centre(input.face);
  // The departure from FreeCAD: the axis's point moved along the axis to the profile's
  // centre's height, so FreeCAD's start offset, 10000 |centre . axis - base . axis|, is 0.
  const gp_Vec along = gp_Vec(dir) * (gp_Vec(input.axis_point, centre).Dot(gp_Vec(dir)));
  const gp_Pnt base = input.axis_point.Translated(along);

  // FreeCAD's radius a hundred times the profile centre's distance from the axis, so the
  // profile is small against the path's curvature (`2ba95b3423`), the path turned half
  // round where the profile lies on the side away from `start`.
  const gp_Vec c(centre.XYZ()), b(base.XYZ());
  const double axis_offset = 100.0 * (c.Dot(start) - b.Dot(start));
  const double radius = std::fabs(axis_offset);
  const bool turned = axis_offset < 0;
  if (!(radius >= Precision::Confusion())) {
    throw Standard_Failure("Error: Result is self intersecting");
  }
  const double height = input.pitch * (double(input.whole) + input.part);

  HelixBuild build;
  TopoDS_Shape path = spiral_path(radius, height, input.whole, input.part, input.left);

  // Placed as FreeCAD places it: turned end for end (a half turn about the start
  // direction) when reversed, half round about the axis when turned, then onto the axis.
  const gp_Pnt origin(0.0, 0.0, 0.0);
  const gp_Dir z(0.0, 0.0, 1.0);
  const gp_Dir x(1.0, 0.0, 0.0);
  gp_Trsf move;
  if (input.reversed) {
    move.SetRotation(gp_Ax1(origin, x), Pi);
    path.Move(TopLoc_Location(move));
  }
  if (turned) {
    move.SetRotation(gp_Ax1(origin, z), Pi);
    path.Move(TopLoc_Location(move));
  }
  move.SetTransformation(gp_Ax3(origin, z, x), gp_Ax3(base, dir, start_dir));
  path.Move(TopLoc_Location(move).Inverted());
  build.path = TopoDS::Wire(path);

  // A tiny floor under the path's tolerances, raising any below it, for very big parts
  // (FreeCAD's "OCCT has a bug where the side-walls of the Pipe disappear with very large
  // (km range) pieces increasing a tiny bit of extra tolerance to the path fixes this").
  Bnd_Box bounds;
  BRepBndLib::Add(build.path, bounds);
  const double size = std::sqrt(bounds.SquareExtent());
  ShapeFix_ShapeTolerance tolerances;
  tolerances.LimitTolerance(build.path, Precision::Confusion() * 1e-6 * size);

  build.pipe = std::make_unique<BRepOffsetAPI_MakePipe>(build.path, input.face,
                                                        GeomFill_IsFrenet, Standard_False);
  TopoDS_Shape swept = build.pipe->Shape();
  BRepClass3d_SolidClassifier inside(swept);
  inside.PerformInfinitePoint(Precision::Confusion());
  if (inside.State() == TopAbs_IN) {
    swept.Reverse();
  }
  build.swept = swept;
  // FreeCAD's "significant precision reduction due to helical approximation - needed to
  // allow fusion to succeed": it raises tolerances below the floor, and lowers none.
  tolerances.LimitTolerance(swept, Precision::Confusion() * size * FusionTolerance);

  if (swept.ShapeType() != TopAbs_SOLID) {
    throw Standard_Failure("the helix's sweep isn't a solid");
  }
  ShapeFix_Solid fixer;
  fixer.Init(TopoDS::Solid(swept));
  build.solid = swept;
  if (fixer.Perform()) {
    build.solid = fixer.Solid();
    build.fixed = fixer.Context();
  }
  return build;
}

} // namespace silico_helix
