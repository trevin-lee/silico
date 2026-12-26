#include "silico-kernel/cpp/bridge.h"
#include "silico-kernel/cpp/sweep.h"
#include "silico-kernel/cpp/wire.h"
#include "silico-kernel/cpp/boolean.h"
#include "silico-kernel/cpp/draft.h"
#include "silico-kernel/cpp/helix.h"
#include "silico-kernel/cpp/loft.h"
#include "silico-kernel/src/lib.rs.h"

#include <BOPAlgo_Alerts.hxx>
#include <BOPAlgo_Builder.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BSplCLib.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <algorithm>
#include <limits>
#include <Geom_Curve.hxx>
#include <Geom2d_Curve.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>
#include <Geom_Surface.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BezierCurve.hxx>
#include <gp_Cone.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Elips.hxx>
#include <gp_Pln.hxx>
#include <gp_Sphere.hxx>
#include <gp_Torus.hxx>
#include <BRepAlgo.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepLib_ToolTriangulatedShape.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <IMeshTools_Parameters.hxx>
#include <BRepMesh_ShapeTool.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GCPnts_TangentialDeflection.hxx>
#include <Poly_PolygonOnTriangulation.hxx>
#include <Poly_Triangulation.hxx>
#include <BRepTools.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Builder.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <Draft_ErrorStatus.hxx>
#include <ShapeUpgrade_RemoveLocations.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomAbs_JoinType.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <Extrema_ExtPC.hxx>
#include <Extrema_POnCurv.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepPrim_Cylinder.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <Geom_Plane.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Vec.hxx>
#include <BinTools.hxx>
#include <GProp_GProps.hxx>
#include <Message_Alert.hxx>
#include <Message_Report.hxx>
#include <OSD.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_BezierCurve.hxx>
#include <Geom2d_Circle.hxx>
#include <Geom2d_Ellipse.hxx>
#include <Geom2d_Hyperbola.hxx>
#include <Geom2d_Line.hxx>
#include <Geom2d_OffsetCurve.hxx>
#include <Geom2d_Parabola.hxx>
#include <Geom2d_TrimmedCurve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_BezierSurface.hxx>
#include <Geom_Circle.hxx>
#include <Geom_ConicalSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Ellipse.hxx>
#include <Geom_Hyperbola.hxx>
#include <Geom_Line.hxx>
#include <Geom_OffsetCurve.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_Parabola.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_SphericalSurface.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <Geom_SweptSurface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <BRep_TEdge.hxx>
#include <BRep_TFace.hxx>
#include <BRep_TVertex.hxx>
#include <Poly_Polygon3D.hxx>
#include <gp_Ax22d.hxx>
#include <ElCLib.hxx>
#include <Precision.hxx>
#include <TopExp.hxx>
#include <TopTools_DataMapOfShapeListOfShape.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopLoc_Datum3D.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_MapOfShape.hxx>
#include <TopoDS_Iterator.hxx>
#include <NCollection_List.hxx>
#include <TopTools_IndexedDataMapOfShapeListOfShape.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <Standard_OutOfRange.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Pnt.hxx>

#include <array>
#include <cmath>
#include <csignal>
#include <sstream>
#include <stdexcept>
#include <string>
#include <unordered_set>
#include <vector>

#if defined(__linux__)
#include <fenv.h>
#endif

namespace silico {

std::unique_ptr<Shape> make_box(double dx, double dy, double dz) {
  // Throws Standard_DomainError for a size at or below Precision::Confusion().
  BRepPrimAPI_MakeBox box(dx, dy, dz);
  return std::make_unique<Shape>(Shape{box.Shape()});
}

namespace {
// Distinct sub-shapes, numbered from 1 in the order TopExp::MapShapes finds them.
using ShapeMap = NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>;

uint32_t count_distinct(const TopoDS_Shape &shape, TopAbs_ShapeEnum kind) {
  ShapeMap map;
  TopExp::MapShapes(shape, kind, map);
  return static_cast<uint32_t>(map.Extent());
}

// Degrees to radians as FreeCAD converts them (Base::toRadians), so OCCT gets the same
// angles, bit for bit.
double radians(double degrees) { return degrees * (M_PI / 180.0); }
} // namespace

// Each primitive is built as FreeCAD's Part and PartDesign features build it, so faces
// and edges come out in the same order (FreeCAD's Face1, Edge1, ...). See
// docs/ports/primitives.md.

std::unique_ptr<Shape> make_cylinder(double radius, double height) {
  // FreeCAD extrudes the cylinder's bottom disc (Part::Cylinder, through PrismExtension),
  // which numbers faces and edges differently from the cylinder itself.
  BRepPrimAPI_MakeCylinder cylinder(radius, height, radians(360.0));
  BRepPrim_Cylinder &primitive = cylinder.Cylinder();
  BRepPrimAPI_MakePrism prism(primitive.BottomFace(), gp_Vec(0.0, 0.0, height));
  return std::make_unique<Shape>(Shape{prism.Shape()});
}

std::unique_ptr<Shape> make_sphere(double radius) {
  BRepPrimAPI_MakeSphere sphere(radius, radians(-90.0), radians(90.0), radians(360.0));
  return std::make_unique<Shape>(Shape{sphere.Shape()});
}

std::unique_ptr<Shape> make_cylinder_directly(double radius, double height) {
  BRepPrimAPI_MakeCylinder cylinder(radius, height, radians(360.0));
  return std::make_unique<Shape>(Shape{cylinder.Shape()});
}

std::unique_ptr<Shape> make_cone(double radius1, double radius2, double height) {
  BRepPrimAPI_MakeCone cone(radius1, radius2, height, radians(360.0));
  return std::make_unique<Shape>(Shape{cone.Shape()});
}

std::unique_ptr<Shape> make_torus(double major_radius, double minor_radius) {
  // FreeCAD revolves a circular face about Z (TopoShape::makeTorus) rather than building
  // OCCT's torus: the circle centered at (major, 0, 0), in the XZ plane, from -180 to 180
  // degrees, revolved a full turn.
  gp_Circ circle;
  circle.SetRadius(minor_radius);
  circle.SetAxis(gp_Ax1(gp_Pnt(major_radius, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0)));
  BRepBuilderAPI_MakeEdge edge(circle, radians(-180.0), radians(180.0));
  BRepBuilderAPI_MakeWire wire;
  wire.Add(edge.Edge());
  BRepBuilderAPI_MakeFace face(wire.Wire());
  BRepPrimAPI_MakeRevol revolve(face.Face(), gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)),
                                radians(360.0), true);
  return std::make_unique<Shape>(Shape{revolve.Shape()});
}

namespace {
// The tight box of the shape's geometry, as Shape.optimalBoundingBox(False, False), into
// `low` and `high`; false for a shape with nothing in it. OCCT's quick box (Shape.BoundBox)
// bounds each surface's control points, so it moves with how a surface is parametrized,
// which two OCCT builds can do differently.
bool tight_box(const TopoDS_Shape &shape, Point3 &low, Point3 &high) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, false, false);
  if (box.IsVoid()) {
    return false;
  }
  box.Get(low.x, low.y, low.z, high.x, high.y, high.z);
  return true;
}
}  // namespace

Measures measure(const Shape &shape, double precision) {
  // Integrated adaptively to the relative precision Rust passes (silico_protocol's
  // MEASURE_PRECISION, 1e-9). OCCT's default, a fixed order of Gauss points per face
  // (FreeCAD's Shape.Volume), misjudges faces trimmed by curves: the common of two tori
  // (R 2, r 1) 2.2 apart measures 12.238 for 12.3586, 1% low.
  //
  // Measured moved by minus the tight box's centre, and the centre of mass moved back.
  // BRepGProp evaluates every surface where the shape is, so a shape far from the origin
  // loses the low digits of its own size there: a 1 nm foil at x = 1e5, a box at the
  // origin moved there by its location, measured 2e-6 low. The move to the centre is
  // composed with the shape's own location first, so a shape moved out is integrated
  // where it was made. (A GProp_GProps built about the centre wouldn't do:
  // VolumeProperties replaces the one it's given with one about the shape's location, and
  // integrates about the mean of its vertices.)
  Point3 low{0.0, 0.0, 0.0};
  Point3 high{0.0, 0.0, 0.0};
  const bool bounded = tight_box(shape.shape, low, high);
  const gp_Vec middle = bounded ? gp_Vec((low.x + high.x) / 2, (low.y + high.y) / 2,
                                         (low.z + high.z) / 2)
                                : gp_Vec(0.0, 0.0, 0.0);
  gp_Trsf to_centre;
  to_centre.SetTranslation(-middle);
  const TopoDS_Shape centred = shape.shape.Moved(TopLoc_Location(to_centre));
  GProp_GProps volume;
  BRepGProp::VolumeProperties(centred, volume, precision);
  GProp_GProps surface;
  BRepGProp::SurfaceProperties(centred, surface, precision);
  const gp_Pnt c = volume.CentreOfMass().Translated(middle);
  return Measures{volume.Mass(),
                  surface.Mass(),
                  Point3{c.X(), c.Y(), c.Z()},
                  count_distinct(shape.shape, TopAbs_FACE),
                  count_distinct(shape.shape, TopAbs_EDGE),
                  count_distinct(shape.shape, TopAbs_VERTEX),
                  bounded,
                  low,
                  high};
}

Amounts rough_amounts(const Shape &shape) {
  GProp_GProps volume;
  BRepGProp::VolumeProperties(shape.shape, volume);
  GProp_GProps surface;
  BRepGProp::SurfaceProperties(shape.shape, surface);
  return Amounts{volume.Mass(), surface.Mass()};
}

FreecadMeasures measure_as_freecad(const Shape &shape) {
  // OCCT's default integration, as FreeCAD's Shape.Volume, Area, and CenterOfMass.
  GProp_GProps volume;
  BRepGProp::VolumeProperties(shape.shape, volume);
  GProp_GProps surface;
  BRepGProp::SurfaceProperties(shape.shape, surface);
  const gp_Pnt c = volume.CentreOfMass();
  Point3 low{0.0, 0.0, 0.0};
  Point3 high{0.0, 0.0, 0.0};
  const bool bounded = tight_box(shape.shape, low, high);
  return FreecadMeasures{volume.Mass(), surface.Mass(), Point3{c.X(), c.Y(), c.Z()},
                         bounded,       low,           high};
}

namespace {
Point3 point3(const gp_XYZ &p) { return Point3{p.X(), p.Y(), p.Z()}; }

// An axis's origin and direction, into `origin` and `direction`.
void put_axis(const gp_Ax1 &axis, Point3 &origin, Point3 &direction) {
  origin = point3(axis.Location().XYZ());
  direction = point3(axis.Direction().XYZ());
}

FaceOut describe_face(const TopoDS_Face &face, double precision) {
  FaceOut out{};
  // Its orientation as the map holds it: a raw fact, the core reads its outside from it.
  switch (face.Orientation()) {
  case TopAbs_FORWARD:
    out.orientation = Orientation::Forward;
    break;
  case TopAbs_REVERSED:
    out.orientation = Orientation::Reversed;
    break;
  case TopAbs_INTERNAL:
    out.orientation = Orientation::Internal;
    break;
  case TopAbs_EXTERNAL:
    out.orientation = Orientation::External;
    break;
  }
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props, precision);
  out.area = props.Mass();
  out.centroid = point3(props.CentreOfMass().XYZ());
  const BRepAdaptor_Surface surface(face, false);
  switch (surface.GetType()) {
  case GeomAbs_Plane: {
    // The surface's normal, Du × Dv: the plane's axis, or its opposite where the plane's
    // frame is left-handed (a chamfer's, a revolve's, a mirrored shape's), as FreeCAD's
    // Face.normalAt has it; reversed where the face is, so out of a solid. (An internal or
    // external face's is its surface's: neither way is out.)
    const gp_Pln plane = surface.Plane();
    gp_Dir normal = plane.Axis().Direction();
    if (!plane.Position().Direct()) {
      normal.Reverse();
    }
    if (face.Orientation() == TopAbs_REVERSED) {
      normal.Reverse();
    }
    out.surface = SurfaceType::Plane;
    out.normal = point3(normal.XYZ());
    // The plane's own location, a point on it as OCCT stores it (the face's location
    // applied by the adaptor), not measured: where a sketch on the face is placed from.
    out.location = point3(plane.Location().XYZ());
    break;
  }
  case GeomAbs_Cylinder: {
    const gp_Cylinder c = surface.Cylinder();
    out.surface = SurfaceType::Cylinder;
    put_axis(c.Axis(), out.origin, out.direction);
    out.radius = c.Radius();
    break;
  }
  case GeomAbs_Cone: {
    const gp_Cone c = surface.Cone();
    out.surface = SurfaceType::Cone;
    put_axis(c.Axis(), out.origin, out.direction);
    out.radius = c.RefRadius();
    out.angle = c.SemiAngle();
    break;
  }
  case GeomAbs_Sphere: {
    const gp_Sphere c = surface.Sphere();
    out.surface = SurfaceType::Sphere;
    put_axis(c.Position().Axis(), out.origin, out.direction);
    out.radius = c.Radius();
    break;
  }
  case GeomAbs_Torus: {
    const gp_Torus c = surface.Torus();
    out.surface = SurfaceType::Torus;
    put_axis(c.Axis(), out.origin, out.direction);
    out.radius = c.MajorRadius();
    out.radius2 = c.MinorRadius();
    break;
  }
  case GeomAbs_BezierSurface:
    out.surface = SurfaceType::Bezier;
    break;
  case GeomAbs_BSplineSurface:
    out.surface = SurfaceType::Bspline;
    break;
  case GeomAbs_SurfaceOfRevolution:
    out.surface = SurfaceType::Revolution;
    break;
  case GeomAbs_SurfaceOfExtrusion:
    out.surface = SurfaceType::Extrusion;
    break;
  case GeomAbs_OffsetSurface:
    out.surface = SurfaceType::Offset;
    break;
  default:
    out.surface = SurfaceType::Other;
    break;
  }
  return out;
}

EdgeOut describe_edge(const TopoDS_Edge &edge, double precision) {
  EdgeOut out{};
  // Its ends in its curve's own order: its vertices as the edge runs forward, whatever
  // orientation the face OCCT met it in first gives it, as FreeCAD's Edge.firstVertex()
  // gives them, so they don't swap when an upstream edit reorders the faces. (Taken from the
  // edge turned forward, since an internal or external edge, which a boolean can leave in a
  // valid face, has no vertex forward or reversed in it as it is.)
  TopoDS_Vertex first;
  TopoDS_Vertex last;
  TopExp::Vertices(TopoDS::Edge(edge.Oriented(TopAbs_FORWARD)), first, last, false);
  if (first.IsNull() || last.IsNull()) {
    throw Standard_Failure("an edge without both its vertices");
  }
  out.start = point3(BRep_Tool::Pnt(first).XYZ());
  out.end = point3(BRep_Tool::Pnt(last).XYZ());
  if (BRep_Tool::Degenerated(edge)) {
    // No curve: a point (a sphere's pole, a cone's apex).
    out.curve = CurveType::Other;
    out.degenerated = true;
    out.middle = out.start;
    return out;
  }
  const BRepAdaptor_Curve curve(edge);
  out.middle =
      point3(curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0).XYZ());
  // OCCT's tolerance for a length is absolute (the integration stops when two estimates
  // are that close): `precision` of a first estimate's length, so relative, as areas are.
  const double rough = GCPnts_AbscissaPoint::Length(curve);
  out.length = GCPnts_AbscissaPoint::Length(curve, precision * rough);
  switch (curve.GetType()) {
  case GeomAbs_Line:
    out.curve = CurveType::Line;
    break;
  case GeomAbs_Circle: {
    const gp_Circ c = curve.Circle();
    out.curve = CurveType::Circle;
    put_axis(c.Axis(), out.origin, out.direction);
    out.radius = c.Radius();
    break;
  }
  case GeomAbs_Ellipse: {
    const gp_Elips c = curve.Ellipse();
    out.curve = CurveType::Ellipse;
    put_axis(c.Axis(), out.origin, out.direction);
    out.radius = c.MajorRadius();
    out.radius2 = c.MinorRadius();
    break;
  }
  case GeomAbs_Hyperbola:
    out.curve = CurveType::Hyperbola;
    break;
  case GeomAbs_Parabola:
    out.curve = CurveType::Parabola;
    break;
  case GeomAbs_BezierCurve: {
    const Handle(Geom_BezierCurve) b = curve.Bezier();
    out.curve = CurveType::Bezier;
    out.degree = static_cast<uint32_t>(b->Degree());
    out.poles = static_cast<uint32_t>(b->NbPoles());
    break;
  }
  case GeomAbs_BSplineCurve: {
    const Handle(Geom_BSplineCurve) b = curve.BSpline();
    out.curve = CurveType::Bspline;
    out.degree = static_cast<uint32_t>(b->Degree());
    out.poles = static_cast<uint32_t>(b->NbPoles());
    break;
  }
  case GeomAbs_OffsetCurve:
    out.curve = CurveType::Offset;
    break;
  default:
    out.curve = CurveType::Other;
    break;
  }
  return out;
}
} // namespace

DescribeOut describe(const Shape &shape, Kind kind, uint32_t first, uint32_t count,
                     double precision) {
  // Elements of `kind` numbered first to first + count - 1 (from 1), as many as there are.
  TopAbs_ShapeEnum type = TopAbs_FACE;
  switch (kind) {
  case Kind::Face:
    type = TopAbs_FACE;
    break;
  case Kind::Edge:
    type = TopAbs_EDGE;
    break;
  case Kind::Vertex:
    type = TopAbs_VERTEX;
    break;
  default:
    throw Standard_Failure("describe takes faces, edges, or vertices");
  }
  if (first == 0) {
    throw Standard_Failure("elements are numbered from 1");
  }
  TopTools_IndexedMapOfShape elements;
  TopExp::MapShapes(shape.shape, type, elements);
  DescribeOut out;
  out.total = static_cast<uint32_t>(elements.Extent());
  const uint64_t last = std::min<uint64_t>(uint64_t{first} + count, uint64_t{out.total} + 1);
  for (uint64_t i = first; i < last; ++i) {
    const TopoDS_Shape &element = elements(static_cast<int>(i));
    switch (kind) {
    case Kind::Face:
      out.faces.push_back(describe_face(TopoDS::Face(element), precision));
      break;
    case Kind::Edge:
      out.edges.push_back(describe_edge(TopoDS::Edge(element), precision));
      break;
    default:
      out.vertices.push_back(point3(BRep_Tool::Pnt(TopoDS::Vertex(element)).XYZ()));
      break;
    }
  }
  return out;
}

namespace {
// A shape's binary B-rep, as `shape_to_brep` writes it: without triangulations, so a mesh
// made for display never changes a shape's bytes (nor which of two elements `distance`
// gives OCCT first).
std::string brep_bytes(const TopoDS_Shape &shape) {
  std::ostringstream out(std::ios::binary);
  BinTools::Write(shape, out, false, false, BinTools_FormatVersion_CURRENT);
  if (!out) {
    throw Standard_Failure("writing the B-rep failed");
  }
  return std::move(out).str();
}

// The shape type of a face, edge, or vertex; none for a solid, which distance doesn't take.
bool element_type(Kind kind, TopAbs_ShapeEnum &type) {
  switch (kind) {
  case Kind::Face:
    type = TopAbs_FACE;
    return true;
  case Kind::Edge:
    type = TopAbs_EDGE;
    return true;
  case Kind::Vertex:
    type = TopAbs_VERTEX;
    return true;
  default:
    return false;
  }
}
} // namespace

DistanceOut distance(const Shape &first_shape, Kind first_kind, uint32_t first,
                     const Shape &second_shape, Kind second_kind, uint32_t second) {
  // Each element by its kind and number (from 1, TopExp::MapShapes order); if either isn't
  // one, how many of its kind its shape has, and nothing measured.
  DistanceOut out;
  out.found = false;
  out.done = false;
  out.value = 0.0;
  TopAbs_ShapeEnum first_type = TopAbs_FACE;
  TopAbs_ShapeEnum second_type = TopAbs_FACE;
  if (!element_type(first_kind, first_type) || !element_type(second_kind, second_type)) {
    throw Standard_Failure("distance takes faces, edges, or vertices");
  }
  TopTools_IndexedMapOfShape firsts;
  TopTools_IndexedMapOfShape seconds;
  TopExp::MapShapes(first_shape.shape, first_type, firsts);
  TopExp::MapShapes(second_shape.shape, second_type, seconds);
  out.first_total = static_cast<uint32_t>(firsts.Extent());
  out.second_total = static_cast<uint32_t>(seconds.Extent());
  if (first == 0 || first > out.first_total || second == 0 || second > out.second_total) {
    return out;
  }
  out.found = true;
  const TopoDS_Shape &a = firsts(static_cast<int>(first));
  const TopoDS_Shape &b = seconds(static_cast<int>(second));
  // OCCT's search isn't symmetric in its two shapes: the other way round it can find other
  // pairs. So it's given the two elements in one order, by their own B-reps (each with its
  // place), whatever order they came in, and its pairs are put back in the request's: the
  // same two elements give the same answer either way round, and nothing else decides it.
  const bool reversed = brep_bytes(b) < brep_bytes(a);
  // One thread, as FreeCAD runs it, so its solutions come the same way every run; OCCT's
  // default precision.
  BRepExtrema_DistShapeShape extrema;
  extrema.SetMultiThread(Standard_False);
  extrema.LoadS1(reversed ? b : a);
  extrema.LoadS2(reversed ? a : b);
  extrema.Perform();
  if (!extrema.IsDone()) {
    return out;
  }
  out.done = true;
  out.value = extrema.Value();
  for (int i = 1; i <= extrema.NbSolution(); ++i) {
    const gp_Pnt &on_a = reversed ? extrema.PointOnShape2(i) : extrema.PointOnShape1(i);
    const gp_Pnt &on_b = reversed ? extrema.PointOnShape1(i) : extrema.PointOnShape2(i);
    out.pairs.push_back(point3(on_a.XYZ()));
    out.pairs.push_back(point3(on_b.XYZ()));
  }
  return out;
}

