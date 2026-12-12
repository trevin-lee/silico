// Determinism stress probe: ~600 randomized OCCT operations from a seeded
// integer generator, each written as exact bits (or its exact error), so
// builds on different machines can be compared bit for bit. After them come
// the drafts (M6.14, docs/ports/draft.md): the port note's probed cases, each
// by its row's letter, then randomized drafts.
// Usage: stress <output.json> [cases]

#include <BRepAdaptor_Surface.hxx>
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
#include <Geom_BezierCurve.hxx>
#include <BRep_Tool.hxx>
#include <BinTools.hxx>
#include <Bnd_Box.hxx>
#include <Draft_ErrorStatus.hxx>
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


// ---- Drafts (M6.14, docs/ports/draft.md, section 8) ----
//
// Each is one BRepOffsetAPI_DraftAngle, its faces (numbered from 1 in TopExp::MapShapes
// order) added in increasing order and no Add after a refusal, as the kernel's draft
// makes it (section 7.1). A refusal is written as an error: which Add, or the Build,
// OCCT's status, and the element it blames by kind and number in the input. A draft
// that builds is written as every other case, with its history besides: each input
// face's, edge's, and vertex's image by ModifiedShape, as its number in the result
// (0 where it has none), and the faces Generated gives a new face (the drafted ones).
//
// No math function is called here (the harness links no libm shim, and
// check-math-imports.sh holds it to that): angles are degrees times pi over 180, exact
// IEEE operations, and the few values a trigonometric function gives are written out.

constexpr double kPi = 3.14159265358979323846;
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
  std::vector<int> order = c.faces;
  std::sort(order.begin(), order.end());
  BRepOffsetAPI_DraftAngle d(c.shape);
  for (int f : order) {
    d.Add(TopoDS::Face(faces(f)), c.pull, c.angle, c.neutral);
    if (!d.AddDone()) {
      return draftError("draft: Add refused Face" + std::to_string(f) + ": " + draftStatus(d.Status()) +
                        ", problem " + blamed(c.shape, d.ProblematicShape()));
    }
  }
  d.Build();
  if (!d.IsDone()) {
    return draftError(std::string("draft: Build refused: ") + draftStatus(d.Status()) + ", problem " +
                      blamed(c.shape, d.ProblematicShape()));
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

// The port note's probed cases (section 2), each by its row: the letter after the
// case's kind. Their volumes are checked by hand by check-draft-hand.py.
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
// DRAW script builds it, by its file's name.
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
      gp_Ax2 base(ax.Location().Translated(gp_Vec(z) * r.uni(2, 8) + gp_Vec(ax.XDirection()) * r.uni(-2, 2)), z);
      double height = r.uni(8, 16);
      TopoDS_Shape s = BRepAlgoAPI_Fuse(torus, BRepPrimAPI_MakeCone(base, r.uni(1, 3), r.uni(1, 4), height).Shape()).Shape();
      TopTools_IndexedMapOfShape all;
      TopExp::MapShapes(s, TopAbs_FACE, all);
      int face = 1 + r.pick(all.Extent());
      gp_Pln neutral = plane(height, 0.5, 1.5);
      return {s, {face}, z, sign(r.uni(0.002, 0.1)), neutral};
    }
  }
}

constexpr int kHardDrafts = 24;
constexpr int kOldCases = 605;
constexpr int kAllCases = kOldCases + kProbeCount + kRandomDrafts + kOcctDraftTestCount + kHardDrafts;

}  // namespace

int main(int argc, char** argv) {
  if (argc < 2) {
    std::fprintf(stderr, "usage: stress <output.json> [cases]\n");
    return 2;
  }
  int cases = argc > 2 ? std::atoi(argv[2]) : kAllCases;
  FILE* out = std::fopen(argv[1], "w");
  if (!out) return 2;
  std::fprintf(out, "{\n");
  for (int i = 0; i < cases; ++i) {
    // The first 605 cases cycle through 11 kinds; the drafts follow: the port note's probes
    // (kind 11, each by its row), randomized ones (kind 12), OCCT's own draft tests that its
    // suite marks as differing between platforms (kind 13, each by its file), and harder
    // randomized ones (kind 14).
    const int probes = kOldCases + kProbeCount, randoms = probes + kRandomDrafts,
              occts = randoms + kOcctDraftTestCount;
    int kind = i < kOldCases ? i % 11 : i < probes ? 11 : i < randoms ? 12 : i < occts ? 13 : 14;
    Rng r{static_cast<uint64_t>(i)};
    // A kernel worker resets serials per request, so results never depend on earlier work.
    std::string body;
    std::string row;
    try {
      if (kind <= 10) {
        body = summarize(makeCase(kind, r), kind == 10);
      } else if (kind == 11) {
        const Probe& probe = kProbes[i - kOldCases];
        row = std::string("_") + probe.row;
        body = draft(probe.make());
      } else if (kind == 12) {
        body = draft(randomDraft((i - probes) % 4, r));
      } else if (kind == 13) {
        const OcctDraftTest& test = kOcctDraftTests[i - randoms];
        row = std::string("_") + test.row;
        body = draft(test.make());
      } else {
        body = draft(hardDraft((i - occts) % 3, r));
      }
    } catch (const Standard_Failure& e) {
      // The type and message as OCCT 7.9 gives them (its Standard_Failure isn't a
      // std::exception).
      const char* message = e.GetMessageString();
      body = std::string("{\"error\": \"") + escape(e.DynamicType()->Name()) + ": " +
             escape(message != nullptr ? message : "") + "\"}";
    } catch (const std::exception& e) {
      body = std::string("{\"error\": \"std: ") + escape(e.what()) + "\"}";
    }
    if (i < kOldCases) {
      std::fprintf(out, "  \"case%03d_kind%02d\": %s%s\n", i, kind, body.c_str(),
                   i + 1 == cases || i + 1 == kOldCases ? "" : ",");
    } else {
      // The drafts were added after the reference's first 605 entries, which stay byte for
      // byte as they were: each later entry leads with its comma.
      std::fprintf(out, "  ,\"case%03d_kind%02d%s\": %s\n", i, kind, row.c_str(), body.c_str());
    }
  }
  std::fprintf(out, "}\n");
  std::fclose(out);
  return 0;
}
