// Determinism stress probe: ~600 randomized OCCT operations from a seeded
// integer generator, each written as exact bits (or its exact error), so
// builds on different machines can be compared bit for bit. After them come
// the helices (docs/ports/helix.md, section 3), built by the kernel's recipe,
// then the sweeps (docs/ports/sweep.md, section 7, The stress test's sweeps),
// swept by the kernel's recipe, then the lofts (docs/ports/loft.md, section 8, M6.L1),
// each built by the kernel's recipe, then the drafts (M6.14, docs/ports/draft.md, section 8),
// each made by the kernel's recipe, then STEP files (docs/ports/step-import.md), each written
// by OCCT and read by the STEP worker's recipe.
// Usage: stress <output.json> [cases]   (cases: how many of the 605; the helices, sweeps, lofts, drafts, and STEP files follow)

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BuilderAlgo.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepOffsetAPI_MakeOffsetShape.hxx>
#include <BRepOffsetAPI_MakePipe.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRep_Tool.hxx>
#include <BRep_Builder.hxx>
#include <BinTools.hxx>
#include <Bnd_Box.hxx>
#include <DESTEP_Parameters.hxx>
#include <Draft_ErrorStatus.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_PointsToBSpline.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Poly_Triangulation.hxx>
#include <STEPControl_Writer.hxx>
#include <Standard_Failure.hxx>
#include <Standard_Transient.hxx>
#include <StdFail_NotDone.hxx>
#include <TColgp_Array1OfPnt.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopTools_ListOfShape.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <UnitsMethods_LengthUnit.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Trsf.hxx>
#include <gp_XY.hxx>

#include "silico-kernel/cpp/boolean.h"
#include "silico-kernel/cpp/draft.h"
#include "silico-kernel/cpp/helix.h"
#include "silico-kernel/cpp/loft.h"
#include "silico-kernel/cpp/step_read.h"
#include "silico-kernel/cpp/sweep.h"

#include <Geom_Plane.hxx>
#include <TopTools_ListIteratorOfListOfShape.hxx>
#include <TopoDS_Iterator.hxx>
#include <gp_Ax3.hxx>
#include <algorithm>
#include <cmath>
#include <utility>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <map>
#include <sstream>
#include <string>
#include <vector>

namespace {

// splitmix64: integer-only, so inputs are identical on every machine.
struct Rng {
  uint64_t s;
  explicit Rng(uint64_t seed) : s(seed * 0x9E3779B97F4A7C15ULL + 1) {}
  uint64_t next() {
    uint64_t z = (s += 0x9E3779B97F4A7C15ULL);
    z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9ULL;
    z = (z ^ (z >> 27)) * 0x94D049BB133111EBULL;
    return z ^ (z >> 31);
  }
  // Uniform in [lo, hi). The integer-to-double conversion and scaling are exact IEEE ops.
  double uni(double lo, double hi) { return lo + (hi - lo) * (double(next() >> 11) * 0x1.0p-53); }
  int pick(int n) { return int(next() % uint64_t(n)); }
  // x, y, then z, each its own statement: a call's arguments are unsequenced, and these are
  // the order the pinned clang drew them in (left to right) when the reference was recorded.
  gp_Pnt pnt(double r) {
    double x = uni(-r, r), y = uni(-r, r), z = uni(-r, r);
    return gp_Pnt(x, y, z);
  }
  gp_Dir dir() {
    for (;;) {
      double x = uni(-1, 1), y = uni(-1, 1), z = uni(-1, 1);
      if (x * x + y * y + z * z > 0.05) return gp_Dir(x, y, z);
    }
  }
  gp_Ax2 ax2(double r) {
    gp_Dir n = dir();
    gp_Dir t = dir();
    while (n.IsParallel(t, 0.1)) t = dir();
    return gp_Ax2(pnt(r), n, n.Crossed(t));
  }
};

uint64_t fnv1a(const void* data, size_t len, uint64_t h = 1469598103934665603ULL) {
  const auto* p = static_cast<const unsigned char*>(data);
  for (size_t i = 0; i < len; ++i) {
    h ^= p[i];
    h *= 1099511628211ULL;
  }
  return h;
}

std::string hex64(uint64_t u) {
  char buf[32];
  std::snprintf(buf, sizeof buf, "%016llx", static_cast<unsigned long long>(u));
  return buf;
}

std::string hexd(double d) {
  uint64_t u;
  std::memcpy(&u, &d, sizeof u);
  return hex64(u);
}

TopoDS_Shape rotated(const TopoDS_Shape& s, Rng& r) {
  gp_Trsf t;
  t.SetRotation(gp_Ax1(gp::Origin(), r.dir()), r.uni(-3.2, 3.2));  // sin/cos inside OCCT
  return BRepBuilderAPI_Transform(s, t, true).Shape();
}

TopoDS_Shape primitive(Rng& r) {
  switch (r.pick(5)) {
    case 0: return BRepPrimAPI_MakeBox(r.ax2(3), r.uni(1, 8), r.uni(1, 8), r.uni(1, 8)).Shape();
    case 1: return BRepPrimAPI_MakeCylinder(r.ax2(3), r.uni(0.5, 4), r.uni(1, 8)).Shape();
    case 2: return BRepPrimAPI_MakeSphere(r.pnt(3), r.uni(0.5, 5)).Shape();
    case 3: return BRepPrimAPI_MakeCone(r.ax2(3), r.uni(0.5, 4), r.uni(0, 2), r.uni(1, 8)).Shape();
    default: return BRepPrimAPI_MakeTorus(r.ax2(3), r.uni(3, 6), r.uni(0.3, 2)).Shape();
  }
}

TopoDS_Shape boolean(Rng& r) {
  TopoDS_Shape a = primitive(r), b = primitive(r);
  switch (r.pick(3)) {
    case 0: return BRepAlgoAPI_Fuse(a, b).Shape();
    case 1: return BRepAlgoAPI_Cut(a, b).Shape();
    default: return BRepAlgoAPI_Common(a, b).Shape();
  }
}

std::vector<TopoDS_Edge> someEdges(const TopoDS_Shape& s, Rng& r, bool skipClosed) {
  TopTools_IndexedMapOfShape edges;
  TopExp::MapShapes(s, TopAbs_EDGE, edges);
  std::vector<TopoDS_Edge> out;
  for (int i = 1; i <= edges.Extent(); ++i) {
    TopoDS_Edge e = TopoDS::Edge(edges(i));
    if (skipClosed && BRep_Tool::IsClosed(e)) continue;
    if (r.pick(3) == 0) out.push_back(e);
  }
  if (out.empty() && edges.Extent() > 0) out.push_back(TopoDS::Edge(edges(1)));
  return out;
}

TopoDS_Wire polygonWire(Rng& r, int n, double z, double rad) {
  BRepBuilderAPI_MakePolygon p;
  // Points on a jittered square/regular-ish ring without trig: use fixed unit directions.
  static const double ux[8] = {1, 0.7071067811865476, 0, -0.7071067811865476, -1, -0.7071067811865476, 0, 0.7071067811865476};
  static const double uy[8] = {0, 0.7071067811865476, 1, 0.7071067811865476, 0, -0.7071067811865476, -1, -0.7071067811865476};
  for (int i = 0; i < n; ++i) {
    int k = i * 8 / n;
    double rr = rad * r.uni(0.8, 1.2);
    p.Add(gp_Pnt(ux[k] * rr, uy[k] * rr, z));
  }
  p.Close();
  return p.Wire();
}

TopoDS_Shape makeCase(int kind, Rng& r) {
  switch (kind) {
    case 0: return boolean(r);
    case 1: return rotated(boolean(r), r);
    case 2: {
      TopoDS_Shape s = r.pick(2) ? BRepPrimAPI_MakeBox(r.ax2(2), r.uni(3, 9), r.uni(3, 9), r.uni(3, 9)).Shape() : boolean(r);
      BRepFilletAPI_MakeFillet f(s);
      for (auto& e : someEdges(s, r, true)) f.Add(r.uni(0.1, 1.2), e);
      return f.Shape();
    }
    case 3: {
      TopoDS_Shape s = r.pick(2) ? BRepPrimAPI_MakeBox(r.ax2(2), r.uni(3, 9), r.uni(3, 9), r.uni(3, 9)).Shape() : boolean(r);
      BRepFilletAPI_MakeChamfer c(s);
      for (auto& e : someEdges(s, r, true)) c.Add(r.uni(0.1, 1.0), e);
      return c.Shape();
    }
    case 4: {
      TopoDS_Shape s = r.pick(2) ? BRepPrimAPI_MakeBox(r.ax2(2), r.uni(4, 9), r.uni(4, 9), r.uni(4, 9)).Shape()
                                 : BRepPrimAPI_MakeCylinder(r.ax2(2), r.uni(2, 5), r.uni(3, 9)).Shape();
      TopTools_IndexedMapOfShape faces;
      TopExp::MapShapes(s, TopAbs_FACE, faces);
      TopTools_ListOfShape remove;
      remove.Append(faces(1 + r.pick(faces.Extent())));
      BRepOffsetAPI_MakeThickSolid t;
      t.MakeThickSolidByJoin(s, remove, -r.uni(0.2, 1.5), 1e-3);
      return t.Shape();
    }
    case 5: {
      TopoDS_Shape s = r.pick(2) ? primitive(r) : boolean(r);
      BRepOffsetAPI_MakeOffsetShape o;
      o.PerformByJoin(s, r.uni(-0.5, 1.0), 1e-3);
      return o.Shape();
    }
    case 6: {
      TopoDS_Face f = BRepBuilderAPI_MakeFace(polygonWire(r, 3 + r.pick(6), 0, r.uni(1, 3)));
      gp_Trsf t;
      t.SetTranslation(gp_Vec(r.uni(4, 6), 0, 0));
      TopoDS_Shape moved = BRepBuilderAPI_Transform(f, t, true).Shape();
      return BRepPrimAPI_MakeRevol(moved, gp_Ax1(gp::Origin(), gp::DY()), r.uni(0.3, 6.28)).Shape();
    }
    case 7: {
      int n = 5 + r.pick(5);
      TColgp_Array1OfPnt pts(1, n);
      for (int i = 1; i <= n; ++i) pts(i) = gp_Pnt(i * r.uni(1, 2), r.uni(-3, 3), 0);
      Handle(Geom_BSplineCurve) c = GeomAPI_PointsToBSpline(pts).Curve();
      TopoDS_Wire w = BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(c), BRepBuilderAPI_MakeEdge(pts(n), pts(1)));
      return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(w).Face(), gp_Vec(r.uni(-1, 1), r.uni(-1, 1), r.uni(2, 6))).Shape();
    }
    case 8: {
      BRepOffsetAPI_ThruSections loft(true);
      int sections = 2 + r.pick(3);
      for (int i = 0; i < sections; ++i) {
        if (r.pick(2)) {
          gp_Circ c(gp_Ax2(gp_Pnt(r.uni(-1, 1), r.uni(-1, 1), i * r.uni(2, 4)), gp::DZ()), r.uni(1, 4));
          loft.AddWire(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(c)));
        } else {
          loft.AddWire(polygonWire(r, 8, i * r.uni(2, 4), r.uni(1, 4)));
        }
      }
      return loft.Shape();
    }
    case 9: {
      TColgp_Array1OfPnt pts(1, 5);
      for (int i = 1; i <= 5; ++i) pts(i) = gp_Pnt(r.uni(-2, 2), r.uni(-2, 2), (i - 1) * r.uni(3, 5));
      pts(1) = gp_Pnt(0, 0, 0);
      pts(2) = gp_Pnt(0, 0, 3);  // fixed start tangent along +Z, so a profile in the XY plane is perpendicular
      Handle(Geom_BSplineCurve) c = GeomAPI_PointsToBSpline(pts).Curve();
      TopoDS_Wire spine = BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(c));
      gp_Circ prof(gp_Ax2(gp::Origin(), gp::DZ()), r.uni(0.3, 1.2));
      TopoDS_Face face = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(prof)));
      return BRepOffsetAPI_MakePipe(spine, face).Shape();
    }
    default: {
      TopoDS_Shape s = boolean(r);
      BRepMesh_IncrementalMesh(s, r.uni(0.01, 0.2), false, r.uni(0.1, 0.5), false);
      return s;
    }
  }
}

std::string summarize(const TopoDS_Shape& s, bool mesh) {
  std::ostringstream o;
  if (s.IsNull()) return "\"null\"";
  GProp_GProps vp, sp;
  BRepGProp::VolumeProperties(s, vp);
  BRepGProp::SurfaceProperties(s, sp);
  Bnd_Box b;
  BRepBndLib::AddOptimal(s, b, false, false);
  double v[11] = {vp.Mass(), sp.Mass(), vp.CentreOfMass().X(), vp.CentreOfMass().Y(), vp.CentreOfMass().Z()};
  if (!b.IsVoid()) b.Get(v[5], v[6], v[7], v[8], v[9], v[10]);
  TopTools_IndexedMapOfShape f, e, vt;
  TopExp::MapShapes(s, TopAbs_FACE, f);
  TopExp::MapShapes(s, TopAbs_EDGE, e);
  TopExp::MapShapes(s, TopAbs_VERTEX, vt);
  uint64_t vh = 1469598103934665603ULL;
  for (int i = 1; i <= vt.Extent(); ++i) {
    gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(vt(i)));
    double xyz[3] = {p.X(), p.Y(), p.Z()};
    vh = fnv1a(xyz, sizeof xyz, vh);
  }
  uint64_t mh = 1469598103934665603ULL;
  if (mesh) {
    for (TopExp_Explorer ex(s, TopAbs_FACE); ex.More(); ex.Next()) {
      TopLoc_Location loc;
      Handle(Poly_Triangulation) t = BRep_Tool::Triangulation(TopoDS::Face(ex.Current()), loc);
      if (t.IsNull()) continue;
      for (int i = 1; i <= t->NbNodes(); ++i) {
        gp_Pnt p = t->Node(i);
        double xyz[3] = {p.X(), p.Y(), p.Z()};
        mh = fnv1a(xyz, sizeof xyz, mh);
      }
    }
  }
  std::ostringstream blob;
  BinTools::Write(s, blob, mesh, false, BinTools_FormatVersion_CURRENT);
  std::string bytes = blob.str();
  o << "{";
  const char* names[11] = {"volume", "area", "cx", "cy", "cz", "bx0", "by0", "bz0", "bx1", "by1", "bz1"};
  for (int i = 0; i < 11; ++i) o << "\"" << names[i] << "\": [\"" << hexd(v[i]) << "\", " << v[i] << "], ";
  o << "\"counts\": \"" << f.Extent() << "/" << e.Extent() << "/" << vt.Extent() << "\", ";
  o << "\"valid\": " << (BRepCheck_Analyzer(s).IsValid() ? 1 : 0) << ", ";
  o << "\"vertex_coords\": \"" << hex64(vh) << "\", ";
  if (mesh) o << "\"mesh_nodes\": \"" << hex64(mh) << "\", ";
  o << "\"brep_bytes\": \"" << hex64(fnv1a(bytes.data(), bytes.size())) << "\"}";
  return o.str();
}

std::string escape(const std::string& s) {
  std::string out;
  for (char c : s) {
    if (c == '"' || c == '\\') out += '\\';
    if (c >= 32) out += c;
  }
  return out;
}

// An exception as an entry's error: its type and message as OCCT 7.9 gives them (its
// Standard_Failure isn't a std::exception), or a standard exception's message.
std::string failureOf(const Standard_Failure& e) {
  const char* message = e.GetMessageString();
  return std::string("\"error\": \"") + escape(e.DynamicType()->Name()) + ": " +
         escape(message != nullptr ? message : "") + "\"";
}
std::string failureOf(const std::exception& e) { return std::string("\"error\": \"std: ") + escape(e.what()) + "\""; }

// ---- Helices (docs/ports/helix.md, section 3, Helix 1) ----
//
// Each built by the kernel's own recipe (crates/silico-kernel/cpp/helix.h): a profile in a
// half-plane of a random frame, swept about the frame's z, then for half of them a
// rectangle straddling a coaxial cylinder's radius, fused with it or cut from it as the
// kernel's booleans are. Each entry writes its case's numbers as exact bits besides its
// summary, and check-helix-hand.py works each volume out from them by Pappus. Seeded apart
// from every case before them, and written after them, so they move no earlier entry.

constexpr int kHelices = 60;  // helix000 to helix059: the last five, 45 to 100 turns
// Rng{n}'s stream is Rng{n - 1}'s a step on, so each helix's seed is a million past the
// last, every stream its own, and past every earlier case's.
constexpr uint64_t kHelixSeed = 1000000;

enum HelixProfile { kDisc, kRectangle, kTriangle };
enum HelixOp { kAlone, kFuse, kCut };

struct HelixCase {
  HelixProfile profile;
  HelixOp op;
  gp_Ax2 frame;     // the axis is its z, through its origin; the profile in its x, z half-plane
  double base;      // the axis point the kernel is given, this far along z from the origin
  std::vector<double> points;  // the profile in (x, z): a disc's centre then its radius, or
                               // a polygon's corners in turn
  double pitch;
  uint32_t whole;
  double part;
  bool left;
  bool reversed;
  double cylinder[3];  // the cylinder's radius, and where it starts and ends along z
  gp_Dir seam;         // the cylinder's x, where its seam lies
};

gp_Pnt inFrame(const gp_Ax2& f, double x, double z) {
  return f.Location().Translated(gp_Vec(f.XDirection()) * x + gp_Vec(f.Direction()) * z);
}

// A direction perpendicular to `n`, at random.
gp_Dir perpendicular(const gp_Dir& n, Rng& r) {
  for (;;) {
    gp_Vec v(r.dir());
    v -= gp_Vec(n) * v.Dot(gp_Vec(n));
    if (v.SquareMagnitude() > 0.05) return gp_Dir(v);
  }
}