DistanceOut point_distance(const Shape &shape, Kind kind, uint32_t index, const Point3 &point) {
  DistanceOut out;
  out.found = false;
  out.done = false;
  out.value = 0.0;
  TopAbs_ShapeEnum type = TopAbs_FACE;
  if (!element_type(kind, type)) {
    throw Standard_Failure("distance takes faces, edges, or vertices");
  }
  TopTools_IndexedMapOfShape elements;
  TopExp::MapShapes(shape.shape, type, elements);
  out.first_total = 1;
  out.second_total = static_cast<uint32_t>(elements.Extent());
  if (index == 0 || index > out.second_total) {
    return out;
  }
  out.found = true;
  // FreeCAD's Measurement::circleCenterDistance (CircleToEdge, CircleToSurface): the centre
  // made a vertex, measured against the element. One order, the vertex first, so nothing
  // but the point and the element decides the answer.
  const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(gp_Pnt(point.x, point.y, point.z));
  BRepExtrema_DistShapeShape extrema;
  extrema.SetMultiThread(Standard_False);
  extrema.LoadS1(vertex);
  extrema.LoadS2(elements(static_cast<int>(index)));
  extrema.Perform();
  if (!extrema.IsDone()) {
    return out;
  }
  out.done = true;
  out.value = extrema.Value();
  for (int i = 1; i <= extrema.NbSolution(); ++i) {
    out.pairs.push_back(point3(extrema.PointOnShape1(i).XYZ()));
    out.pairs.push_back(point3(extrema.PointOnShape2(i).XYZ()));
  }
  return out;
}

namespace {
// The parameter of the point of `curve` nearest `point`: the least of its two ends and of
// every foot of a perpendicular OCCT finds from the point, the first of those as near.
double nearest_parameter(const BRepAdaptor_Curve &curve, const gp_Pnt &point) {
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  double nearest = first;
  double least = curve.Value(first).SquareDistance(point);
  auto consider = [&](double parameter) {
    const double distance = curve.Value(parameter).SquareDistance(point);
    if (distance < least) {
      nearest = parameter;
      least = distance;
    }
  };
  consider(last);
  const Extrema_ExtPC feet(point, curve, first, last);
  if (feet.IsDone()) {
    for (int i = 1; i <= feet.NbExt(); ++i) {
      consider(std::min(std::max(feet.Point(i).Parameter(), first), last));
    }
  }
  return nearest;
}

// `edge_at` gives an edge's direction, and a surface's normal, within a hundredth of a degree of
// what OCCT's own curve or surface has there, or not at all.
//
// - Each is read only where rounding can't have turned it by more than `RoundingTurns`, in
//   radians; and a normal only where nor can what its surface has at a point beside it
//   (`PointLine`), and the surface goes farther both ways than its poles being out can make of it
//   (`PoleOut`).
// - Where it can have, or where there's none, it's what the readings beside the point tend to
//   (`tends_to`), if two answers from them are no more than `TendsApart` radians apart. The first
//   turns such an answer by five times a reading's at most, 1e-4. Of the readings' own bend it
//   leaves out what goes as the cube of how far they are from the point, a seventh of what the
//   two are apart by, the first's part taken in: 4.3e-5. The two are 0.0082°.
constexpr double RoundingTurns = 2e-5;
constexpr double TendsApart = 1e-4;
// How far rounding puts a coordinate out, over the size of the numbers it's worked out from: four
// roundings.
constexpr double Rounding = 4.0 * std::numeric_limits<double>::epsilon();
// How far out, in mm, a pole is that a file has to five decimals. A rate that's no more than twice
// what that can make of it is no way the body goes: where two sides of a patch run on into one
// another, its corner is turned over by it as often as not.
constexpr double PoleOut = 1e-5;
// How far beside a crease it's read, as a share of the face's or the edge's own parameters.
constexpr double Hair = 0x1p-30;

// A unit vector read at a place, or (0, 0, 0), none; and which piece of its curve, or of its
// surface each way, the place is on.
struct Told {
  gp_Vec unit;
  std::array<int, 2> piece;
  bool any() const { return unit.Magnitude() > 0.0; }
};

// The direction `at(w)` reads at an edge's parameter `u`, or, where it reads none, the one it
// tends to there from the side of `far`, one of the edge's ends; none if that can't be told.
// It's told from the nearest four places that are all read, each twice as far from `u` as the
// one before: the parabola through the first three says one answer, and through the last three
// another, and the two must agree. Where they don't, the surface turns too fast there to tell.
// All four must be in the first eighth of the piece beside `u`: past its end the surface can be
// any other shape, and they'd agree on that one, and over much of it they can agree by chance.
template <typename At>
gp_Vec tends_to(const At &at, double u, double far) {
  const Told here = at(u);
  if (here.any()) {
    return here.unit;
  }
  constexpr double nearest = 0x1p-40;
  const std::array<int, 2> piece = at(u + nearest * (far - u)).piece;
  for (double part = nearest; part <= 0x1p-6; part *= 2.0) {
    // (A little short of the far end, which another piece can start at.)
    if (at(u + 63.0 * part * (far - u)).piece != piece) {
      break;
    }
    gp_Vec read[4];
    int found = 0;
    for (double beside = part; found < 4; ++found, beside *= 2.0) {
      const Told there = at(u + beside * (far - u));
      if (!there.any()) {
        break;
      }
      read[found] = there.unit;
    }
    if (found < 4) {
      continue;
    }
    auto parabola = [&](int i) {
      return (read[i] * 8.0 - read[i + 1] * 6.0 + read[i + 2]) / 3.0;
    };
    const gp_Vec out = parabola(0);
    const bool agree = (out - parabola(1)).Magnitude() <= TendsApart;
    return agree ? out : gp_Vec(0.0, 0.0, 0.0);
  }
  return gp_Vec(0.0, 0.0, 0.0);
}

// The piece of a spline that holds a parameter: its number, the first of the degree + 1 poles
// it's worked out from, counted from 0, and how far its rate can be out for each its poles are.
// A polynomial's rate is its degree over its piece's length, times how far apart two of its
// poles are.
struct Piece {
  int number;
  int pole;
  double gain;
};

Piece piece_at(const TColStd_Array1OfReal &knots, const TColStd_Array1OfInteger &mults,
               int degree, bool periodic, double at) {
  int i = 0;
  double within = at;
  BSplCLib::LocateParameter(degree, knots, &mults, at, periodic, i, within);
  return Piece{i, BSplCLib::PoleIndex(degree, i, periodic, mults),
               2.0 * degree / (knots(i + 1) - knots(i))};
}

struct Pole {
  gp_Pnt at;
  double weight;
};

// How far out rounding puts a point of a spline, and how uneven the weights are that it's worked
// out by: the greatest over the least, 1 for one without any.
struct PolesOut {
  double point;
  double uneven;
};

// That of one worked out from (`degree_u` + 1) × (`degree_v` + 1) poles, `pole(i, j)`:
// - each pole is itself a rounding of how far from 0 it is;
// - OCCT adds up a piece by the powers of its parameter, which can each be three times as large
//   for each degree as the poles are apart. To the third degree that's within the four
//   roundings, and past it goes by the greater of the two;
// - a rational one is worked out from its poles times their weights, which don't come to how
//   far apart they are, over a weight; and in its rate a pole weighs as much more again, which
//   is in the rate's gain.
template <typename At>
PolesOut poles_out(int degree_u, int degree_v, const At &pole) {
  const gp_Pnt first = pole(0, 0).at;
  double reach = 0.0;
  double apart = 0.0;
  double least = std::numeric_limits<double>::infinity();
  double most = 0.0;
  for (int i = 0; i <= degree_u; ++i) {
    for (int j = 0; j <= degree_v; ++j) {
      const Pole one = pole(i, j);
      reach = std::max(reach, one.at.Distance(gp::Origin()));
      apart = std::max(apart, one.at.Distance(first));
      least = std::min(least, one.weight);
      most = std::max(most, one.weight);
    }
  }
  double powers = most > least ? reach : apart;
  for (int degree = 3; degree < std::max(degree_u, degree_v); ++degree) {
    powers *= 3.0;
  }
  const double uneven = most / least;
  return PolesOut{Rounding * std::max(reach, powers) * uneven, uneven};
}

// How far out a point of a curve may be, and its rate; how far its rate's own rate for each its
// rate is; and the piece of it that's of.
struct CurveOut {
  double point;
  double rate;
  double gain;
  int piece;
};

CurveOut spline_out(const TColgp_Array1OfPnt &poles, const TColStd_Array1OfReal *weights,
                    int degree, const Piece &piece) {
  const PolesOut out = poles_out(degree, 0, [&](int i, int) {
    const int at = poles.Lower() + (piece.pole + i) % poles.Length();
    return Pole{poles(at), weights == nullptr ? 1.0 : (*weights)(at)};
  });
  const double gain = piece.gain * out.uneven;
  return CurveOut{out.point, out.point * gain, gain, piece.number};
}

CurveOut curve_out(const Adaptor3d_Curve &curve, double u) {
  gp_Pnt centre;
  switch (curve.GetType()) {
  case GeomAbs_Line:
    centre = curve.Line().Location();
    break;
  case GeomAbs_Circle:
    centre = curve.Circle().Location();
    break;
  case GeomAbs_Ellipse:
    centre = curve.Ellipse().Location();
    break;
  case GeomAbs_Hyperbola:
    centre = curve.Hyperbola().Location();
    break;
  case GeomAbs_Parabola:
    centre = curve.Parabola().Location();
    break;
  case GeomAbs_BezierCurve: {
    const Handle(Geom_BezierCurve) spline = curve.Bezier();
    return spline_out(spline->Poles(), spline->Weights(), spline->Degree(),
                      Piece{0, 0, 2.0 * spline->Degree()});
  }
  case GeomAbs_BSplineCurve: {
    const Handle(Geom_BSplineCurve) spline = curve.BSpline();
    return spline_out(spline->Poles(), spline->Weights(), spline->Degree(),
                      piece_at(spline->Knots(), spline->Multiplicities(), spline->Degree(),
                               spline->IsPeriodic(), u));
  }
  case GeomAbs_OffsetCurve: {
    // It's off the curve under it square to that one's direction.
    const Handle(Geom_OffsetCurve) offset = curve.OffsetCurve();
    const GeomAdaptor_Curve basis(offset->BasisCurve());
    const CurveOut under = curve_out(basis, u);
    const double turns = std::abs(offset->Offset()) / basis.DN(u, 1).Magnitude();
    return CurveOut{under.point + turns * under.rate,
                    under.rate * (1.0 + turns * under.gain), under.gain, under.piece};
  }
  default:
    // No curve OCCT keeps in a body.
    throw Standard_Failure("a curve of an unknown kind");
  }
  // Worked out about its centre, or its line's start, by its own sizes.
  gp_Pnt point;
  gp_Vec rate;
  curve.D1(u, point, rate);
  const double size = point.Distance(centre);
  return CurveOut{Rounding * (centre.Distance(gp::Origin()) + size),
                  Rounding * (size + rate.Magnitude()), 1.0, 0};
}

// How far out a surface's two rates may be at (u, v); how far each one's own rate is for each
// that is; and the piece of it that's of each way.
struct SurfaceOut {
  double u;
  double v;
  double gain_u;
  double gain_v;
  std::array<int, 2> piece;
};

SurfaceOut spline_out(const TColgp_Array2OfPnt &poles, const TColStd_Array2OfReal *weights,
                      int degree_u, int degree_v, const Piece &along_u,
                      const Piece &along_v) {
  const PolesOut out = poles_out(degree_u, degree_v, [&](int i, int j) {
    const int row = poles.LowerRow() + (along_u.pole + i) % poles.ColLength();
    const int column = poles.LowerCol() + (along_v.pole + j) % poles.RowLength();
    return Pole{poles(row, column), weights == nullptr ? 1.0 : (*weights)(row, column)};
  });
  const double gain_u = along_u.gain * out.uneven;
  const double gain_v = along_v.gain * out.uneven;
  return SurfaceOut{out.point * gain_u, out.point * gain_v, gain_u, gain_v,
                    {along_u.number, along_v.number}};
}

// The surface an offset one is off, over the same parameters.
GeomAdaptor_Surface basis_of(const GeomAdaptor_Surface &offset) {
  return GeomAdaptor_Surface(
      Handle(Geom_OffsetSurface)::DownCast(offset.Surface())->BasisSurface(),
      offset.FirstUParameter(), offset.LastUParameter(), offset.FirstVParameter(),
      offset.LastVParameter());
}

SurfaceOut surface_out(const GeomAdaptor_Surface &surface, double u, double v) {
  // The sizes a rate that comes to nothing somewhere is worked out from.
  double size = 0.0;
  switch (surface.GetType()) {
  case GeomAbs_Plane:
  case GeomAbs_Cylinder:
    break;
  case GeomAbs_Cone:
    size = surface.Cone().RefRadius() + std::abs(v);
    break;
  case GeomAbs_Sphere:
    size = surface.Sphere().Radius();
    break;
  case GeomAbs_Torus:
    // OCCT takes a part of its rates for nothing within ten roundings of the two (ElSLib).
    size = 2.5 * (surface.Torus().MajorRadius() + surface.Torus().MinorRadius());
    break;
  case GeomAbs_BezierSurface: {
    const Handle(Geom_BezierSurface) spline = surface.Bezier();
    return spline_out(spline->Poles(), spline->Weights(), spline->UDegree(),
                      spline->VDegree(), Piece{0, 0, 2.0 * spline->UDegree()},
                      Piece{0, 0, 2.0 * spline->VDegree()});
  }
  case GeomAbs_BSplineSurface: {
    const Handle(Geom_BSplineSurface) spline = surface.BSpline();
    const Piece along_u = piece_at(spline->UKnots(), spline->UMultiplicities(),
                                   spline->UDegree(), spline->IsUPeriodic(), u);
    const Piece along_v = piece_at(spline->VKnots(), spline->VMultiplicities(),
                                   spline->VDegree(), spline->IsVPeriodic(), v);
    return spline_out(spline->Poles(), spline->Weights(), spline->UDegree(),
                      spline->VDegree(), along_u, along_v);
  }
  case GeomAbs_SurfaceOfExtrusion: {
    // The other way it's straight, by one unit vector everywhere.
    const CurveOut curve = curve_out(*surface.BasisCurve(), u);
    return SurfaceOut{curve.rate, 0.0, curve.gain, 0.0, {curve.piece, 0}};
  }
  case GeomAbs_SurfaceOfRevolution: {
    // Du is square to the axis and to the way from the axis's own point to the curve's.
    const CurveOut curve = curve_out(*surface.BasisCurve(), v);
    const gp_Pnt axis = surface.AxeOfRevolution().Location();
    return SurfaceOut{curve.point + Rounding * axis.Distance(gp::Origin()), curve.rate, 1.0,
                      curve.gain, {0, curve.piece}};
  }
  case GeomAbs_OffsetSurface:
    // Those of the surface under it, whose normal it has.
    return surface_out(basis_of(surface), u, v);
  default:
    // No surface OCCT keeps in a body.
    throw Standard_Failure("a surface of an unknown kind");
  }
  return SurfaceOut{Rounding * size, Rounding * size, 1.0, 1.0, {0, 0}};
}

// Du, Dv, and Du × Dv of a surface at (u, v), and how long each is. Its length over Dv's is how
// long Du is square to Dv, and over Du's the other way.
struct Cross {
  gp_Vec u;
  gp_Vec v;
  gp_Vec way;
  double size;
  double size_u;
  double size_v;
};

Cross cross_at(const GeomAdaptor_Surface &surface, double u, double v) {
  gp_Pnt point;
  gp_Vec du, dv;
  // (Of the surface itself: the adaptor chooses a side of a crease of its own.)
  surface.Surface()->D1(u, v, point, du, dv);
  const gp_Vec way = du.Crossed(dv);
  return Cross{du, dv, way, way.Magnitude(), du.Magnitude(), dv.Magnitude()};
}

// A line of a surface that's one point of the body: along u at that v, or along v at that u. Its
// rate along the line should be nothing there. What it is instead, a tip's poles in a file a hair
// apart or a profile a hair past its axis, says nothing of the wall, and is in the same rate
// beside the line too, up to as much.
struct PointLine {
  bool along_u;
  double at;
};

// The rate of `surface` along `line`, at the place of it nearest (u, v).
gp_Vec hair_of(const GeomAdaptor_Surface &surface, const PointLine &line, double u, double v) {
  return line.along_u ? cross_at(surface, u, line.at).u : cross_at(surface, line.at, v).v;
}

// Those of `surface`'s sides, as OCCT finds them (ShapeAnalysis_Surface): the ones whose ends and
// middle are no farther apart than `together`.
std::vector<PointLine> point_sides(const GeomAdaptor_Surface &surface, double together) {
  const double u0 = surface.FirstUParameter();
  const double u1 = surface.LastUParameter();
  const double v0 = surface.FirstVParameter();
  const double v1 = surface.LastVParameter();
  auto one = [&](const gp_Pnt &a, const gp_Pnt &b, const gp_Pnt &c) {
    return a.Distance(b) <= together && b.Distance(c) <= together && a.Distance(c) <= together;
  };
  std::vector<PointLine> out;
  for (double v : {v0, v1}) {
    if (one(surface.Value(u0, v), surface.Value(0.5 * (u0 + u1), v), surface.Value(u1, v))) {
      out.push_back(PointLine{true, v});
    }
  }
  for (double u : {u0, u1}) {
    if (one(surface.Value(u, v0), surface.Value(u, 0.5 * (v0 + v1)), surface.Value(u, v1))) {
      out.push_back(PointLine{false, u});
    }
  }
  return out;
}

// Those of `face`'s surface: its sides that are, and every line an edge that's a point runs along,
// however far apart the surface has it. A ball's points are its poles, its sides, and it's as
// round beside them as anywhere: STEP's reader can leave such an edge round one, where two others
// meet only as near as a rough file has them. A plane and a cylinder have none.
std::vector<PointLine> point_lines(const TopoDS_Face &face, const GeomAdaptor_Surface &surface,
                                   double together) {
  std::vector<PointLine> out = point_sides(surface, together);
  const GeomAbs_SurfaceType type = surface.GetType();
  if (type == GeomAbs_Plane || type == GeomAbs_Cylinder || type == GeomAbs_Sphere) {
    return out;
  }
  for (TopExp_Explorer on(face, TopAbs_EDGE); on.More(); on.Next()) {
    const TopoDS_Edge &edge = TopoDS::Edge(on.Current());
    double first = 0.0;
    double last = 0.0;
    const Handle(Geom2d_Curve) curve = BRep_Tool::CurveOnSurface(edge, face, first, last);
    if (!BRep_Tool::Degenerated(edge) || curve.IsNull()) {
      continue;
    }
    const gp_Pnt2d a = curve->Value(first);
    const gp_Pnt2d b = curve->Value(last);
    const bool along_u = std::abs(a.Y() - b.Y()) <= Precision::PConfusion();
    const bool along_v = std::abs(a.X() - b.X()) <= Precision::PConfusion();
    if (along_u != along_v) {
      out.push_back(PointLine{along_u, along_u ? a.Y() : a.X()});
    }
  }
  return out;
}

// Whether a surface goes both ways at (u, v): each of its rates there, square to the other, is
// more than its poles being out can make of it. One along `points`, lines of it that are one
// point, has nothing of the poles on them (what it is there is asked of `hair_of`), and of those
// off them no more than they weigh in it: nothing on the line, and half its gain the other way
// for each parameter from it.
bool goes_both_ways(const Cross &cross, const SurfaceOut &out,
                    const std::vector<PointLine> &points, double u, double v) {
  double weigh_u = 1.0;
  double weigh_v = 1.0;
  for (const PointLine &line : points) {
    if (line.along_u) {
      weigh_u = std::min(weigh_u, 0.5 * out.gain_v * std::abs(v - line.at));
    } else {
      weigh_v = std::min(weigh_v, 0.5 * out.gain_u * std::abs(u - line.at));
    }
  }
  return cross.size > 2.0 * PoleOut * weigh_u * out.gain_u * cross.size_v &&
         cross.size > 2.0 * PoleOut * weigh_v * out.gain_v * cross.size_u;
}

// The unit normal of `surface`, Du × Dv, at (u, v); none where it doesn't go both ways, or where
// rounding, or the rates of `points`, may have turned it past `RoundingTurns`.
Told normal_at(const GeomAdaptor_Surface &surface, const std::vector<PointLine> &points,
               double together, double u, double v) {
  SurfaceOut out = surface_out(surface, u, v);
  const Told none{gp_Vec(0.0, 0.0, 0.0), out.piece};
  if (surface.GetType() == GeomAbs_OffsetSurface) {
    // The normal of the surface it's off, or that turned over where it has folded.
    const GeomAdaptor_Surface basis = basis_of(surface);
    const std::vector<PointLine> sides = point_sides(basis, together);
    const Told under = normal_at(basis, sides, together, u, v);
    if (!under.any()) {
      return none;
    }
    for (const PointLine &side : sides) {
      (side.along_u ? out.u : out.v) += hair_of(basis, side, u, v).Magnitude();
    }
    const Cross below = cross_at(basis, u, v);
    const Cross over = cross_at(surface, u, v);
    // How many times as large as what's under it, less than nothing where it has folded. That's
    // out by how far off it is, times how far out the normal's turning is for each millimetre
    // along it: as far as the rates' own rates are, over the squares of how wide it is.
    const double times = over.way.Dot(under.unit) / below.size;
    const double wide_u = below.size / below.size_v;
    const double wide_v = below.size / below.size_u;
    const double turns = std::abs(surface.OffsetValue()) *
                         (out.u * out.gain_u / (wide_u * wide_u) +
                          2.0 * out.u * out.gain_v / (wide_u * wide_v) +
                          out.v * out.gain_v / (wide_v * wide_v));
    const double stretch =
        std::max(over.size_u / below.size_u, over.size_v / below.size_v);
    if (!(goes_both_ways(over, out, points, u, v) &&
          turns * (1.0 + stretch) <= 0.1 * std::abs(times))) {
      return none;
    }
    return times > 0.0 ? under : Told{under.unit.Reversed(), out.piece};
  }
  const Cross cross = cross_at(surface, u, v);
  if (!goes_both_ways(cross, out, points, u, v)) {
    return none;
  }
  const gp_Vec unit = cross.way / cross.size;
  double hair_u = 0.0;
  double hair_v = 0.0;
  for (const PointLine &line : points) {
    // It turns the normal by what of it is along that, the most of any line's, as each is less
    // the farther from its own; but where it's a tenth of the surface's own rate there, which way
    // the surface goes may be its doing.
    const gp_Vec hair = hair_of(surface, line, u, v);
    const double own = cross.size / (line.along_u ? cross.size_v : cross.size_u);
    if (!(hair.Magnitude() <= 0.1 * own)) {
      return none;
    }
    double &most = line.along_u ? hair_u : hair_v;
    most = std::max(most, std::abs(hair.Dot(unit)));
  }
  const double turned =
      ((out.u + hair_u) * cross.size_v + (out.v + hair_v) * cross.size_u) / cross.size;
  return turned <= RoundingTurns ? Told{unit, out.piece} : none;
}

// The normal of `face`'s surface (Du × Dv, whichever way the face is turned) at the parameter
// `u` of `edge`, into `normal`; false if it has none that can be told. `edge` is turned as the
// face has it: a seam has two curves on its face's surface, one for each way, and that's how
// OCCT tells which is asked for. Where the surface closes to a point (a cone's tip, a sphere's
// pole), or its two directions fall into line, the normal is the one it tends to along the edge
// from the side of `far`. `together` is how near two points are one to the body.
bool surface_normal(const TopoDS_Face &face, const TopoDS_Edge &edge, double u, double far,
                    double together, gp_Dir &normal) {
  const BRepAdaptor_Surface placed(face);
  // Where OCCT keeps it, so that how far it's then moved doesn't come into it.
  const GeomAdaptor_Surface &surface = placed.Surface();
  gp_Vec out;
  if (surface.GetType() == GeomAbs_Plane) {
    // The same everywhere, and an edge needs no curve of its own on one.
    out = normal_at(surface, {}, together, 0.0, 0.0).unit;
  } else {
    double first = 0.0;
    double last = 0.0;
    const Handle(Geom2d_Curve) curve = BRep_Tool::CurveOnSurface(edge, face, first, last);
    if (curve.IsNull()) {
      throw Standard_Failure("an edge with no curve on its face's surface");
    }
    // The face is on the left of its edges, and so on the right of one gone along backwards.
    const double left = (edge.Orientation() == TopAbs_REVERSED) == (far > u) ? -1.0 : 1.0;
    const double range_u = surface.LastUParameter() - surface.FirstUParameter();
    const double range_v = surface.LastVParameter() - surface.FirstVParameter();
    const std::vector<PointLine> points = point_lines(face, surface, together);
    out = tends_to(
        [&](double w) {
          gp_Pnt2d at = curve->Value(w);
          // On a crease of the surface it's read a hair on along the edge, as past the crease can
          // be another face's; and where the edge runs along the crease, a hair into the face.
          gp_Pnt2d in;
          gp_Vec2d along;
          curve->D1(w + Hair * (far - w), in, along);
          const double on_u = Hair * (far - w) * along.X() / range_u;
          const double on_v = Hair * (far - w) * along.Y() / range_v;
          auto step = [](double on, double into) {
            return std::abs(on) >= 1e-3 * std::abs(into) ? on : into;
          };
          in.SetCoord(at.X() + step(on_u, -left * on_v) * range_u,
                      at.Y() + step(on_v, left * on_u) * range_v);
          if (surface_out(surface, at.X(), at.Y()).piece !=
              surface_out(surface, in.X(), in.Y()).piece) {
            at = in;
          }
          return normal_at(surface, points, together, at.X(), at.Y());
        },
        u, far);
  }
  if (!(out.Magnitude() > 0.0)) {
    return false;
  }
  // (No location mirrors: `from_brep` refuses one.)
  normal = gp_Dir(out).Transformed(placed.Trsf());
  return true;
}

// The direction of `placed` along itself at its parameter `u`, or the one it tends to from the
// side of `far`; none if that can't be told. `goes` is whether it was seen to get anywhere: one
// whose rate over the whole of it is nowhere past what OCCT tells two points apart by is a
// point.
gp_Vec curve_direction(const BRepAdaptor_Curve &placed, double u, double far, bool &goes) {
  if (!placed.Is3DCurve()) {
    throw Standard_Failure("an edge with no curve of its own");
  }
  const GeomAdaptor_Curve &curve = placed.Curve();
  const double range = placed.LastParameter() - placed.FirstParameter();
  goes = false;
  const gp_Vec out = tends_to(
      [&](double w) {
        // Where the curve has a corner it's read a hair from it, as a surface is on a crease.
        const double in = w + Hair * (far - w);
        const double at = curve_out(curve, w).piece == curve_out(curve, in).piece ? w : in;
        gp_Pnt point;
        gp_Vec rate;
        curve.Curve()->D1(at, point, rate);
        const double size = rate.Magnitude();
        const bool gets = size * range > Precision::Confusion();
        goes = goes || gets;
        const CurveOut off = curve_out(curve, at);
        const bool told = gets && off.rate / size <= RoundingTurns;
        return Told{told ? rate / size : gp_Vec(0.0, 0.0, 0.0), {off.piece, 0}};
      },
      u, far);
  return out.Transformed(placed.Trsf());
}

// The uses of `edge` by the boundaries of `faces`, in order of their numbers, one along the
// edge's curve before one against it. A face that closes on itself along the edge has one of
// each, and so has a face the edge lies inside (an internal edge, which a boolean can leave).
// A face that bounds nothing (one internal or external to its solid) has none, nor has a face
// the edge lies outside.
rust::Vec<EdgeUse> edge_uses(const ShapeMap &faces, const TopoDS_Edge &edge) {
  rust::Vec<EdgeUse> uses;
  for (int number = 1; number <= faces.Extent(); ++number) {
    const TopAbs_Orientation out = faces(number).Orientation();
    if (out != TopAbs_FORWARD && out != TopAbs_REVERSED) {
      continue;
    }
    size_t along = 0;
    size_t against = 0;
    for (TopExp_Explorer on(faces(number).Oriented(TopAbs_FORWARD), TopAbs_EDGE); on.More();
         on.Next()) {
      if (!on.Current().IsSame(edge)) {
        continue;
      }
      const TopAbs_Orientation way = on.Current().Orientation();
      if (way == TopAbs_FORWARD || way == TopAbs_INTERNAL) {
        ++along;
      }
      if (way == TopAbs_REVERSED || way == TopAbs_INTERNAL) {
        ++against;
      }
    }
    EdgeUse use{};
    use.face = static_cast<uint32_t>(number);
    use.reversed = out == TopAbs_REVERSED;
    for (size_t i = 0; i < along + against; ++i) {
      use.against = i >= along;
      uses.push_back(use);
    }
  }
  return uses;
}
} // namespace

