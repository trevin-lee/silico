// Determinism stress probe: ~600 randomized OCCT operations from a seeded
// integer generator, each written as exact bits (or its exact error), so
// builds on different machines can be compared bit for bit. After them come
// the helices (docs/ports/helix.md, section 3), built by the kernel's recipe.
// Usage: stress <output.json> [cases]   (cases: how many of the 605; the helices follow)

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

#include <cmath>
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
  std::fprintf(out, "}\n");
  std::fclose(out);
  return 0;
}