HelixCase helixCase(int k, Rng& r) {
  HelixCase c{};
  c.frame = r.ax2(20);
  c.base = r.uni(-30, 30);
  // The profile's distance from the axis, 1 to 50, in two decades, and the profile at
  // least 0.5 across the axis and along it. Nearer the axis or thinner, the sweep's error,
  // its surfaces up to about 3e-6 off their own, passes 1e-5 of the volume, on FreeCAD
  // 1.1.3 as here (README.md, Helices).
  double at = (r.pick(2) ? 1 : 5) * r.uni(1, 10);
  double w = 0.25 + (0.5 * at - 0.25) * r.uni(0, 1);  // half its width, across the axis
  double z0 = r.uni(-10, 10);
  double extent;  // its span along the axis
  c.op = k % 2 == 0 ? kAlone : k % 4 == 1 ? kFuse : kCut;
  // Three lone helices of less than a turn, one of each profile.
  int under = k == 14 ? kDisc : k == 34 ? kTriangle : k == 54 ? kRectangle : -1;
  c.profile = c.op != kAlone ? kRectangle : under >= 0 ? HelixProfile(under) : HelixProfile(r.pick(3));
  if (c.profile == kDisc) {
    c.points = {at, z0, w};
    extent = 2 * w;
  } else if (c.profile == kRectangle) {
    extent = 0.5 + at * r.uni(0, 0.75);
    c.points = {at - w, z0, at + w, z0, at + w, z0 + extent, at - w, z0 + extent};
  } else {
    extent = 0.5 + at * r.uni(0, 0.75);
    c.points = {at - w, z0, at + w, z0 + extent * r.uni(0, 0.6), at + w * r.uni(-1, 1), z0 + extent};
  }
  // 0 to 30 turns, then 45 to 100 for the last five; whole, or with a part turn.
  static const uint32_t many[5] = {45, 64, 80, 99, 100};
  c.whole = under >= 0 ? 0 : k < kHelices - 5 ? uint32_t(r.pick(31)) : many[k - (kHelices - 5)];
  c.part = c.whole == 0 ? r.uni(0.1, 0.95) : (r.pick(2) || c.whole == 100) ? 0 : r.uni(0.05, 0.95);
  // Above the profile's span, so no turn meets the next; under a turn, any pitch.
  c.pitch = extent * (c.whole == 0 ? r.uni(0.3, 3) : r.uni(1.1, 3));
  c.left = r.pick(2);
  c.reversed = r.pick(2);
  if (c.op != kAlone) {
    double a = c.points[0], b = c.points[2];
    double advance = c.pitch * (double(c.whole) + c.part);
    double lo = c.reversed ? z0 - advance : z0, hi = c.reversed ? z0 + extent : z0 + extent + advance;
    double margin = c.pitch * r.uni(0.5, 1.5);
    c.cylinder[0] = a + (b - a) * r.uni(0.25, 0.75);
    c.cylinder[1] = lo - margin;
    c.cylinder[2] = hi + margin;
    c.seam = r.pick(2) ? c.frame.XDirection() : perpendicular(c.frame.Direction(), r);
  }
  return c;
}

TopoDS_Face helixProfile(const HelixCase& c) {
  if (c.profile == kDisc) {
    gp_Circ circle(gp_Ax2(inFrame(c.frame, c.points[0], c.points[1]), c.frame.YDirection(), c.frame.XDirection()),
                   c.points[2]);
    return BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(circle)));
  }
  BRepBuilderAPI_MakePolygon polygon;
  for (size_t i = 0; i < c.points.size(); i += 2) polygon.Add(inFrame(c.frame, c.points[i], c.points[i + 1]));
  polygon.Close();
  return BRepBuilderAPI_MakeFace(polygon.Wire());
}

// A boolean set up as the kernel sets one up (boolean.h, which bridge.cpp's run_boolean
// shares): FreeCAD 1.1.3's automatic fuzzy value, non-destructive, single-threaded.
TopoDS_Shape helixBoolean(BRepAlgoAPI_BooleanOperation& maker, const TopoDS_Shape& base, const TopoDS_Shape& tool) {
  TopTools_ListOfShape arguments, tools;
  arguments.Append(base);
  tools.Append(tool);
  silico_boolean::set_up(maker, arguments, tools);
  maker.Build();
  if (maker.HasErrors() || !maker.IsDone()) throw Standard_Failure("the boolean couldn't be built");
  return maker.Shape();
}

TopoDS_Shape helix(const HelixCase& c) {
  silico_helix::HelixInput input{helixProfile(c),
                                 c.frame.Location().Translated(gp_Vec(c.frame.Direction()) * c.base),
                                 c.frame.Direction(),
                                 c.pitch,
                                 c.whole,
                                 c.part,
                                 c.left,
                                 c.reversed};
  TopoDS_Shape swept = silico_helix::build_helix(input).solid;
  if (c.op == kAlone) return swept;
  gp_Ax2 at(c.frame.Location().Translated(gp_Vec(c.frame.Direction()) * c.cylinder[1]), c.frame.Direction(), c.seam);
  TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(at, c.cylinder[0], c.cylinder[2] - c.cylinder[1]).Shape();
  if (c.op == kFuse) {
    BRepAlgoAPI_Fuse fuse;
    return helixBoolean(fuse, cylinder, swept);
  }
  BRepAlgoAPI_Cut cut;
  return helixBoolean(cut, cylinder, swept);
}

std::string hexList(const double* v, size_t n) {
  std::string s = "[";
  for (size_t i = 0; i < n; ++i) s += std::string(i ? ", " : "") + "\"" + hexd(v[i]) + "\"";
  return s + "]";
}

// The case's numbers, each double as its bits.
std::string helixNumbers(const HelixCase& c) {
  static const char* profiles[3] = {"disc", "rectangle", "triangle"};
  static const char* ops[3] = {"alone", "fuse", "cut"};
  const gp_Ax2& f = c.frame;
  double frame[9] = {f.Location().X(),   f.Location().Y(),   f.Location().Z(),   f.Direction().X(), f.Direction().Y(),
                     f.Direction().Z(),  f.XDirection().X(), f.XDirection().Y(), f.XDirection().Z()};
  std::ostringstream o;
  o << "\"helix\": {\"profile\": \"" << profiles[c.profile] << "\", \"op\": \"" << ops[c.op]
    << "\", \"frame\": " << hexList(frame, 9) << ", \"base\": \"" << hexd(c.base)
    << "\", \"points\": " << hexList(c.points.data(), c.points.size()) << ", \"pitch\": \"" << hexd(c.pitch)
    << "\", \"whole\": " << c.whole << ", \"part\": \"" << hexd(c.part) << "\", \"hand\": \""
    << (c.left ? "left" : "right") << "\", \"reversed\": " << (c.reversed ? 1 : 0);
  if (c.op != kAlone) {
    double seam[3] = {c.seam.X(), c.seam.Y(), c.seam.Z()};
    o << ", \"cylinder\": " << hexList(c.cylinder, 3) << ", \"seam\": " << hexList(seam, 3);
  }
  o << "}";
  return o.str();
}


// ---- Sweeps (M6.S1, docs/ports/sweep.md, section 7, The stress test's sweeps) ----
//
// Each swept by the kernel's own recipe (crates/silico-kernel/cpp/sweep.h): a profile's face,
// built as MakeFaces builds one (its outer loop counter-clockwise about its normal, its holes
// clockwise, each arc counter-clockwise about the normal or about it reversed) by this file's
// own copy of its steps until M6.S2 shares one builder, swept along a
// path of lines and tangent arcs, or one circle, built as the kernel builds a path, with one
// MakePipeShell for each loop, `follow` or `fixed`. First the port note's probed rows by
// name (section 2), then randomized sweeps: open paths from the profile's plane, the profile
// around the path's start or beside it, the path leaving the plane at an angle or square to
// it, and either way about the normal; some along arcs too tight for the profile; closed
// paths crossing the plane inside the profile. Each entry writes the case's geometry as exact
// bits besides its summary, where OCCT placed each loop, whether the loops were reversed, and
// which profile edge and path curve each face came from; check-sweep-hand.py works each volume
// out from the geometry, and which cases the core's rules would refuse. No entry runs OCCT's
// self-interference check, which the kernel doesn't (docs/ports/sweep.md, decision 6).
// Seeded apart from every case before them, and written after them, so they move no earlier
// entry.
//
// No math function is called here but sqrt: angles turn by the rational parametrization
// (cos, sin) = ((1 - t^2), 2t) / (1 + t^2), and an arc's parameters are OCCT's
// (gp_Dir::AngleWithRef), as the kernel's are worked out from the sketch.