EdgeAt edge_at(const Shape &shape, uint32_t index, const Point3 &point) {
  EdgeAt out{};
  ShapeMap edges;
  TopExp::MapShapes(shape.shape, TopAbs_EDGE, edges);
  out.edges = static_cast<uint32_t>(edges.Extent());
  if (index == 0 || index > out.edges) {
    return out;
  }
  // Forward: along its own curve.
  const TopoDS_Edge edge =
      TopoDS::Edge(edges(static_cast<int>(index)).Oriented(TopAbs_FORWARD));
  out.degenerate = BRep_Tool::Degenerated(edge);
  if (out.degenerate) {
    return out;
  }
  const BRepAdaptor_Curve curve(edge);
  const double first = curve.FirstParameter();
  const double last = curve.LastParameter();
  const gp_Pnt asked(point.x, point.y, point.z);
  const double u = nearest_parameter(curve, asked);
  // The end most of the edge is toward: what the edge has none of at the point is told from
  // that side.
  const double far = last - u >= u - first ? last : first;
  // How near two points are one to the body here: as OCCT tells them apart, or, in a rough
  // file, as the edge's own ends say.
  const double together =
      std::max(Precision::Confusion(), BRep_Tool::MaxTolerance(edge, TopAbs_VERTEX));
  bool goes = false;
  const gp_Vec direction = curve_direction(curve, u, far, goes);
  if (!goes) {
    out.degenerate = true;
    return out;
  }
  out.has_direction = direction.Magnitude() > 0.0;
  if (out.has_direction) {
    out.direction = point3(gp_Dir(direction).XYZ());
  }
  const gp_Pnt at = curve.Value(u);
  out.at = point3(at.XYZ());
  out.distance = at.Distance(asked);
  out.tolerance = BRep_Tool::Tolerance(edge);
  for (TopExp_Explorer on(edge, TopAbs_VERTEX); on.More(); on.Next()) {
    const TopoDS_Vertex &vertex = TopoDS::Vertex(on.Current());
    out.vertices.push_back(
        NearVertex{BRep_Tool::Pnt(vertex).Distance(asked), BRep_Tool::Tolerance(vertex)});
  }
  ShapeMap faces;
  TopExp::MapShapes(shape.shape, TopAbs_FACE, faces);
  out.uses = edge_uses(faces, edge);
  for (EdgeUse &use : out.uses) {
    const TopoDS_Face face =
        TopoDS::Face(faces(static_cast<int>(use.face)).Oriented(TopAbs_FORWARD));
    const TopoDS_Edge way =
        TopoDS::Edge(edge.Oriented(use.against ? TopAbs_REVERSED : TopAbs_FORWARD));
    gp_Dir normal;
    use.has_normal = surface_normal(face, way, u, far, together, normal);
    if (use.has_normal) {
      use.normal = point3(normal.XYZ());
    }
  }
  return out;
}

double bounding_diagonal(const Shape &shape) {
  Bnd_Box box;
  BRepBndLib::Add(shape.shape, box);
  return box.IsVoid() ? 0.0 : std::sqrt(box.SquareExtent());
}

double bounding_reach(const Shape &shape) {
  Bnd_Box box;
  BRepBndLib::Add(shape.shape, box);
  if (box.IsVoid()) {
    return 0.0;
  }
  double x0, y0, z0, x1, y1, z1;
  box.Get(x0, y0, z0, x1, y1, z1);
  double reach = 0.0;
  for (double c : {x0, y0, z0, x1, y1, z1}) {
    reach = std::max(reach, std::abs(c));
  }
  return reach;
}

std::unique_ptr<Tessellation> tessellate(const Shape &shape, double deflection) {
  // Mesh a copy. Meshing changes the shape it meshes: OCCT stores the mesh on it (where
  // later meshing would reuse it) and updates edge flags, which changes the shape's B-rep
  // bytes. The copy shares the geometry but not the topology those live on.
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(shape.shape, false, false).Shape();
  // isRelative = false, angular deflection 0.5 rad, isInParallel = false (deterministic).
  BRepMesh_IncrementalMesh mesher(copy, deflection, false, 0.5, false);
  if (!mesher.IsDone()) {
    throw Standard_Failure("the shape couldn't be meshed");
  }
  auto out = std::make_unique<Tessellation>();

  ShapeMap faces;
  TopExp::MapShapes(copy, TopAbs_FACE, faces);
  for (int i = 1; i <= faces.Extent(); ++i) {
    const TopoDS_Face face = TopoDS::Face(faces(i));
    TopLoc_Location location;
    const Handle(Poly_Triangulation) mesh = BRep_Tool::Triangulation(face, location);
    if (mesh.IsNull()) {
      // No triangles: a count of 0, from which Rust finds the faces left unmeshed.
      out->face_triangles_.push_back(0);
      continue;
    }
    const gp_Trsf transform = location.Transformation();
    const uint32_t base = static_cast<uint32_t>(out->positions_.size() / 3);
    // A reversed face's triangles wind the other way, and its normals point the other way,
    // so both still face out of the solid. (No location mirrors: `from_brep` refuses one.)
    const bool reversed = face.Orientation() == TopAbs_REVERSED;
    // Each node's normal is the face's surface normal at the node's (u, v). Where the surface
    // has none, it's the average of the node's triangles' normals. This is OCCT's own
    // ComputeNormals, which FreeCAD's display uses; it keeps them as floats. Each normal is
    // turned with the face, like its node.
    BRepLib_ToolTriangulatedShape::ComputeNormals(face, mesh);
    for (int n = 1; n <= mesh->NbNodes(); ++n) {
      const gp_Pnt p = mesh->Node(n).Transformed(transform);
      out->positions_.insert(out->positions_.end(), {p.X(), p.Y(), p.Z()});
      gp_Dir normal = mesh->Normal(n);
      if (reversed) {
        normal.Reverse();
      }
      normal.Transform(transform);
      out->normals_.insert(out->normals_.end(), {static_cast<float>(normal.X()),
                                                 static_cast<float>(normal.Y()),
                                                 static_cast<float>(normal.Z())});
    }
    for (int t = 1; t <= mesh->NbTriangles(); ++t) {
      int a, b, c;
      mesh->Triangle(t).Get(a, b, c);
      if (reversed) {
        std::swap(b, c);
      }
      out->triangles_.insert(out->triangles_.end(),
                             {base + static_cast<uint32_t>(a - 1),
                              base + static_cast<uint32_t>(b - 1),
                              base + static_cast<uint32_t>(c - 1)});
    }
    out->face_triangles_.push_back(static_cast<uint32_t>(mesh->NbTriangles()));
  }

  ShapeMap edges;
  TopExp::MapShapes(copy, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge edge = TopoDS::Edge(edges(i));
    if (BRep_Tool::Degenerated(edge)) {
      out->edge_points_per_edge_.push_back(0);
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    const GCPnts_TangentialDeflection points(curve, 0.5, deflection);
    for (int k = 1; k <= points.NbPoints(); ++k) {
      const gp_Pnt p = points.Value(k);
      out->edge_points_.insert(out->edge_points_.end(), {p.X(), p.Y(), p.Z()});
    }
    out->edge_points_per_edge_.push_back(static_cast<uint32_t>(points.NbPoints()));
  }

  // Each vertex's own point, of the shape as given (the copy's are the same vertices'), in
  // the order describe numbers them.
  ShapeMap vertices;
  TopExp::MapShapes(shape.shape, TopAbs_VERTEX, vertices);
  for (int i = 1; i <= vertices.Extent(); ++i) {
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(vertices(i)));
    out->vertex_points_.insert(out->vertex_points_.end(), {p.X(), p.Y(), p.Z()});
  }
  return out;
}

std::unique_ptr<ExportTriangulation> export_mesh(const Shape &shape, double tolerance,
                                                 double angle, bool force_face_deflection) {
  // Mesh a copy, as tessellate does, so the shape's own bytes don't change.
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(shape.shape, false, false).Shape();
  // As FreeCAD's export (BRepMesh_IncrementalMesh(shape, tolerance, false, angle, true),
  // whose other parameters are IMeshTools_Parameters' defaults): Relative false, but
  // InParallel false (deterministic). ForceFaceDeflection drops only the floors under a
  // face's deflection (BRepMesh_Deflection.cxx:137).
  IMeshTools_Parameters parameters;
  parameters.Deflection = tolerance;
  parameters.Angle = angle;
  parameters.Relative = false;
  parameters.InParallel = false;
  parameters.ForceFaceDeflection = force_face_deflection;
  BRepMesh_IncrementalMesh mesher(copy, parameters);
  if (!mesher.IsDone()) {
    throw Standard_Failure("the shape couldn't be meshed");
  }
  auto out = std::make_unique<ExportTriangulation>();
  ShapeMap faces;
  TopExp::MapShapes(copy, TopAbs_FACE, faces);
  ShapeMap edges;
  TopExp::MapShapes(copy, TopAbs_EDGE, edges);
  ShapeMap vertices;
  TopExp::MapShapes(copy, TopAbs_VERTEX, vertices);
  // Faces some solid's shell holds, by number, to find those in none.
  std::vector<bool> in_solid(static_cast<size_t>(faces.Extent()) + 1, false);
  uint32_t shell_count = 0;
  for (TopExp_Explorer solids(copy, TopAbs_SOLID); solids.More(); solids.Next()) {
    const TopoDS_Solid solid = TopoDS::Solid(solids.Current());
    const TopoDS_Shell outer = BRepClass3d::OuterShell(solid);
    for (TopExp_Explorer shells(solid, TopAbs_SHELL); shells.More(); shells.Next()) {
      const TopoDS_Shape &shell = shells.Current();
      out->shell_solids_.push_back(out->solids_);
      out->shell_outer_.push_back(shell.IsSame(outer) ? 1 : 0);
      // Each face as the shell holds it: the explorer composes the shell's orientation and
      // the solid's into the face's, so a reversed face winds the other way, outward.
      for (TopExp_Explorer explorer(shell, TopAbs_FACE); explorer.More(); explorer.Next()) {
        const TopoDS_Face face = TopoDS::Face(explorer.Current());
        const int number = faces.FindIndex(face);
        in_solid[static_cast<size_t>(number)] = true;
        const TopAbs_Orientation orientation = face.Orientation();
        if (orientation != TopAbs_FORWARD && orientation != TopAbs_REVERSED) {
          // INTERNAL and EXTERNAL faces bound no change of material: reported apart, with
          // their shell, for the core to leave out and say so (a shell of nothing else,
          // as OCCT's general fuse makes of a face inside a solid, is a membrane).
          out->unoriented_faces_.push_back(static_cast<uint32_t>(number));
          out->unoriented_shells_.push_back(shell_count);
          continue;
        }
        const uint32_t use = static_cast<uint32_t>(out->face_nodes_.size());
        out->face_numbers_.push_back(static_cast<uint32_t>(number));
        out->face_shells_.push_back(shell_count);
        // The largest tolerance of the face, its edges, and its vertices: OCCT meshes the
        // face no finer than twice it (BRepMesh_Deflection.cxx:149-152).
        out->face_tolerances_.push_back(BRepMesh_ShapeTool::MaxFaceTolerance(face));
        TopLoc_Location location;
        const Handle(Poly_Triangulation) mesh = BRep_Tool::Triangulation(face, location);
        if (mesh.IsNull()) {
          out->face_nodes_.push_back(0);
          out->face_triangles_.push_back(0);
          out->face_deflections_.push_back(0.0);
          continue;
        }
        const gp_Trsf transform = location.Transformation();
        const uint32_t base = static_cast<uint32_t>(out->nodes_.size() / 3);
        for (int n = 1; n <= mesh->NbNodes(); ++n) {
          const gp_Pnt p = mesh->Node(n).Transformed(transform);
          out->nodes_.insert(out->nodes_.end(), {p.X(), p.Y(), p.Z()});
        }
        const bool reversed = orientation == TopAbs_REVERSED;
        for (int t = 1; t <= mesh->NbTriangles(); ++t) {
          int a, b, c;
          mesh->Triangle(t).Get(a, b, c);
          if (reversed) {
            std::swap(b, c);
          }
          out->triangles_.insert(out->triangles_.end(),
                                 {base + static_cast<uint32_t>(a - 1),
                                  base + static_cast<uint32_t>(b - 1),
                                  base + static_cast<uint32_t>(c - 1)});
        }
        out->face_nodes_.push_back(static_cast<uint32_t>(mesh->NbNodes()));
        out->face_triangles_.push_back(static_cast<uint32_t>(mesh->NbTriangles()));
        out->face_deflections_.push_back(mesh->Deflection());
        // The face's polygon on each of its edges. A seam is visited twice, once each way,
        // and BRep_Tool gives each orientation its own polygon.
        for (TopExp_Explorer edge_explorer(face, TopAbs_EDGE); edge_explorer.More();
             edge_explorer.Next()) {
          const TopoDS_Edge edge = TopoDS::Edge(edge_explorer.Current());
          TopoDS_Vertex first, last;
          // The edge's own vertices, at its first and last parameter, whatever its
          // orientation: the polygon's nodes run in the parameter's order.
          TopExp::Vertices(edge, first, last);
          const Handle(Poly_PolygonOnTriangulation) polygon =
              BRep_Tool::PolygonOnTriangulation(edge, mesh, location);
          out->edge_faces_.push_back(use);
          out->edge_numbers_.push_back(static_cast<uint32_t>(edges.FindIndex(edge)));
          out->edge_degenerate_.push_back(BRep_Tool::Degenerated(edge) ? 1 : 0);
          out->edge_vertices_.push_back(static_cast<uint32_t>(vertices.FindIndex(first)));
          out->edge_vertices_.push_back(static_cast<uint32_t>(vertices.FindIndex(last)));
          if (polygon.IsNull()) {
            out->edge_deflections_.push_back(0.0);
            out->edge_node_counts_.push_back(0);
            continue;
          }
          out->edge_deflections_.push_back(polygon->Deflection());
          const TColStd_Array1OfInteger &nodes = polygon->Nodes();
          for (int k = nodes.Lower(); k <= nodes.Upper(); ++k) {
            out->edge_nodes_.push_back(base + static_cast<uint32_t>(nodes(k) - 1));
          }
          out->edge_node_counts_.push_back(static_cast<uint32_t>(nodes.Length()));
        }
      }
      ++shell_count;
    }
    ++out->solids_;
  }
  for (int i = 1; i <= faces.Extent(); ++i) {
    if (!in_solid[static_cast<size_t>(i)]) {
      out->loose_faces_.push_back(static_cast<uint32_t>(i));
    }
  }
  return out;
}

namespace {
Kind kind_of(TopAbs_ShapeEnum type) {
  switch (type) {
  case TopAbs_VERTEX:
    return Kind::Vertex;
  case TopAbs_EDGE:
    return Kind::Edge;
  case TopAbs_FACE:
    return Kind::Face;
  case TopAbs_SOLID:
    return Kind::Solid;
  default:
    return Kind::Other;
  }
}

// A result's elements, mapped once for its operation however many inputs it has: a
// copies boolean has up to a thousand, and mapping its result for each was most of its time.
struct ResultMaps {
  // Indexed by Kind's values, which lib.rs fixes at Vertex 0, Edge 1, Face 2, Solid 3.
  static_assert(static_cast<uint8_t>(Kind::Vertex) == 0 && static_cast<uint8_t>(Kind::Edge) == 1 &&
                    static_cast<uint8_t>(Kind::Face) == 2 && static_cast<uint8_t>(Kind::Solid) == 3,
                "kinds[] is indexed by Kind");
  ShapeMap kinds[4];
  explicit ResultMaps(const TopoDS_Shape &result) {
    TopExp::MapShapes(result, TopAbs_VERTEX, kinds[0]);
    TopExp::MapShapes(result, TopAbs_EDGE, kinds[1]);
    TopExp::MapShapes(result, TopAbs_FACE, kinds[2]);
    TopExp::MapShapes(result, TopAbs_SOLID, kinds[3]);
  }
};

// Reports what `maker` did to input `input` (`source`): for each of its faces, edges, and
// vertices, whether the result has it unchanged (the same sub-shape: TShape and location),
// and what OCCT says it was modified into and generated, each numbered in the result
// (0 when the result doesn't have it) with its position in OCCT's list. Facts only; Rust
// decides what to keep. For each element the Kept entry comes first: Rust relies on it.
// OCCT's IsDeleted isn't asked: it's wrong for fillets (docs/ports/history.md).
void capture_history(BRepBuilderAPI_MakeShape &maker, uint32_t input,
                     const TopoDS_Shape &source, const ResultMaps &maps,
                     rust::Vec<HistoryEntry> &history) {
  const ShapeMap *results = maps.kinds;
  for (TopAbs_ShapeEnum type : {TopAbs_FACE, TopAbs_EDGE, TopAbs_VERTEX}) {
    const Kind input_kind = kind_of(type);
    ShapeMap inputs;
    TopExp::MapShapes(source, type, inputs);
    for (int i = 1; i <= inputs.Extent(); ++i) {
      const TopoDS_Shape &element = inputs(i);
      auto record = [&](Relation relation, const TopoDS_Shape &output, uint32_t position) {
        const Kind kind = kind_of(output.ShapeType());
        const int index =
            kind == Kind::Other ? 0 : results[static_cast<uint8_t>(kind)].FindIndex(output);
        history.push_back(HistoryEntry{input, input_kind, static_cast<uint32_t>(i), relation,
                                       kind, static_cast<uint32_t>(index), position});
      };
      if (results[static_cast<uint8_t>(input_kind)].Contains(element)) {
        record(Relation::Kept, element, 0);
      }
      uint32_t position = 0;
      for (const TopoDS_Shape &output : maker.Modified(element)) {
        record(Relation::Modified, output, ++position);
      }
      position = 0;
      for (const TopoDS_Shape &output : maker.Generated(element)) {
        record(Relation::Generated, output, ++position);
      }
    }
  }
}
} // namespace

