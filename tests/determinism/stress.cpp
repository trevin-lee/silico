// Determinism stress probe: ~600 randomized OCCT operations from a seeded
// integer generator, each written as exact bits (or its exact error), so
// builds on different machines can be compared bit for bit. After them come
// the lofts (docs/ports/loft.md, section 8, M6.L1), built by the kernel's recipe.
// Usage: stress <output.json> [cases]   (cases: how many of the 605; the lofts follow)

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
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Trsf.hxx>
#include <gp_XY.hxx>

#include "silico-kernel/cpp/loft.h"

#include <algorithm>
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
      double a = columns[k], b = k + 1 < columns.size() ? columns[k + 1] : columns[0] + 2 * 3.14159265358979323846;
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
  const double k = 3.14159265358979323846 / 180;
  for (size_t i = 0; i < degrees.size(); ++i) {
    double a = degrees[i] * k, b = (i + 1 < degrees.size() ? degrees[i + 1] : degrees[0] + 360) * k;
    wire.Add(BRepBuilderAPI_MakeEdge(c, a, b).Edge());
  }
  return wire.Wire();
}

silico_loft::LoftSection wireSection(const TopoDS_Wire& outer) {
  silico_loft::LoftSection s;
  s.outer = outer;
  return s;
}
silico_loft::LoftSection holedSection(const TopoDS_Wire& outer, const TopoDS_Wire& hole) {
  silico_loft::LoftSection s;
  s.outer = outer;
  s.has_hole = true;
  s.hole = hole;
  return s;
}
silico_loft::LoftSection pointSection(const gp_Pnt& p) {
  silico_loft::LoftSection s;
  s.point = true;
  s.vertex = BRepBuilderAPI_MakeVertex(p).Vertex();
  return s;
}

std::vector<gp_Pnt> square(double h, double z) {
  return {gp_Pnt(h, -h, z), gp_Pnt(h, h, z), gp_Pnt(-h, h, z), gp_Pnt(-h, -h, z)};
}

// A square of side 2h on the plane through `centre` spanned by `x` and `y`, counter-clockwise
// about x × y from its corner at 315 degrees, then 45, 135, 225.
std::vector<gp_Pnt> squareOn(const gp_Pnt& centre, const gp_Dir& x, const gp_Dir& y, double h) {
  auto at = [&](double u, double v) { return centre.Translated(gp_Vec(x) * u + gp_Vec(y) * v); };
  return {at(h, -h), at(h, h), at(-h, h), at(-h, -h)};
}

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
    double a = (turn + 45 + 90 * k) * 3.14159265358979323846 / 180;
    if (a >= 2 * 3.14159265358979323846) a -= 2 * 3.14159265358979323846;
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
silico_loft::LoftInput ringOfSquares(int k, double R, double h, bool ruled) {
  std::vector<silico_loft::LoftSection> sections;
  const double s3 = std::sqrt(3.0) / 2;
  for (int i = 0; i < k; ++i) {
    gp_Dir out = k == 4 ? std::vector<gp_Dir>{kX, kY, -kX, -kY}[i]
                        : std::vector<gp_Dir>{kX, gp_Dir(-0.5, s3, 0), gp_Dir(-0.5, -s3, 0)}[i];
    gp_Pnt c = gp::Origin().Translated(gp_Vec(out) * R);
    sections.push_back(wireSection(polyWire(squareOn(c, kZ, out, h))));
  }
  return loftOf(sections, ruled, true);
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
  const double step = 3.14159265358979323846 / 24;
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
      gp_XY e = unitAt(2 * 3.14159265358979323846 * i / n);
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
  try {
    silico_loft::LoftBuild b = silico_loft::build_loft(in);
    if (b.outcome == silico_loft::LoftOutcome::Malformed) {
      return "{\"error\": \"loft: malformed: " + escape(b.problem) + "\", " + shape + "}";
    }
    if (b.outcome == silico_loft::LoftOutcome::NotDone) {
      return "{\"error\": \"loft: not done, chain " + std::to_string(b.chain) + ", status " + std::to_string(b.status) +
             "\", " + shape + "}";
    }
    std::string body = summarize(b.solid, false);
    body.pop_back();  // the closing brace
    return body + ", " + shape + "}";
  } catch (const Standard_Failure& e) {
    const char* message = e.GetMessageString();
    return std::string("{\"error\": \"") + escape(e.DynamicType()->Name()) + ": " +
           escape(message != nullptr ? message : "") + "\", " + shape + "}";
  }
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
      // The type and message as OCCT 7.9 gives them (its Standard_Failure isn't a
      // std::exception).
      const char* message = e.GetMessageString();
      body = std::string("{\"error\": \"") + escape(e.DynamicType()->Name()) + ": " +
             escape(message != nullptr ? message : "") + "\"}";
    } catch (const std::exception& e) {
      body = std::string("{\"error\": \"std: ") + escape(e.what()) + "\"}";
    }
    std::fprintf(out, "  \"case%03d_kind%02d\": %s%s\n", i, kind, body.c_str(), i + 1 == cases ? "" : ",");
  }
  // The lofts, after every case: added after the reference's earlier entries, which stay
  // byte for byte as they were, so each leads with its comma (but a first entry).
  bool first = cases == 0;
  for (const LoftRow& row : kLoftRows) {
    std::fprintf(out, "  %s\"loft_%s\": %s\n", first ? "" : ",", row.name, loftEntry(row.make()).c_str());
    first = false;
  }
  for (int k = 0; k < kRandomLofts; ++k) {
    Rng r{kLoftSeed + 1000000 * static_cast<uint64_t>(k)};
    std::fprintf(out, "  %s\"loft%03d\": %s\n", first ? "" : ",", k, loftEntry(randomLoft(k, r)).c_str());
    first = false;
  }
  std::fprintf(out, "}\n");
  std::fclose(out);
  return 0;
}