namespace sweeps {

constexpr int kSweeps = 100;  // sweep000 to sweep099
// Rng{n}'s stream is Rng{n - 1}'s a step on: each sweep's seed is 2^32 past the last, and the
// first 2^50 past Rng{0}, far past every earlier case's and every helix's.
constexpr uint64_t kSweepSeed = 1ULL << 50;
constexpr uint64_t kSweepStride = 1ULL << 32;
constexpr double kSweepPi = 3.14159265358979323846;

// One curve in 3D, in walking order: a line from `a` to `b`; an arc about `c` of radius `r`,
// counter-clockwise about `axis` from `a` to `b`; or a whole circle about `c` of radius `r`,
// counter-clockwise about `axis`, from its point at `x` from `c` (its vertex).
struct Curve3 {
  enum Kind { Line, Arc, Circle } kind;
  gp_Pnt a, b, c;
  double r = 0;
  gp_Dir axis, x;
};

struct SweepCase {
  std::string row;  // a probe's row, or empty
  gp_Ax3 plane;     // the profile's plane: its origin, normal, and x
  std::vector<std::vector<Curve3>> loops;  // the outer loop, then the holes
  std::vector<Curve3> path;
  bool open = true;
  silico_sweep::Orientation orientation = silico_sweep::Orientation::Follow;
  const char* expect = "clean";  // clean, tight, folds, or a probe's
  gp_Dir pathX = gp::DX();         // the path sketch's x, an arc's frame x
};

// A turn by the rational parametrization: (cos, sin) of 2 atan t.
struct Turn {
  double c, s;
};
Turn turnOf(double t) { return Turn{(1 - t * t) / (1 + t * t), 2 * t / (1 + t * t)}; }

// The arc's parameters about its frame (centre, axis, x): where `from` is, then where the arc
// ends after turning counter-clockwise about the axis to `to` (a half turn or less is never
// taken the other way round).
std::pair<double, double> arcRange(const Curve3& k, const gp_Dir& x) {
  const double first = x.AngleWithRef(gp_Dir(gp_Vec(k.c, k.a)), k.axis);
  double turn = gp_Dir(gp_Vec(k.c, k.a)).AngleWithRef(gp_Dir(gp_Vec(k.c, k.b)), k.axis);
  if (turn <= 0) turn += 2 * kSweepPi;
  return {first, first + turn};
}

// A loop's curves as edges, each point a vertex shared by the curves meeting there, built by
// wire.h as the kernel's make_faces builds them, each arc's and circle's frame x the plane's x.
TopoDS_Wire loopWire(const std::vector<Curve3>& loop, const gp_Dir& x) {
  std::vector<gp_Pnt> points;
  for (const Curve3& k : loop) {
    if (k.kind != Curve3::Circle) points.push_back(k.a);
  }
  const std::vector<TopoDS_Vertex> vertices = silico_wire::make_vertices(points);
  std::vector<TopoDS_Edge> edges;
  for (size_t i = 0; i < loop.size(); ++i) {
    const Curve3& k = loop[i];
    silico_wire::WireCurve curve;
    if (k.kind == Curve3::Circle) {
      curve.kind = silico_wire::WireCurve::Circle;
      curve.frame = gp_Ax2(k.c, k.axis, x);
      curve.radius = k.r;
    } else {
      curve.start = static_cast<uint32_t>(i);
      curve.end = static_cast<uint32_t>((i + 1) % points.size());
      if (k.kind == Curve3::Line) {
        curve.kind = silico_wire::WireCurve::Line;
      } else {
        curve.kind = silico_wire::WireCurve::Arc;
        curve.frame = gp_Ax2(k.c, k.axis, x);
        curve.radius = k.r;
        std::pair<double, double> range = arcRange(k, x);
        curve.first = range.first;
        curve.last = range.second;
      }
    }
    edges.push_back(silico_wire::make_edge(curve, vertices, "the profile"));
  }
  return silico_wire::make_wire(edges);
}

TopoDS_Face profileFace(const SweepCase& c) {
  BRep_Builder builder;
  TopoDS_Face face;
  builder.MakeFace(face, new Geom_Plane(c.plane), 1e-7);
  for (const auto& loop : c.loops) builder.Add(face, loopWire(loop, c.plane.XDirection()));
  return face;
}

// The path as the kernel's request would give it: its points in walking order (an open path's
// last too), each curve's frame x the path sketch's x, `c.pathX`.
TopoDS_Wire pathWire(const SweepCase& c) {
  std::vector<gp_Pnt> points;
  std::vector<silico_sweep::PathCurve> curves;
  for (const Curve3& k : c.path) {
    if (k.kind != Curve3::Circle) points.push_back(k.a);
  }
  if (c.open) points.push_back(c.path.back().b);
  const uint32_t n = static_cast<uint32_t>(points.size());
  for (size_t i = 0; i < c.path.size(); ++i) {
    const Curve3& k = c.path[i];
    silico_sweep::PathCurve curve;
    if (k.kind != Curve3::Circle) {
      curve.start = static_cast<uint32_t>(i);
      curve.end = static_cast<uint32_t>((i + 1) % n);
    }
    if (k.kind == Curve3::Line) {
      curve.kind = silico_sweep::PathCurve::Line;
    } else if (k.kind == Curve3::Arc) {
      curve.kind = silico_sweep::PathCurve::Arc;
      curve.frame = gp_Ax2(k.c, k.axis, c.pathX);
      curve.radius = k.r;
      std::pair<double, double> range = arcRange(k, c.pathX);
      curve.first = range.first;
      curve.last = range.second;
    } else {
      curve.kind = silico_sweep::PathCurve::Circle;
      curve.frame = gp_Ax2(k.c, k.axis, k.x);
      curve.radius = k.r;
    }
    curves.push_back(curve);
  }
  return silico_sweep::make_path(points, curves).wire;
}

// ---- The probes: docs/ports/sweep.md, section 2, each by its row ----

// A point on the XZ plane (sketch x along global x, sketch y along global z).
gp_Pnt xz(double x, double z) { return gp_Pnt(x, 0, z); }
const gp_Dir kUp(0, 1, 0), kDown(0, -1, 0);

Curve3 line3(gp_Pnt a, gp_Pnt b) { return Curve3{Curve3::Line, a, b, gp_Pnt(), 0, gp::DZ(), gp::DX()}; }
Curve3 arc3(gp_Pnt a, gp_Pnt c, const gp_Dir& axis, gp_Pnt b) {
  return Curve3{Curve3::Arc, a, b, c, a.Distance(c), axis, gp::DX()};
}
Curve3 circle3(gp_Pnt c, double r, const gp_Dir& axis, const gp_Dir& x) {
  return Curve3{Curve3::Circle, c.Translated(gp_Vec(x) * r), gp_Pnt(), c, r, axis, x};
}

// A loop of the XY plane's profile, counter-clockwise about +z: a circle, or a polygon of lines.
std::vector<Curve3> discXY(double cx, double cy, double r, bool hole = false) {
  return {circle3(gp_Pnt(cx, cy, 0), r, hole ? -gp::DZ() : gp::DZ(), gp::DX())};
}
std::vector<Curve3> boxXY(double x0, double y0, double x1, double y1) {
  gp_Pnt p[4] = {gp_Pnt(x0, y0, 0), gp_Pnt(x1, y0, 0), gp_Pnt(x1, y1, 0), gp_Pnt(x0, y1, 0)};
  return {line3(p[0], p[1]), line3(p[1], p[2]), line3(p[2], p[3]), line3(p[3], p[0])};
}

std::vector<SweepCase> sweepProbes() {
  const double h = 10 * std::sqrt(3.0);  // 20 cos 30 degrees
  const gp_Ax3 xy(gp::Origin(), gp::DZ(), gp::DX());
  auto probe = [&](const char* row, std::vector<std::vector<Curve3>> loops, std::vector<Curve3> path,
                   bool open = true, silico_sweep::Orientation o = silico_sweep::Orientation::Follow) {
    SweepCase c;
    c.row = row;
    c.plane = xy;
    c.loops = std::move(loops);
    c.path = std::move(path);
    c.open = open;
    c.orientation = o;
    c.expect = row;
    return c;
  };
  const auto fixed = silico_sweep::Orientation::Fixed;
  // A quarter arc r 20 from the origin, up and over to (20, 0, 20).
  const std::vector<Curve3> quarter = {arc3(xz(0, 0), xz(20, 0), kUp, xz(20, 20))};
  // A line 30 up, a quarter arc r 10, a line 20 along x.
  const std::vector<Curve3> lal = {line3(xz(0, 0), xz(0, 30)), arc3(xz(0, 30), xz(10, 30), kUp, xz(10, 40)),
                                   line3(xz(10, 40), xz(30, 40))};
  // A circle R 20 about the origin on XZ, its vertex at (20, 0, 0), walked up there.
  const std::vector<Curve3> ring = {circle3(gp::Origin(), 20, kDown, gp::DX())};
  // A 40 x 40 rounded rectangle on XZ, corners r 10, from (-10, 0, -20) along x.
  const std::vector<Curve3> rounded = {
      line3(xz(-10, -20), xz(10, -20)),  arc3(xz(10, -20), xz(10, -10), kDown, xz(20, -10)),
      line3(xz(20, -10), xz(20, 10)),    arc3(xz(20, 10), xz(10, 10), kDown, xz(10, 20)),
      line3(xz(10, 20), xz(-10, 20)),    arc3(xz(-10, 20), xz(-10, 10), kDown, xz(-20, 10)),
      line3(xz(-20, 10), xz(-20, -10)),  arc3(xz(-20, -10), xz(-10, -10), kDown, xz(-10, -20))};
  // A quarter arc r 3 about (3, 0, 0), and r 5 about (5, 0, 0).
  const std::vector<Curve3> tight3 = {arc3(xz(0, 0), xz(3, 0), kUp, xz(3, 3))};
  const std::vector<Curve3> tight5 = {arc3(xz(0, 0), xz(5, 0), kUp, xz(5, 5))};
  // Two tangent 30 degree arcs r 20 curving opposite ways.
  const gp_Pnt joint = xz(20 - h, 10);
  const std::vector<Curve3> scurve = {arc3(xz(0, 0), xz(20, 0), kUp, joint),
                                      arc3(joint, xz(2 * (20 - h) - 20, 20), kDown, xz(2 * (20 - h), 20))};
  // Arcs r 10 from the origin, up and over about (10, 0, 0), each ending where it has turned by
  // 2 atan t (the point (10 - 10 cos, 0, 10 sin)): a half turn, back down to (20, 0, 0); just
  // past a quarter turn (t 1.000001), its end heading down by a millionth; and past three
  // quarters (t -0.5, about 306.87 degrees), down through the plane and climbing again at its
  // end, so only its middle turns back.
  auto upAndOver = [&](double t) {
    const Turn u = turnOf(t);
    return std::vector<Curve3>{arc3(xz(0, 0), xz(10, 0), kUp, xz(10 - 10 * u.c, 10 * u.s))};
  };
  const std::vector<Curve3> half = {arc3(xz(0, 0), xz(10, 0), kUp, xz(20, 0))};
  // S13's quarter arc r 20 stopped short (t 0.999999, its direction a millionth above the
  // plane), then 20 along its tangent: a fixed path that keeps just clear of the plane.
  const Turn shy = turnOf(0.999999);
  const gp_Pnt shyEnd = xz(20 - 20 * shy.c, 20 * shy.s);
  const std::vector<Curve3> shallow = {arc3(xz(0, 0), xz(20, 0), kUp, shyEnd),
                                       line3(shyEnd, shyEnd.Translated(gp_Vec(20 * shy.s, 0, 20 * shy.c)))};
  return {
      probe("S1", {discXY(0, 0, 1)}, {line3(xz(0, 0), xz(0, 1))}),
      probe("S3", {discXY(0, 0, 2)}, {line3(xz(0, 0), xz(0, 50))}),
      probe("S4", {discXY(0, 0, 2)}, quarter),
      probe("S5", {discXY(0, 0, 2)}, lal),
      probe("S5_square", {boxXY(-2, -2, 2, 2)}, lal),
      probe("S5_annulus", {discXY(0, 0, 2), discXY(0, 0, 1, true)}, lal),
      probe("S9", {discXY(0, 0, 2)}, {line3(xz(0, 0), xz(10, 10))}),
      probe("S10", {boxXY(-2, -1, 2, 1)}, quarter),
      probe("S11", {discXY(0, 0, 2), discXY(0, 0, 1, true)}, {line3(xz(0, 0), xz(0, 10))}),
      probe("S8", {discXY(20, 0, 2)}, ring, false),
      probe("S8b", {discXY(20, 0, 2)}, rounded, false),
      probe("S8c", {discXY(-20, 0, 2)}, ring, false),
      probe("S8_annulus", {discXY(20, 0, 2), discXY(20, 0, 1, true)}, ring, false),
      probe("S8_fixed", {discXY(20, 0, 2)}, ring, false, fixed),
      probe("S13", {boxXY(3, -2, 7, 2)}, quarter),
      probe("S13_fixed", {boxXY(3, -2, 7, 2)}, quarter, true, fixed),
      // The rule for a fixed path at its edges (section 7): one that turns back toward the
      // plane, and one that runs along it.
      probe("S13_fixed_back", {discXY(0, 0, 2)}, half, true, fixed),
      probe("S13_fixed_past", {discXY(0, 0, 2)}, upAndOver(1.000001), true, fixed),
      probe("S13_fixed_loop", {discXY(0, 0, 2)}, upAndOver(-0.5), true, fixed),
      probe("S13_fixed_shallow", {boxXY(3, -2, 7, 2)}, shallow, true, fixed),
      probe("S5_fixed", {discXY(0, 0, 2)}, lal, true, fixed),
      probe("S14", {boxXY(1, -1, 3, 1)}, scurve),
      probe("S12", {discXY(0, 0, 5)}, tight3),
      probe("S12b", {discXY(0, 0, 3)}, tight3),
      // The rule for a tight arc at its edges: S12b's disc a millionth past the axis; S12b's
      // disc as two half circles joined smoothly on the axis; and a diamond touching the axis
      // at a corner, as S12b's disc touches it at a point.
      probe("S12b_past", {discXY(0, 0, 3.000001)}, tight3),
      probe("S12b_split",
            {{arc3(gp_Pnt(3, 0, 0), gp::Origin(), gp::DZ(), gp_Pnt(-3, 0, 0)),
              arc3(gp_Pnt(-3, 0, 0), gp::Origin(), gp::DZ(), gp_Pnt(3, 0, 0))}},
            tight3),
      probe("S12_vertex_on_axis",
            {{line3(gp_Pnt(3, 0, 0), gp_Pnt(0, 2, 0)), line3(gp_Pnt(0, 2, 0), gp_Pnt(-1, 0, 0)),
              line3(gp_Pnt(-1, 0, 0), gp_Pnt(0, -2, 0)), line3(gp_Pnt(0, -2, 0), gp_Pnt(3, 0, 0))}},
            tight3),
      probe("S12c", {boxXY(1, -5, 11, 5)}, tight5),
      probe("S12c_away", {boxXY(-11, -5, -1, 5)}, tight5),
      probe("S12_edge_on_axis", {boxXY(-1, -2, 3, 2)}, tight3),
      probe("S23", {discXY(0, 0, 2)},
            {line3(xz(0, 0), xz(0, 20)), arc3(xz(0, 20), xz(10, 20), kUp, xz(10, 10)), line3(xz(10, 10), xz(1, 10))}),
  };
}

// ---- The randomized sweeps ----

// A loop walked the other way: a hole from an outer loop's shape.
std::vector<Curve3> reversedLoop(std::vector<Curve3> loop) {
  std::reverse(loop.begin(), loop.end());
  for (Curve3& k : loop) {
    std::swap(k.a, k.b);
    k.axis.Reverse();
    if (k.kind == Curve3::Circle) k.a = k.c.Translated(gp_Vec(k.x) * k.r);
  }
  return loop;
}

// A profile's outer loop in its plane's (u, v), counter-clockwise about the normal, about
// (cu, cv): a circle, a rectangle, a triangle, a slot, or a rounded rectangle; `size` its
// half-width, `reach` how far from (cu, cv) it reaches at most, `inner` the radius of the
// largest disc about (cu, cv) inside it.
struct Shape2 {
  std::vector<Curve3> loop;
  double reach, inner;
};

Shape2 outerShape(Rng& r, const gp_Ax3& plane, double cu, double cv, double size) {
  const gp_Pnt o = plane.Location();
  const gp_Vec x(plane.XDirection()), y(plane.YDirection());
  const gp_Dir n = plane.Direction();
  auto at = [&](double u, double v) { return o.Translated(x * (cu + u) + y * (cv + v)); };
  auto poly = [&](std::vector<std::pair<double, double>> p) {
    std::vector<Curve3> loop;
    for (size_t i = 0; i < p.size(); ++i) {
      const auto& q = p[(i + 1) % p.size()];
      loop.push_back(Curve3{Curve3::Line, at(p[i].first, p[i].second), at(q.first, q.second), gp_Pnt(), 0, n, plane.XDirection()});
    }
    return loop;
  };
  auto arc = [&](double ua, double va, double uc, double vc, double ub, double vb) {
    return Curve3{Curve3::Arc, at(ua, va), at(ub, vb), at(uc, vc), std::sqrt((ua - uc) * (ua - uc) + (va - vc) * (va - vc)), n, plane.XDirection()};
  };
  switch (r.pick(5)) {
    case 0: {
      Curve3 k{Curve3::Circle, gp_Pnt(), gp_Pnt(), at(0, 0), size, n, plane.XDirection()};
      k.a = k.c.Translated(x * size);
      return Shape2{{k}, size, size};
    }
    case 1: {
      const double w = size, hh = size * r.uni(0.4, 1.0);
      return Shape2{poly({{-w, -hh}, {w, -hh}, {w, hh}, {-w, hh}}), std::sqrt(w * w + hh * hh), hh};
    }
    case 2: {
      // A triangle about its incircle's centre near (cu, cv).
      return Shape2{poly({{-size, -size * 0.5}, {size, -size * 0.5}, {0, size}}), size * 1.2, size * 0.35};
    }
    case 3: {
      const double l = size * r.uni(0.3, 1.0), rr = size * r.uni(0.3, 0.7);
      return Shape2{{arc(l, -rr, l, 0, l, rr), Curve3{Curve3::Line, at(l, rr), at(-l, rr), gp_Pnt(), 0, n, plane.XDirection()},
                     arc(-l, rr, -l, 0, -l, -rr), Curve3{Curve3::Line, at(-l, -rr), at(l, -rr), gp_Pnt(), 0, n, plane.XDirection()}},
                    l + rr, rr};
    }
    default: {
      const double w = size, hh = size * r.uni(0.5, 1.0), rc = hh * r.uni(0.2, 0.8);
      auto line = [&](double ua, double va, double ub, double vb) {
        return Curve3{Curve3::Line, at(ua, va), at(ub, vb), gp_Pnt(), 0, n, plane.XDirection()};
      };
      return Shape2{{line(-w + rc, -hh, w - rc, -hh), arc(w - rc, -hh, w - rc, -hh + rc, w, -hh + rc),
                     line(w, -hh + rc, w, hh - rc), arc(w, hh - rc, w - rc, hh - rc, w - rc, hh),
                     line(w - rc, hh, -w + rc, hh), arc(-w + rc, hh, -w + rc, hh - rc, -w, hh - rc),
                     line(-w, hh - rc, -w, -hh + rc), arc(-w, -hh + rc, -w + rc, -hh + rc, -w + rc, -hh)},
                    std::sqrt(w * w + hh * hh), hh};
    }
  }
}

// A hole about (cu, cv), within a disc of radius `inner` about it: a circle or a square.
std::vector<Curve3> holeShape(Rng& r, const gp_Ax3& plane, double cu, double cv, double inner) {
  const gp_Pnt o = plane.Location();
  const gp_Vec x(plane.XDirection()), y(plane.YDirection());
  const gp_Dir n = plane.Direction();
  auto at = [&](double u, double v) { return o.Translated(x * (cu + u) + y * (cv + v)); };
  const double s = inner * r.uni(0.25, 0.6);
  if (r.pick(2)) {
    Curve3 k{Curve3::Circle, gp_Pnt(), gp_Pnt(), at(0, 0), s, n, plane.XDirection()};
    k.a = k.c.Translated(x * s);
    return reversedLoop({k});
  }
  std::vector<Curve3> loop;
  const double q = s * 0.7;
  std::pair<double, double> p[4] = {{-q, -q}, {q, -q}, {q, q}, {-q, q}};
  for (int i = 0; i < 4; ++i) {
    loop.push_back(Curve3{Curve3::Line, at(p[i].first, p[i].second), at(p[(i + 1) % 4].first, p[(i + 1) % 4].second), gp_Pnt(), 0, n, plane.XDirection()});
  }
  return reversedLoop(loop);
}

// A path's curves in its plane's 2D (along e1, e2, from p0), mapped into 3D; an arc's side +1
// turns left (counter-clockwise about e1 x e2), -1 right.
struct Path2 {
  struct Seg {
    bool arc;
    double ax, ay, bx, by, cx, cy, r;
    int side;
  };
  std::vector<Seg> segs;
};

std::vector<Curve3> pathTo3(const Path2& p, const gp_Pnt& p0, const gp_Vec& e1, const gp_Vec& e2, const gp_Dir& b) {
  auto at = [&](double u, double v) { return p0.Translated(e1 * u + e2 * v); };
  std::vector<Curve3> out;
  for (const auto& s : p.segs) {
    if (s.arc) {
      out.push_back(Curve3{Curve3::Arc, at(s.ax, s.ay), at(s.bx, s.by), at(s.cx, s.cy), s.r, s.side > 0 ? b : -b, gp::DX()});
    } else {
      out.push_back(Curve3{Curve3::Line, at(s.ax, s.ay), at(s.bx, s.by), gp_Pnt(), 0, b, gp::DX()});
    }
  }
  // Each curve starts exactly where the last ended.
  for (size_t i = 1; i < out.size(); ++i) out[i].a = out[i - 1].b;
  return out;
}

// An open path from (0, 0) heading along e1: one to four lines and arcs, each arc tangent to
// what it follows, its radius at least `minRadius` (or below `tightRadius` when that's set);
// its heading kept within 60 degrees of e1, and, when `keep` is set, keep(hx, hy) true at
// every joint (a fixed sweep's path never turning back toward the profile's plane).
template <typename Keep>
Path2 openPath(Rng& r, double minRadius, double tightRadius, Keep keep) {
  Path2 p;
  double x = 0, y = 0, hx = 1, hy = 0;
  const int curves = 1 + r.pick(4);
  bool tightDone = false;
  for (int i = 0; i < curves; ++i) {
    bool arc = r.pick(5) < 3 || (tightRadius > 0 && !tightDone && i + 1 == curves);
    if (arc) {
      const double radius = tightRadius > 0 && !tightDone ? tightRadius * r.uni(0.3, 0.9) : minRadius * r.uni(1.0, 2.5);
      const Turn t = turnOf(r.uni(0.1, 0.7));
      int side = r.pick(2) ? 1 : -1;
      bool placed = false;
      for (int attempt = 0; attempt < 2 && !placed; ++attempt, side = -side) {
        const double nhx = hx * t.c - side * hy * t.s, nhy = side * hx * t.s + hy * t.c;
        if (nhx < 0.5 || !keep(nhx, nhy)) continue;
        const double cx = x - side * radius * hy, cy = y + side * radius * hx;
        // The end: the start turned about the centre.
        const double dx = x - cx, dy = y - cy;
        const double ex = cx + dx * t.c - side * dy * t.s, ey = cy + side * dx * t.s + dy * t.c;
        p.segs.push_back(Path2::Seg{true, x, y, ex, ey, cx, cy, radius, side});
        x = ex, y = ey, hx = nhx, hy = nhy;
        placed = true;
        if (tightRadius > 0) tightDone = true;
      }
      if (placed) continue;
    }
    const double length = r.uni(1, 12);
    p.segs.push_back(Path2::Seg{false, x, y, x + length * hx, y + length * hy, 0, 0, 0, 0});
    x += length * hx, y += length * hy;
  }
  return p;
}

// A closed path walked counter-clockwise, then turned and moved so a point on curve `on` lies
// at (0, 0) heading along (1, 0), and mirrored when `mirror` (so walked clockwise); the
// point's place along the walk is check-sweep-hand.py's to work out. A circle, a stadium, or
// a rounded rectangle, its radii at least `minRadius`.
Path2 closedPath(Rng& r, double minRadius) {
  Path2 shape;
  auto line = [&](double ax, double ay, double bx, double by) {
    shape.segs.push_back(Path2::Seg{false, ax, ay, bx, by, 0, 0, 0, 0});
  };
  auto arc = [&](double ax, double ay, double cx, double cy, double bx, double by) {
    shape.segs.push_back(Path2::Seg{true, ax, ay, bx, by, cx, cy, std::sqrt((ax - cx) * (ax - cx) + (ay - cy) * (ay - cy)), 1});
  };
  const int which = r.pick(3);
  const double rr = minRadius * r.uni(1.0, 2.0);
  if (which == 1) {
    const double l = r.uni(2, 20);
    line(0, -rr, l, -rr), arc(l, -rr, l, 0, l, rr), line(l, rr, 0, rr), arc(0, rr, 0, 0, 0, -rr);
  } else if (which == 2) {
    const double w = r.uni(2, 15), hh = r.uni(2, 15);
    line(0, -rr, w, -rr), arc(w, -rr, w, 0, w + rr, 0), line(w + rr, 0, w + rr, hh), arc(w + rr, hh, w, hh, w, hh + rr),
        line(w, hh + rr, 0, hh + rr), arc(0, hh + rr, 0, hh, -rr, hh), line(-rr, hh, -rr, 0), arc(-rr, 0, 0, 0, 0, -rr);
  }
  // The point: on a line at a fraction along it, on an arc turned part of the way, or a joint;
  // a circle's anywhere on it.
  double px, py, tx, ty;
  size_t on = 0;
  if (which == 0) {
    const Turn t = turnOf(r.uni(-1, 1));
    px = rr * t.c, py = rr * t.s, tx = -t.s, ty = t.c;
  } else {
    on = static_cast<size_t>(r.pick(static_cast<int>(shape.segs.size())));
    const Path2::Seg& s = shape.segs[on];
    const double f = r.pick(4) == 0 ? 0.0 : r.uni(0.2, 0.8);
    if (!s.arc) {
      px = s.ax + f * (s.bx - s.ax), py = s.ay + f * (s.by - s.ay);
      const double len = std::sqrt((s.bx - s.ax) * (s.bx - s.ax) + (s.by - s.ay) * (s.by - s.ay));
      tx = (s.bx - s.ax) / len, ty = (s.by - s.ay) / len;
    } else {
      // Every arc here turns a quarter or a half; tan of a quarter of its turn is 0.41... or 1.
      const Turn t = turnOf(f * 0.4);
      const double dx = s.ax - s.cx, dy = s.ay - s.cy;
      px = s.cx + dx * t.c - dy * t.s, py = s.cy + dx * t.s + dy * t.c;
      tx = -(py - s.cy) / s.r, ty = (px - s.cx) / s.r;
    }
  }
  const bool mirror = r.pick(2);
  auto map = [&](double ax, double ay, double& ox, double& oy) {
    const double dx = ax - px, dy = ay - py;
    ox = tx * dx + ty * dy;
    oy = -ty * dx + tx * dy;
    if (mirror) oy = -oy;
  };
  Path2 p;
  if (which == 0) {
    double cx, cy;
    map(0, 0, cx, cy);
    p.segs.push_back(Path2::Seg{true, 0, 0, 0, 0, cx, cy, rr, mirror ? -1 : 1});
    return p;
  }
  for (const auto& s : shape.segs) {
    Path2::Seg m = s;
    map(s.ax, s.ay, m.ax, m.ay);
    map(s.bx, s.by, m.bx, m.by);
    map(s.cx, s.cy, m.cx, m.cy);
    if (mirror) m.side = -m.side;
    p.segs.push_back(m);
  }
  return p;
}

SweepCase randomSweep(int k, Rng& r) {
  // 0 to 3: open, follow; 4: open, follow, too tight; 5, 6: open, fixed; 7, 8: closed,
  // follow; 9: closed, fixed.
  const int what = k % 10;
  const bool open = what < 7;
  const bool fixed = what == 5 || what == 6 || what == 9;
  SweepCase c;
  c.open = open;
  c.orientation = fixed ? silico_sweep::Orientation::Fixed : silico_sweep::Orientation::Follow;
  c.expect = what == 4 ? "tight" : what == 9 ? "folds" : "clean";
  const gp_Ax2 frame = r.ax2(20);
  c.plane = gp_Ax3(frame.Location(), frame.Direction(), frame.XDirection());
  const gp_Pnt p0 = frame.Location();
  const gp_Vec n(frame.Direction());
  // The profile: about the path's start, or (on an open path, half the time) beside it.
  const double size = r.uni(0.5, 4);
  const bool beside = open && r.pick(2);
  const double offset = open ? 0.3 : 0.15;
  double cu = r.uni(-offset, offset) * size, cv = r.uni(-offset, offset) * size;
  if (beside) {
    const Turn t = turnOf(r.uni(-1, 1));
    const double away = size * r.uni(2.0, 4.0);
    cu = away * t.c, cv = away * t.s;
  }
  Shape2 outer = outerShape(r, c.plane, cu, cv, size);
  c.loops.push_back(outer.loop);
  if (r.pick(2)) c.loops.push_back(holeShape(r, c.plane, cu, cv, outer.inner));
  const double rho = std::sqrt(cu * cu + cv * cv) + outer.reach;
  // The path's start direction: square to the plane, or at an angle to it, either side.
  const double side = r.pick(2) ? 1.0 : -1.0;
  gp_Vec e1;
  if (r.pick(3) == 0) {
    e1 = n * side;
  } else {
    const double along = r.uni(0.3, 1.0);
    const Turn t = turnOf(r.uni(-1, 1));
    gp_Vec in = gp_Vec(c.plane.XDirection()) * t.c + gp_Vec(c.plane.YDirection()) * t.s;
    e1 = in * std::sqrt(1 - along * along) + n * (along * side);
  }
  e1.Normalize();
  gp_Vec e2;
  for (;;) {
    gp_Vec v(r.dir());
    e2 = v - e1 * v.Dot(e1);
    if (e2.Magnitude() > 0.3) break;
  }
  e2.Normalize();
  const gp_Dir b(e1.Crossed(e2));
  {
    const Turn t = turnOf(r.uni(-1, 1));
    c.pathX = gp_Dir(e1 * t.c + e2 * t.s);
  }
  const double ne1 = n.Dot(e1), ne2 = n.Dot(e2);
  const double minRadius = 1.5 * rho + r.uni(0.5, 10);
  Path2 path2;
  if (open) {
    auto keep = [&](double hx, double hy) { return !fixed || (hx * ne1 + hy * ne2) * side >= 0.25; };
    path2 = openPath(r, minRadius, what == 4 ? rho : 0.0, keep);
  } else {
    path2 = closedPath(r, minRadius * 1.5);
  }
  c.path = pathTo3(path2, p0, e1, e2, b);
  if (!open && c.path.size() == 1) {
    // The circle: its vertex a part turn on from the crossing.
    Curve3& k = c.path[0];
    k.kind = Curve3::Circle;
    const Turn t = turnOf(r.uni(-1, 1));
    const gp_Vec out(k.c, p0);
    const gp_Vec rotated = out * t.c + gp_Vec(k.axis).Crossed(out) * t.s;
    k.x = gp_Dir(rotated);
    k.a = k.c.Translated(gp_Vec(k.x) * k.r);
    k.b = k.a;
    c.pathX = k.x;
  } else if (!open) {
    // The walk starts at the shape's first curve, wherever the crossing is.
    c.path.back().b = c.path.front().a;
  }
  return c;
}

// ---- One sweep's entry ----

std::string hexPnt(const gp_Pnt& p) { return "[\"" + hexd(p.X()) + "\", \"" + hexd(p.Y()) + "\", \"" + hexd(p.Z()) + "\"]"; }
std::string hexDir(const gp_Dir& d) { return "[\"" + hexd(d.X()) + "\", \"" + hexd(d.Y()) + "\", \"" + hexd(d.Z()) + "\"]"; }

std::string curveNumbers(const Curve3& k) {
  static const char* kinds[3] = {"line", "arc", "circle"};
  std::string s = std::string("{\"kind\": \"") + kinds[k.kind] + "\", \"a\": " + hexPnt(k.a);
  if (k.kind == Curve3::Line || k.kind == Curve3::Arc) s += ", \"b\": " + hexPnt(k.b);
  if (k.kind != Curve3::Line) s += ", \"c\": " + hexPnt(k.c) + ", \"r\": \"" + hexd(k.r) + "\", \"axis\": " + hexDir(k.axis);
  return s + "}";
}

std::string sweepNumbers(const SweepCase& c) {
  std::string s = "\"sweep\": {\"expect\": \"" + std::string(c.expect) + "\", \"open\": " + (c.open ? "1" : "0") +
                  ", \"orientation\": \"" + (c.orientation == silico_sweep::Orientation::Follow ? "follow" : "fixed") +
                  "\", \"plane\": [" + hexPnt(c.plane.Location()) + ", " + hexDir(c.plane.Direction()) + ", " +
                  hexDir(c.plane.XDirection()) + "], \"loops\": [";
  for (size_t i = 0; i < c.loops.size(); ++i) {
    s += i ? ", [" : "[";
    for (size_t j = 0; j < c.loops[i].size(); ++j) s += (j ? ", " : "") + curveNumbers(c.loops[i][j]);
    s += "]";
  }
  s += "], \"path\": [";
  for (size_t j = 0; j < c.path.size(); ++j) s += (j ? ", " : "") + curveNumbers(c.path[j]);
  return s + "]}";
}

// Which profile edge (numbered from 1 through the loops, each in its walking order) and which
// path curve (from 1, walking order) each of the result's faces came from, by the makers'
// Generated; F and L for the end faces.
std::string wallsOf(const silico_sweep::Swept& s, const TopoDS_Wire& path) {
  TopTools_IndexedMapOfShape faces;
  TopExp::MapShapes(s.solid, TopAbs_FACE, faces);
  std::vector<std::string> fromEdge(faces.Extent() + 1), fromCurve(faces.Extent() + 1);
  int edgeNumber = 0;
  for (size_t m = 0; m < s.makers.size(); ++m) {
    for (TopoDS_Iterator it(s.loops[m]); it.More(); it.Next()) {
      ++edgeNumber;
      for (TopTools_ListIteratorOfListOfShape g(s.makers[m]->Generated(it.Value())); g.More(); g.Next()) {
        const int i = faces.FindIndex(g.Value());
        if (i > 0) fromEdge[i] += (fromEdge[i].empty() ? "" : "+") + std::to_string(edgeNumber);
      }
    }
    int curveNumber = 0;
    for (TopoDS_Iterator it(path); it.More(); it.Next()) {
      ++curveNumber;
      for (TopTools_ListIteratorOfListOfShape g(s.makers[m]->Generated(it.Value())); g.More(); g.Next()) {
        const int i = faces.FindIndex(g.Value());
        if (i > 0) fromCurve[i] += (fromCurve[i].empty() ? "" : "+") + std::to_string(curveNumber);
      }
    }
  }
  std::string out;
  for (int i = 1; i <= faces.Extent(); ++i) {
    std::string w;
    if (!s.first.IsNull() && faces(i).IsSame(s.first)) {
      w = "F";
    } else if (!s.last.IsNull() && faces(i).IsSame(s.last)) {
      w = "L";
    } else {
      w = (fromEdge[i].empty() ? "?" : fromEdge[i]) + "." + (fromCurve[i].empty() ? "?" : fromCurve[i]);
    }
    out += (i > 1 ? " " : "") + w;
  }
  return out;
}

std::string sweepEntry(const SweepCase& c) {
  std::string body;
  try {
    const TopoDS_Face face = profileFace(c);
    const TopoDS_Wire path = pathWire(c);
    silico_sweep::Swept s = silico_sweep::sweep(face, path, c.open, c.orientation);
    std::string placed = "\"placements\": [";
    for (size_t i = 0; i < s.placements.size(); ++i) placed += (i ? ", \"" : "\"") + hexd(s.placements[i]) + "\"";
    placed += "], \"reversed\": " + std::string(s.reversed ? "1" : "0");
    if (s.not_done >= 0) {
      body = "{\"not_done\": " + std::to_string(s.not_done) + ", \"status\": \"" + silico_sweep::status_name(s.status) + "\", " + placed;
    } else {
      body = summarize(s.solid, false);
      body.pop_back();  // the closing brace
      body += ", " + placed +
              ", \"walls\": \"" + wallsOf(s, path) + "\"";
    }
  } catch (const Standard_Failure& e) {
    body = "{" + failureOf(e);
  } catch (const std::exception& e) {
    body = "{" + failureOf(e);
  }
  return body + ", " + sweepNumbers(c) + "}";
}

}  // namespace sweeps