Counts count_elements(const Shape &shape) {
  return Counts{count_distinct(shape.shape, TopAbs_FACE), count_distinct(shape.shape, TopAbs_EDGE),
                count_distinct(shape.shape, TopAbs_VERTEX),
                count_distinct(shape.shape, TopAbs_SOLID)};
}

TopologyFacts topology(const Shape &shape) {
  ShapeMap faces, edges, vertices;
  TopExp::MapShapes(shape.shape, TopAbs_FACE, faces);
  TopExp::MapShapes(shape.shape, TopAbs_EDGE, edges);
  TopExp::MapShapes(shape.shape, TopAbs_VERTEX, vertices);
  TopologyFacts facts;
  // Appends the numbers in `all` of `element`'s sub-shapes of `kind`, in MapShapes order,
  // and returns how many there were.
  auto list = [](const TopoDS_Shape &element, TopAbs_ShapeEnum kind, const ShapeMap &all,
                 rust::Vec<uint32_t> &out) {
    ShapeMap sub;
    if (!element.IsNull()) {
      TopExp::MapShapes(element, kind, sub);
    }
    for (int i = 1; i <= sub.Extent(); ++i) {
      out.push_back(static_cast<uint32_t>(all.FindIndex(sub(i))));
    }
    return static_cast<uint32_t>(sub.Extent());
  };
  for (int i = 1; i <= faces.Extent(); ++i) {
    const TopoDS_Face &face = TopoDS::Face(faces(i));
    facts.face_edge_counts.push_back(list(face, TopAbs_EDGE, edges, facts.face_edges));
    facts.outer_edge_counts.push_back(
        list(BRepTools::OuterWire(face), TopAbs_EDGE, edges, facts.outer_edges));
  }
  for (int i = 1; i <= edges.Extent(); ++i) {
    facts.edge_vertex_counts.push_back(list(edges(i), TopAbs_VERTEX, vertices, facts.edge_vertices));
  }
  ShapeMap solids;
  TopExp::MapShapes(shape.shape, TopAbs_SOLID, solids);
  for (int i = 1; i <= solids.Extent(); ++i) {
    facts.solid_face_counts.push_back(list(solids(i), TopAbs_FACE, faces, facts.solid_faces));
  }
  return facts;
}

EdgeFacts edge_facts(const Shape &shape) {
  ShapeMap edges, vertices, faces;
  TopExp::MapShapes(shape.shape, TopAbs_EDGE, edges);
  TopExp::MapShapes(shape.shape, TopAbs_VERTEX, vertices);
  TopExp::MapShapes(shape.shape, TopAbs_FACE, faces);
  TopTools_IndexedDataMapOfShapeListOfShape ancestors;
  TopExp::MapShapesAndAncestors(shape.shape, TopAbs_EDGE, TopAbs_FACE, ancestors);
  EdgeFacts facts;
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge &edge = TopoDS::Edge(edges(i));
    TopoDS_Vertex first, last;
    TopExp::Vertices(edge, first, last);
    auto number = [&](const TopoDS_Vertex &v) {
      return v.IsNull() ? 0u : static_cast<uint32_t>(vertices.FindIndex(v));
    };
    bool seam = false;
    uint32_t count = 0;
    if (const TopTools_ListOfShape *on = ancestors.Seek(edge)) {
      for (const TopoDS_Shape &face : *on) {
        facts.faces.push_back(static_cast<uint32_t>(faces.FindIndex(face)));
        seam = seam || BRep_Tool::IsClosed(edge, TopoDS::Face(face));
        ++count;
      }
    }
    facts.edges.push_back(
        EdgeFact{BRep_Tool::Degenerated(edge), seam, number(first), number(last), count});
  }
  return facts;
}

struct Dressing::Impl {
  TopoDS_Shape shape;
  ShapeMap edges;
  ShapeMap vertices;
  ShapeMap faces;
  // The fillet or the chamfer: `maker` owns it, never null, and exactly one of `fillet` and
  // `chamfer` points to it too.
  std::unique_ptr<BRepFilletAPI_LocalOperation> maker;
  BRepFilletAPI_MakeFillet *fillet = nullptr;
  BRepFilletAPI_MakeChamfer *chamfer = nullptr;

  const TopoDS_Edge &edge(uint32_t n) const {
    // Rust checks the numbers; this guards the map itself.
    if (n < 1 || static_cast<int>(n) > edges.Extent()) {
      throw Standard_Failure("edge number out of range");
    }
    return TopoDS::Edge(edges(static_cast<int>(n)));
  }
  const TopoDS_Face &face(uint32_t n) const {
    if (n < 1 || static_cast<int>(n) > faces.Extent()) {
      throw Standard_Failure("face number out of range");
    }
    return TopoDS::Face(faces(static_cast<int>(n)));
  }
  BRepFilletAPI_MakeChamfer &chamfer_maker() const {
    if (chamfer == nullptr) {
      throw Standard_Failure("not a chamfer");
    }
    return *chamfer;
  }
};

Dressing::Dressing(const TopoDS_Shape &shape, Of of) : impl_(std::make_unique<Impl>()) {
  impl_->shape = shape;
  TopExp::MapShapes(shape, TopAbs_EDGE, impl_->edges);
  TopExp::MapShapes(shape, TopAbs_VERTEX, impl_->vertices);
  TopExp::MapShapes(shape, TopAbs_FACE, impl_->faces);
  if (of == Of::Chamfer) {
    auto chamfer = std::make_unique<BRepFilletAPI_MakeChamfer>(shape);
    impl_->chamfer = chamfer.get();
    impl_->maker = std::move(chamfer);
  } else {
    auto fillet = std::make_unique<BRepFilletAPI_MakeFillet>(shape);
    impl_->fillet = fillet.get();
    impl_->maker = std::move(fillet);
  }
}

Dressing::~Dressing() = default;

void Dressing::add_fillet(uint32_t edge, double radius) {
  if (impl_->fillet == nullptr) {
    throw Standard_Failure("not a fillet");
  }
  impl_->fillet->Add(radius, impl_->edge(edge));
}

void Dressing::add_distances(uint32_t edge, uint32_t face, double distance, double other) {
  impl_->chamfer_maker().Add(distance, other, impl_->edge(edge), impl_->face(face));
}

void Dressing::add_distance_angle(uint32_t edge, uint32_t face, double distance,
                                  double radians) {
  impl_->chamfer_maker().AddDA(distance, radians, impl_->edge(edge), impl_->face(face));
}

uint32_t Dressing::contour_of(uint32_t edge) const {
  return static_cast<uint32_t>(impl_->maker->Contour(impl_->edge(edge)));
}

rust::Vec<uint32_t> Dressing::contour_edges(uint32_t contour) const {
  const BRepFilletAPI_LocalOperation &maker = *impl_->maker;
  const int ic = static_cast<int>(contour);
  if (ic < 1 || ic > maker.NbContours()) {
    throw Standard_Failure("contour number out of range");
  }
  rust::Vec<uint32_t> out;
  for (int j = 1; j <= maker.NbEdges(ic); ++j) {
    out.push_back(static_cast<uint32_t>(impl_->edges.FindIndex(maker.Edge(ic, j))));
  }
  return out;
}

std::unique_ptr<Shape> Dressing::build(rust::Vec<HistoryEntry> &history) {
  BRepFilletAPI_LocalOperation &maker = *impl_->maker;
  maker.Build();
  if (!maker.IsDone()) {
    throw Standard_Failure(impl_->fillet != nullptr ? "the fillet couldn't be built"
                                                    : "the chamfer couldn't be built");
  }
  const TopoDS_Shape result = maker.Shape();
  capture_history(maker, 0, impl_->shape, ResultMaps(result), history);
  return std::make_unique<Shape>(Shape{result});
}

namespace {
// The report of `maker` (a fillet's, or a chamfer's through Silico's OCCT patch 0002), which
// share it but not a base class that declares it.
template <class Maker>
rust::Vec<uint32_t> faulty_contours_of(const Maker &maker) {
  rust::Vec<uint32_t> out;
  for (int i = 1; i <= maker.NbFaultyContours(); ++i) {
    out.push_back(static_cast<uint32_t>(maker.FaultyContour(i)));
  }
  return out;
}

template <class Maker>
rust::Vec<uint32_t> faulty_vertices_of(const Maker &maker, const ShapeMap &vertices) {
  rust::Vec<uint32_t> out;
  for (int i = 1; i <= maker.NbFaultyVertices(); ++i) {
    // 0 for a vertex not of the shape, at which no edge ends.
    out.push_back(static_cast<uint32_t>(vertices.FindIndex(maker.FaultyVertex(i))));
  }
  return out;
}

template <class Maker> bool contour_failed_of(const Maker &maker, uint32_t contour) {
  const int ic = static_cast<int>(contour);
  // `NbContours` counts the given contours only: it stops at the first stripe without a
  // spine, as are the corner stripes building appends, whose status can't be read.
  if (ic < 1 || ic > maker.NbContours()) {
    throw Standard_Failure("contour number out of range");
  }
  return maker.StripeStatus(ic) != ChFiDS_Ok;
}
} // namespace

rust::Vec<uint32_t> Dressing::faulty_contours() const {
  return impl_->fillet != nullptr ? faulty_contours_of(*impl_->fillet)
                                  : faulty_contours_of(impl_->chamfer_maker());
}

rust::Vec<uint32_t> Dressing::faulty_vertices() const {
  return impl_->fillet != nullptr ? faulty_vertices_of(*impl_->fillet, impl_->vertices)
                                  : faulty_vertices_of(impl_->chamfer_maker(), impl_->vertices);
}

uint32_t Dressing::contour_count() const {
  return static_cast<uint32_t>(impl_->maker->NbContours());
}

bool Dressing::contour_failed(uint32_t contour) const {
  return impl_->fillet != nullptr ? contour_failed_of(*impl_->fillet, contour)
                                  : contour_failed_of(impl_->chamfer_maker(), contour);
}

std::unique_ptr<Dressing> new_fillet(const Shape &shape) {
  return std::make_unique<Dressing>(shape.shape, Dressing::Of::Fillet);
}

std::unique_ptr<Dressing> new_chamfer(const Shape &shape) {
  return std::make_unique<Dressing>(shape.shape, Dressing::Of::Chamfer);
}

namespace {
bool is_identity(const gp_Trsf &trsf) {
  for (int row = 1; row <= 3; ++row) {
    for (int column = 1; column <= 4; ++column) {
      if (trsf.Value(row, column) != (row == column ? 1.0 : 0.0)) {
        return false;
      }
    }
  }
  return true;
}
} // namespace

std::unique_ptr<Shape> translate(const Shape &shape, double dx, double dy, double dz,
                                 rust::Vec<HistoryEntry> &history) {
  gp_Trsf move;
  move.SetTranslation(gp_Vec(dx, dy, dz));
  // One location, the move composed with the shape's own, as FreeCAD places a shape:
  // moving it again replaces the location rather than adding to it, and a shape moved
  // back to where it was has no location at all, as it started.
  const gp_Trsf placed = move * shape.shape.Location().Transformation();
  // A move by nothing is the shape itself, with its own location, so every element is
  // kept (a new location of the same value isn't the same sub-shape to OCCT).
  const TopoDS_Shape result =
      is_identity(move)     ? shape.shape
      : is_identity(placed) ? shape.shape.Located(TopLoc_Location())
                            : shape.shape.Located(TopLoc_Location(placed));
  // The result has the same sub-shapes in the same order, each with a new location: its
  // element n is the input's element n (the same TShape, the same orientation), moved.
  // Checked rather than assumed; kept where it's the same sub-shape (a move by nothing).
  for (TopAbs_ShapeEnum type : {TopAbs_FACE, TopAbs_EDGE, TopAbs_VERTEX}) {
    const Kind kind = kind_of(type);
    ShapeMap inputs, outputs;
    TopExp::MapShapes(shape.shape, type, inputs);
    TopExp::MapShapes(result, type, outputs);
    if (inputs.Extent() != outputs.Extent()) {
      throw Standard_Failure("the moved shape doesn't have the shape's elements");
    }
    for (int i = 1; i <= inputs.Extent(); ++i) {
      const TopoDS_Shape &in = inputs(i);
      const TopoDS_Shape &out = outputs(i);
      if (!in.IsPartner(out) || in.Orientation() != out.Orientation()) {
        throw Standard_Failure("the moved shape's elements aren't the shape's, in order");
      }
      const Relation relation = in.IsSame(out) ? Relation::Kept : Relation::Modified;
      history.push_back(HistoryEntry{0, kind, static_cast<uint32_t>(i), relation, kind,
                                     static_cast<uint32_t>(i),
                                     relation == Relation::Kept ? 0u : 1u});
    }
  }
  return std::make_unique<Shape>(Shape{result});
}

std::unique_ptr<Shape> make_polygon_face(rust::Slice<const Point3> points) {
  BRepBuilderAPI_MakePolygon polygon;
  for (const Point3 &p : points) {
    polygon.Add(gp_Pnt(p.x, p.y, p.z));
  }
  polygon.Close();
  if (!polygon.IsDone()) {
    throw Standard_Failure("the profile's polygon couldn't be built");
  }
  // OnlyPlane = true: the face's surface is a plane, as the points are.
  BRepBuilderAPI_MakeFace face(polygon.Wire(), true);
  if (!face.IsDone()) {
    throw Standard_Failure("the profile's face couldn't be built");
  }
  return std::make_unique<Shape>(Shape{face.Face()});
}


namespace {
// A curve as the request gives it, as wire.h builds it: its frame about its centre and axis,
// its x the sketch plane's `x`.
silico_wire::WireCurve wire_curve(const FaceCurve &curve, const gp_Dir &x) {
  silico_wire::WireCurve made;
  switch (curve.kind) {
  case CurveKind::Line:
    made.kind = silico_wire::WireCurve::Line;
    break;
  case CurveKind::Arc:
    made.kind = silico_wire::WireCurve::Arc;
    break;
  case CurveKind::Circle:
    made.kind = silico_wire::WireCurve::Circle;
    break;
  default:
    throw Standard_Failure("a curve of an unknown kind");
  }
  made.start = curve.start;
  made.end = curve.end;
  made.frame = gp_Ax2(gp_Pnt(curve.center.x, curve.center.y, curve.center.z),
                      gp_Dir(curve.axis.x, curve.axis.y, curve.axis.z), x);
  made.radius = curve.radius;
  made.first = curve.first;
  made.last = curve.last;
  return made;
}
} // namespace

std::unique_ptr<Shape> make_faces(FacePlane plane, rust::Slice<const Point3> points,
                                  rust::Slice<const FaceCurve> curves,
                                  rust::Slice<const uint32_t> loop_curves,
                                  rust::Slice<const uint32_t> region_loops,
                                  rust::Vec<HistoryEntry> &history) {
  const double tolerance = Precision::Confusion();
  const Point3 &origin = plane.origin;
  const Point3 &normal = plane.normal;
  const gp_Dir x(plane.x_axis.x, plane.x_axis.y, plane.x_axis.z);
  BRep_Builder builder;
  std::vector<gp_Pnt> places;
  places.reserve(points.size());
  for (const Point3 &p : points) {
    places.emplace_back(p.x, p.y, p.z);
  }
  const std::vector<TopoDS_Vertex> vertices = silico_wire::make_vertices(places);
  std::vector<TopoDS_Edge> edges;
  edges.reserve(curves.size());
  for (const FaceCurve &curve : curves) {
    edges.push_back(silico_wire::make_edge(wire_curve(curve, x), vertices, "the profile"));
  }
  std::vector<TopoDS_Wire> wires;
  size_t next = 0;
  for (uint32_t count : loop_curves) {
    std::vector<TopoDS_Edge> loop;
    for (uint32_t i = 0; i < count; ++i) {
      if (next >= edges.size()) {
        throw Standard_OutOfRange("a loop names curves that aren't there");
      }
      loop.push_back(edges[next++]);
    }
    wires.push_back(silico_wire::make_wire(loop));
  }
  if (next != edges.size()) {
    throw Standard_OutOfRange("a curve is in no loop");
  }
  // The sketch's plane, through its origin: the model's origin for an origin plane, a face
  // frame's own for a face's.
  const gp_Ax3 axes(gp_Pnt(origin.x, origin.y, origin.z), gp_Dir(normal.x, normal.y, normal.z),
                    x);
  std::vector<TopoDS_Face> faces;
  next = 0;
  for (uint32_t count : region_loops) {
    TopoDS_Face face;
    builder.MakeFace(face, new Geom_Plane(axes), tolerance);
    for (uint32_t i = 0; i < count; ++i) {
      if (next >= wires.size()) {
        throw Standard_OutOfRange("a region names loops that aren't there");
      }
      builder.Add(face, wires[next++]);
    }
    faces.push_back(face);
  }
  if (next != wires.size() || faces.empty()) {
    throw Standard_OutOfRange("a loop is in no region");
  }
  TopoDS_Shape result;
  if (faces.size() == 1) {
    result = faces.front();
  } else {
    TopoDS_Compound compound;
    builder.MakeCompound(compound);
    for (const TopoDS_Face &face : faces) {
      builder.Add(compound, face);
    }
    result = compound;
  }
  ShapeMap result_edges, result_vertices;
  TopExp::MapShapes(result, TopAbs_EDGE, result_edges);
  TopExp::MapShapes(result, TopAbs_VERTEX, result_vertices);
  for (size_t i = 0; i < edges.size(); ++i) {
    history.push_back(HistoryEntry{0, Kind::Edge, static_cast<uint32_t>(i + 1), Relation::Kept,
                                   Kind::Edge,
                                   static_cast<uint32_t>(result_edges.FindIndex(edges[i])), 0});
  }
  for (size_t i = 0; i < vertices.size(); ++i) {
    history.push_back(HistoryEntry{
        0, Kind::Vertex, static_cast<uint32_t>(i + 1), Relation::Kept, Kind::Vertex,
        static_cast<uint32_t>(result_vertices.FindIndex(vertices[i])), 0});
  }
  return std::make_unique<Shape>(Shape{result});
}

namespace {
// What OCCT's makers say `element` generated, each maker's list in turn: a profile's element
// is one maker's (its loop's), a path's every maker's.
std::vector<TopoDS_Shape> generated_by(const silico_sweep::Swept &swept,
                                       const TopoDS_Shape &element) {
  std::vector<TopoDS_Shape> all;
  for (const auto &maker : swept.makers) {
    for (const TopoDS_Shape &output : maker->Generated(element)) {
      all.push_back(output);
    }
  }
  return all;
}

// The faces of `ends` (a sweep's FirstShape or LastShape, or a face on them) by their
// numbers in `result`, 0 for one the result doesn't have.
void record_end_faces(const TopoDS_Shape &ends, const TopoDS_Shape &result,
                      rust::Vec<uint32_t> &numbers) {
  if (ends.IsNull()) {
    return;
  }
  ShapeMap faces;
  TopExp::MapShapes(result, TopAbs_FACE, faces);
  ShapeMap seen;
  TopExp::MapShapes(ends, TopAbs_FACE, seen);
  for (int i = 1; i <= seen.Extent(); ++i) {
    numbers.push_back(static_cast<uint32_t>(faces.FindIndex(seen(i))));
  }
}

// Reports a sweep along a path's history as OCCT gives it (docs/ports/sweep.md, section 3):
// the profile's face as input 0, the path as input 1 (its curves' edges, then its points'
// vertices, in the request's order), each element kept where the result has it unchanged,
// and generating what OCCT's makers say it generated, each at its place in their answer
// (a profile edge its walls, a profile vertex its rails, a path curve its walls, a path
// point its section edges, an open path's ends too); and an open path's start and end faces,
// on the makers' first and last shapes, in `start` and `end`. Facts only: the core pairs
// each element's sources from these and the result's topology
// (History::paired_path_sweep), and checks the pairs (History::path_sweep_fault).
void capture_path_sweep(const silico_sweep::Swept &swept, const TopoDS_Face &face,
                        const silico_sweep::Path &path, bool open, const TopoDS_Shape &result,
                        rust::Vec<HistoryEntry> &history, rust::Vec<uint32_t> &start,
                        rust::Vec<uint32_t> &end) {
  const ResultMaps maps(result);
  auto number = [&](const TopoDS_Shape &output) -> uint32_t {
    const Kind kind = kind_of(output.ShapeType());
    return kind == Kind::Other
               ? 0
               : static_cast<uint32_t>(maps.kinds[static_cast<uint8_t>(kind)].FindIndex(output));
  };
  // An element's history: kept if the result has it, and what OCCT says it generated.
  auto report = [&](uint32_t input, Kind input_kind, uint32_t index, const TopoDS_Shape &element) {
    if (maps.kinds[static_cast<uint8_t>(input_kind)].Contains(element)) {
      history.push_back(HistoryEntry{input, input_kind, index, Relation::Kept, input_kind,
                                     number(element), 0});
    }
    uint32_t position = 0;
    for (const TopoDS_Shape &output : generated_by(swept, element)) {
      history.push_back(HistoryEntry{input, input_kind, index, Relation::Generated,
                                     kind_of(output.ShapeType()), number(output), ++position});
    }
  };
  if (maps.kinds[2].Contains(face)) {
    history.push_back(
        HistoryEntry{0, Kind::Face, 1, Relation::Kept, Kind::Face, number(face), 0});
  }
  ShapeMap profile_edges, profile_vertices;
  TopExp::MapShapes(face, TopAbs_EDGE, profile_edges);
  TopExp::MapShapes(face, TopAbs_VERTEX, profile_vertices);
  for (int i = 1; i <= profile_edges.Extent(); ++i) {
    report(0, Kind::Edge, static_cast<uint32_t>(i), profile_edges(i));
  }
  for (int j = 1; j <= profile_vertices.Extent(); ++j) {
    report(0, Kind::Vertex, static_cast<uint32_t>(j), profile_vertices(j));
  }
  for (size_t c = 0; c < path.edges.size(); ++c) {
    report(1, Kind::Edge, static_cast<uint32_t>(c + 1), path.edges[c]);
  }
  for (size_t k = 0; k < path.vertices.size(); ++k) {
    report(1, Kind::Vertex, static_cast<uint32_t>(k + 1), path.vertices[k]);
  }
  if (open) {
    record_end_faces(swept.first, result, start);
    record_end_faces(swept.last, result, end);
  }
}

// OCCT's status for a pipe that isn't done, by its name: 1 to 3 in BRepBuilderAPI_PipeError's
// order of names (silico_protocol::PipeStatus), 1000 past any other.
uint32_t pipe_status_code(BRepBuilderAPI_PipeError status) {
  switch (status) {
  case BRepBuilderAPI_PipeNotDone:
    return 1;
  case BRepBuilderAPI_PlaneNotIntersectGuide:
    return 2;
  case BRepBuilderAPI_ImpossibleContact:
    return 3;
  case BRepBuilderAPI_PipeDone:
    break;
  }
  return 1000 + static_cast<uint32_t>(status);
}
} // namespace

