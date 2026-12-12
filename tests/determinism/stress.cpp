// Determinism stress probe: ~600 randomized OCCT operations from a seeded
// integer generator, each written as exact bits (or its exact error), so
// builds on different machines can be compared bit for bit. After them come
// the helices (docs/ports/helix.md, section 3), built by the kernel's recipe,
// then the sweeps (docs/ports/sweep.md, section 7, The stress test's sweeps),
// swept by the kernel's recipe.
// Usage: stress <output.json> [cases]   (cases: how many of the 605; the helices and sweeps follow)

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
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
#include <BinTools.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_PointsToBSpline.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Poly_Triangulation.hxx>
#include <Standard_Failure.hxx>
#include <Standard_Transient.hxx>
#include <TColgp_Array1OfPnt.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopTools_ListOfShape.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Trsf.hxx>

#include "silico-kernel/cpp/boolean.h"
#include "silico-kernel/cpp/helix.h"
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
  gp_Pnt pnt(double r) { return gp_Pnt(uni(-r, r), uni(-r, r), uni(-r, r)); }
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
  std::fprintf(out, "}\n");
  std::fclose(out);
  return 0;
}