// ---- Lofts (M6.L1, docs/ports/loft.md, section 8) ----
//
// Each built by the kernel's own recipe (crates/silico-kernel/cpp/loft.h): OCCT's
// ThruSections, ruled or smoothed, maximum degree 5, OCCT's own matching off, on loops
// already matched as the core matches them (decision 3): every loop of a chain (the
// sections' outer loops, or their holes) cut at the same columns, the rays from its centre
// at the angles where any loop of the chain has a corner (a circle's at angle 0), each
// walked counter-clockwise about its section's normal from the column at the least angle.
// First the port note's cases worked by hand, each by its row (check-loft-hand.py checks
// them), then randomized ones, each seeded apart from every earlier case and helix and
// written after them, so they move no earlier entry. Each entry adds the case's shape. No
// self-interference check: it's no rebuild's (docs/ports/loft.md, section 7), and the
// probes record its verdicts.

const double kPi = 3.14159265358979323846;  // the double nearest pi

// cos and sin of `a` radians, from OCCT's rotation (its trigonometry is the libm shim's;
// this harness calls no inexact math function itself).
gp_XY unitAt(double a) {
  gp_Trsf t;
  t.SetRotation(gp::OZ(), a);
  gp_XYZ p(1, 0, 0);
  t.Transforms(p);
  return gp_XY(p.X(), p.Y());
}

// A section's plane: its origin and axes, its normal x × y.
struct LoftPlane {
  gp_Pnt origin;
  gp_Dir x, y;
  gp_Dir normal() const { return x.Crossed(y); }
  gp_Pnt at(const gp_XY& v) const { return origin.Translated(gp_Vec(x) * v.X() + gp_Vec(y) * v.Y()); }
};

// A loop in its section's plane: a circle, or a polygon star-shaped about its centre, its
// corners at increasing angles in [0, 2 pi) seen from the centre.
struct LoftLoop {
  bool circle = false;
  gp_XY centre;
  double radius = 0;
  std::vector<double> angles, radii;
};

// The loop cut at `columns` (increasing angles in [0, 2 pi), every corner's among them)
// and walked counter-clockwise from the first.
TopoDS_Wire cutLoop(const LoftPlane& plane, const LoftLoop& loop, const std::vector<double>& columns) {
  BRepBuilderAPI_MakeWire wire;
  if (loop.circle) {
    gp_Circ c(gp_Ax2(plane.at(loop.centre), plane.normal(), plane.x), loop.radius);
    for (size_t k = 0; k < columns.size(); ++k) {
      double a = columns[k], b = k + 1 < columns.size() ? columns[k + 1] : columns[0] + 2 * kPi;
      wire.Add(BRepBuilderAPI_MakeEdge(c, a, b).Edge());
    }
    return wire.Wire();
  }
  BRepBuilderAPI_MakePolygon poly;
  const size_t m = loop.angles.size();
  for (double phi : columns) {
    size_t j = 0;
    while (j < m && loop.angles[j] < phi) ++j;
    if (j < m && loop.angles[j] == phi) {
      poly.Add(plane.at(loop.centre + unitAt(phi) * loop.radii[j]));
      continue;
    }
    // Between corners j - 1 and j (cyclically): where the ray at phi meets that side.
    size_t i0 = (j + m - 1) % m, i1 = j % m;
    gp_XY a = unitAt(loop.angles[i0]) * loop.radii[i0], b = unitAt(loop.angles[i1]) * loop.radii[i1], d = unitAt(phi);
    double s = -(d ^ a) / (d ^ (b - a));
    poly.Add(plane.at(loop.centre + a + (b - a) * s));
  }
  poly.Close();
  return poly.Wire();
}

// Every corner's angle of every loop, a circle's at 0, once each, in order.
std::vector<double> columnsOf(const std::vector<const LoftLoop*>& loops) {
  std::vector<double> out;
  for (const LoftLoop* l : loops) {
    if (l->circle) out.push_back(0);
    for (double a : l->angles) out.push_back(a);
  }
  std::sort(out.begin(), out.end());
  out.erase(std::unique(out.begin(), out.end()), out.end());
  return out;
}

TopoDS_Wire polyWire(const std::vector<gp_Pnt>& pts) {
  BRepBuilderAPI_MakePolygon poly;
  for (const gp_Pnt& p : pts) poly.Add(p);
  poly.Close();
  return poly.Wire();
}

// A circle about `centre` square to `normal`, its angle 0 along `x`, cut at `angles`
// (degrees, increasing, within one turn of the first).
TopoDS_Wire arcWire(const gp_Pnt& centre, const gp_Dir& normal, const gp_Dir& x, double radius,
                    const std::vector<double>& degrees) {
  gp_Circ c(gp_Ax2(centre, normal, x), radius);
  BRepBuilderAPI_MakeWire wire;
  const double k = kPi / 180;
  for (size_t i = 0; i < degrees.size(); ++i) {
    double a = degrees[i] * k, b = (i + 1 < degrees.size() ? degrees[i + 1] : degrees[0] + 360) * k;
    wire.Add(BRepBuilderAPI_MakeEdge(c, a, b).Edge());
  }
  return wire.Wire();
}

silico_loft::LoftSection wireSection(const TopoDS_Wire& outer) { return silico_loft::wire_section(outer); }
silico_loft::LoftSection holedSection(const TopoDS_Wire& outer, const TopoDS_Wire& hole) {
  return silico_loft::holed_section(outer, hole);
}
silico_loft::LoftSection pointSection(const gp_Pnt& p) {
  return silico_loft::point_section(BRepBuilderAPI_MakeVertex(p).Vertex());
}

// A square of side 2h on the plane through `centre` spanned by `x` and `y`, counter-clockwise
// about x × y from its corner at 315 degrees, then 45, 135, 225.
std::vector<gp_Pnt> squareOn(const gp_Pnt& centre, const gp_Dir& x, const gp_Dir& y, double h) {
  auto at = [&](double u, double v) { return centre.Translated(gp_Vec(x) * u + gp_Vec(y) * v); };
  return {at(h, -h), at(h, h), at(-h, h), at(-h, -h)};
}

// The square of side 2h about z at height z.
std::vector<gp_Pnt> square(double h, double z) { return squareOn(gp_Pnt(0, 0, z), gp_Dir(1, 0, 0), gp_Dir(0, 1, 0), h); }

silico_loft::LoftInput loftOf(std::vector<silico_loft::LoftSection> sections, bool ruled, bool closed = false) {
  silico_loft::LoftInput in;
  in.sections = std::move(sections);
  in.ruled = ruled;
  in.closed = closed;
  return in;
}

const gp_Dir kZ(0, 0, 1), kX(1, 0, 0), kY(0, 1, 0);

// L6: the square 10 to the circle r 5 20 above, cut at the circle's vertex (0) and the
// square's corners (45, 135, 225, 315), the square's side at x = 5 at its middle.
silico_loft::LoftInput squareToCircle(bool ruled) {
  std::vector<gp_Pnt> sq = {gp_Pnt(5, 0, 0), gp_Pnt(5, 5, 0), gp_Pnt(-5, 5, 0), gp_Pnt(-5, -5, 0), gp_Pnt(5, -5, 0)};
  return loftOf({wireSection(polyWire(sq)), wireSection(arcWire(gp_Pnt(0, 0, 20), kZ, kX, 5, {0, 45, 135, 225, 315}))},
                ruled);
}

// L6 with the square turned `turn` degrees: columns at the circle's vertex (0) and the
// square's corners (turn + 45 + 90 k), the side the ray at 0 meets cut there.
silico_loft::LoftInput turnedSquareToCircle(double turn) {
  LoftPlane bottom{gp_Pnt(0, 0, 0), kX, kY};
  LoftLoop sq;
  for (int k = 0; k < 4; ++k) {
    double a = (turn + 45 + 90 * k) * kPi / 180;
    if (a >= 2 * kPi) a -= 2 * kPi;
    sq.angles.push_back(a);
  }
  std::sort(sq.angles.begin(), sq.angles.end());
  sq.radii.assign(4, 5 * std::sqrt(2.0));
  LoftLoop circle;
  circle.circle = true;
  circle.radius = 5;
  std::vector<double> columns = columnsOf({&sq, &circle});
  return loftOf({wireSection(cutLoop(bottom, sq, columns)), wireSection(cutLoop(LoftPlane{gp_Pnt(0, 0, 20), kX, kY}, circle, columns))},
                true);
}

// A ring of `k` squares of side 2h, centred `R` from z on vertical planes through z at
// 360/k degrees apart, each plane's x along z and its y outward, so its normal runs
// counter-clockwise about z, as the loft does; every corner in its column.
// With `hole` > 0, each square has a square hole of side 2 hole about its centre.
silico_loft::LoftInput ringOfSquares(int k, double R, double h, bool ruled, double hole = 0) {
  std::vector<silico_loft::LoftSection> sections;
  for (int i = 0; i < k; ++i) {
    gp_XY e = unitAt(2 * kPi * i / k);
    gp_Dir out(e.X(), e.Y(), 0);
    gp_Pnt c = gp::Origin().Translated(gp_Vec(out) * R);
    TopoDS_Wire w = polyWire(squareOn(c, kZ, out, h));
    sections.push_back(hole > 0 ? holedSection(w, polyWire(squareOn(c, kZ, out, hole))) : wireSection(w));
  }
  return loftOf(sections, ruled, true);
}

// Circles of `radii` about z, 5 apart from z = 0, smoothed.
silico_loft::LoftInput coaxialCircles(const std::vector<double>& radii) {
  std::vector<silico_loft::LoftSection> sections;
  for (size_t i = 0; i < radii.size(); ++i) sections.push_back(wireSection(arcWire(gp_Pnt(0, 0, 5.0 * i), kZ, kX, radii[i], {0})));
  return loftOf(sections, false);
}

struct LoftRow {
  const char* name;
  silico_loft::LoftInput (*make)();
};

const double kRoot2 = 1.4142135623730951;  // the double nearest sqrt 2