namespace {
// A sweep's request as sweep.h takes it: the profile's one face, the path built by wire.h on
// its sketch's plane, its orientation, and whether it's open.
struct SweepInput {
  TopoDS_Face face;
  silico_sweep::Path path;
  silico_sweep::Orientation orientation = silico_sweep::Orientation::Follow;
  bool open = true;
};

// The request read into `input`; false, and nothing built, if the face is reversed or moved,
// not as make_faces makes it.
bool sweep_input(const Shape &faces, rust::Slice<const Point3> points,
                 rust::Slice<const FaceCurve> curves, const SweepHow &how, SweepInput &input) {
  TopExp_Explorer faces_of(faces.shape, TopAbs_FACE);
  if (!faces_of.More()) {
    throw Standard_Failure("the profile has no face");
  }
  input.face = TopoDS::Face(faces_of.Current());
  faces_of.Next();
  if (faces_of.More()) {
    throw Standard_Failure("the profile has more than one face");
  }
  if (input.face.Orientation() != TopAbs_FORWARD || !input.face.Location().IsIdentity()) {
    return false;
  }
  const gp_Dir x(how.plane.x_axis.x, how.plane.x_axis.y, how.plane.x_axis.z);
  std::vector<gp_Pnt> places;
  places.reserve(points.size());
  for (const Point3 &p : points) {
    places.emplace_back(p.x, p.y, p.z);
  }
  std::vector<silico_sweep::PathCurve> path_curves;
  path_curves.reserve(curves.size());
  for (const FaceCurve &curve : curves) {
    path_curves.push_back(wire_curve(curve, x));
  }
  input.path = silico_sweep::make_path(places, path_curves);
  input.orientation = how.orientation == SweepMode::Fixed ? silico_sweep::Orientation::Fixed
                                                          : silico_sweep::Orientation::Follow;
  input.open = !how.closed;
  return true;
}
} // namespace

SweepPlaces sweep_places(const Shape &faces, rust::Slice<const Point3> points,
                         rust::Slice<const FaceCurve> curves, SweepHow how) {
  SweepPlaces out{false, rust::Vec<double>(), 0.0};
  SweepInput input;
  if (!sweep_input(faces, points, curves, how, input)) {
    out.moved = true;
    return out;
  }
  const silico_sweep::Placed placed =
      silico_sweep::place(input.face, input.path.wire, input.open, input.orientation);
  for (const double at : placed.placements) {
    out.placements.push_back(at);
  }
  out.length = placed.length;
  return out;
}

std::unique_ptr<Shape> sweep_along(const Shape &faces, rust::Slice<const Point3> points,
                                   rust::Slice<const FaceCurve> curves, SweepHow how,
                                   rust::Vec<HistoryEntry> &history, EndFaces &ends,
                                   SweepFacts &facts) {
  // A face reversed or moved was refused by sweep_places, which the caller asks first.
  SweepInput input;
  if (!sweep_input(faces, points, curves, how, input)) {
    throw Standard_Failure("the profile's face is reversed or moved");
  }
  silico_sweep::Swept swept =
      silico_sweep::sweep(input.face, input.path.wire, input.open, input.orientation);
  if (swept.not_done >= 0) {
    facts.not_done = swept.not_done;
    facts.status = pipe_status_code(swept.status);
    return nullptr;
  }
  capture_path_sweep(swept, input.face, input.path, input.open, swept.solid, history,
                     ends.start, ends.end);
  return std::make_unique<Shape>(Shape{swept.solid});
}

namespace {
// The faces of `ends` (a sweep's FirstShape or LastShape) by their numbers in `result`,
// 0 for one the result doesn't have.
void record_ends(const TopoDS_Shape &ends, const TopoDS_Shape &result,
                 rust::Vec<uint32_t> &numbers) {
  if (ends.IsNull()) {
    return;
  }
  ShapeMap faces;
  TopExp::MapShapes(result, TopAbs_FACE, faces);
  ShapeMap seen;
  TopExp::MapShapes(ends, TopAbs_FACE, seen);
  for (int i = 1; i <= seen.Extent(); ++i) {
    numbers.push_back(static_cast<uint32_t>(faces.FindIndex(seen(i))));
  }
}
} // namespace

std::unique_ptr<Shape> extrude(const Shape &face, double dx, double dy, double dz,
                               rust::Vec<HistoryEntry> &history, rust::Vec<uint32_t> &start,
                               rust::Vec<uint32_t> &end) {
  BRepPrimAPI_MakePrism prism(face.shape, gp_Vec(dx, dy, dz));
  if (!prism.IsDone()) {
    throw Standard_Failure("the extrusion couldn't be built");
  }
  const TopoDS_Shape result = prism.Shape();
  capture_history(prism, 0, face.shape, ResultMaps(result), history);
  record_ends(prism.FirstShape(), result, start);
  record_ends(prism.LastShape(), result, end);
  return std::make_unique<Shape>(Shape{result});
}

std::unique_ptr<Shape> revolve(const Shape &face, Point3 origin, Point3 direction,
                               double radians, rust::Vec<HistoryEntry> &history,
                               rust::Vec<uint32_t> &start, rust::Vec<uint32_t> &end) {
  const gp_Ax1 axis(gp_Pnt(origin.x, origin.y, origin.z),
                    gp_Dir(direction.x, direction.y, direction.z));
  BRepPrimAPI_MakeRevol revolution(face.shape, axis, radians);
  if (!revolution.IsDone()) {
    throw Standard_Failure("the revolve couldn't be built");
  }
  const TopoDS_Shape result = revolution.Shape();
  capture_history(revolution, 0, face.shape, ResultMaps(result), history);
  record_ends(revolution.FirstShape(), result, start);
  record_ends(revolution.LastShape(), result, end);
  return std::make_unique<Shape>(Shape{result});
}

Flat flat_normal(const Shape &shape) {
  Flat out{false, Point3{0.0, 0.0, 0.0}};
  bool first = true;
  gp_Dir normal;
  for (TopExp_Explorer faces(shape.shape, TopAbs_FACE); faces.More(); faces.Next()) {
    TopLoc_Location location;
    const Handle(Geom_Surface) surface =
        BRep_Tool::Surface(TopoDS::Face(faces.Current()), location);
    const Handle(Geom_Plane) plane = Handle(Geom_Plane)::DownCast(surface);
    if (plane.IsNull()) {
      return out;
    }
    const gp_Dir here = plane->Axis().Direction().Transformed(location.Transformation());
    if (first) {
      normal = here;
      first = false;
    } else if (!normal.IsParallel(here, Precision::Angular())) {
      return out;
    }
  }
  if (first) {
    return out;
  }
  return Flat{true, Point3{normal.X(), normal.Y(), normal.Z()}};
}

Bounds tight_bounds(const Shape &shape) {
  Point3 low{0.0, 0.0, 0.0};
  Point3 high{0.0, 0.0, 0.0};
  const bool bounded = tight_box(shape.shape, low, high);
  return Bounds{bounded, low, high};
}

double max_tolerance(const Shape &shape) {
  // A vertex's is at least its edges', an edge's at least its faces', but each is asked, as
  // OCCT doesn't enforce it.
  double tolerance = Precision::Confusion();
  for (const TopAbs_ShapeEnum kind : {TopAbs_VERTEX, TopAbs_EDGE, TopAbs_FACE}) {
    if (TopExp_Explorer(shape.shape, kind).More()) {
      tolerance = std::max(tolerance, BRep_Tool::MaxTolerance(shape.shape, kind));
    }
  }
  return tolerance;
}

PointState classify_point(const Shape &shape, const Point3 &point) {
  BRepClass3d_SolidClassifier classifier(shape.shape);
  classifier.Perform(gp_Pnt(point.x, point.y, point.z), max_tolerance(shape));
  switch (classifier.State()) {
  case TopAbs_IN:
    return PointState::Inside;
  case TopAbs_ON:
    return PointState::On;
  case TopAbs_OUT:
    return PointState::Outside;
  default:
    throw Standard_Failure("OCCT's solid classifier couldn't tell whether the point is inside");
  }
}

namespace {
// `shape` moved by `move`, with one location (the move composed with its own), as translate
// places a shape; the shape itself for a move by nothing.
TopoDS_Shape placed(const TopoDS_Shape &shape, const gp_Trsf &move) {
  if (is_identity(move)) {
    return shape;
  }
  const gp_Trsf composed = move * shape.Location().Transformation();
  return is_identity(composed) ? shape.Located(TopLoc_Location())
                               : shape.Located(TopLoc_Location(composed));
}

// Reports what a sweep (`maker`) of `moved`, which is `source` moved to where the sweep
// starts, did to each of `source`'s faces, edges, and vertices: its start counterpart
// (OCCT's FirstShape of its moved copy) as Modified, never Kept, even where it's the element
// itself; its end counterpart (LastShape) as Generated, even where it's the start (an
// element on a revolution's axis, and a whole turn's seams and vertices), which the core
// reports once (History::paired_sweep);
// and what OCCT says it Generated (its sides). Each numbered in the result, 0 where the
// result doesn't have it, with its position in OCCT's Generated list (1 for the start and
// the end, which aren't in one). Facts only: Rust pairs and checks them.
template <class Maker>
void capture_sweep(Maker &maker, const TopoDS_Shape &source, const TopoDS_Shape &moved,
                   const TopoDS_Shape &result, rust::Vec<HistoryEntry> &history) {
  ShapeMap results[4];
  TopExp::MapShapes(result, TopAbs_VERTEX, results[0]);
  TopExp::MapShapes(result, TopAbs_EDGE, results[1]);
  TopExp::MapShapes(result, TopAbs_FACE, results[2]);
  TopExp::MapShapes(result, TopAbs_SOLID, results[3]);
  for (TopAbs_ShapeEnum type : {TopAbs_FACE, TopAbs_EDGE, TopAbs_VERTEX}) {
    const Kind input_kind = kind_of(type);
    ShapeMap inputs, copies;
    TopExp::MapShapes(source, type, inputs);
    TopExp::MapShapes(moved, type, copies);
    if (inputs.Extent() != copies.Extent()) {
      throw Standard_Failure("the moved faces don't have the faces' elements");
    }
    for (int i = 1; i <= inputs.Extent(); ++i) {
      const TopoDS_Shape &copy = copies(i);
      if (!inputs(i).IsPartner(copy) || inputs(i).Orientation() != copy.Orientation()) {
        throw Standard_Failure("the moved faces' elements aren't the faces', in order");
      }
      auto record = [&](Relation relation, const TopoDS_Shape &output, uint32_t position) {
        if (output.IsNull()) {
          return;
        }
        const Kind kind = kind_of(output.ShapeType());
        const int index =
            kind == Kind::Other ? 0 : results[static_cast<uint8_t>(kind)].FindIndex(output);
        history.push_back(HistoryEntry{0, input_kind, static_cast<uint32_t>(i), relation, kind,
                                       static_cast<uint32_t>(index), position});
      };
      record(Relation::Modified, maker.FirstShape(copy), 1);
      record(Relation::Generated, maker.LastShape(copy), 1);
      uint32_t position = 0;
      for (const TopoDS_Shape &output : maker.Generated(copy)) {
        record(Relation::Generated, output, ++position);
      }
    }
  }
}
} // namespace

std::unique_ptr<Shape> sweep_prism(const Shape &faces, Point3 start, Point3 vector,
                                   rust::Vec<HistoryEntry> &history) {
  gp_Trsf move;
  move.SetTranslation(gp_Vec(start.x, start.y, start.z));
  const TopoDS_Shape moved = placed(faces.shape, move);
  // Copy = true: the sweep builds on copies of the faces' edges and vertices, so the faces
  // it was given are left as they were (shared, MakePrism would add the side faces' curves
  // to their edges). FirstShape, LastShape, and Generated still answer for the faces' own
  // elements.
  BRepPrimAPI_MakePrism prism(moved, gp_Vec(vector.x, vector.y, vector.z), true);
  if (!prism.IsDone()) {
    throw Standard_Failure("the prism couldn't be built");
  }
  const TopoDS_Shape result = prism.Shape();
  capture_sweep(prism, faces.shape, moved, result, history);
  return std::make_unique<Shape>(Shape{result});
}

std::unique_ptr<Shape> sweep_revolution(const Shape &faces, Point3 origin, Point3 direction,
                                        double start, double angle,
                                        rust::Vec<HistoryEntry> &history) {
  const gp_Ax1 axis(gp_Pnt(origin.x, origin.y, origin.z),
                    gp_Dir(direction.x, direction.y, direction.z));
  gp_Trsf turn;
  if (start != 0.0) {
    turn.SetRotation(axis, start);
  }
  const TopoDS_Shape moved = placed(faces.shape, turn);
  // Copy = true, as for sweep_prism: the faces given are left as they were.
  BRepPrimAPI_MakeRevol revolution(moved, axis, angle, true);
  if (!revolution.IsDone() || revolution.Shape().IsNull()) {
    throw Standard_Failure("the revolution couldn't be built");
  }
  const TopoDS_Shape result = revolution.Shape();
  capture_sweep(revolution, faces.shape, moved, result, history);
  return std::make_unique<Shape>(Shape{result});
}

namespace {
// The one face of `faces`, which a helix sweeps; throws if it has none, or several.
TopoDS_Face the_one_face(const TopoDS_Shape &faces) {
  TopoDS_Face face;
  for (TopExp_Explorer explorer(faces, TopAbs_FACE); explorer.More(); explorer.Next()) {
    if (!face.IsNull()) {
      throw Standard_Failure("a helix sweeps one face");
    }
    face = TopoDS::Face(explorer.Current());
  }
  if (face.IsNull()) {
    throw Standard_Failure("a helix sweeps one face");
  }
  return face;
}

// Of the vertices mapped in `among`, the one nearest `point`; throws where there's none, or
// two are as near.
TopoDS_Shape nearest_vertex(const ShapeMap &among, const gp_Pnt &point) {
  TopoDS_Shape chosen;
  double least = 0.0;
  bool tied = false;
  for (int k = 1; k <= among.Extent(); ++k) {
    const double distance = BRep_Tool::Pnt(TopoDS::Vertex(among(k))).Distance(point);
    if (chosen.IsNull() || distance < least) {
      chosen = among(k);
      least = distance;
      tied = false;
    } else if (distance == least) {
      tied = true;
    }
  }
  if (chosen.IsNull() || tied) {
    throw Standard_Failure("a profile vertex has no one nearest vertex on the helix's first face");
  }
  return chosen;
}

// The history of a helix swept from `profile` (the face given the pipe): OCCT's answers, and
// what only geometry can tell, each element as the fixed solid has it. The face is Modified
// into the pipe's first face (position 1), and Generates its last face (position: the turns)
// and the solid; each profile edge Generates its side face in each turn, as the pipe says of
// it and the path's edge for the turn (position: the turn's number); and each profile vertex
// is Modified into its start, the first face's vertex nearest its point (position 1). Facts
// only: the core pairs the rest from the result's topology (History::paired_helix) and
// checks the pairs.
void capture_helix(silico_helix::HelixBuild &build, const TopoDS_Face &profile,
                   rust::Vec<HistoryEntry> &history) {
  const ResultMaps results(build.solid);
  auto record = [&](Kind input_kind, int input, Relation relation, const TopoDS_Shape &output,
                    uint32_t position) {
    if (output.IsNull()) {
      throw Standard_Failure("the helix's pipe made nothing of a profile element");
    }
    // Through ShapeFix_Solid's reshape, applied to the element and what it's made of: where
    // it replaced a face, the face's edges are its replacement's, which the reshape's Value
    // of an edge alone doesn't say (a half disc's arc, swept short of a turn).
    const TopoDS_Shape fixed = build.fixed.IsNull() ? output : build.fixed->Apply(output);
    const Kind kind = fixed.IsNull() ? Kind::Other : kind_of(fixed.ShapeType());
    const int index =
        kind == Kind::Other ? 0 : results.kinds[static_cast<uint8_t>(kind)].FindIndex(fixed);
    if (kind != Kind::Other && index == 0) {
      throw Standard_Failure("an element of the helix's pipe isn't in its fixed solid");
    }
    history.push_back(HistoryEntry{0, input_kind, static_cast<uint32_t>(input), relation, kind,
                                   static_cast<uint32_t>(index), position});
  };
  // The path's edges in order, one a turn: as BRepFill_Pipe explores them.
  std::vector<TopoDS_Edge> spine;
  for (BRepTools_WireExplorer path(build.path); path.More(); path.Next()) {
    spine.push_back(path.Current());
  }
  const uint32_t turns = static_cast<uint32_t>(spine.size());
  if (turns == 0) {
    throw Standard_Failure("the helix's path has no edge");
  }
  const TopoDS_Shape first = build.pipe->FirstShape();
  record(Kind::Face, 1, Relation::Modified, first, 1);
  record(Kind::Face, 1, Relation::Generated, build.pipe->LastShape(), turns);
  record(Kind::Face, 1, Relation::Generated, build.solid, 1);
  ShapeMap edges;
  TopExp::MapShapes(profile, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    uint32_t turn = 0;
    for (const TopoDS_Edge &edge : spine) {
      record(Kind::Edge, i, Relation::Generated, build.pipe->Generated(edge, edges(i)), ++turn);
    }
  }
  // Each vertex's start: the first face is the profile where the path starts, its own
  // elements but not the profile's, so the vertex's counterpart is the one at its point,
  // the nearest (a tolerance raised far from the axis can hold two of its vertices).
  ShapeMap at_first, vertices;
  TopExp::MapShapes(first, TopAbs_VERTEX, at_first);
  TopExp::MapShapes(profile, TopAbs_VERTEX, vertices);
  for (int j = 1; j <= vertices.Extent(); ++j) {
    record(Kind::Vertex, j, Relation::Modified,
           nearest_vertex(at_first, BRep_Tool::Pnt(TopoDS::Vertex(vertices(j)))), 1);
  }
}
} // namespace

std::unique_ptr<Shape> sweep_helix(const Shape &faces, Point3 origin, Point3 direction,
                                   HelixHow how, rust::Vec<HistoryEntry> &history) {
  const TopoDS_Face face = the_one_face(faces.shape);
  // A copy, as sweep_prism's Copy: the pipe builds on its profile's edges and vertices, and
  // the tolerances raised after it would raise theirs. Its elements are the face's, in order.
  const TopoDS_Face copy = TopoDS::Face(BRepBuilderAPI_Copy(face).Shape());
  const silico_helix::HelixInput input{copy,
                                       gp_Pnt(origin.x, origin.y, origin.z),
                                       gp_Dir(direction.x, direction.y, direction.z),
                                       how.pitch,
                                       how.whole,
                                       how.part,
                                       how.left,
                                       how.reversed};
  silico_helix::HelixBuild build = silico_helix::build_helix(input);
  capture_helix(build, copy, history);
  return std::make_unique<Shape>(Shape{build.solid});
}

HelixPlace helix_place(const Shape &faces, Point3 origin, Point3 direction) {
  const TopoDS_Face face = the_one_face(faces.shape);
  BRepAdaptor_Surface surface(face);
  if (surface.GetType() != GeomAbs_Plane) {
    throw Standard_Failure("Face must be planar");
  }
  const gp_Pln plane = surface.Plane();
  const gp_Vec normal(plane.Axis().Direction());
  const gp_Pnt point(origin.x, origin.y, origin.z);
  // The build's start direction, axis x normal; its sign doesn't change the distance.
  const gp_Vec start = gp_Vec(direction.x, direction.y, direction.z).Crossed(normal);
  const gp_Vec from(point, silico_helix::profile_centre(face));
  return HelixPlace{std::fabs(from.Dot(start)),
                    std::fabs(gp_Vec(plane.Location(), point).Dot(normal))};
}

// `shape`'s shapes, a compound's every child's that isn't a compound itself, in order:
// FreeCAD's expandCompound (TopoShapeExpansion.cpp 122-134).
static void expand_compound(const TopoDS_Shape &shape, NCollection_List<TopoDS_Shape> &into) {
  if (shape.ShapeType() != TopAbs_COMPOUND) {
    into.Append(shape);
    return;
  }
  for (TopoDS_Iterator child(shape); child.More(); child.Next()) {
    expand_compound(child.Value(), into);
  }
}

namespace {
// The elements of a pair OCCT skipped intersecting, each numbered as its input numbers it
// (TopExp::MapShapes, as every element is numbered), or as no input's (index 0): an element
// OCCT made of one (a copy with a larger tolerance, which a non-destructive boolean makes
// instead of changing its input). Each input's map of a kind is built once, the first time
// an element of that kind is looked for. OCCT gives only vertices, edges, and faces
// (AddIntersectionFailedWarning's callers); anything else is Kind::Other, of no input, for
// the log to say so: this is for the log alone, so it never throws.
class SkippedElements {
public:
  explicit SkippedElements(std::vector<const TopoDS_Shape *> inputs)
      : inputs_(std::move(inputs)), maps_(inputs_.size()), built_(inputs_.size()) {}