const LoftRow kLoftRows[] = {
    // L3: squares 10 and 20, 30 apart: 7,000 ruled and smoothed (two sections: one solid).
    {"L3r", [] { return loftOf({wireSection(polyWire(square(5, 0))), wireSection(polyWire(square(10, 30)))}, true); }},
    {"L3s", [] { return loftOf({wireSection(polyWire(square(5, 0))), wireSection(polyWire(square(10, 30)))}, false); }},
    // L4: circles r 5 and r 10, 30 apart: 1,750 pi.
    {"L4s", [] { return loftOf({wireSection(arcWire(gp_Pnt(0, 0, 0), kZ, kX, 5, {0})), wireSection(arcWire(gp_Pnt(0, 0, 30), kZ, kX, 10, {0}))}, false); }},
    // L5: circles r 5, 10, 5 at 0, 10, 20: ruled 3,500 pi / 3; smoothed FreeCAD's 4,502.949484.
    {"L5r", [] { return loftOf({wireSection(arcWire(gp_Pnt(0, 0, 0), kZ, kX, 5, {0})), wireSection(arcWire(gp_Pnt(0, 0, 10), kZ, kX, 10, {0})), wireSection(arcWire(gp_Pnt(0, 0, 20), kZ, kX, 5, {0}))}, true); }},
    {"L5s", [] { return loftOf({wireSection(arcWire(gp_Pnt(0, 0, 0), kZ, kX, 5, {0})), wireSection(arcWire(gp_Pnt(0, 0, 10), kZ, kX, 10, {0})), wireSection(arcWire(gp_Pnt(0, 0, 20), kZ, kX, 5, {0}))}, false); }},
    // L6: the square 10 to the circle r 5, five walls: (20/3)(100 + 25 pi + 200 sqrt 2 / pi).
    {"L6r", [] { return squareToCircle(true); }},
    {"L6s", [] { return squareToCircle(false); }},
    // L6 with the square turned 39 and 40 degrees (OCCT's snap band: FreeCAD has four walls),
    // five walls, by the mixed-area rule (check-loft-hand.py); and turned 45, its corner on
    // the circle's vertex: four.
    {"L6t39", [] { return turnedSquareToCircle(39); }},
    {"L6t40", [] { return turnedSquareToCircle(40); }},
    {"L6t45", [] { return turnedSquareToCircle(45); }},
    // L7: the square to the square turned 45, 20 above, twisted counter-clockwise (the tie's
    // rule): (1,000/3)(4 + sqrt 2).
    {"L7r", [] {
       double a = 5 * kRoot2;
       return loftOf({wireSection(polyWire(square(5, 0))), wireSection(polyWire({gp_Pnt(a, 0, 20), gp_Pnt(0, a, 20), gp_Pnt(-a, 0, 20), gp_Pnt(0, -a, 20)}))}, true);
     }},
    // L8: the circle r 5 to a point 15 above: 125 pi, ruled and smoothed.
    {"L8r", [] { return loftOf({wireSection(arcWire(gp_Pnt(0, 0, 0), kZ, kX, 5, {0})), pointSection(gp_Pnt(0, 0, 15))}, true); }},
    {"L8s", [] { return loftOf({wireSection(arcWire(gp_Pnt(0, 0, 0), kZ, kX, 5, {0})), pointSection(gp_Pnt(0, 0, 15))}, false); }},
    // The point first: a point 15 below the square 10, a pyramid, 500.
    {"P1", [] { return loftOf({pointSection(gp_Pnt(0, 0, -15)), wireSection(polyWire(square(5, 0)))}, true); }},
    // The square, the square turned 45 20 above (as L7), and a point 10 above that:
    // (1,000/3)(4 + sqrt 2) + 1,000/3.
    {"P2", [] {
       double a = 5 * kRoot2;
       return loftOf({wireSection(polyWire(square(5, 0))), wireSection(polyWire({gp_Pnt(a, 0, 20), gp_Pnt(0, a, 20), gp_Pnt(-a, 0, 20), gp_Pnt(0, -a, 20)})), pointSection(gp_Pnt(0, 0, 30))}, true);
     }},
    // L9: TestLoft's cones, the annulus r 20 and 12.5 to r 7.5 and 4, 20 apart: 2,560 pi.
    {"L9r", [] { return loftOf({holedSection(arcWire(gp_Pnt(0, 0, 0), kZ, kX, 20, {0}), arcWire(gp_Pnt(0, 0, 0), kZ, kX, 12.5, {0})), holedSection(arcWire(gp_Pnt(0, 0, 20), kZ, kX, 7.5, {0}), arcWire(gp_Pnt(0, 0, 20), kZ, kX, 4, {0}))}, true); }},
    {"L9s", [] { return loftOf({holedSection(arcWire(gp_Pnt(0, 0, 0), kZ, kX, 20, {0}), arcWire(gp_Pnt(0, 0, 0), kZ, kX, 12.5, {0})), holedSection(arcWire(gp_Pnt(0, 0, 20), kZ, kX, 7.5, {0}), arcWire(gp_Pnt(0, 0, 20), kZ, kX, 4, {0}))}, false); }},
    // A square tube, squares 20 and 10 with square holes 10 and 4, 30 apart, ruled: the
    // frusta's difference, 10 (400 + 100 + 200) - 10 (100 + 16 + 40) = 5,440.
    {"H1", [] { return loftOf({holedSection(polyWire(square(10, 0)), polyWire(square(5, 0))), holedSection(polyWire(square(5, 30)), polyWire(square(2, 30)))}, true); }},
    // Three sections with a hole off centre, ruled: the outer prism 20 x 20 x 40 less a bore r 2
    // whose centre runs from (5, 0) to (-5, 0) to (5, 0): 16,000 - 160 pi by Cavalieri.
    {"H2", [] {
       return loftOf({holedSection(polyWire(square(10, 0)), arcWire(gp_Pnt(5, 0, 0), kZ, kX, 2, {0})),
                      holedSection(polyWire(square(10, 20)), arcWire(gp_Pnt(-5, 0, 20), kZ, kX, 2, {0})),
                      holedSection(polyWire(square(10, 40)), arcWire(gp_Pnt(5, 0, 40), kZ, kX, 2, {0}))}, true);
     }},
    // L16: two squares 10, the second 30 to the side, 20 apart: 2,000.
    {"L16", [] {
       std::vector<gp_Pnt> b = {gp_Pnt(35, -5, 20), gp_Pnt(35, 5, 20), gp_Pnt(25, 5, 20), gp_Pnt(25, -5, 20)};
       return loftOf({wireSection(polyWire(square(5, 0))), wireSection(polyWire(b))}, true);
     }},
    // L1: TestLoft's unit squares, on XY and on XZ (x 0 to 1, z 1 to 2), each corner
    // (x, y, 0) of the first matched to (x, 0, 1 + y): 1, ruled and smoothed.
    {"L1r", [] { return loftOf({wireSection(polyWire({gp_Pnt(0, 0, 0), gp_Pnt(1, 0, 0), gp_Pnt(1, 1, 0), gp_Pnt(0, 1, 0)})), wireSection(polyWire({gp_Pnt(0, 0, 1), gp_Pnt(1, 0, 1), gp_Pnt(1, 0, 2), gp_Pnt(0, 0, 2)}))}, true); }},
    {"L1s", [] { return loftOf({wireSection(polyWire({gp_Pnt(0, 0, 0), gp_Pnt(1, 0, 0), gp_Pnt(1, 1, 0), gp_Pnt(0, 1, 0)})), wireSection(polyWire({gp_Pnt(0, 0, 1), gp_Pnt(1, 0, 1), gp_Pnt(1, 0, 2), gp_Pnt(0, 0, 2)}))}, false); }},
    // Closed rings of squares 10 centred 20 from z, ruled: four, 4 R s^2 = 8,000; three,
    // 3 R s^2 sin 120 = 3,000 sqrt 3. Each span is ruled corner to corner, the closing one
    // too, so a closing span twisted by a column fails the volume. Smoothed, four: refused,
    // a closed loft must be ruled.
    {"R4r", [] { return ringOfSquares(4, 20, 5, true); }},
    {"R3r", [] { return ringOfSquares(3, 20, 5, true); }},
    {"R4s", [] { return ringOfSquares(4, 20, 5, false); }},
    // L10: TestLoft's closed loft, four circles r 10 40 from z on XZ and YZ, smoothed:
    // refused, a closed loft must be ruled (TestLoft asserts more than 80,000; FreeCAD
    // builds 85,105.57887, its smoothed wall creased where it closes).
    {"L10", [] {
       std::vector<silico_loft::LoftSection> s;
       for (gp_Dir out : {kX, kY, -kX, -kY}) {
         gp_Dir normal = kZ.Crossed(out);
         s.push_back(wireSection(arcWire(gp::Origin().Translated(gp_Vec(out) * 40), normal, kZ, 10, {0})));
       }
       return loftOf(s, false, true);
     }},
    // L10 ruled: the same circles, each in a frame whose x runs outward and whose normal runs
    // counter-clockwise about z, cut outward and inward (at 0 and 180) as FreeCAD's matching
    // cuts them. Each span is the band of chords between two quarter turns of the circle, of
    // section area (1/2)(rho_max^2 - rho_min^2) at each height, so the span is the circle's
    // integral of rho, 100 pi x 40, and the ring 16,000 pi (FreeCAD 50,265.482521).
    {"L10r", [] {
       std::vector<silico_loft::LoftSection> s;
       for (gp_Dir out : {kX, kY, -kX, -kY}) {
         gp_Dir normal = kZ.Crossed(out);
         s.push_back(wireSection(arcWire(gp::Origin().Translated(gp_Vec(out) * 40), normal, out, 10, {0, 180})));
       }
       return loftOf(s, true, true);
     }},
    // Closed and ruled with a hole: the rings of squares 10 with square holes 5, and L10r with
    // a bore r 5 (each span's section the band of chords less the bore's band): k R (s^2 -
    // h^2) sin(360 / k), 6,000 and 2,250 sqrt 3; 16,000 pi - 4,000 pi = 12,000 pi.
    {"R4h", [] { return ringOfSquares(4, 20, 5, true, 2.5); }},
    {"R3h", [] { return ringOfSquares(3, 20, 5, true, 2.5); }},
    {"L10rh", [] {
       std::vector<silico_loft::LoftSection> s;
       for (gp_Dir out : {kX, kY, -kX, -kY}) {
         gp_Dir normal = kZ.Crossed(out);
         gp_Pnt c = gp::Origin().Translated(gp_Vec(out) * 40);
         s.push_back(holedSection(arcWire(c, normal, out, 10, {0, 180}), arcWire(c, normal, out, 5, {0, 180})));
       }
       return loftOf(s, true, true);
     }},
    // Smoothed through seven and eight coaxial circles 5 apart, more than the maximum degree
    // 5 takes without its cap: FreeCAD's 4,412.654897 and 5,300.060161 (OCCT's default
    // degree, 8, gives 4,894.979116 and 5,086.139803).
    {"S7s", [] { return coaxialCircles({5, 7, 6, 8, 6, 7, 5}); }},
    {"S8s", [] { return coaxialCircles({5, 7, 6, 8, 6, 7, 5, 6}); }},
    // What the recipe refuses before OCCT, one row for each of its checks.
    {"M1", [] { return loftOf({wireSection(polyWire(square(5, 0)))}, true); }},
    {"M2", [] { return loftOf({wireSection(polyWire(square(5, 0))), wireSection(polyWire(square(5, 10)))}, true, true); }},
    {"M3", [] {
       silico_loft::LoftSection p;
       p.point = true;
       return loftOf({p, wireSection(polyWire(square(5, 0)))}, true);
     }},
    {"M4", [] { return loftOf({wireSection(polyWire(square(5, 0))), pointSection(gp_Pnt(0, 0, 5)), wireSection(polyWire(square(5, 10)))}, true); }},
    {"M5", [] { return loftOf({pointSection(gp_Pnt(0, 0, -5)), wireSection(polyWire(square(5, 0))), wireSection(polyWire(square(5, 10)))}, true, true); }},
    {"M6", [] {
       silico_loft::LoftSection p = pointSection(gp_Pnt(0, 0, -5));
       p.has_hole = true;
       p.hole = polyWire(square(2, -5));
       return loftOf({p, wireSection(polyWire(square(5, 0)))}, true);
     }},
    {"M7", [] {
       BRepBuilderAPI_MakePolygon open;
       open.Add(gp_Pnt(5, -5, 0));
       open.Add(gp_Pnt(5, 5, 0));
       open.Add(gp_Pnt(-5, 5, 0));
       return loftOf({wireSection(open.Wire()), wireSection(polyWire(square(5, 10)))}, true);
     }},
    {"M8", [] { return loftOf({wireSection(polyWire(square(5, 0))), wireSection(arcWire(gp_Pnt(0, 0, 10), kZ, kX, 5, {0}))}, true); }},
    {"M9", [] { return loftOf({holedSection(polyWire(square(5, 0)), polyWire(square(2, 0))), wireSection(polyWire(square(5, 10)))}, true); }},
    {"M10", [] {
       BRepBuilderAPI_MakePolygon open;
       open.Add(gp_Pnt(2, -2, 0));
       open.Add(gp_Pnt(2, 2, 0));
       open.Add(gp_Pnt(-2, 2, 0));
       return loftOf({holedSection(polyWire(square(5, 0)), open.Wire()), holedSection(polyWire(square(5, 10)), polyWire(square(2, 10)))}, true);
     }},
    {"M11", [] { return loftOf({holedSection(polyWire(square(5, 0)), polyWire(square(2, 0))), holedSection(polyWire(square(5, 10)), arcWire(gp_Pnt(0, 0, 10), kZ, kX, 2, {0}))}, true); }},
    {"M12", [] { return loftOf({pointSection(gp_Pnt(0, 0, 0)), pointSection(gp_Pnt(0, 0, 10))}, true); }},
    {"M13", [] { return loftOf({pointSection(gp_Pnt(0, 0, -5)), holedSection(polyWire(square(5, 0)), polyWire(square(2, 0)))}, true); }},
    {"M14", [] {
       TopoDS_Wire w = polyWire(square(5, 0));
       return loftOf({wireSection(w), wireSection(polyWire(square(5, 10))), wireSection(w)}, true);
     }},
    {"M15", [] {
       TopoDS_Wire w = polyWire(square(5, 0));
       return loftOf({holedSection(w, w), holedSection(polyWire(square(5, 10)), polyWire(square(2, 10)))}, true);
     }},
    // An edge out and back, which reads as closed (each vertex met twice), and two loops in
    // one wire: OCCT counts each edge as it occurs, so neither may reach it.
    {"M16", [] {
       TopoDS_Edge e = BRepBuilderAPI_MakeEdge(gp_Pnt(-5, 0, 0), gp_Pnt(5, 0, 0)).Edge();
       TopoDS_Wire w;
       BRep_Builder b;
       b.MakeWire(w);
       b.Add(w, e);
       b.Add(w, e.Reversed());
       return loftOf({wireSection(w), wireSection(arcWire(gp_Pnt(0, 0, 10), kZ, kX, 5, {0, 180}))}, true);
     }},
    {"M17", [] {
       TopoDS_Wire w;
       BRep_Builder b;
       b.MakeWire(w);
       for (const TopoDS_Wire& loop : {polyWire(square(5, 0)), polyWire(square(2, 0))}) {
         for (TopoDS_Iterator at(loop); at.More(); at.Next()) b.Add(w, at.Value());
       }
       return loftOf({wireSection(w), wireSection(polyWire(square(5, 10)))}, true);
     }},
    // A loop shared between sections, each pairing that M14 and M15 don't: hole and hole,
    // a hole that is an earlier outer loop, and an outer loop that is an earlier hole.
    {"M18", [] {
       TopoDS_Wire h = polyWire(square(2, 0));
       return loftOf({holedSection(polyWire(square(5, 0)), h), holedSection(polyWire(square(5, 10)), h)}, true);
     }},
    {"M19", [] {
       TopoDS_Wire w = polyWire(square(5, 0));
       return loftOf({holedSection(w, polyWire(square(2, 0))), holedSection(polyWire(square(5, 10)), w)}, true);
     }},
    {"M20", [] {
       TopoDS_Wire h = polyWire(square(2, 0));
       return loftOf({holedSection(polyWire(square(5, 0)), h), holedSection(h, polyWire(square(1, 10)))}, true);
     }},
    // What OCCT itself fails, past the checks: a point on the square's corner, and the same
    // square twice (two wires), not done; an end loop that isn't planar, first, last, and a
    // hole's, built without its end face.
    {"D1", [] { return loftOf({wireSection(polyWire(square(5, 0))), pointSection(gp_Pnt(5, -5, 0))}, true); }},
    {"D2", [] { return loftOf({wireSection(polyWire(square(5, 0))), wireSection(polyWire(square(5, 0)))}, true); }},
    {"E1", [] {
       return loftOf({wireSection(polyWire({gp_Pnt(5, -5, 0), gp_Pnt(5, 5, 2), gp_Pnt(-5, 5, 0), gp_Pnt(-5, -5, 2)})),
                      wireSection(polyWire(square(5, 10)))}, true);
     }},
    {"E2", [] {
       return loftOf({wireSection(polyWire(square(5, 0))),
                      wireSection(polyWire({gp_Pnt(5, -5, 10), gp_Pnt(5, 5, 12), gp_Pnt(-5, 5, 10), gp_Pnt(-5, -5, 12)}))}, true);
     }},
    {"E3", [] {
       return loftOf({holedSection(polyWire(square(5, 0)), polyWire({gp_Pnt(2, -2, 0), gp_Pnt(2, 2, 1), gp_Pnt(-2, 2, 0), gp_Pnt(-2, -2, 1)})),
                      holedSection(polyWire(square(5, 10)), polyWire(square(2, 10)))}, true);
     }},
};

// Written after the random lofts, so every earlier line stays byte for byte as it was: a
// hole's loft that OCCT leaves not done on its own, its outer loops' built (#670's review).
// Two faces with holes, on z = 0 and on the plane through the x axis tilted to (0, 3, 4),
// the hole's last edge, from (-2, 0, 0) to (2, 0, 0), on that axis in both, so its ruled
// wall between the two has no width: not done, status Done (OCCT caught its own throw), as
// D2's same square twice. The outer loops, a square 10 and a 12 by 20 rectangle, cross the
// axis apart and build.
const LoftRow kLateLoftRows[] = {
    {"D3", [] {
       return loftOf({holedSection(polyWire(square(5, 0)), polyWire({gp_Pnt(2, 0, 0), gp_Pnt(2, 4, 0), gp_Pnt(-2, 4, 0), gp_Pnt(-2, 0, 0)})),
                      holedSection(polyWire({gp_Pnt(6, -6, -8), gp_Pnt(6, 6, 8), gp_Pnt(-6, 6, 8), gp_Pnt(-6, -6, -8)}),
                                   polyWire({gp_Pnt(2, 0, 0), gp_Pnt(2, 3, 4), gp_Pnt(-2, 3, 4), gp_Pnt(-2, 0, 0)}))}, true);
     }},
};

// A randomized loft in a random frame: variant 0, two to four sections on parallel planes;
// 1, on planes tilted up to 0.25 rad; 2, as 0 or 1 with a point first, last, or both; 3,
// closed and ruled, three or four sections round an axis; 4, as 0 or 1 with a hole in every section.
// A loop is a circle one time in three, else a polygon of three to eight corners at angles
// in steps of 7.5 degrees, none more than 150 apart (90 round a hole), each 0.8 to 1.2 times
// the loop's radius from its centre. Ruled or smoothed at random.
silico_loft::LoftInput randomLoft(int k, Rng& r) {
  const int variant = k % 5;
  // A closed loft is ruled: a smoothed one is refused (loft.h).
  const bool ruled = r.pick(2) == 1 || variant == 3;
  const double step = kPi / 24;
  auto polygon = [&](double radius, int maxGap) {
    LoftLoop l;
    if (r.pick(3) == 0) {
      l.circle = true;
      l.radius = radius;
      return l;
    }
    for (;;) {
      std::vector<int> slots;
      int m = 3 + r.pick(6);
      for (int i = 0; i < m; ++i) slots.push_back(r.pick(48));
      std::sort(slots.begin(), slots.end());
      slots.erase(std::unique(slots.begin(), slots.end()), slots.end());
      int gap = 0;
      for (size_t i = 0; i < slots.size(); ++i) {
        int next = i + 1 < slots.size() ? slots[i + 1] : slots[0] + 48;
        gap = std::max(gap, next - slots[i]);
      }
      if (slots.size() < 3 || gap > maxGap) continue;
      for (int s : slots) {
        l.angles.push_back(s * step);
        l.radii.push_back(radius * r.uni(0.8, 1.2));
      }
      return l;
    }
  };
  gp_Trsf frame;
  frame.SetTransformation(gp_Ax3(r.ax2(3)), gp_Ax3());
  auto place = [&](const gp_Pnt& p) { return p.Transformed(frame); };
  auto turn = [&](const gp_Dir& d) { return d.Transformed(frame); };
  std::vector<LoftPlane> planes;
  std::vector<LoftLoop> outer, holes;
  bool closed = false;
  if (variant == 3) {
    closed = true;
    int n = 3 + r.pick(2);
    double R = r.uni(9, 14);
    for (int i = 0; i < n; ++i) {
      gp_XY e = unitAt(2 * kPi * i / n);
      gp_Dir out(e.X(), e.Y(), 0);
      planes.push_back(LoftPlane{place(gp::Origin().Translated(gp_Vec(out) * R + gp_Vec(kZ) * r.uni(-1, 1))), turn(kZ), turn(out)});
      outer.push_back(polygon(r.uni(1.5, 3), 20));
    }
  } else {
    int n = 2 + r.pick(3);
    bool tilted = variant == 1 || ((variant == 2 || variant == 4) && r.pick(2) == 1);
    double z = 0;
    for (int i = 0; i < n; ++i) {
      gp_Pnt o(r.uni(-1, 1), r.uni(-1, 1), z);
      gp_Dir x = kX, y = kY;
      if (tilted) {
        gp_XY a = unitAt(r.uni(0, 6.28));
        gp_Trsf t;
        t.SetRotation(gp_Ax1(o, gp_Dir(a.X(), a.Y(), 0)), r.uni(-0.25, 0.25));
        x = x.Transformed(t);
        y = y.Transformed(t);
      }
      planes.push_back(LoftPlane{place(o), turn(x), turn(y)});
      double radius = r.uni(variant == 4 ? 2.5 : 1, 4);
      outer.push_back(polygon(radius, variant == 4 ? 12 : 20));
      if (variant == 4) {
        LoftLoop h = polygon(radius * r.uni(0.2, 0.3), 20);
        h.centre = gp_XY(radius * r.uni(-0.1, 0.1), radius * r.uni(-0.1, 0.1));
        holes.push_back(h);
      }
      z += r.uni(3, 6);
    }
  }
  std::vector<const LoftLoop*> outers, inners;
  for (const LoftLoop& l : outer) outers.push_back(&l);
  for (const LoftLoop& l : holes) inners.push_back(&l);
  std::vector<double> columns = columnsOf(outers), holeColumns = columnsOf(inners);
  std::vector<silico_loft::LoftSection> sections;
  for (size_t i = 0; i < planes.size(); ++i) {
    TopoDS_Wire w = cutLoop(planes[i], outer[i], columns);
    sections.push_back(holes.empty() ? wireSection(w) : holedSection(w, cutLoop(planes[i], holes[i], holeColumns)));
  }
  if (variant == 2) {
    int ends = 1 + r.pick(3);  // 1 first, 2 last, 3 both
    if (ends & 1) {
      const LoftPlane& p = planes.front();
      sections.insert(sections.begin(), pointSection(p.origin.Translated(gp_Vec(p.normal()) * -r.uni(2, 5))));
    }
    if (ends & 2) {
      const LoftPlane& p = planes.back();
      sections.push_back(pointSection(p.origin.Translated(gp_Vec(p.normal()) * r.uni(2, 5))));
    }
  }
  return loftOf(sections, ruled, closed);
}

constexpr int kRandomLofts = 60;  // loft000 to loft059
// Rng{n}'s stream is Rng{n - 1}'s a step on, so each loft's seed is a million past the
// last, past every earlier case's and every helix's.
constexpr uint64_t kLoftSeed = 4294967296ULL;

// What keeps `wire` from being one closed loop with each edge once, in words, or "".
std::string loopProblem(const TopoDS_Wire& wire) {
  switch (silico_loft::detail::loop_fault(wire)) {
    case silico_loft::detail::LoopFault::NotClosed:
      return "isn't a closed wire";
    case silico_loft::detail::LoopFault::EdgeTwice:
      return "uses an edge twice";
    case silico_loft::detail::LoopFault::NotOneLoop:
      return "isn't one loop";
    case silico_loft::detail::LoopFault::None:
      break;
  }
  return "";
}

// The kernel's request refuses a loft by its own rules before OCCT (silico_protocol's
// `check_loft` and `loft_sections_refusal`, in these words where they overlap); the harness,
// which builds through the recipe directly, refuses by this copy of them, so each refused row
// is written as it always was. Empty when the input is well formed.
std::string loftMalformed(const silico_loft::LoftInput& in) {
  using silico_loft::LoftSection;
  using silico_loft::detail::edge_count;
  const size_t n = in.sections.size();
  if (n < 2) {
    return "a loft takes two sections or more";
  }
  if (in.closed && n < 3) {
    return "a closed loft takes three sections or more";
  }
  if (in.closed && !in.ruled) {
    // OCCT smooths a closed loft with a surface that isn't periodic, creased where it closes
    // (docs/ports/loft.md, section 2, M6.L1's probes; decision 6): only a ruled one is built.
    return "a closed loft must be ruled";
  }
  int edges = -1, hole_edges = -1, holes = -1;
  bool any_point = false;
  for (size_t i = 0; i < n; ++i) {
    const LoftSection& s = in.sections[i];
    if (s.point) {
      if (s.vertex.IsNull()) {
        return "section " + std::to_string(i) + " is a point with no vertex";
      }
      if (i != 0 && i + 1 != n) {
        return "section " + std::to_string(i) + " is a point between two others";
      }
      if (in.closed) {
        return "section " + std::to_string(i) + " is a point in a closed loft";
      }
      if (s.has_hole) {
        return "section " + std::to_string(i) + " is a point with a hole";
      }
      any_point = true;
      continue;
    }
    if (const std::string problem = loopProblem(s.outer); !problem.empty()) {
      return "section " + std::to_string(i) + "'s outer loop " + problem;
    }
    const int e = edge_count(s.outer);
    if (edges >= 0 && e != edges) {
      return "section " + std::to_string(i) + "'s outer loop has " + std::to_string(e) + " edges, not " +
             std::to_string(edges);
    }
    edges = e;
    const int h = s.has_hole ? 1 : 0;
    if (holes >= 0 && h != holes) {
      return "section " + std::to_string(i) + " has " + std::to_string(h) + " holes, not " + std::to_string(holes);
    }
    holes = h;
    if (s.has_hole) {
      if (const std::string problem = loopProblem(s.hole); !problem.empty()) {
        return "section " + std::to_string(i) + "'s hole " + problem;
      }
      const int he = edge_count(s.hole);
      if (hole_edges >= 0 && he != hole_edges) {
        return "section " + std::to_string(i) + "'s hole has " + std::to_string(he) + " edges, not " +
               std::to_string(hole_edges);
      }
      hole_edges = he;
    }
  }
  if (edges < 0) {
    return "every section is a point";
  }
  // OCCT reads a wire that is an earlier one (the same TShape) as the loft closing on it,
  // so no loop may be another's: a closed loft adds its first wire again itself.
  for (size_t i = 0; i < n; ++i) {
    const LoftSection& s = in.sections[i];
    if (s.point) continue;
    for (size_t j = 0; j < i; ++j) {
      const LoftSection& t = in.sections[j];
      if (t.point) continue;
      if (s.outer.IsSame(t.outer) || (s.has_hole && (s.hole.IsSame(t.hole) || s.hole.IsSame(t.outer) || s.outer.IsSame(t.hole)))) {
        return "section " + std::to_string(i) + " has a loop of section " + std::to_string(j) + "'s";
      }
    }
    if (s.has_hole && s.hole.IsSame(s.outer)) {
      return "section " + std::to_string(i) + "'s hole is its outer loop";
    }
  }
  if (holes == 1 && any_point) {
    return "a point section with sections that have a hole";
  }
  return "";
}

// A loft's entry: its summary, or why it wasn't built;
// and its shape: how many sections, ruled, closed, points, a hole.
std::string loftEntry(const silico_loft::LoftInput& in) {
  int points = 0;
  bool hole = false;
  for (const silico_loft::LoftSection& s : in.sections) {
    points += s.point ? 1 : 0;
    hole = hole || s.has_hole;
  }
  std::string shape = "\"sections\": " + std::to_string(in.sections.size()) + ", \"ruled\": " + (in.ruled ? "1" : "0") +
                      ", \"closed\": " + (in.closed ? "1" : "0") + ", \"points\": " + std::to_string(points) +
                      ", \"hole\": " + (hole ? "1" : "0");
  if (const std::string problem = loftMalformed(in); !problem.empty()) {
    return "{\"error\": \"loft: malformed: " + escape(problem) + "\", " + shape + "}";
  }
  try {
    silico_loft::LoftBuild b = silico_loft::build_loft(in);
    if (b.outcome == silico_loft::LoftOutcome::NotDone) {
      return "{\"error\": \"loft: not done, chain " + std::to_string(b.chain) + ", status " + std::to_string(b.status) +
             "\", " + shape + "}";
    }
    if (b.outcome == silico_loft::LoftOutcome::NoEndFace) {
      return "{\"error\": \"loft: an end without its face, chain " + std::to_string(b.chain) + "\", " + shape + "}";
    }
    std::string body = summarize(b.solid, false);
    body.pop_back();  // the closing brace
    // The history the kernel names from: each end face's centre of mass (null where the
    // loft has none there), and how many of the solid's faces are neither one of the
    // makers' nor an end face (none, if every face's history is known).
    auto endOf = [](const TopoDS_Shape& face) -> std::string {
      if (face.IsNull()) return "null";
      GProp_GProps p;
      BRepGProp::SurfaceProperties(face, p);
      gp_Pnt c = p.CentreOfMass();
      return "[\"" + hexd(c.X()) + "\", \"" + hexd(c.Y()) + "\", \"" + hexd(c.Z()) + "\"]";
    };
    TopTools_IndexedMapOfShape known;
    for (const auto& m : b.makers) TopExp::MapShapes(m->Shape(), TopAbs_FACE, known);
    if (!b.first_face.IsNull()) known.Add(b.first_face);
    if (!b.last_face.IsNull()) known.Add(b.last_face);
    int foreign = 0;
    for (TopExp_Explorer f(b.solid, TopAbs_FACE); f.More(); f.Next()) foreign += known.Contains(f.Current()) ? 0 : 1;
    return body + ", \"first_end\": " + endOf(b.first_face) + ", \"last_end\": " + endOf(b.last_face) +
           ", \"foreign_faces\": " + std::to_string(foreign) + ", " + shape + "}";
  } catch (const Standard_Failure& e) {
    return "{" + failureOf(e) + ", " + shape + "}";
  } catch (const std::exception& e) {
    return "{" + failureOf(e) + ", " + shape + "}";
  }
}


// ---- Drafts (M6.14, docs/ports/draft.md, section 8) ----
//
// Each is made by the kernel's own recipe (crates/silico-kernel/cpp/draft.h, section 7.1):
// one BRepOffsetAPI_DraftAngle, its faces (numbered from 1 in TopExp::MapShapes order)
// added in increasing order and no Add after a refusal. A refusal is written as an error:
// which Add, or the Build, OCCT's status, and the element it blames by kind and number in
// the input (the harness's own words, not the kernel's). A draft
// that builds is written as every other case, with its history besides: each input
// face's, edge's, and vertex's image by ModifiedShape, as its number in the result
// (0 where it has none), and the faces Generated gives a new face (the drafted ones).
//
// No math function is called here (the harness links no libm shim, and
// check-math-imports.sh holds it to that): angles are degrees times pi over 180, exact
// IEEE operations, and the few values a trigonometric function gives are written out.

// kPi is the loft's, above: the double nearest pi.
// tan 10 degrees, and cos and sin of it, as the nearest doubles.
constexpr double kTan10 = 0.17632698070846498;
constexpr double kCos10 = 0.984807753012208;
constexpr double kSin10 = 0.17364817766693033;

double degrees(double d) { return d * kPi / 180; }

struct DraftCase {
  TopoDS_Shape shape;
  std::vector<int> faces;
  gp_Dir pull;
  double angle;  // radians
  gp_Pln neutral;
};

const char* draftStatus(Draft_ErrorStatus s) {
  switch (s) {
    case Draft_NoError: return "NoError";
    case Draft_FaceRecomputation: return "FaceRecomputation";
    case Draft_EdgeRecomputation: return "EdgeRecomputation";
    case Draft_VertexRecomputation: return "VertexRecomputation";
  }
  return "unknown";
}

// The element OCCT blames, by kind and number in the input.
std::string blamed(const TopoDS_Shape& input, const TopoDS_Shape& bad) {
  if (bad.IsNull()) return "none";
  const TopAbs_ShapeEnum kinds[3] = {TopAbs_FACE, TopAbs_EDGE, TopAbs_VERTEX};
  const char* names[3] = {"Face", "Edge", "Vertex"};
  for (int k = 0; k < 3; ++k) {
    TopTools_IndexedMapOfShape m;
    TopExp::MapShapes(input, kinds[k], m);
    int i = m.FindIndex(bad);
    if (i > 0) return names[k] + std::to_string(i);
  }
  return "not the input's";
}

std::string draftError(const std::string& what) { return "{\"error\": \"" + escape(what) + "\"}"; }

std::string draft(const DraftCase& c) {
  TopTools_IndexedMapOfShape faces;
  TopExp::MapShapes(c.shape, TopAbs_FACE, faces);
  BRepOffsetAPI_DraftAngle d(c.shape);
  // No face these drafts' adds reach comes to a point (draft_O's sphere is refused at its
  // Add, and G8's disk and cap are never reached; a build that reached one would crash the
  // run), so none is `pointed`.
  const silico_draft::DraftBuild built = silico_draft::build_draft(d, faces, c.faces, c.pull, c.angle, c.neutral, {});
  switch (built.outcome) {
    case silico_draft::DraftOutcome::AddRefused:
      return draftError("draft: Add refused Face" + std::to_string(built.face) + ": " + draftStatus(built.status) +
                        ", problem " + blamed(c.shape, built.problem));
    case silico_draft::DraftOutcome::Reached:
      return draftError("draft: a face it reached comes to a point");
    case silico_draft::DraftOutcome::BuildRefused:
      return draftError(std::string("draft: Build refused: ") + draftStatus(built.status) + ", problem " +
                        blamed(c.shape, built.problem));
    case silico_draft::DraftOutcome::Built:
      break;
  }
  const TopoDS_Shape& r = d.Shape();
  std::string body = summarize(r, false);
  std::string history;
  const TopAbs_ShapeEnum kinds[3] = {TopAbs_FACE, TopAbs_EDGE, TopAbs_VERTEX};
  const char* names[3] = {"F", "E", "V"};
  for (int k = 0; k < 3; ++k) {
    TopTools_IndexedMapOfShape in, out;
    TopExp::MapShapes(c.shape, kinds[k], in);
    TopExp::MapShapes(r, kinds[k], out);
    history += std::string(k == 0 ? "" : " ") + names[k];
    for (int i = 1; i <= in.Extent(); ++i) history += " " + std::to_string(out.FindIndex(d.ModifiedShape(in(i))));
  }
  std::string drafted;
  for (int i = 1; i <= faces.Extent(); ++i) {
    if (!d.Generated(faces(i)).IsEmpty()) drafted += (drafted.empty() ? "" : " ") + std::to_string(i);
  }
  body.pop_back();  // the closing brace
  return body + ", \"history\": \"" + history + "\", \"drafted\": \"" + drafted + "\"}";
}

// The faces of `s` whose surface `keep` takes, by number.
template <typename Keep>
std::vector<int> facesWhere(const TopoDS_Shape& s, Keep keep) {
  TopTools_IndexedMapOfShape m;
  TopExp::MapShapes(s, TopAbs_FACE, m);
  std::vector<int> out;
  for (int i = 1; i <= m.Extent(); ++i) {
    if (keep(BRepAdaptor_Surface(TopoDS::Face(m(i))))) out.push_back(i);
  }
  return out;
}

double dot(const gp_Dir& a, const gp_Dir& b) { return a.X() * b.X() + a.Y() * b.Y() + a.Z() * b.Z(); }

// A plane whose normal is square to the pull: a side.
std::vector<int> sides(const TopoDS_Shape& s, const gp_Dir& pull) {
  return facesWhere(s, [&](const BRepAdaptor_Surface& a) {
    if (a.GetType() != GeomAbs_Plane) return false;
    double c = dot(a.Plane().Axis().Direction(), pull);
    return c < 1e-9 && c > -1e-9;
  });
}

std::vector<int> ofType(const TopoDS_Shape& s, GeomAbs_SurfaceType type) {
  return facesWhere(s, [&](const BRepAdaptor_Surface& a) { return a.GetType() == type; });
}

// `s` with every edge parallel to `along` (when `parallel`) or lying in the plane
// through `at` square to it (when not) filleted by `radius`.
TopoDS_Shape filleted(const TopoDS_Shape& s, const gp_Dir& along, bool parallel, const gp_Pnt& at, double radius) {
  BRepFilletAPI_MakeFillet f(s);
  TopTools_IndexedMapOfShape edges;
  TopExp::MapShapes(s, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    TopoDS_Vertex a, b;
    TopExp::Vertices(TopoDS::Edge(edges(i)), a, b);
    gp_Pnt p = BRep_Tool::Pnt(a), q = BRep_Tool::Pnt(b);
    gp_XYZ v = q.XYZ() - p.XYZ();
    gp_XYZ w(along.X(), along.Y(), along.Z());
    bool take;
    if (parallel) {
      take = v.Crossed(w).SquareModulus() < 1e-18 * v.SquareModulus();
    } else {
      double hp = (p.XYZ() - at.XYZ()).Dot(w), hq = (q.XYZ() - at.XYZ()).Dot(w);
      take = hp < 1e-9 && hp > -1e-9 && hq < 1e-9 && hq > -1e-9;
    }
    if (take) f.Add(radius, TopoDS::Edge(edges(i)));
  }
  return f.Shape();
}