  SkippedElement of(const TopoDS_Shape &element) {
    size_t slot;
    Kind kind;
    switch (element.ShapeType()) {
    case TopAbs_VERTEX:
      slot = 0;
      kind = Kind::Vertex;
      break;
    case TopAbs_EDGE:
      slot = 1;
      kind = Kind::Edge;
      break;
    case TopAbs_FACE:
      slot = 2;
      kind = Kind::Face;
      break;
    default:
      return SkippedElement{Kind::Other, 0, 0};
    }
    for (size_t input = 0; input < inputs_.size(); ++input) {
      if (!built_[input][slot]) {
        TopExp::MapShapes(*inputs_[input], element.ShapeType(), maps_[input][slot]);
        built_[input][slot] = true;
      }
      const int index = maps_[input][slot].FindIndex(element);
      if (index > 0) {
        return SkippedElement{kind, static_cast<uint32_t>(input), static_cast<uint32_t>(index)};
      }
    }
    return SkippedElement{kind, 0, 0};
  }

private:
  std::vector<const TopoDS_Shape *> inputs_;
  std::vector<std::array<TopTools_IndexedMapOfShape, 3>> maps_;
  std::vector<std::array<bool, 3>> built_;
};

// The boolean `op` makes, or a throw for one there isn't.
std::unique_ptr<BRepAlgoAPI_BooleanOperation> boolean_maker(BooleanOp op) {
  switch (op) {
  case BooleanOp::Fuse:
    return std::make_unique<BRepAlgoAPI_Fuse>();
  case BooleanOp::Cut:
    return std::make_unique<BRepAlgoAPI_Cut>();
  case BooleanOp::Common:
    return std::make_unique<BRepAlgoAPI_Common>();
  default:
    throw Standard_Failure("unknown boolean operation");
  }
}

// Runs `maker` on `arguments` and `tools`, non-destructive and single-threaded, with
// FreeCAD 1.1.3's automatic fuzzy value, throwing with OCCT's report if it fails, and
// appends the names of the warnings OCCT reported to `warnings` and, two by two, each pair
// of elements it skipped intersecting to `skipped`, each element by its place among
// `inputs`.
void run_boolean(BRepAlgoAPI_BooleanOperation &maker,
                 const NCollection_List<TopoDS_Shape> &arguments,
                 const NCollection_List<TopoDS_Shape> &tools,
                 std::vector<const TopoDS_Shape *> inputs, rust::Vec<rust::String> &warnings,
                 rust::Vec<SkippedElement> &skipped) {
  // FreeCAD 1.1.3's automatic fuzzy value, non-destructive, single-threaded (boolean.h,
  // which the stress test's helices set theirs up with too).
  silico_boolean::set_up(maker, arguments, tools);
  maker.Build();
  if (maker.HasErrors() || !maker.IsDone()) {
    std::ostringstream report;
    maker.DumpErrors(report);
    std::string message = report.str();
    while (!message.empty() && (message.back() == '\n' || message.back() == ' ')) {
      message.pop_back();
    }
    throw Standard_Failure(
        (message.empty() ? std::string("the boolean couldn't be built") : message).c_str());
  }
  SkippedElements elements(std::move(inputs));
  for (const Handle(Message_Alert) &alert : maker.GetReport()->GetAlerts(Message_Warning)) {
    warnings.push_back(rust::String(alert->GetMessageKey()));
    // Its shape is a compound of the pair, in OCCT's order (AddIntersectionFailedWarning);
    // alerts with a shape are never merged, so each pair is its own. A compound of other
    // than two (none, from 7.9.3) is left to its warning's key.
    Handle(BOPAlgo_AlertIntersectionOfPairOfShapesFailed) pair =
        Handle(BOPAlgo_AlertIntersectionOfPairOfShapesFailed)::DownCast(alert);
    if (pair.IsNull() || pair->GetShape().NbChildren() != 2) {
      continue;
    }
    for (TopoDS_Iterator element(pair->GetShape()); element.More(); element.Next()) {
      skipped.push_back(elements.of(element.Value()));
    }
  }
}
} // namespace

std::unique_ptr<Shape> boolean(BooleanOp op, const Shape &base, const Shape &tool,
                               rust::Vec<HistoryEntry> &history,
                               rust::Vec<rust::String> &warnings,
                               rust::Vec<SkippedElement> &skipped) {
  std::unique_ptr<BRepAlgoAPI_BooleanOperation> maker = boolean_maker(op);
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(base.shape);
  NCollection_List<TopoDS_Shape> tools;
  // A cut's tool that's a compound of several shapes (a pocket's or groove's sweep of
  // several regions) is given as that many tools, as FreeCAD 1.1.3's
  // TopoShape::makeElementBoolean expands it (expandCompound, TopoShapeExpansion.cpp
  // 122-134 and 5905-5940): one compound of tools that overlap is a self-intersecting
  // argument, which OCCT cuts wrongly. A compound of one is given as it is, so every
  // single-tool boolean is unchanged. The history is still the tool's, by its own
  // numbering, whatever order the tools are in. FreeCAD expands a fuse's tool the same
  // way; no fuse here has a tool of several shapes yet (a pad or revolve of several
  // regions is refused, and an M2 boolean's tool is one solid), so a fuse's tool is
  // expanded too once multi-region pads or revolves exist.
  if (op == BooleanOp::Cut && tool.shape.ShapeType() == TopAbs_COMPOUND &&
      tool.shape.NbChildren() > 1) {
    expand_compound(tool.shape, tools);
  } else {
    tools.Append(tool.shape);
  }
  run_boolean(*maker, arguments, tools, {&base.shape, &tool.shape}, warnings, skipped);
  const TopoDS_Shape result = maker->Shape();
  const ResultMaps maps(result);
  capture_history(*maker, 0, base.shape, maps, history);
  capture_history(*maker, 1, tool.shape, maps, history);
  return std::make_unique<Shape>(Shape{result});
}

namespace {
// The transformation a placement says, by OCCT's own: a translation, a rotation (about the
// axis through `origin` along `direction`), a mirror in the plane through `origin` whose
// normal is `direction`, or the rotation then the translation; each after the move `before`
// where it's `moved`.
gp_Trsf placement_trsf(const CopyPlacement &placement) {
  const gp_Pnt origin(placement.origin.x, placement.origin.y, placement.origin.z);
  const gp_Vec offset(placement.offset.x, placement.offset.y, placement.offset.z);
  // Made only for the placements that have one: a translation's is 0, no direction.
  auto direction = [&placement] {
    return gp_Dir(placement.direction.x, placement.direction.y, placement.direction.z);
  };
  gp_Trsf trsf;
  switch (placement.kind) {
  case PlacementKind::Translation:
    trsf.SetTranslation(offset);
    break;
  case PlacementKind::Rotation:
    trsf.SetRotation(gp_Ax1(origin, direction()), placement.angle);
    break;
  case PlacementKind::Mirror:
    trsf.SetMirror(gp_Ax2(origin, direction()));
    break;
  case PlacementKind::TurnedAndMoved: {
    gp_Trsf turn;
    turn.SetRotation(gp_Ax1(origin, direction()), placement.angle);
    gp_Trsf move;
    move.SetTranslation(offset);
    trsf = move * turn;
    break;
  }
  default:
    throw Standard_Failure("unknown placement");
  }
  // Moved first, where it says so (a pattern's copy of a hole other than its first).
  if (placement.moved) {
    gp_Trsf before;
    before.SetTranslation(gp_Vec(placement.before.x, placement.before.y, placement.before.z));
    trsf = trsf * before;
  }
  return trsf;
}
} // namespace

std::unique_ptr<Shape> make_copies(const Shape &tool, rust::Slice<const CopyPlacement> placements,
                                   bool with_tool) {
  TopoDS_Compound copies;
  BRep_Builder builder;
  builder.MakeCompound(copies);
  if (with_tool) {
    builder.Add(copies, tool.shape);
  }
  const TopAbs_ShapeEnum types[3] = {TopAbs_FACE, TopAbs_EDGE, TopAbs_VERTEX};
  ShapeMap tools[3];
  for (int t = 0; t < 3; ++t) {
    TopExp::MapShapes(tool.shape, types[t], tools[t]);
  }
  size_t n = 0;
  for (const CopyPlacement &placement : placements) {
    // A copy that can't be made names its placement, from 0.
    const auto failed = [n](const char *why) {
      return Standard_Failure(("placements." + std::to_string(n) + ": " + why).c_str());
    };
    const gp_Trsf trsf = placement_trsf(placement);
    TopoDS_Shape copy;
    std::unique_ptr<BRepBuilderAPI_Transform> rebuilt;
    if (placement.kind == PlacementKind::Mirror) {
      rebuilt = std::make_unique<BRepBuilderAPI_Transform>(tool.shape, trsf, Standard_True);
      if (!rebuilt->IsDone()) {
        throw failed("the mirrored copy couldn't be built");
      }
      copy = rebuilt->Shape();
    } else {
      copy = placed(tool.shape, trsf);
    }
    // The copy's element n is the tool's element n: the same sub-shape moved (a location),
    // or the one the transform rebuilt from it. Checked rather than assumed.
    for (int t = 0; t < 3; ++t) {
      const ShapeMap &inputs = tools[t];
      ShapeMap outputs;
      TopExp::MapShapes(copy, types[t], outputs);
      if (inputs.Extent() != outputs.Extent()) {
        throw failed("the copy doesn't have the tool's elements");
      }
      for (int i = 1; i <= inputs.Extent(); ++i) {
        const bool same =
            rebuilt ? rebuilt->ModifiedShape(inputs(i)).IsSame(outputs(i))
                    : inputs(i).IsPartner(outputs(i)) &&
                          inputs(i).Orientation() == outputs(i).Orientation();
        if (!same) {
          throw failed("the copy's elements aren't the tool's, in order");
        }
      }
    }
    builder.Add(copies, copy);
    ++n;
  }
  return std::make_unique<Shape>(Shape{copies});
}

std::unique_ptr<Shape> copies_boolean(BooleanOp op, const Shape &base, const Shape &copies,
                                      rust::Vec<HistoryEntry> &history,
                                      rust::Vec<rust::String> &warnings,
                                      rust::Vec<SkippedElement> &skipped,
                                      rust::Vec<CellHolder> &cells) {
  if (op == BooleanOp::Common) {
    throw Standard_Failure("copies are fused or cut, not intersected");
  }
  std::unique_ptr<BRepAlgoAPI_BooleanOperation> maker = boolean_maker(op);
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(base.shape);
  NCollection_List<TopoDS_Shape> tools;
  std::vector<TopoDS_Shape> each;
  for (TopoDS_Iterator copy(copies.shape); copy.More(); copy.Next()) {
    each.push_back(copy.Value());
  }
  std::vector<const TopoDS_Shape *> inputs{&base.shape};
  for (const TopoDS_Shape &copy : each) {
    // Each copy a tool of its own, a compound's every shape: one compound of copies that
    // overlap is a self-intersecting argument, which OCCT cuts wrongly (booleans.md).
    expand_compound(copy, tools);
    inputs.push_back(&copy);
  }
  run_boolean(*maker, arguments, tools, inputs, warnings, skipped);
  const TopoDS_Shape result = maker->Shape();
  const ResultMaps maps(result);
  capture_history(*maker, 0, base.shape, maps, history);
  for (size_t k = 0; k < each.size(); ++k) {
    capture_history(*maker, static_cast<uint32_t>(k + 1), each[k], maps, history);
  }
  // The cells: the builder splits each input's solids by every face of the others inside
  // them, and gives two inputs' pieces bounded by the same faces as one shape
  // (BOPAlgo_Builder::BuildSplitSolids), so a piece of the base inside a copy is the copy's
  // piece too. A solid it didn't split (one that meets nothing) has no images: it is its
  // own cell, and the shape any other input's piece of the same faces is.
  const BOPAlgo_PBuilder &builder = maker->Builder();
  if (builder == nullptr) {
    throw Standard_Failure("the boolean's builder is gone");
  }
  const TopTools_DataMapOfShapeListOfShape &images = builder->Images();
  TopTools_IndexedMapOfShape numbered;
  for (size_t input = 0; input < inputs.size(); ++input) {
    TopTools_IndexedMapOfShape solids;
    TopExp::MapShapes(*inputs[input], TopAbs_SOLID, solids);
    for (int s = 1; s <= solids.Extent(); ++s) {
      const TopTools_ListOfShape *split = images.Seek(solids(s));
      auto hold = [&](const TopoDS_Shape &cell) {
        cells.push_back(CellHolder{static_cast<uint32_t>(numbered.Add(cell) - 1),
                                   static_cast<uint32_t>(input)});
      };
      if (split == nullptr) {
        hold(solids(s));
      } else {
        for (const TopoDS_Shape &cell : *split) {
          hold(cell);
        }
      }
    }
  }
  return std::make_unique<Shape>(Shape{result});
}

ConeDistance cone_distance(double rho, double h, double sin_half, double cos_half) {
  const double s = rho * sin_half + h * cos_half;
  // Tested as s ≤ 0, so a point not a number (s not a number) reads not a number on the
  // nappe, unmeasured, never at the apex, past an end.
  if (s <= 0) {
    return ConeDistance{std::sqrt(rho * rho + h * h), true};
  }
  return ConeDistance{std::fabs(rho * cos_half - h * sin_half), false};
}

namespace {
// The surface a face's offset is measured against, the bounds its projector searches, and
// which of those bounds are ends. The face's surface as OCCT carries it on past the face
// where the intersection join, or a removed face's cap, extends an offset face
// (BRepOffset_Tool's EnlargeGeometry):
// - a plane, cylinder, cone, sphere, or torus, trimmed or not, is measured against the whole
//   surface, which OCCT projects onto exactly (a rectangular trim's basis is what OCCT
//   extends): a sweep's walls along an arc are cylinders and cones trimmed to it, whose
//   offsets carried past the trim had no nearest point on it at all (the analytic projection
//   keeps only the feet inside its bounds). A cone is measured against its face's own nappe,
//   whose end is its apex: its other nappe isn't the face's, and near the apex lies nearer
//   than the face to an offset outward from it. Where OCCT's projection finds no foot on the
//   nappe (a point on the axis, whose feet are a whole circle, or one past the apex), the
//   distance is worked in closed form (`cone_closed_form`). No other of their bounds is an end (a
//   sphere's poles aren't; the others' are infinite or periodic).
// - any other surface (a B-spline patch: a loft's wall, a fillet's blend; an extrusion or a
//   revolution, which may be unbounded and can't be searched whole) as the face holds it: its
//   bounds are ends where it isn't closed (a periodic or closed direction's bounds are a seam,
//   and OCCT extends neither). An infinite bound (2e100) is never within the confusion of a
//   foot.
struct MeasuredSurface {
  Handle(Geom_Surface) surface;
  double u_first = 0, u_last = 0, v_first = 0, v_last = 0;
  // Whether the bounds in u, and in v, are ends.
  bool u_ends = false, v_ends = false;
  // A cone's: its apex, the unit direction along its axis from the apex into the face's
  // nappe, and its half-angle's sine and cosine (both at least 0).
  bool cone = false;
  gp_Pnt apex;
  gp_Dir into;
  double sin_half = 0, cos_half = 1;

  // Whether (u, v) lies on an end, within OCCT's parametric confusion.
  bool at_end(double u, double v) const {
    auto at = [](double t, double bound) {
      return std::fabs(t - bound) <= Precision::PConfusion();
    };
    return (u_ends && (at(u, u_first) || at(u, u_last))) ||
           (v_ends && (at(v, v_first) || at(v, v_last)));
  }
};

MeasuredSurface measured_surface(const TopoDS_Face &face) {
  MeasuredSurface measured;
  const Handle(Geom_Surface) surface = BRep_Tool::Surface(face);
  Handle(Geom_Surface) basis = surface;
  for (Handle(Geom_RectangularTrimmedSurface) trimmed =
           Handle(Geom_RectangularTrimmedSurface)::DownCast(basis);
       !trimmed.IsNull(); trimmed = Handle(Geom_RectangularTrimmedSurface)::DownCast(basis)) {
    basis = trimmed->BasisSurface();
  }
  if (basis->IsKind(STANDARD_TYPE(Geom_ElementarySurface))) {
    measured.surface = basis;
    basis->Bounds(measured.u_first, measured.u_last, measured.v_first, measured.v_last);
    if (const Handle(Geom_ConicalSurface) cone = Handle(Geom_ConicalSurface)::DownCast(basis);
        !cone.IsNull()) {
      // The apex's v, as OCCT's own projection onto a cone takes it (Extrema_ExtPElS); a
      // trim's parameters are its basis's.
      const double apex = -cone->RefRadius() / std::sin(cone->SemiAngle());
      double u_min = 0, u_max = 0, v_min = 0, v_max = 0;
      BRepTools::UVBounds(face, u_min, u_max, v_min, v_max);
      // The face's nappe, decided once: the side of the apex its middle lies on. A point's
      // height along the axis is v cos α from the cone's place, cos α above 0, so v above
      // the apex's is along the axis, for the projector's bounds and the closed form alike.
      const bool along_axis = (v_min + v_max) / 2 >= apex;
      if (along_axis) {
        measured.v_first = apex;
      } else {
        measured.v_last = apex;
      }
      measured.cone = true;
      measured.apex = cone->Apex();
      const gp_Dir axis = cone->Axis().Direction();
      measured.into = along_axis ? axis : axis.Reversed();
      measured.sin_half = std::fabs(std::sin(cone->SemiAngle()));
      measured.cos_half = std::fabs(std::cos(cone->SemiAngle()));
    }
    return measured;
  }
  measured.surface = surface;
  surface->Bounds(measured.u_first, measured.u_last, measured.v_first, measured.v_last);
  measured.u_ends = !surface->IsUClosed();
  measured.v_ends = !surface->IsVClosed();
  return measured;
}

// What was measured of an offset face's points sampled against the surface of its face
// (projected by `onto`, made for `measured` once): its own surface at the middle of its UV
// bounds and at the ends and middle of each edge's curve on it (on its surface exactly, as a
// vertex's or an edge's 3D point, within their tolerances, needn't be). Of the points whose
// nearest point on the surface isn't on one of its ends, the distance furthest from
// `thickness` (NaN if any has no nearest point; `thickness` if there are none); and of those
// whose nearest point is on an end, the least distance (infinite if none), and how many.
// Every point of a true offset lies `thickness` from its face's surface; a face offset
// through its centre of curvature doesn't, in part or whole (a frustum's past its apex only
// near the end it closes at, which its edges reach), and lies nearer. Rust decides from these
// (thick.rs, `offsets_off`).
struct Reading {
  double distance = 0;
  double nearest_past_end = std::numeric_limits<double>::infinity();
  uint32_t samples = 0;
  uint32_t past_end = 0;
};

// A point's distance from a cone's nappe (`measured`, a cone), in closed form, where OCCT's
// projection finds no foot on it (cone_distance): its ρ, the distance from the axis, and h,
// along the axis from the apex into the nappe. (A point on the axis inside the nappe, an
// inward offset's apex, has a circle of feet, h sin α away; one beyond the apex, an outward
// offset's, has the apex.)
ConeDistance cone_closed_form(const MeasuredSurface &measured, const gp_Pnt &point) {
  const gp_Vec from_apex(measured.apex, point);
  const double h = from_apex.Dot(gp_Vec(measured.into));
  const double rho = (from_apex - h * gp_Vec(measured.into)).Magnitude();
  return cone_distance(rho, h, measured.sin_half, measured.cos_half);
}

Reading read_offset(const TopoDS_Face &offset, GeomAPI_ProjectPointOnSurf &onto,
                    const MeasuredSurface &measured, double thickness) {
  Reading reading;
  reading.distance = thickness;
  const Handle(Geom_Surface) own = BRep_Tool::Surface(offset);
  auto past_end = [&](double d) {
    ++reading.past_end;
    reading.nearest_past_end = std::min(reading.nearest_past_end, d);
  };
  auto take = [&](double u, double v) {
    ++reading.samples;
    const gp_Pnt point = own->Value(u, v);
    onto.Perform(point);
    double d = std::numeric_limits<double>::quiet_NaN();
    if (onto.NbPoints() == 0 && measured.cone) {
      const ConeDistance closed = cone_closed_form(measured, point);
      if (closed.at_apex) {
        past_end(closed.distance);
        return;
      }
      d = closed.distance;
    } else if (onto.NbPoints() > 0) {
      d = onto.LowerDistance();
      double foot_u = 0, foot_v = 0;
      onto.LowerDistanceParameters(foot_u, foot_v);
      if (measured.at_end(foot_u, foot_v)) {
        past_end(d);
        return;
      }
    }
    if (std::isnan(d) || std::isnan(reading.distance)) {
      reading.distance = std::numeric_limits<double>::quiet_NaN();
    } else if (std::fabs(d - thickness) > std::fabs(reading.distance - thickness)) {
      reading.distance = d;
    }
  };
  double u_min = 0, u_max = 0, v_min = 0, v_max = 0;
  BRepTools::UVBounds(offset, u_min, u_max, v_min, v_max);
  take((u_min + u_max) / 2, (v_min + v_max) / 2);
  for (TopExp_Explorer edges(offset, TopAbs_EDGE); edges.More(); edges.Next()) {
    double first = 0, last = 0;
    const Handle(Geom2d_Curve) on_face =
        BRep_Tool::CurveOnSurface(TopoDS::Edge(edges.Current()), offset, first, last);
    if (on_face.IsNull()) {
      continue;
    }
    for (double t : {first, (first + last) / 2, last}) {
      const gp_Pnt2d uv = on_face->Value(t);
      take(uv.X(), uv.Y());
    }
  }
  return reading;
}

// One projector for `measured`'s surface, its grid built once, at OCCT's confusion
// tolerance, as the projector made for one point takes it (the bounded Init's default is
// PConfusion).
void init_projector(GeomAPI_ProjectPointOnSurf &onto, const MeasuredSurface &measured) {
  onto.Init(measured.surface, measured.u_first, measured.u_last, measured.v_first,
            measured.v_last, Precision::Confusion());
}

// What's read of `offset` as an offset of face `face` (its number), measured by `onto` against
// `measured`, at `thickness`: read_offset's reading, the offset face's area and the diagonal
// of its box.
FaceDistance face_distance(uint32_t face, const TopoDS_Face &offset,
                           GeomAPI_ProjectPointOnSurf &onto, const MeasuredSurface &measured,
                           double thickness) {
  const Reading reading = read_offset(offset, onto, measured, thickness);
  GProp_GProps properties;
  BRepGProp::SurfaceProperties(offset, properties);
  Bnd_Box box;
  BRepBndLib::Add(offset, box);
  const double diagonal = box.IsVoid() ? 0.0 : std::sqrt(box.SquareExtent());
  return FaceDistance{face,           reading.distance, reading.nearest_past_end,
                      reading.samples, reading.past_end, properties.Mass(),
                      diagonal};
}

// The face numbered `face` (from 1) of `shape`, in TopExp::MapShapes order; throws if it has
// none.
TopoDS_Face numbered_face(const Shape &shape, uint32_t face) {
  TopTools_IndexedMapOfShape faces;
  TopExp::MapShapes(shape.shape, TopAbs_FACE, faces);
  if (face == 0 || face > static_cast<uint32_t>(faces.Extent())) {
    throw Standard_Failure("the shape has no such face");
  }
  return TopoDS::Face(faces(static_cast<int>(face)));
}

// OCCT's BRepOffset_Error by name, as OffsetStatus numbers them, so a reordering of OCCT's
// enumeration can't change what Silico reads; 1000 and on for one this doesn't know.
uint32_t offset_status(BRepOffset_Error error) {
  switch (error) {
  case BRepOffset_NoError:
    return 0;
  case BRepOffset_UnknownError:
    return 1;
  case BRepOffset_BadNormalsOnGeometry:
    return 2;
  case BRepOffset_C0Geometry:
    return 3;
  case BRepOffset_NullOffset:
    return 4;
  case BRepOffset_NotConnectedShell:
    return 5;
  case BRepOffset_CannotTrimEdges:
    return 6;
  case BRepOffset_CannotFuseVertices:
    return 7;
  case BRepOffset_CannotExtentEdge:
    return 8;
  case BRepOffset_UserBreak:
    return 9;
  case BRepOffset_MixedConnectivity:
    return 10;
  }
  return 1000 + static_cast<uint32_t>(error);
}

// Whether a location turns what it places (a rotation, or a rotation and a move), rather
// than moving it alone or leaving it.
bool turns(const TopLoc_Location &location) {
  const gp_TrsfForm form = location.Transformation().Form();
  return form != gp_Identity && form != gp_Translation;
}

// Whether `shape`, or any face, edge, or vertex of it, is placed by a location that turns it
// (each sub-shape's location as found in the shape, its ancestors' composed with its own).
bool turned(const TopoDS_Shape &shape) {
  if (turns(shape.Location())) {
    return true;
  }
  for (const TopAbs_ShapeEnum kind : {TopAbs_FACE, TopAbs_EDGE, TopAbs_VERTEX}) {
    for (TopExp_Explorer at(shape, kind); at.More(); at.Next()) {
      if (turns(at.Current().Location())) {
        return true;
      }
    }
  }
  return false;
}

} // namespace

ConeDistance cone_face_distance(const Shape &shape, uint32_t face, const Point3 &point) {
  const MeasuredSurface measured = measured_surface(numbered_face(shape, face));
  if (!measured.cone) {
    throw Standard_Failure("the face isn't a cone");
  }
  return cone_closed_form(measured, gp_Pnt(point.x, point.y, point.z));
}

FaceDistance offset_distance(const Shape &shape, uint32_t face, const Shape &offset_shape,
                             uint32_t offset_face, double thickness) {
  const MeasuredSurface measured = measured_surface(numbered_face(shape, face));
  GeomAPI_ProjectPointOnSurf onto;
  init_projector(onto, measured);
  return face_distance(face, numbered_face(offset_shape, offset_face), onto, measured,
                       thickness);
}

std::unique_ptr<Shape> thick_solid(const Shape &shape, rust::Slice<const uint32_t> faces,
                                   ThickHow how, rust::Vec<HistoryEntry> &history,
                                   rust::Vec<FaceDistance> &offsets, uint32_t &status) {
  // OCCT's offset changes the topology it's given (its edges' curves on faces, and
  // tolerances), so it's given a copy of the topology, numbered as the shape, sharing its
  // geometry: the shape is left as it came.
  const TopoDS_Shape copied =
      BRepBuilderAPI_Copy(shape.shape, Standard_False, Standard_False).Shape();
  // OCCT's offset refuses faces a location turns where it offsets the same faces placed
  // where they lie (FreeCAD's issue 5829, which its main fixes for a feature's placement,
  // d8d85f05ff): a polar pattern's copies are its tool turned by a location, kept by the
  // fuse as their faces' location, and a solid whose corners three fillets meet at is then
  // refused (BadNormalsOnGeometry) located, and offset once baked. So a shape some location
  // turns is given with every location taken into its geometry, a compound's own too, its
  // elements numbered as the shape's (`ShapeUpgrade_RemoveLocations` rebuilds them in order:
  // checked, element by element, rather than assumed); one only moved, or not placed at
  // all, is given as it came, as it always was.
  TopoDS_Shape input = copied;
  if (turned(copied)) {
    ShapeUpgrade_RemoveLocations unlocated;
    unlocated.SetRemoveLevel(TopAbs_COMPOUND);
    unlocated.Remove(copied);
    input = unlocated.GetResult();
    if (input.IsNull() || turned(input)) {
      throw Standard_Failure("the shape's locations couldn't be taken into its geometry");
    }
    for (const TopAbs_ShapeEnum kind : {TopAbs_FACE, TopAbs_EDGE, TopAbs_VERTEX}) {
      ShapeMap before;
      ShapeMap after;
      TopExp::MapShapes(copied, kind, before);
      TopExp::MapShapes(input, kind, after);
      if (before.Extent() != after.Extent()) {
        throw Standard_Failure("the shape with its locations taken in has other elements");
      }
      for (int i = 1; i <= before.Extent(); ++i) {
        if (!unlocated.ModifiedShape(before(i)).IsSame(after(i))) {
          throw Standard_Failure(
              "the shape with its locations taken in doesn't number its elements as the shape");
        }
      }
    }
  }
  // A compound of one solid gives OCCT's offset a shell, not a solid (FreeCAD's c3a8348861):
  // the solid itself is offset. Its faces are the compound's, in the same order.
  TopoDS_Shape solid = input;
  if (solid.ShapeType() == TopAbs_COMPOUND) {
    TopExp_Explorer inside(solid, TopAbs_SOLID);
    if (inside.More()) {
      solid = inside.Current();
    }
  }
  ShapeMap all;
  TopExp::MapShapes(input, TopAbs_FACE, all);
  NCollection_List<TopoDS_Shape> removed;
  for (uint32_t face : faces) {
    if (face == 0 || face > static_cast<uint32_t>(all.Extent())) {
      throw Standard_Failure("a face to remove isn't the shape's");
    }
    removed.Append(all(static_cast<int>(face)));
  }
  BRepOffsetAPI_MakeThickSolid maker;
  GeomAbs_JoinType join = GeomAbs_Arc;
  switch (how.join) {
  case ThickJoinKind::Arc:
    join = GeomAbs_Arc;
    break;
  case ThickJoinKind::Intersection:
    join = GeomAbs_Intersection;
    break;
  default:
    throw Standard_Failure("a join the bridge doesn't know");
  }
  maker.MakeThickSolidByJoin(solid, removed, how.thickness, how.tolerance, BRepOffset_Skin,
                             Standard_False, Standard_False, join);
  if (!maker.IsDone()) {
    status = offset_status(maker.MakeOffset().Error());
    return nullptr;
  }
  const TopoDS_Shape result = maker.Shape();
  const ResultMaps maps(result);
  capture_history(maker, 0, input, maps, history);
  const ShapeMap &result_faces = maps.kinds[static_cast<uint8_t>(Kind::Face)];
  const double thickness = std::fabs(how.thickness);
  for (int i = 1; i <= all.Extent(); ++i) {
    const MeasuredSurface measured = measured_surface(TopoDS::Face(all(i)));
    GeomAPI_ProjectPointOnSurf onto;
    init_projector(onto, measured);
    // Generated's list is the maker's own, rewritten by its next call: copied first.
    const NCollection_List<TopoDS_Shape> generated = maker.Generated(all(i));
    for (const TopoDS_Shape &made : generated) {
      if (made.ShapeType() != TopAbs_FACE || !result_faces.Contains(made)) {
        continue;
      }
      offsets.push_back(face_distance(static_cast<uint32_t>(i), TopoDS::Face(made), onto,
                                      measured, thickness));
    }
  }
  return std::make_unique<Shape>(Shape{result});
}

struct Loft::Impl {
  silico_loft::LoftInput input;
  // Each section as it was given: its face, or its point's vertex. Section k is history input k.
  std::vector<Shape> sections;
};

Loft::Loft(bool ruled, bool closed) : impl_(std::make_unique<Impl>()) {
  impl_->input.ruled = ruled;
  impl_->input.closed = closed;
}

Loft::~Loft() = default;

std::unique_ptr<Loft> new_loft(bool ruled, bool closed) {
  return std::make_unique<Loft>(ruled, closed);
}

namespace {
// A loop's fault as the bridge reports it, by name.
LoftLoopFault loft_loop_fault(silico_loft::detail::LoopFault fault) {
  switch (fault) {
  case silico_loft::detail::LoopFault::None:
    return LoftLoopFault::None;
  case silico_loft::detail::LoopFault::NotClosed:
    return LoftLoopFault::NotClosed;
  case silico_loft::detail::LoopFault::EdgeTwice:
    return LoftLoopFault::EdgeTwice;
  case silico_loft::detail::LoopFault::NotOneLoop:
    return LoftLoopFault::NotOneLoop;
  }
  return LoftLoopFault::NotOneLoop;
}

// OCCT's status by its name, or Other.
LoftStatusKind loft_status(int status) {
  switch (static_cast<BRepFill_ThruSectionErrorStatus>(status)) {
  case BRepFill_ThruSectionErrorStatus_Done:
    return LoftStatusKind::Done;
  case BRepFill_ThruSectionErrorStatus_NotDone:
    return LoftStatusKind::NotDone;
  case BRepFill_ThruSectionErrorStatus_NotSameTopology:
    return LoftStatusKind::NotSameTopology;
  case BRepFill_ThruSectionErrorStatus_ProfilesInconsistent:
    return LoftStatusKind::ProfilesInconsistent;
  case BRepFill_ThruSectionErrorStatus_WrongUsage:
    return LoftStatusKind::WrongUsage;
  case BRepFill_ThruSectionErrorStatus_Null3DCurve:
    return LoftStatusKind::Null3DCurve;
  case BRepFill_ThruSectionErrorStatus_Failed:
    return LoftStatusKind::Failed;
  }
  return LoftStatusKind::Other;
}
} // namespace

LoftFace Loft::add_face(const Shape &face) {
  LoftFace facts{};
  ShapeMap faces;
  TopExp::MapShapes(face.shape, TopAbs_FACE, faces);
  facts.faces = static_cast<uint32_t>(faces.Extent());
  facts.other = face.shape.IsNull() || face.shape.ShapeType() != TopAbs_FACE;
  silico_loft::LoftSection section;
  if (!facts.other && facts.faces == 1) {
    // The face's loops in the order it holds them, the outer first, as `make_faces` adds them.
    std::vector<TopoDS_Wire> wires;
    for (TopoDS_Iterator at(face.shape); at.More(); at.Next()) {
      if (at.Value().ShapeType() != TopAbs_WIRE) {
        facts.other = true;
        continue;
      }
      const TopoDS_Wire wire = TopoDS::Wire(at.Value());
      LoftLoopFault fault = loft_loop_fault(silico_loft::detail::loop_fault(wire));
      for (const TopoDS_Wire &earlier : wires) {
        if (earlier.IsSame(wire)) {
          fault = LoftLoopFault::Shared;
        }
      }
      facts.loops.push_back(
          LoftLoop{static_cast<uint32_t>(silico_loft::detail::edge_count(wire)), fault});
      wires.push_back(wire);
    }
    if (wires.size() == 1) {
      section = silico_loft::wire_section(wires[0]);
    } else if (wires.size() >= 2) {
      section = silico_loft::holed_section(wires[0], wires[1]);
    }
  }
  impl_->input.sections.push_back(section);
  impl_->sections.push_back(Shape{face.shape});
  return facts;
}

void Loft::add_point(const Point3 &point) {
  TopoDS_Vertex vertex;
  BRep_Builder().MakeVertex(vertex, gp_Pnt(point.x, point.y, point.z), Precision::Confusion());
  impl_->input.sections.push_back(silico_loft::point_section(vertex));
  impl_->sections.push_back(Shape{vertex});
}

const Shape &Loft::section(uint32_t k) const {
  if (k >= impl_->sections.size()) {
    throw Standard_OutOfRange("a loft's section number out of range");
  }
  return impl_->sections[k];
}

namespace {
// A loft's history (docs/ports/loft.md, sections 3 and 7), section k as input k, numbered in
// its own shape's TopExp::MapShapes order: facts only (ARCHITECTURE.md, Process model). For
// each element, `Kept` comes first, where the result has it. The first section's face is
// modified into the first end face and the last generates the last (a closed loft has
// none). Built ruled (as Rust says: OCCT rules two sections however it's asked), that's all:
// every section edge and vertex is the result's own, and the walls and side edges each
// bounds are the core's to read from the result's topology (History::paired_loft), since
// OCCT's Generated gives a ruled edge every wall of its column, the spans it doesn't bound
// too. Smoothed, a middle section has no element in the result and the end sections' edges
// are rebuilt: each edge and vertex generates what OCCT's Generated gives, the one wall and
// side edge of its column.
void loft_history(const silico_loft::LoftInput &input, bool built_ruled,
                  const std::vector<Shape> &sections, const silico_loft::LoftBuild &built,
                  rust::Vec<HistoryEntry> &history) {
  const ResultMaps maps(built.solid);
  const ShapeMap &result_vertices = maps.kinds[0];
  const ShapeMap &result_edges = maps.kinds[1];
  const ShapeMap &result_faces = maps.kinds[2];
  const size_t n = sections.size();
  // Each of `outputs` that the result has, once, in the result's order.
  auto in_result = [](const ShapeMap &result, const TopTools_ListOfShape &outputs) {
    std::vector<int> found;
    for (const TopoDS_Shape &output : outputs) {
      const int index = result.FindIndex(output);
      if (index > 0 && std::find(found.begin(), found.end(), index) == found.end()) {
        found.push_back(index);
      }
    }
    std::sort(found.begin(), found.end());
    return found;
  };
  // What OCCT's makers say `source` generated, of the result's `kind`, each at its place.
  auto generated = [&](const TopoDS_Shape &source, const ShapeMap &result) {
    TopTools_ListOfShape outputs;
    for (const auto &maker : built.makers) {
      for (const TopoDS_Shape &output : maker->Generated(source)) {
        outputs.Append(output);
      }
    }
    return in_result(result, outputs);
  };
  for (size_t k = 0; k < n; ++k) {
    const uint32_t in = static_cast<uint32_t>(k);
    const TopoDS_Shape &source = sections[k].shape;
    auto push = [&](Kind input_kind, int i, Relation relation, Kind output_kind, int output,
                    uint32_t position) {
      history.push_back(HistoryEntry{in, input_kind, static_cast<uint32_t>(i), relation,
                                     output_kind, static_cast<uint32_t>(output), position});
    };
    ShapeMap faces, edges, vertices;
    TopExp::MapShapes(source, TopAbs_FACE, faces);
    TopExp::MapShapes(source, TopAbs_EDGE, edges);
    TopExp::MapShapes(source, TopAbs_VERTEX, vertices);
    for (int i = 1; i <= faces.Extent(); ++i) {
      if (const int kept = result_faces.FindIndex(faces(i))) {
        push(Kind::Face, i, Relation::Kept, Kind::Face, kept, 0);
      }
      if (!input.closed && k == 0 && !built.first_face.IsNull()) {
        push(Kind::Face, i, Relation::Modified, Kind::Face,
             result_faces.FindIndex(built.first_face), 1);
      }
      if (!input.closed && k + 1 == n && !built.last_face.IsNull()) {
        push(Kind::Face, i, Relation::Generated, Kind::Face,
             result_faces.FindIndex(built.last_face), 1);
      }
    }
    for (int i = 1; i <= edges.Extent(); ++i) {
      if (const int kept = result_edges.FindIndex(edges(i))) {
        push(Kind::Edge, i, Relation::Kept, Kind::Edge, kept, 0);
      }
      if (!built_ruled) {
        uint32_t position = 0;
        for (int wall : generated(edges(i), result_faces)) {
          push(Kind::Edge, i, Relation::Generated, Kind::Face, wall, ++position);
        }
      }
    }
    for (int i = 1; i <= vertices.Extent(); ++i) {
      if (const int kept = result_vertices.FindIndex(vertices(i))) {
        push(Kind::Vertex, i, Relation::Kept, Kind::Vertex, kept, 0);
      }
      if (!built_ruled) {
        uint32_t position = 0;
        for (int side : generated(vertices(i), result_edges)) {
          push(Kind::Vertex, i, Relation::Generated, Kind::Edge, side, ++position);
        }
      }
    }
  }
}
} // namespace

std::unique_ptr<Shape> Loft::build(bool built_ruled, rust::Vec<HistoryEntry> &history,
                                   LoftEnd &end) {
  const silico_loft::LoftBuild built = silico_loft::build_loft(impl_->input);
  end.chain = static_cast<uint32_t>(built.chain);
  end.status = loft_status(built.status);
  end.code = static_cast<uint32_t>(built.status);
  switch (built.outcome) {
  case silico_loft::LoftOutcome::NotDone:
    end.kind = LoftEndKind::NotDone;
    return nullptr;
  case silico_loft::LoftOutcome::NoEndFace:
    end.kind = LoftEndKind::NoEndFace;
    return nullptr;
  case silico_loft::LoftOutcome::Built:
    break;
  }
  end.kind = LoftEndKind::Built;
  loft_history(impl_->input, built_ruled, impl_->sections, built, history);
  return std::make_unique<Shape>(Shape{built.solid});
}

namespace {

// OCCT's Draft_ErrorStatus by name, as DraftStatus numbers them, so a reordering of OCCT's
// enumeration can't change what Silico reads; 1000 and on for one this doesn't know.
uint32_t draft_status(Draft_ErrorStatus status) {
  switch (status) {
  case Draft_NoError:
    return 0;
  case Draft_FaceRecomputation:
    return 1;
  case Draft_EdgeRecomputation:
    return 2;
  case Draft_VertexRecomputation:
    return 3;
  }
  return 1000u + static_cast<uint32_t>(status);
}

// The element OCCT blamed, by kind and number in `input`; Kind::Other and 0 where it's null
// or none of the input's faces, edges, or vertices.
void blame(const TopoDS_Shape &input, const TopoDS_Shape &problem, DraftReport &report) {
  report.problem_kind = Kind::Other;
  report.problem_index = 0;
  if (problem.IsNull()) {
    return;
  }
  for (TopAbs_ShapeEnum type : {TopAbs_FACE, TopAbs_EDGE, TopAbs_VERTEX}) {
    ShapeMap elements;
    TopExp::MapShapes(input, type, elements);
    const int index = elements.FindIndex(problem);
    if (index > 0) {
      report.problem_kind = kind_of(type);
      report.problem_index = static_cast<uint32_t>(index);
      return;
    }
  }
}

} // namespace

std::unique_ptr<Shape> draft(const Shape &shape, rust::Slice<const uint32_t> faces, DraftHow how,
                             rust::Slice<const uint32_t> pointed, rust::Vec<HistoryEntry> &history,
                             rust::Vec<uint32_t> &drafted, DraftReport &report) {
  const TopoDS_Shape &input = shape.shape;
  ShapeMap all;
  TopExp::MapShapes(input, TopAbs_FACE, all);
  const gp_Dir pull(how.pull.x, how.pull.y, how.pull.z);
  const gp_Pln neutral(gp_Pnt(how.point.x, how.point.y, how.point.z),
                       gp_Dir(how.normal.x, how.normal.y, how.normal.z));
  // The recipe, shared with the stress test's drafts (cpp/draft.h). A number past an int's
  // reach is past the shape's faces, so the recipe refuses it as it does one.
  const auto numbers = [](rust::Slice<const uint32_t> list) {
    std::vector<int> out;
    for (uint32_t n : list) {
      out.push_back(static_cast<int>(std::min(n, static_cast<uint32_t>(std::numeric_limits<int>::max()))));
    }
    return out;
  };
  BRepOffsetAPI_DraftAngle maker(input);
  const silico_draft::DraftBuild built =
      silico_draft::build_draft(maker, all, numbers(faces), pull, how.angle, neutral, numbers(pointed));
  for (int face : built.reached) {
    report.reached.push_back(static_cast<uint32_t>(face));
  }
  switch (built.outcome) {
  case silico_draft::DraftOutcome::AddRefused:
    report.stage = DraftStage::Add;
    report.face = static_cast<uint32_t>(built.face);
    report.status = draft_status(built.status);
    blame(input, built.problem, report);
    return nullptr;
  case silico_draft::DraftOutcome::Reached:
    report.stage = DraftStage::Reached;
    return nullptr;
  case silico_draft::DraftOutcome::BuildRefused:
    report.stage = DraftStage::Build;
    report.face = 0;
    report.status = draft_status(built.status);
    blame(input, built.problem, report);
    return nullptr;
  case silico_draft::DraftOutcome::Built:
    break;
  }
  report.stage = DraftStage::Built;
  const TopoDS_Shape result = maker.Shape();
  const ResultMaps maps(result);
  for (TopAbs_ShapeEnum type : {TopAbs_FACE, TopAbs_EDGE, TopAbs_VERTEX}) {
    const Kind kind = kind_of(type);
    const ShapeMap &results = maps.kinds[static_cast<uint8_t>(kind)];
    ShapeMap inputs;
    TopExp::MapShapes(input, type, inputs);
    for (int i = 1; i <= inputs.Extent(); ++i) {
      const TopoDS_Shape &element = inputs(i);
      if (results.Contains(element)) {
        history.push_back(
            HistoryEntry{0, kind, static_cast<uint32_t>(i), Relation::Kept, kind,
                         static_cast<uint32_t>(results.FindIndex(element)), 0});
      }
      const TopoDS_Shape image = maker.ModifiedShape(element);
      if (image.IsNull() || image.IsSame(element)) {
        continue;
      }
      const Kind image_kind = kind_of(image.ShapeType());
      const int index =
          image_kind == Kind::Other ? 0 : maps.kinds[static_cast<uint8_t>(image_kind)].FindIndex(image);
      history.push_back(HistoryEntry{0, kind, static_cast<uint32_t>(i), Relation::Modified,
                                     image_kind, static_cast<uint32_t>(index), 1});
    }
  }
  const ShapeMap &result_faces = maps.kinds[static_cast<uint8_t>(Kind::Face)];
  for (int i = 1; i <= all.Extent(); ++i) {
    // Generated's list is the maker's own, rewritten by its next call: read before the next.
    for (const TopoDS_Shape &made : maker.Generated(all(i))) {
      if (made.ShapeType() == TopAbs_FACE && result_faces.Contains(made)) {
        drafted.push_back(static_cast<uint32_t>(i));
        break;
      }
    }
  }
  return std::make_unique<Shape>(Shape{result});
}

bool is_valid_where_changed(const Shape &input, const Shape &result) {
  NCollection_List<TopoDS_Shape> inputs;
  inputs.Append(input.shape);
  // closedSolid = false, GeomCtrl = false: FreeCAD's arguments since 87293fac9b.
  return BRepAlgo::IsValid(inputs, result.shape, false, false);
}

bool is_valid_where_changed_from_two(const Shape &first, const Shape &second,
                                     const Shape &result) {
  NCollection_List<TopoDS_Shape> inputs;
  inputs.Append(first.shape);
  inputs.Append(second.shape);
  return BRepAlgo::IsValid(inputs, result.shape, false, false);
}

bool is_valid(const Shape &shape) { return BRepCheck_Analyzer(shape.shape).IsValid(); }

// Returned whole, so Rust copies it once (copying byte by byte across the bridge costs
// about 16 times more).
std::unique_ptr<std::string> shape_to_brep(const Shape &shape) {
  return std::make_unique<std::string>(brep_bytes(shape.shape));
}