// A block cut through by a smaller one along its z, and the hole's walls by number.
TopoDS_Shape holed(const gp_Ax2& ax, double dx, double dy, double dz, double ox, double oy, double hx, double hy,
                   std::vector<int>& walls) {
  TopoDS_Shape block = BRepPrimAPI_MakeBox(ax, dx, dy, dz).Shape();
  gp_Ax2 at = ax.Translated(gp_Vec(ax.XDirection()) * ox + gp_Vec(ax.YDirection()) * oy - gp_Vec(ax.Direction()));
  TopoDS_Shape tool = BRepPrimAPI_MakeBox(at, hx, hy, dz + 2).Shape();
  BRepAlgoAPI_Cut cut(block, tool);
  TopoDS_Shape r = cut.Shape();
  TopTools_IndexedMapOfShape toolFaces, out;
  TopExp::MapShapes(tool, TopAbs_FACE, toolFaces);
  TopExp::MapShapes(r, TopAbs_FACE, out);
  for (int i = 1; i <= 4; ++i) {  // the tool box's four sides
    const TopTools_ListOfShape& pieces = cut.Modified(toolFaces(i));
    if (pieces.IsEmpty()) {
      int j = out.FindIndex(toolFaces(i));
      if (j > 0) walls.push_back(j);
    }
    for (const TopoDS_Shape& piece : pieces) {
      int j = out.FindIndex(piece);
      if (j > 0) walls.push_back(j);
    }
  }
  return r;
}

// The port note's probed cases (section 2), each by its row (draft_<row>). Their volumes
// are checked by hand by check-draft-hand.py.
struct Probe {
  const char* row;
  DraftCase (*make)();
};

const gp_Pln kXY(gp::Origin(), gp::DZ());

TopoDS_Shape cube() { return BRepPrimAPI_MakeBox(10, 10, 10).Shape(); }
TopoDS_Shape middleCube() { return BRepPrimAPI_MakeBox(gp_Pnt(0, 0, -5), 10, 10, 10).Shape(); }
DraftCase cubeSides(double angle, const gp_Pln& neutral) { return {cube(), {1, 2, 3, 4}, gp::DZ(), degrees(angle), neutral}; }

// A 10 block whose x = 10 face leans 10 degrees (F's solid): x from 0 to 10 at z = 0,
// to 10 - 10 tan 10 at z = 10.
TopoDS_Shape leaning() {
  BRepBuilderAPI_MakePolygon poly(gp_Pnt(0, 0, 0), gp_Pnt(10, 0, 0), gp_Pnt(10 - 10 * kTan10, 0, 10), gp_Pnt(0, 0, 10), true);
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(poly.Wire()).Face(), gp_Vec(0, 10, 0)).Shape();
}
std::vector<int> leaningFace(const TopoDS_Shape& s) {
  return facesWhere(s, [](const BRepAdaptor_Surface& a) {
    if (a.GetType() != GeomAbs_Plane) return false;
    gp_Dir n = a.Plane().Axis().Direction();
    return (n.X() > 0.5 || n.X() < -0.5) && (n.Z() > 0.05 || n.Z() < -0.05);
  });
}
DraftCase leaningDrafted(double angle) {
  TopoDS_Shape s = leaning();
  return {s, leaningFace(s), gp::DZ(), degrees(angle), kXY};
}
TopoDS_Shape unitCube() { return BRepPrimAPI_MakeBox(1, 1, 1).Shape(); }

const Probe kProbes[] = {
    {"A", [] { return cubeSides(5, kXY); }},
    {"Arev", [] { return cubeSides(-5, kXY); }},
    {"B", [] { return cubeSides(5, gp_Pln(gp_Pnt(0, 0, 10), gp::DZ())); }},
    {"C", [] { return DraftCase{middleCube(), {1, 2, 3, 4}, gp::DZ(), degrees(5), kXY}; }},
    {"P", [] { return cubeSides(5, gp_Pln(gp_Pnt(0, 0, 20), gp::DZ())); }},
    {"S", [] { return DraftCase{middleCube(), {2}, gp::DZ(), degrees(5), kXY}; }},
    {"F", [] { return DraftCase{cube(), {2}, gp::DZ(), degrees(10), kXY}; }},
    {"D", [] { return DraftCase{cube(), {6}, gp::DX(), degrees(-45), gp_Pln(gp::Origin(), gp::DX())}; }},
    {"D2", [] { return DraftCase{cube(), {6}, gp::DX(), degrees(45), gp_Pln(gp::Origin(), gp::DX())}; }},
    {"E", [] { return DraftCase{unitCube(), {1, 2, 3, 4}, gp::DZ(), degrees(225), kXY}; }},
    {"E6", [] { return DraftCase{unitCube(), {1, 2, 3, 4, 5, 6}, gp::DZ(), degrees(-45), kXY}; }},
    {"G", [] { TopoDS_Shape s = BRepPrimAPI_MakeCylinder(5, 10).Shape(); return DraftCase{s, ofType(s, GeomAbs_Cylinder), gp::DZ(), degrees(5), kXY}; }},
    {"Grev", [] { TopoDS_Shape s = BRepPrimAPI_MakeCylinder(5, 10).Shape(); return DraftCase{s, ofType(s, GeomAbs_Cylinder), gp::DZ(), degrees(-5), kXY}; }},
    {"N", [] { TopoDS_Shape s = BRepPrimAPI_MakeCone(5, 3, 10).Shape(); return DraftCase{s, ofType(s, GeomAbs_Cone), gp::DZ(), degrees(5), kXY}; }},
    {"T5", [] { return leaningDrafted(5); }},
    {"T15", [] { return leaningDrafted(15); }},
    {"T2", [] { return leaningDrafted(10); }},
    {"H", [] {
       TopoDS_Shape s = filleted(cube(), gp::DZ(), true, gp::Origin(), 2);
       // The flat side at x = 10 alone.
       std::vector<int> one = facesWhere(s, [](const BRepAdaptor_Surface& a) {
         return a.GetType() == GeomAbs_Plane && a.Plane().Axis().Direction().X() * a.Plane().Axis().Direction().X() > 0.25 &&
                a.Plane().Location().X() > 5;
       });
       return DraftCase{s, one, gp::DZ(), degrees(5), kXY};
     }},
    {"I", [] {
       TopoDS_Shape s = filleted(cube(), gp::DZ(), false, gp_Pnt(0, 0, 10), 2);
       return DraftCase{s, sides(s, gp::DZ()), gp::DZ(), degrees(5), kXY};
     }},
    {"J", [] { return DraftCase{cube(), {6}, gp::DZ(), degrees(5), kXY}; }},
    {"K", [] {
       std::vector<int> walls;
       TopoDS_Shape s = holed(gp_Ax2(gp::Origin(), gp::DZ(), gp::DX()), 10, 10, 10, 3, 3, 4, 4, walls);
       return DraftCase{s, walls, gp::DZ(), degrees(5), kXY};
     }},
    {"L20", [] { return cubeSides(20, kXY); }},
    {"L26", [] { return cubeSides(26, kXY); }},
    {"L27", [] { return cubeSides(27, kXY); }},
    {"L45", [] { return cubeSides(45, kXY); }},
    {"M", [] { return DraftCase{cube(), {2}, gp::DZ(), degrees(0.0057), kXY}; }},
    {"M573", [] { return DraftCase{cube(), {2}, gp::DZ(), degrees(0.00573), kXY}; }},
    {"M58", [] { return DraftCase{cube(), {2}, gp::DZ(), degrees(0.0058), kXY}; }},
    {"O", [] { TopoDS_Shape s = BRepPrimAPI_MakeSphere(5).Shape(); return DraftCase{s, {1}, gp::DZ(), degrees(5), kXY}; }},
    {"Q", [] { return DraftCase{cube(), {1, 2, 3, 4}, gp::DY(), degrees(5), gp_Pln(gp::Origin(), gp::DY())}; }},
    {"R", [] { return DraftCase{cube(), {1, 2, 3, 4}, gp_Dir(1, 0, 1), degrees(5), kXY}; }},
    {"U", [] {
       TopoDS_Shape s = leaning();
       std::vector<int> ys = facesWhere(s, [](const BRepAdaptor_Surface& a) {
         return a.GetType() == GeomAbs_Plane && a.Plane().Axis().Direction().Y() * a.Plane().Axis().Direction().Y() > 0.81;
       });
       const gp_Dir n0(kCos10, 0, kSin10);  // the leaning face's outward normal, the pull
       return DraftCase{s, ys, n0, degrees(5), gp_Pln(gp_Pnt(10, 0, 0), n0)};
     }},
};
constexpr int kProbeCount = sizeof kProbes / sizeof kProbes[0];

// A randomized draft about a random frame: a box's sides, a cylinder's side, a box
// with its edges along the pull filleted (one side listed, its tangent chain drafted
// with it), or a box's square hole's walls; the neutral plane square to the frame's z
// at a random height, the angle either way.
DraftCase randomDraft(int variant, Rng& r) {
  gp_Ax2 ax = r.ax2(3);
  gp_Dir z = ax.Direction();
  auto plane = [&](double height, double lo, double hi) {
    return gp_Pln(ax.Location().Translated(gp_Vec(z) * (height * r.uni(lo, hi))), z);
  };
  auto sign = [&](double a) { return r.pick(2) ? a : -a; };
  switch (variant) {
    case 0: {
      double dx = r.uni(4, 9), dy = r.uni(4, 9), dz = r.uni(4, 9);
      TopoDS_Shape s = BRepPrimAPI_MakeBox(ax, dx, dy, dz).Shape();
      std::vector<int> all = sides(s, z), some;
      for (int f : all) {
        if (r.pick(2)) some.push_back(f);
      }
      if (some.empty()) some.push_back(all[r.pick(int(all.size()))]);
      gp_Pln neutral = plane(dz, -0.25, 1.25);
      return {s, some, z, sign(r.uni(0.002, 0.12)), neutral};
    }
    case 1: {
      double radius = r.uni(2, 5), height = r.uni(2, 9);
      TopoDS_Shape s = BRepPrimAPI_MakeCylinder(ax, radius, height).Shape();
      gp_Pln neutral = plane(height, -0.25, 1.25);
      return {s, ofType(s, GeomAbs_Cylinder), z, sign(r.uni(0.002, 0.12)), neutral};
    }
    case 2: {
      double dx = r.uni(4, 9), dy = r.uni(4, 9), dz = r.uni(4, 9);
      TopoDS_Shape s = filleted(BRepPrimAPI_MakeBox(ax, dx, dy, dz).Shape(), z, true, gp::Origin(), r.uni(0.3, 1.5));
      std::vector<int> all = sides(s, z);
      std::vector<int> one{all[r.pick(int(all.size()))]};
      gp_Pln neutral = plane(dz, -0.25, 1.25);
      return {s, one, z, sign(r.uni(0.002, 0.12)), neutral};
    }
    default: {
      double dx = r.uni(6, 9), dy = r.uni(6, 9), dz = r.uni(4, 9);
      double hx = r.uni(1.5, 3), hy = r.uni(1.5, 3);
      double ox = r.uni(1, dx - hx - 1), oy = r.uni(1, dy - hy - 1);
      std::vector<int> walls;
      TopoDS_Shape s = holed(ax, dx, dy, dz, ox, oy, hx, hy, walls);
      gp_Pln neutral = plane(dz, 0, 1);
      return {s, walls, z, sign(r.uni(0.002, 0.06)), neutral};
    }
  }
}

constexpr int kRandomDrafts = 44;

// The face DRAW's `nexplode s f` numbers `n`, as OCCT's own draft tests name their faces:
// the faces in TopExp_Explorer order, each once, sorted (stably) by 999 x + 99 y + 0.9 z of
// the centre of mass of its edges (DBRep.cxx's nexplode). Its number in TopExp::MapShapes.
int nexploded(const TopoDS_Shape& s, int n) {
  std::vector<TopoDS_Shape> faces;
  TopTools_IndexedMapOfShape seen;
  for (TopExp_Explorer at(s, TopAbs_FACE); at.More(); at.Next()) {
    if (seen.Add(at.Current())) faces.push_back(at.Current());
  }
  std::vector<double> key;
  for (const TopoDS_Shape& f : faces) {
    GProp_GProps props;
    BRepGProp::LinearProperties(f, props);
    gp_Pnt c = props.CentreOfMass();
    key.push_back(c.X() * 999 + c.Y() * 99 + c.Z() * 0.9);
  }
  std::vector<int> order(faces.size());
  for (size_t i = 0; i < order.size(); ++i) order[i] = int(i);
  std::stable_sort(order.begin(), order.end(), [&](int a, int b) { return key[a] < key[b]; });
  TopTools_IndexedMapOfShape numbered;
  TopExp::MapShapes(s, TopAbs_FACE, numbered);
  return numbered.FindIndex(faces[order.at(n - 1)]);
}

// OCCT's draft tests whose results its own suite marks as differing between platforms
// (tests/draft/angle/G8 and K7, `TODO OCC22803 Linux Windows`): each base and draft as the
// DRAW script builds it, by its file's name (draft_occt_<file>).
struct OcctDraftTest {
  const char* row;
  DraftCase (*make)();
};

const OcctDraftTest kOcctDraftTests[] = {
    // G8: a revolved body under a Bezier cap, fused with a revolved quadrilateral; f_4
    // drafted 3 degrees, pulled up, about z = 10.
    {"G8", [] {
       TColgp_Array1OfPnt poles(1, 4);
       poles(1) = gp_Pnt(10, 0, 3);
       poles(2) = gp_Pnt(7, 0, 2);
       poles(3) = gp_Pnt(3, 0, 3);
       poles(4) = gp_Pnt(0, 0, 3);
       BRepBuilderAPI_MakePolygon line(gp_Pnt(0, 0, 3), gp_Pnt(0, 0, 0), gp_Pnt(10, 0, 0), gp_Pnt(10, 0, 3));
       BRepBuilderAPI_MakeWire wire(line.Wire());
       wire.Add(BRepBuilderAPI_MakeEdge(Handle(Geom_Curve)(new Geom_BezierCurve(poles))).Edge());
       TopoDS_Shape body = BRepPrimAPI_MakeRevol(BRepBuilderAPI_MakeFace(wire.Wire(), true).Face(),
                                                 gp_Ax1(gp::Origin(), gp::DZ()), degrees(360))
                               .Shape();
       // `profile pf o 0 -5 1 p 1 -1 0 1 1 0 l 7 t 0 7 t -5 0`: (0, 0), (7, 0), (7, 7),
       // (2, 7), closed, on the plane through (0, -5, 1) square to (1, -1, 0), x along (1, 1, 0).
       gp_Ax2 on(gp_Pnt(0, -5, 1), gp_Dir(1, -1, 0), gp_Dir(1, 1, 0));
       auto at = [&](double u, double v) {
         return on.Location().Translated(gp_Vec(on.XDirection()) * u + gp_Vec(on.YDirection()) * v);
       };
       BRepBuilderAPI_MakePolygon quad(at(0, 0), at(7, 0), at(7, 7), at(2, 7), true);
       TopoDS_Shape swept = BRepPrimAPI_MakeRevol(BRepBuilderAPI_MakeFace(quad.Wire(), true).Face(),
                                                  gp_Ax1(gp_Pnt(-1, -7, 0), gp::DZ()), degrees(70))
                                .Shape();
       TopoDS_Shape f = BRepAlgoAPI_Fuse(body, swept).Shape();
       return DraftCase{f, {nexploded(f, 4)}, gp::DZ(), degrees(3), gp_Pln(gp_Pnt(0, 0, 10), gp::DZ())};
     }},
    // K7: a torus about x (9, 7) fused with a cone up from (2, 2, 10) (2 to 3, 15 high);
    // f_4 drafted 1 degree, pulled up, about z = 25.
    {"K7", [] {
       TopoDS_Shape torus = BRepPrimAPI_MakeTorus(gp_Ax2(gp::Origin(), gp::DX()), 9, 7).Shape();
       TopoDS_Shape cone = BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(2, 2, 10), gp::DZ()), 2, 3, 15).Shape();
       TopoDS_Shape f = BRepAlgoAPI_Fuse(torus, cone).Shape();
       return DraftCase{f, {nexploded(f, 4)}, gp::DZ(), degrees(1), gp_Pln(gp_Pnt(0, 0, 25), gp::DZ())};
     }},
};
constexpr int kOcctDraftTestCount = sizeof kOcctDraftTests / sizeof kOcctDraftTests[0];

// A randomized draft harder than randomDraft's, reaching OCCT's refusals and curved
// booleans: a box's sides at angles about OCCT's limit for meeting faces; a box with a
// cylinder fused on its top, the box's sides and the cylinder drafted together; or a
// torus fused with a cone, as K7, one face of it drafted.
DraftCase hardDraft(int variant, Rng& r) {
  gp_Ax2 ax = r.ax2(3);
  gp_Dir z = ax.Direction();
  auto plane = [&](double height, double lo, double hi) {
    return gp_Pln(ax.Location().Translated(gp_Vec(z) * (height * r.uni(lo, hi))), z);
  };
  auto sign = [&](double a) { return r.pick(2) ? a : -a; };
  switch (variant) {
    case 0: {
      double dx = r.uni(4, 9), dy = r.uni(4, 9), dz = r.uni(4, 9);
      TopoDS_Shape s = BRepPrimAPI_MakeBox(ax, dx, dy, dz).Shape();
      gp_Pln neutral = plane(dz, 0, 1);
      return {s, sides(s, z), z, sign(r.uni(0.3, 0.8)), neutral};
    }
    case 1: {
      double dx = r.uni(5, 9), dy = r.uni(5, 9), dz = r.uni(3, 7);
      double radius = r.uni(1, std::min(dx, dy) / 2 - 0.5), height = r.uni(2, 6);
      TopoDS_Shape box = BRepPrimAPI_MakeBox(ax, dx, dy, dz).Shape();
      gp_Ax2 top(ax.Location().Translated(gp_Vec(ax.XDirection()) * (dx / 2) + gp_Vec(ax.YDirection()) * (dy / 2) +
                                          gp_Vec(z) * dz),
                 z);
      TopoDS_Shape s = BRepAlgoAPI_Fuse(box, BRepPrimAPI_MakeCylinder(top, radius, height).Shape()).Shape();
      std::vector<int> faces = sides(s, z), round = ofType(s, GeomAbs_Cylinder);
      faces.insert(faces.end(), round.begin(), round.end());
      gp_Pln neutral = plane(dz, 0, 1.5);
      return {s, faces, z, sign(r.uni(0.002, 0.12)), neutral};
    }
    default: {
      double major = r.uni(6, 10), minor = r.uni(2, major - 1);
      TopoDS_Shape torus = BRepPrimAPI_MakeTorus(gp_Ax2(ax.Location(), ax.XDirection()), major, minor).Shape();
      // Each draw its own statement, in the order the pinned clang evaluated them when the
      // reference was recorded (left to right): an operator's operands and a call's
      // arguments are unsequenced, so another compiler could draw them in another order.
      double up = r.uni(2, 8), across = r.uni(-2, 2);
      gp_Ax2 base(ax.Location().Translated(gp_Vec(z) * up + gp_Vec(ax.XDirection()) * across), z);
      double height = r.uni(8, 16);
      double bottom = r.uni(1, 3), top = r.uni(1, 4);
      TopoDS_Shape s = BRepAlgoAPI_Fuse(torus, BRepPrimAPI_MakeCone(base, bottom, top, height).Shape()).Shape();
      TopTools_IndexedMapOfShape all;
      TopExp::MapShapes(s, TopAbs_FACE, all);
      int face = 1 + r.pick(all.Extent());
      gp_Pln neutral = plane(height, 0.5, 1.5);
      return {s, {face}, z, sign(r.uni(0.002, 0.1)), neutral};
    }
  }
}

constexpr int kHardDrafts = 24;
// Rng{n}'s stream is Rng{n - 1}'s a step on, so each random draft's seed is a million past
// the last, and the first 2^44 past Rng{0}: far from every earlier case's, helix's, sweep's,
// and loft's.
constexpr uint64_t kDraftSeed = 17592186044416ULL;  // 2^44
constexpr uint64_t kDraftStride = 1000000;

// A draft's entry: the draft `make` gives, built, or OCCT's exception while making or
// drafting it.
template <typename Make>
std::string draftEntry(Make make) {
  try {
    return draft(make());
  } catch (const Standard_Failure& e) {
    return "{" + failureOf(e) + "}";
  } catch (const std::exception& e) {
    return "{" + failureOf(e) + "}";
  }
}

// ---- STEP files (docs/ports/step-import.md) ----
//
// Each a shape OCCT writes as a STEP file, in memory, and the STEP worker's own recipe reads
// (crates/silico-kernel/cpp/step_read.h), its healing on. An entry is the solids that came, in
// their order, summarized together as every other case is, so their bytes hold their order too,
// and besides: how many they are; which of the file's solids each is, by its rank among them;
// what each of the file's solids that didn't come as one came as (solids, and shells, faces,
// wires, edges, and vertices in none); what else came, in no solid; and of the shape that was
// written, its volume, its solids, and whether it was valid. The healing goes through maps keyed by address (docs/ports/step-import.md, *What
// was measured*), and voids27, voids27_turned, cells_one_shell, and checker_edges are made to
// reach them. Seeded apart from every case before them, and written after them.

struct StepCase {
  TopoDS_Shape shape;
  UnitsMethods_LengthUnit unit = UnitsMethods_LengthUnit_Millimeter;
};

// The file OCCT writes of `c`, set as the STEP worker's writer is (crates/silico-kernel/cpp/step.cpp).
std::string stepFile(const StepCase& c) {
  DESTEP_Parameters parameters;
  parameters.WriteSchema = DESTEP_Parameters::WriteMode_StepSchema_AP214IS;
  parameters.WriteUnit = c.unit;
  parameters.WriteSurfaceCurMode = true;
  parameters.WriteAssembly = DESTEP_Parameters::WriteMode_Assembly_Auto;
  parameters.WritePrecisionMode = DESTEP_Parameters::WriteMode_PrecisionMode_Average;
  STEPControl_Writer writer;
  if (writer.Transfer(c.shape, STEPControl_AsIs, parameters) != IFSelect_RetDone) {
    throw StdFail_NotDone("OCCT's STEP writer couldn't transfer the shape");
  }
  std::ostringstream out;
  if (writer.WriteStream(out) != IFSelect_RetDone) throw StdFail_NotDone("OCCT's STEP writer couldn't write the file");
  return out.str();
}

std::string stepCounts(const silico_step::Counts& c) {
  std::ostringstream o;
  o << c.solids << "/" << c.shells << "/" << c.faces << "/" << c.wires << "/" << c.edges << "/" << c.vertices;
  return o.str();
}

template <typename Make>
std::string stepEntry(Make make) {
  try {
    // OCCT's writer talks to stdout until the first of these.
    silico_step::silence();
    const StepCase c = make();
    if (c.shape.IsNull()) return "{\"null\": 1}";
    const std::string file = stepFile(c);
    silico_step::Reading reading(file);
    if (!reading.parsed()) return "{\"not_done\": \"parse\"}";
    if (!reading.transfer(1000)) return "{\"not_done\": \"order\"}";
    const silico_step::Counts counts = reading.counts();
    // The solids where they stand; and each settled in its own frame, as the worker settles one.
    TopoDS_Compound all, settled;
    BRep_Builder().MakeCompound(all);
    BRep_Builder().MakeCompound(settled);
    std::map<int, int> ranks;  // by the entity's place, so in the file's order
    const std::vector<silico_step::Placed> placed = reading.placed();
    for (const silico_step::Placed& one : placed) ranks.emplace(one.entity, 0);
    int rank = 0;
    for (auto& [entity, its] : ranks) its = ++rank;
    std::string of, came;
    for (const silico_step::Placed& one : placed) {
      of += (of.empty() ? "" : " ") + std::to_string(ranks[one.entity]);
      if (one.solid.IsNull()) {
        came += (came.empty() ? "" : " ") + stepCounts(reading.came_as(one.entity));
      } else {
        BRep_Builder().Add(all, one.solid);
        BRep_Builder().Add(settled, silico_step::settled(one.solid.Located(TopLoc_Location())));
      }
    }
    std::ostringstream blob;
    BinTools::Write(settled, blob, false, false, BinTools_FormatVersion_CURRENT);
    const std::string bytes = blob.str();
    GProp_GProps written;
    BRepGProp::VolumeProperties(c.shape, written);
    int solids = 0;
    for (TopExp_Explorer at(c.shape, TopAbs_SOLID); at.More(); at.Next()) ++solids;
    std::string body = summarize(all, false);
    body.pop_back();  // the closing brace
    return body + ", \"solids\": " + std::to_string(placed.size()) + ", \"of\": \"" + of + "\", \"came_as\": \"" + came +
           "\", \"loose\": \"" + stepCounts(counts) + "\", \"settled_bytes\": \"" + hex64(fnv1a(bytes.data(), bytes.size())) + "\", \"written\": \"" + hexd(written.Mass()) + "\", \"written_solids\": " + std::to_string(solids) +
           ", \"written_valid\": " + (BRepCheck_Analyzer(c.shape).IsValid() ? "1" : "0") + "}";
  } catch (const Standard_Failure& e) {
    return "{" + failureOf(e) + "}";
  } catch (const std::exception& e) {
    return "{" + failureOf(e) + "}";
  }
}

TopoDS_Shape boxAt(double x, double y, double z, double a, double b, double c) {
  return BRepPrimAPI_MakeBox(gp_Pnt(x, y, z), a, b, c).Shape();
}
TopoDS_Shape shellOf(const TopoDS_Shape& solid) { return TopExp_Explorer(solid, TopAbs_SHELL).Current(); }

TopoDS_Shape compoundOf(const std::vector<TopoDS_Shape>& shapes) {
  TopoDS_Compound c;
  BRep_Builder().MakeCompound(c);
  for (const TopoDS_Shape& s : shapes) BRep_Builder().Add(c, s);
  return c;
}

TopoDS_Shape solidOf(const std::vector<TopoDS_Shape>& shells) {
  TopoDS_Solid solid;
  BRep_Builder().MakeSolid(solid);
  for (const TopoDS_Shape& s : shells) BRep_Builder().Add(solid, s);
  return solid;
}

// A 100 cube with 27 voids, 5 cubes 30 apart; with `turned`, every other shell the other way
// out, the cube's first right.
TopoDS_Shape voids(bool turned) {
  std::vector<TopoDS_Shape> shells{shellOf(boxAt(0, 0, 0, 100, 100, 100))};
  for (int i = 0; i < 3; ++i) {
    for (int j = 0; j < 3; ++j) {
      for (int k = 0; k < 3; ++k) {
        const TopoDS_Shape v = shellOf(boxAt(10 + 30 * i, 10 + 30 * j, 10 + 30 * k, 5, 5, 5));
        shells.push_back(turned && shells.size() % 2 == 1 ? v : v.Reversed());
      }
    }
  }
  return solidOf(shells);
}

// Boxes glued where they touch, all their faces in one shell, called a solid.
TopoDS_Shape oneShell(const std::vector<TopoDS_Shape>& boxes, bool closed) {
  TopTools_ListOfShape arguments;
  for (const TopoDS_Shape& b : boxes) arguments.Append(b);
  BRepAlgoAPI_BuilderAlgo glue;
  glue.SetArguments(arguments);
  glue.Build();
  TopTools_IndexedMapOfShape faces;
  TopExp::MapShapes(glue.Shape(), TopAbs_FACE, faces);
  TopoDS_Shell shell;
  BRep_Builder().MakeShell(shell);
  for (int i = 1; i <= faces.Extent(); ++i) BRep_Builder().Add(shell, faces(i));
  shell.Closed(closed);
  return solidOf({shell});
}

// A 10 cube but for its first face, called a solid.
TopoDS_Shape openBox() {
  TopoDS_Shell shell;
  BRep_Builder().MakeShell(shell);
  TopTools_IndexedMapOfShape faces;
  TopExp::MapShapes(boxAt(0, 0, 0, 10, 10, 10), TopAbs_FACE, faces);
  for (int i = 2; i <= faces.Extent(); ++i) BRep_Builder().Add(shell, faces(i));
  return solidOf({shell});
}

struct StepRow {
  const char* row;
  StepCase (*make)();
};
const StepRow kStepRows[] = {
    {"box", [] { return StepCase{boxAt(0, 0, 0, 10, 20, 30)}; }},
    {"box_inch", [] { return StepCase{boxAt(0, 0, 0, 10, 20, 30), UnitsMethods_LengthUnit_Inch}; }},
    {"box_metre", [] { return StepCase{boxAt(0, 0, 0, 10, 20, 30), UnitsMethods_LengthUnit_Meter}; }},
    {"pin", [] { return StepCase{BRepPrimAPI_MakeCylinder(5, 40).Shape()}; }},
    {"ball", [] { return StepCase{BRepPrimAPI_MakeSphere(5).Shape()}; }},
    // A 60 x 40 x 10 plate with two holes of radius 3.
    {"plate", [] {
       TopoDS_Shape p = boxAt(0, 0, 0, 60, 40, 10);
       for (const gp_Pnt& at : {gp_Pnt(10, 10, -1), gp_Pnt(50, 30, -1)}) {
         p = BRepAlgoAPI_Cut(p, BRepPrimAPI_MakeCylinder(gp_Ax2(at, gp::DZ()), 3, 12).Shape()).Shape();
       }
       return StepCase{p};
     }},
    {"three_solids", [] {
       return StepCase{compoundOf({boxAt(0, 0, 0, 10, 10, 10), boxAt(20, 0, 0, 20, 20, 20), boxAt(50, 0, 0, 30, 30, 30)})};
     }},
    // One unit cube placed 16 times, by four levels that each hold the last twice.
    {"doubling4", [] {
       TopoDS_Shape s = boxAt(0, 0, 0, 1, 1, 1);
       for (int i = 0; i < 4; ++i) {
         gp_Trsf t;
         t.SetTranslation(gp_Vec(2 << i, 0, 0));
         s = compoundOf({s, s.Moved(TopLoc_Location(t))});
       }
       return StepCase{s};
     }},
    {"voids27", [] { return StepCase{voids(false)}; }},
    {"voids27_turned", [] { return StepCase{voids(true)}; }},
    // 4 x 4 of a checkerboard, eight 10 cubes that meet along edges, called one solid; a cube
    // standing after them.
    {"checker_edges", [] {
       std::vector<TopoDS_Shape> cubes;
       for (int i = 0; i < 4; ++i) {
         for (int j = 0; j < 4; ++j) {
           if ((i + j) % 2 == 0) cubes.push_back(boxAt(10 * i, 10 * j, 0, 10, 10, 10));
         }
       }
       return StepCase{compoundOf({oneShell(cubes, true), boxAt(100, 0, 0, 10, 10, 10)})};
     }},
    // 3 x 3 x 3 cells of 10 that share their walls, called one solid; a cube standing after them.
    {"cells_one_shell", [] {
       std::vector<TopoDS_Shape> cells;
       for (int i = 0; i < 3; ++i) {
         for (int j = 0; j < 3; ++j) {
           for (int k = 0; k < 3; ++k) cells.push_back(boxAt(10 * i, 10 * j, 10 * k, 10, 10, 10));
         }
       }
       return StepCase{compoundOf({oneShell(cells, false), boxAt(100, 0, 0, 10, 10, 10)})};
     }},
    // A cube with a face missing, called a solid, between two whole ones.
    {"open_between", [] {
       gp_Trsf t;
       t.SetTranslation(gp_Vec(20, 0, 0));
       return StepCase{compoundOf({boxAt(0, 0, 0, 10, 10, 10), openBox().Moved(TopLoc_Location(t)), boxAt(40, 0, 0, 20, 20, 20)})};
     }},
    // A cube, and in no solid: a face, a wire, an edge, and a vertex.
    {"loose", [] {
       auto first = [](double x, TopAbs_ShapeEnum what) { return TopExp_Explorer(boxAt(x, 0, 0, 10, 10, 10), what).Current(); };
       return StepCase{compoundOf({boxAt(0, 0, 0, 10, 10, 10), first(40, TopAbs_FACE), first(60, TopAbs_WIRE),
                                   first(80, TopAbs_EDGE), first(99, TopAbs_VERTEX)})};
     }},
};

// The randomized ones: the stress test's own operations but its meshes, four of each.
constexpr int kStepKinds = 10;
constexpr int kStepReads = 40;
constexpr uint64_t kStepSeed = 35184372088832ULL;  // 2^45: past every draft's
constexpr uint64_t kStepStride = 1000000;

}  // namespace

int main(int argc, char** argv) {
  if (argc < 2) {
    std::fprintf(stderr, "usage: stress <output.json> [cases]\n");
    return 2;
  }
  int cases = argc > 2 ? std::atoi(argv[2]) : 605;
  FILE* out = std::fopen(argv[1], "w");
  if (!out) return 2;
  std::fprintf(out, "{\n");
  for (int i = 0; i < cases; ++i) {
    int kind = i % 11;
    Rng r{static_cast<uint64_t>(i)};
    // A kernel worker resets serials per request, so results never depend on earlier work.
    std::string body;
    try {
      body = summarize(makeCase(kind, r), kind == 10);
    } catch (const Standard_Failure& e) {
      body = "{" + failureOf(e) + "}";
    } catch (const std::exception& e) {
      body = "{" + failureOf(e) + "}";
    }
    std::fprintf(out, "  \"case%03d_kind%02d\": %s%s\n", i, kind, body.c_str(), i + 1 == cases ? "" : ",");
  }
  // The helices, after every case: added after the reference's earlier entries, which stay
  // byte for byte as they were, so each leads with its comma, except the first, when there are no cases.
  for (int k = 0; k < kHelices; ++k) {
    Rng r{kHelixSeed * static_cast<uint64_t>(k + 1)};
    HelixCase c = helixCase(k, r);
    std::string body;
    try {
      TopoDS_Shape result = helix(c);
      TopTools_IndexedMapOfShape solids;
      TopExp::MapShapes(result, TopAbs_SOLID, solids);
      if (result.IsNull()) {
        body = "{\"null\": 1";
      } else {
        body = summarize(result, false);
        body.pop_back();  // the closing brace
      }
      body += ", \"solids\": " + std::to_string(solids.Extent()) + ", " + helixNumbers(c) + "}";
    } catch (const Standard_Failure& e) {
      body = "{" + failureOf(e) + ", " + helixNumbers(c) + "}";
    } catch (const std::exception& e) {
      body = "{" + failureOf(e) + ", " + helixNumbers(c) + "}";
    }
    std::fprintf(out, "  %s\"helix%03d\": %s\n", cases > 0 || k > 0 ? "," : "", k, body.c_str());
  }
  // The sweeps, after the helices: added after the reference's earlier entries, which stay
  // byte for byte as they were, so each leads with its comma.
  for (const sweeps::SweepCase& c : sweeps::sweepProbes()) {
    std::fprintf(out, "  ,\"sweep_%s\": %s\n", c.row.c_str(), sweeps::sweepEntry(c).c_str());
  }
  for (int k = 0; k < sweeps::kSweeps; ++k) {
    Rng r{sweeps::kSweepSeed + sweeps::kSweepStride * static_cast<uint64_t>(k)};
    const sweeps::SweepCase c = sweeps::randomSweep(k, r);
    std::fprintf(out, "  ,\"sweep%03d\": %s\n", k, sweeps::sweepEntry(c).c_str());
  }
  // The lofts, after the helices, each leading with its comma as they do.
  for (const LoftRow& row : kLoftRows) {
    std::fprintf(out, "  ,\"loft_%s\": %s\n", row.name, loftEntry(row.make()).c_str());
  }
  for (int k = 0; k < kRandomLofts; ++k) {
    Rng r{kLoftSeed + 1000000 * static_cast<uint64_t>(k)};
    std::fprintf(out, "  ,\"loft%03d\": %s\n", k, loftEntry(randomLoft(k, r)).c_str());
  }
  // Then the fixed lofts added after the random ones, each leading with its comma too.
  for (const LoftRow& row : kLateLoftRows) {
    std::fprintf(out, "  ,\"loft_%s\": %s\n", row.name, loftEntry(row.make()).c_str());
  }
  // The drafts, after the lofts, each leading with its comma as they do: the port note's
  // probes, each by its row; OCCT's own draft tests that its suite marks as differing
  // between platforms, each by its file; randomized drafts; and harder randomized ones.
  for (const Probe& probe : kProbes) {
    std::fprintf(out, "  ,\"draft_%s\": %s\n", probe.row, draftEntry(probe.make).c_str());
  }
  for (const OcctDraftTest& test : kOcctDraftTests) {
    std::fprintf(out, "  ,\"draft_occt_%s\": %s\n", test.row, draftEntry(test.make).c_str());
  }
  for (int k = 0; k < kRandomDrafts; ++k) {
    Rng r{kDraftSeed + kDraftStride * static_cast<uint64_t>(k)};
    std::fprintf(out, "  ,\"draft%03d\": %s\n", k, draftEntry([&] { return randomDraft(k % 4, r); }).c_str());
  }
  for (int k = 0; k < kHardDrafts; ++k) {
    Rng r{kDraftSeed + kDraftStride * static_cast<uint64_t>(kRandomDrafts + k)};
    std::fprintf(out, "  ,\"draft_hard%03d\": %s\n", k, draftEntry([&] { return hardDraft(k % 3, r); }).c_str());
  }
  // The STEP files, after the drafts, each leading with its comma as they do.
  for (const StepRow& row : kStepRows) {
    std::fprintf(out, "  ,\"step_%s\": %s\n", row.row, stepEntry(row.make).c_str());
  }
  for (int k = 0; k < kStepReads; ++k) {
    Rng r{kStepSeed + kStepStride * static_cast<uint64_t>(k)};
    std::fprintf(out, "  ,\"step%03d\": %s\n", k, stepEntry([&] { return StepCase{makeCase(k % kStepKinds, r)}; }).c_str());
  }
  std::fprintf(out, "}\n");
  std::fclose(out);
  return 0;
}