namespace {
// Reads straight from the caller's bytes, without copying them into a string first.
// Seekable, because BinTools moves around in the stream as it reads.
class ByteStreamBuf : public std::streambuf {
public:
  ByteStreamBuf(const char *data, size_t size) {
    char *begin = const_cast<char *>(data);
    setg(begin, begin, begin + size);
  }

protected:
  pos_type seekoff(off_type off, std::ios_base::seekdir dir,
                   std::ios_base::openmode which) override {
    if (!(which & std::ios_base::in)) {
      return pos_type(off_type(-1));
    }
    char *base = dir == std::ios_base::beg   ? eback()
                 : dir == std::ios_base::cur ? gptr()
                                             : egptr();
    const off_type target = (base - eback()) + off;
    if (target < 0 || target > egptr() - eback()) {
      return pos_type(off_type(-1));
    }
    setg(eback(), eback() + target, egptr());
    return pos_type(target);
  }

  pos_type seekpos(pos_type pos, std::ios_base::openmode which) override {
    return seekoff(off_type(pos), std::ios_base::beg, which);
  }
};
} // namespace

std::unique_ptr<Shape> shape_from_brep(rust::Slice<const uint8_t> brep) {
  ByteStreamBuf buffer(reinterpret_cast<const char *>(brep.data()), brep.size());
  std::istream in(&buffer);
  TopoDS_Shape shape;
  BinTools::Read(shape, in);
  if (shape.IsNull()) {
    throw Standard_Failure("not a B-rep");
  }
  return std::make_unique<Shape>(Shape{shape});
}

std::unique_ptr<Shape> shape_from_text_brep(rust::Slice<const uint8_t> brep) {
  ByteStreamBuf buffer(reinterpret_cast<const char *>(brep.data()), brep.size());
  std::istream in(&buffer);
  TopoDS_Shape shape;
  BRep_Builder builder;
  BRepTools::Read(shape, in, builder);
  if (shape.IsNull()) {
    throw Standard_Failure("not a text B-rep");
  }
  return std::make_unique<Shape>(Shape{shape});
}

namespace {

// Whether every number a piece of geometry is defined by is finite: OCCT reads NaN and
// infinity from a B-rep without complaint, then measures, meshes, or operates on them
// wrongly, slowly, or with a crash.
bool finite(double v) { return std::isfinite(v); }
bool finite(const gp_XYZ &p) { return finite(p.X()) && finite(p.Y()) && finite(p.Z()); }
bool finite(const gp_Pnt &p) { return finite(p.XYZ()); }
bool finite(const gp_Dir &d) { return finite(d.XYZ()); }
bool finite(const gp_XY &p) { return finite(p.X()) && finite(p.Y()); }
bool finite(const gp_Pnt2d &p) { return finite(p.XY()); }
bool finite(const gp_Dir2d &d) { return finite(d.XY()); }
bool finite(const gp_Ax1 &a) { return finite(a.Location()) && finite(a.Direction()); }
bool finite(const gp_Ax2 &a) {
  return finite(a.Location()) && finite(a.Direction()) && finite(a.XDirection()) &&
         finite(a.YDirection());
}
bool finite(const gp_Ax3 &a) {
  return finite(a.Location()) && finite(a.Direction()) && finite(a.XDirection()) &&
         finite(a.YDirection());
}
bool finite(const gp_Ax2d &a) { return finite(a.Location()) && finite(a.Direction()); }
bool finite(const gp_Ax22d &a) {
  return finite(a.Location()) && finite(a.XDirection()) && finite(a.YDirection());
}

// A curve in space. Kinds no reader or operation makes (none Silico knows of) are taken
// as they are.
bool finite_curve(const Handle(Geom_Curve) &curve) {
  if (curve.IsNull()) {
    return true;
  }
  if (Handle(Geom_TrimmedCurve) c = Handle(Geom_TrimmedCurve)::DownCast(curve); !c.IsNull()) {
    return finite(c->FirstParameter()) && finite(c->LastParameter()) &&
           finite_curve(c->BasisCurve());
  }
  if (Handle(Geom_OffsetCurve) c = Handle(Geom_OffsetCurve)::DownCast(curve); !c.IsNull()) {
    return finite(c->Offset()) && finite(c->Direction()) && finite_curve(c->BasisCurve());
  }
  if (Handle(Geom_Line) c = Handle(Geom_Line)::DownCast(curve); !c.IsNull()) {
    return finite(c->Position());
  }
  if (Handle(Geom_Circle) c = Handle(Geom_Circle)::DownCast(curve); !c.IsNull()) {
    return finite(c->Position()) && finite(c->Radius());
  }
  if (Handle(Geom_Ellipse) c = Handle(Geom_Ellipse)::DownCast(curve); !c.IsNull()) {
    return finite(c->Position()) && finite(c->MajorRadius()) && finite(c->MinorRadius());
  }
  if (Handle(Geom_Hyperbola) c = Handle(Geom_Hyperbola)::DownCast(curve); !c.IsNull()) {
    return finite(c->Position()) && finite(c->MajorRadius()) && finite(c->MinorRadius());
  }
  if (Handle(Geom_Parabola) c = Handle(Geom_Parabola)::DownCast(curve); !c.IsNull()) {
    return finite(c->Position()) && finite(c->Focal());
  }
  if (Handle(Geom_BezierCurve) c = Handle(Geom_BezierCurve)::DownCast(curve); !c.IsNull()) {
    for (int i = 1; i <= c->NbPoles(); ++i) {
      if (!finite(c->Pole(i)) || !finite(c->Weight(i))) {
        return false;
      }
    }
    return true;
  }
  if (Handle(Geom_BSplineCurve) c = Handle(Geom_BSplineCurve)::DownCast(curve); !c.IsNull()) {
    for (int i = 1; i <= c->NbPoles(); ++i) {
      if (!finite(c->Pole(i)) || !finite(c->Weight(i))) {
        return false;
      }
    }
    for (int i = 1; i <= c->NbKnots(); ++i) {
      if (!finite(c->Knot(i))) {
        return false;
      }
    }
    return true;
  }
  return true;
}

// A curve in a surface's parameters (an edge's pcurve).
bool finite_curve(const Handle(Geom2d_Curve) &curve) {
  if (curve.IsNull()) {
    return true;
  }
  if (Handle(Geom2d_TrimmedCurve) c = Handle(Geom2d_TrimmedCurve)::DownCast(curve);
      !c.IsNull()) {
    return finite(c->FirstParameter()) && finite(c->LastParameter()) &&
           finite_curve(c->BasisCurve());
  }
  if (Handle(Geom2d_OffsetCurve) c = Handle(Geom2d_OffsetCurve)::DownCast(curve); !c.IsNull()) {
    return finite(c->Offset()) && finite_curve(c->BasisCurve());
  }
  if (Handle(Geom2d_Line) c = Handle(Geom2d_Line)::DownCast(curve); !c.IsNull()) {
    return finite(c->Position());
  }
  if (Handle(Geom2d_Circle) c = Handle(Geom2d_Circle)::DownCast(curve); !c.IsNull()) {
    return finite(c->Position()) && finite(c->Radius());
  }
  if (Handle(Geom2d_Ellipse) c = Handle(Geom2d_Ellipse)::DownCast(curve); !c.IsNull()) {
    return finite(c->Position()) && finite(c->MajorRadius()) && finite(c->MinorRadius());
  }
  if (Handle(Geom2d_Hyperbola) c = Handle(Geom2d_Hyperbola)::DownCast(curve); !c.IsNull()) {
    return finite(c->Position()) && finite(c->MajorRadius()) && finite(c->MinorRadius());
  }
  if (Handle(Geom2d_Parabola) c = Handle(Geom2d_Parabola)::DownCast(curve); !c.IsNull()) {
    return finite(c->Position()) && finite(c->Focal());
  }
  if (Handle(Geom2d_BezierCurve) c = Handle(Geom2d_BezierCurve)::DownCast(curve);
      !c.IsNull()) {
    for (int i = 1; i <= c->NbPoles(); ++i) {
      if (!finite(c->Pole(i)) || !finite(c->Weight(i))) {
        return false;
      }
    }
    return true;
  }
  if (Handle(Geom2d_BSplineCurve) c = Handle(Geom2d_BSplineCurve)::DownCast(curve);
      !c.IsNull()) {
    for (int i = 1; i <= c->NbPoles(); ++i) {
      if (!finite(c->Pole(i)) || !finite(c->Weight(i))) {
        return false;
      }
    }
    for (int i = 1; i <= c->NbKnots(); ++i) {
      if (!finite(c->Knot(i))) {
        return false;
      }
    }
    return true;
  }
  return true;
}

bool finite_surface(const Handle(Geom_Surface) &surface) {
  if (surface.IsNull()) {
    return true;
  }
  if (Handle(Geom_RectangularTrimmedSurface) s =
          Handle(Geom_RectangularTrimmedSurface)::DownCast(surface);
      !s.IsNull()) {
    double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
    s->Bounds(u1, u2, v1, v2);
    return finite(u1) && finite(u2) && finite(v1) && finite(v2) &&
           finite_surface(s->BasisSurface());
  }
  if (Handle(Geom_OffsetSurface) s = Handle(Geom_OffsetSurface)::DownCast(surface);
      !s.IsNull()) {
    return finite(s->Offset()) && finite_surface(s->BasisSurface());
  }
  if (Handle(Geom_SweptSurface) s = Handle(Geom_SweptSurface)::DownCast(surface); !s.IsNull()) {
    bool ok = finite(s->Direction()) && finite_curve(s->BasisCurve());
    if (Handle(Geom_SurfaceOfRevolution) r = Handle(Geom_SurfaceOfRevolution)::DownCast(s);
        !r.IsNull()) {
      ok = ok && finite(r->Location());
    }
    return ok;
  }
  if (Handle(Geom_ElementarySurface) s = Handle(Geom_ElementarySurface)::DownCast(surface);
      !s.IsNull()) {
    bool ok = finite(s->Position());
    if (Handle(Geom_CylindricalSurface) c = Handle(Geom_CylindricalSurface)::DownCast(s);
        !c.IsNull()) {
      ok = ok && finite(c->Radius());
    } else if (Handle(Geom_ConicalSurface) c = Handle(Geom_ConicalSurface)::DownCast(s);
               !c.IsNull()) {
      ok = ok && finite(c->RefRadius()) && finite(c->SemiAngle());
    } else if (Handle(Geom_SphericalSurface) c = Handle(Geom_SphericalSurface)::DownCast(s);
               !c.IsNull()) {
      ok = ok && finite(c->Radius());
    } else if (Handle(Geom_ToroidalSurface) c = Handle(Geom_ToroidalSurface)::DownCast(s);
               !c.IsNull()) {
      ok = ok && finite(c->MajorRadius()) && finite(c->MinorRadius());
    }
    return ok;
  }
  if (Handle(Geom_BezierSurface) s = Handle(Geom_BezierSurface)::DownCast(surface);
      !s.IsNull()) {
    for (int i = 1; i <= s->NbUPoles(); ++i) {
      for (int j = 1; j <= s->NbVPoles(); ++j) {
        if (!finite(s->Pole(i, j)) || !finite(s->Weight(i, j))) {
          return false;
        }
      }
    }
    return true;
  }
  if (Handle(Geom_BSplineSurface) s = Handle(Geom_BSplineSurface)::DownCast(surface);
      !s.IsNull()) {
    for (int i = 1; i <= s->NbUPoles(); ++i) {
      for (int j = 1; j <= s->NbVPoles(); ++j) {
        if (!finite(s->Pole(i, j)) || !finite(s->Weight(i, j))) {
          return false;
        }
      }
    }
    for (int i = 1; i <= s->NbUKnots(); ++i) {
      if (!finite(s->UKnot(i))) {
        return false;
      }
    }
    for (int i = 1; i <= s->NbVKnots(); ++i) {
      if (!finite(s->VKnot(i))) {
        return false;
      }
    }
    return true;
  }
  return true;
}

// A location's links, each raised to its power: values that aren't finite, or a mirror or
// scale (OCCT's TopoDS_Shape::validateTransformation test, which OCCT makes only when
// asked).
BrepDefect location_defect(const TopLoc_Location &location) {
  for (TopLoc_Location l = location; !l.IsIdentity(); l = l.NextLocation()) {
    const gp_Trsf t = l.FirstDatum()->Transformation().Powered(l.FirstPower());
    bool ok = finite(t.ScaleFactor());
    for (int row = 1; row <= 3; ++row) {
      for (int column = 1; column <= 4; ++column) {
        ok = ok && finite(t.Value(row, column));
      }
    }
    if (!ok) {
      return BrepDefect::NotFinite;
    }
    if (Abs(Abs(t.ScaleFactor()) - 1.) > TopLoc_Location::ScalePrec() || t.IsNegative()) {
      return BrepDefect::MirrorOrScale;
    }
  }
  return BrepDefect::None;
}


bool finite_geometry(const Handle(Geom_Curve) &c) { return finite_curve(c); }
bool finite_geometry(const Handle(Geom2d_Curve) &c) { return finite_curve(c); }
bool finite_geometry(const Handle(Geom_Surface) &s) { return finite_surface(s); }

// A sub-shape's own tolerance: BRep_Tool::Tolerance gives at least Precision::Confusion,
// which hides a NaN (NaN compares false), though OCCT's algorithms read the raw value.
template <typename TShape> bool finite_tolerance(const TopoDS_Shape &s) {
  const Handle(TShape) t = Handle(TShape)::DownCast(s.TShape());
  return t.IsNull() || finite(t->Tolerance());
}

// An edge's tolerance, its curve in space (and range), and its stored polygon, each with
// the location it's placed by, which may no more mirror or scale than a shape's.
// The curves and surfaces already found finite in one walk: one may be shared by many
// edges or faces, and is checked once.
using Checked = std::unordered_set<const Standard_Transient *>;

template <typename Geometry>
bool finite_once(Checked &checked, const Handle(Geometry) &geometry) {
  if (checked.count(geometry.get()) != 0) {
    return true;
  }
  const bool ok = finite_geometry(geometry);
  if (ok) {
    checked.insert(geometry.get());
  }
  return ok;
}

BrepDefect edge_defect(const TopoDS_Edge &edge, Checked &checked) {
  if (!finite_tolerance<BRep_TEdge>(edge)) {
    return BrepDefect::CurveNotFinite;
  }
  TopLoc_Location location;
  double first = 0.0, last = 0.0;
  const Handle(Geom_Curve) curve = BRep_Tool::Curve(edge, location, first, last);
  if (!curve.IsNull()) {
    if (const BrepDefect d = location_defect(location); d != BrepDefect::None) {
      return d;
    }
    if (!(finite(first) && finite(last) && finite_once(checked, curve))) {
      return BrepDefect::CurveNotFinite;
    }
  }
  const Handle(Poly_Polygon3D) polygon = BRep_Tool::Polygon3D(edge, location);
  if (!polygon.IsNull()) {
    if (const BrepDefect d = location_defect(location); d != BrepDefect::None) {
      return d;
    }
    for (int i = 1; i <= polygon->NbNodes(); ++i) {
      if (!finite(polygon->Nodes().Value(i))) {
        return BrepDefect::CurveNotFinite;
      }
    }
  }
  return BrepDefect::None;
}

// A face's surface, tolerance, stored mesh, and its edges' curves on it.
BrepDefect face_defect(const TopoDS_Face &face, Checked &checked) {
  TopLoc_Location location;
  const Handle(Geom_Surface) surface = BRep_Tool::Surface(face, location);
  if (surface.IsNull()) {
    return BrepDefect::FaceWithoutSurface;
  }
  if (const BrepDefect d = location_defect(location); d != BrepDefect::None) {
    return d;
  }
  if (!finite_tolerance<BRep_TFace>(face) || !finite_once(checked, surface)) {
    return BrepDefect::SurfaceNotFinite;
  }
  const Handle(Poly_Triangulation) mesh = BRep_Tool::Triangulation(face, location);
  if (!mesh.IsNull()) {
    if (const BrepDefect d = location_defect(location); d != BrepDefect::None) {
      return d;
    }
    for (int i = 1; i <= mesh->NbNodes(); ++i) {
      if (!finite(mesh->Node(i)) || (mesh->HasUVNodes() && !finite(mesh->UVNode(i)))) {
        return BrepDefect::SurfaceNotFinite;
      }
    }
  }
  // Each pcurve: an edge on a seam is there twice, once each way round.
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    double first = 0.0, last = 0.0;
    const Handle(Geom2d_Curve) pcurve =
        BRep_Tool::CurveOnSurface(TopoDS::Edge(it.Current()), face, first, last);
    if (!pcurve.IsNull() && !(finite(first) && finite(last) && finite_once(checked, pcurve))) {
      return BrepDefect::CurveNotFinite;
    }
  }
  return BrepDefect::None;
}

} // namespace

BrepDefect brep_defect(const Shape &shape) {
  // Every location in the shape's tree, and on its geometry (none may mirror or scale, or
  // hold a value that isn't finite); every vertex's point and
  // tolerance; every edge's curve, range, polygon, and tolerance; every face's surface
  // (a face of only a triangulation, as OCCT's STEP and glTF readers make, has none: OCCT
  // measures and meshes it, but a boolean on it segfaults), mesh, tolerance, and curves
  // on it. Each shared sub-shape is visited once.
  TopTools_MapOfShape seen;
  Checked checked;
  std::vector<TopoDS_Shape> todo{shape.shape};
  while (!todo.empty()) {
    const TopoDS_Shape s = todo.back();
    todo.pop_back();
    const BrepDefect defect = location_defect(s.Location());
    if (defect != BrepDefect::None) {
      return defect;
    }
    switch (s.ShapeType()) {
    case TopAbs_VERTEX: {
      const TopoDS_Vertex &v = TopoDS::Vertex(s);
      if (!finite(BRep_Tool::Pnt(v)) || !finite_tolerance<BRep_TVertex>(v)) {
        return BrepDefect::PointNotFinite;
      }
      break;
    }
    case TopAbs_EDGE:
      if (const BrepDefect d = edge_defect(TopoDS::Edge(s), checked); d != BrepDefect::None) {
        return d;
      }
      break;
    case TopAbs_FACE:
      if (const BrepDefect d = face_defect(TopoDS::Face(s), checked); d != BrepDefect::None) {
        return d;
      }
      break;
    default:
      break;
    }
    for (TopoDS_Iterator it(s, false, false); it.More(); it.Next()) {
      if (seen.Add(it.Value())) {
        todo.push_back(it.Value());
      }
    }
  }
  return BrepDefect::None;
}

uint32_t fp_trap_mask() {
#if defined(__linux__)
  // glibc reports the enabled traps; fegetexcept computes nothing, so it's exact.
  return static_cast<uint32_t>(fegetexcept());
#elif defined(__aarch64__)
  // The trap-enable bits of FPCR: IOE, DZE, OFE, UFE, IXE (8-12) and IDE (15). Read
  // directly, since macOS has no fegetexcept.
  uint64_t fpcr;
  __asm__ volatile("mrs %0, fpcr" : "=r"(fpcr));
  return static_cast<uint32_t>(fpcr & 0x9f00);
#else
#error "fp_trap_mask: unsupported platform"
#endif
}

void disable_fp_traps() { OSD::SetFloatingSignal(false); }

#ifdef SILICO_TEST_OPS
void debug_throw_standard_failure(rust::Str message) {
  throw Standard_Failure(std::string(message).c_str());
}

void debug_throw_std_runtime_error(rust::Str message) {
  throw std::runtime_error(std::string(message));
}

void debug_throw_non_exception() { throw 42; }

void debug_enable_fp_traps() { OSD::SetFloatingSignal(true); }

std::unique_ptr<Shape> debug_open_box() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(10, 20, 30).Shape();
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  bool skipped = false;
  for (TopExp_Explorer faces(box, TopAbs_FACE); faces.More(); faces.Next()) {
    if (!skipped) {
      skipped = true;
      continue;
    }
    builder.Add(shell, faces.Current());
  }
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, shell);
  return std::make_unique<Shape>(Shape{solid});
}

std::unique_ptr<Shape> debug_box_with_loose_edge() {
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  builder.Add(compound, BRepPrimAPI_MakeBox(10, 20, 30).Shape());
  builder.Add(compound, BRepBuilderAPI_MakeEdge(gp_Pnt(20, 0, 0), gp_Pnt(30, 0, 0)).Edge());
  return std::make_unique<Shape>(Shape{compound});
}

std::unique_ptr<Shape> debug_box_with_wireless_face() {
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  builder.Add(compound, BRepPrimAPI_MakeBox(10, 20, 30).Shape());
  TopoDS_Face face;
  builder.MakeFace(face, new Geom_Plane(gp_Pnt(50, 0, 0), gp_Dir(1, 0, 0)), Precision::Confusion());
  builder.Add(compound, face);
  return std::make_unique<Shape>(Shape{compound});
}

namespace {
// A 10 x 10 square face at x = 50 (its outer wire), with `inner` added as a second wire.
TopoDS_Face square_face_with(const TopoDS_Wire &inner) {
  BRepBuilderAPI_MakePolygon square(gp_Pnt(50, 0, 0), gp_Pnt(50, 10, 0), gp_Pnt(50, 10, 10),
                                    gp_Pnt(50, 0, 10), Standard_True);
  TopoDS_Face face = BRepBuilderAPI_MakeFace(square.Wire()).Face();
  BRep_Builder().Add(face, inner);
  return face;
}

// A compound of the 10 x 20 x 30 box and `face`.
std::unique_ptr<Shape> box_and(const TopoDS_Face &face) {
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  builder.Add(compound, BRepPrimAPI_MakeBox(10, 20, 30).Shape());
  builder.Add(compound, face);
  return std::make_unique<Shape>(Shape{compound});
}
} // namespace

std::unique_ptr<Shape> debug_box_with_empty_wire_face() {
  TopoDS_Wire empty;
  BRep_Builder().MakeWire(empty);
  return box_and(square_face_with(empty));
}

std::unique_ptr<Shape> debug_box_with_internal_wire_face() {
  BRepBuilderAPI_MakePolygon slit(gp_Pnt(50, 2, 5), gp_Pnt(50, 8, 5));
  return box_and(square_face_with(TopoDS::Wire(slit.Wire().Oriented(TopAbs_INTERNAL))));
}

std::unique_ptr<Shape> debug_empty_shape() {
  TopoDS_Compound compound;
  BRep_Builder().MakeCompound(compound);
  return std::make_unique<Shape>(Shape{compound});
}

void debug_raise_sigsegv() {
  // Rust's runtime handles SIGSEGV (to report stack overflows): its handler restores the
  // default action and returns, so a real fault faults again and kills the process. A
  // raised signal doesn't repeat, so restore the default first, as that second fault would.
  std::signal(SIGSEGV, SIG_DFL);
  std::raise(SIGSEGV);
}
#endif

} // namespace silico
