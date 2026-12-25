// Temporary (docs/study/simulation-mesher.md's spike). Built with Silico's recipe against
// Silico's OCCT 7.9.3: shapes in and out of the kernel's binary B-rep, the kernel's facts of
// each face, and a mesh checked against the shape it was made from.
//
//   meshkit step IN.stp OUTDIR PREFIX    each solid of a STEP file as a binary B-rep
//   meshkit facts IN.bin                 the shape's volume and each face's facts, as JSON
//   meshkit convert IN OUT               .bin, .brep (text), and .step, by extension
//   meshkit trip IN.bin TMP              the shape through text, STEP, and binary, compared
//   meshkit check IN.bin MESH [swap]     the mesh against the shape, as JSON
//   meshkit joint OUTDIR                 two plates and a bolt, apart, glued, and ringed
//   meshkit bad OUTDIR                   shapes no mesher should accept, and hard ones
#include <BOPAlgo_Builder.hxx>
#include <BOPTools_AlgoTools3D.hxx>
#include <IntTools_Context.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BinTools.hxx>
#include <Bnd_Box.hxx>
#include <ElSLib.hxx>
#include <GProp_GProps.hxx>
#include <Message.hxx>
#include <Message_Messenger.hxx>
#include <STEPControl_Reader.hxx>
#include <STEPControl_Writer.hxx>
#include <ShapeAnalysis_Curve.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <ShapeBuild_ReShape.hxx>
#include <ShapeUpgrade_ShapeDivideClosed.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedDataMapOfShapeListOfShape.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopTools_ListIteratorOfListOfShape.hxx>
#include <TopTools_ListOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Lin.hxx>

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fstream>
#include <iostream>
#include <map>
#include <memory>
#include <numeric>
#include <set>
#include <sstream>
#include <string>
#include <vector>

using std::string;
using std::vector;
typedef std::array<double, 3> V3;

static V3 sub(const V3 &a, const V3 &b) { return {a[0] - b[0], a[1] - b[1], a[2] - b[2]}; }
static double dot(const V3 &a, const V3 &b) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }
static V3 cross(const V3 &a, const V3 &b) {
  return {a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]};
}
static double norm(const V3 &a) { return std::sqrt(dot(a, a)); }

static bool ends(const string &s, const char *e) {
  size_t n = std::strlen(e);
  return s.size() >= n && s.compare(s.size() - n, n, e) == 0;
}

static string bin_of(const TopoDS_Shape &shape) {
  std::ostringstream out(std::ios::binary);
  BinTools::Write(shape, out, false, false, BinTools_FormatVersion_CURRENT);
  return out.str();
}

static TopoDS_Shape load(const string &path) {
  TopoDS_Shape shape;
  if (ends(path, ".step") || ends(path, ".stp")) {
    STEPControl_Reader reader;
    if (reader.ReadFile(path.c_str()) != IFSelect_RetDone) throw Standard_Failure("STEP unread");
    reader.TransferRoots();
    shape = reader.OneShape();
  } else if (ends(path, ".brep")) {
    BRep_Builder builder;
    BRepTools::Read(shape, path.c_str(), builder);
  } else {
    std::ifstream in(path, std::ios::binary);
    BinTools::Read(shape, in);
  }
  if (shape.IsNull()) throw Standard_Failure("no shape");
  return shape;
}

static void save(const TopoDS_Shape &shape, const string &path) {
  if (ends(path, ".step")) {
    STEPControl_Writer writer;
    writer.Transfer(shape, STEPControl_AsIs);
    if (writer.Write(path.c_str()) != IFSelect_RetDone) throw Standard_Failure("STEP unwritten");
  } else if (ends(path, ".brep")) {
    std::ofstream out(path, std::ios::binary);
    BRepTools::Write(shape, out);
  } else {
    string b = bin_of(shape);
    std::ofstream out(path, std::ios::binary);
    out.write(b.data(), std::streamsize(b.size()));
  }
}

struct FaceFact {
  TopoDS_Face face;
  double area;
  V3 center;
  int type;
};

static vector<FaceFact> faces_of(const TopoDS_Shape &shape) {
  TopTools_IndexedMapOfShape map;
  TopExp::MapShapes(shape, TopAbs_FACE, map);
  vector<FaceFact> out;
  for (int i = 1; i <= map.Extent(); i++) {
    TopoDS_Face f = TopoDS::Face(map(i));
    GProp_GProps p;
    BRepGProp::SurfaceProperties(f, p, 1e-9);
    gp_Pnt c = p.CentreOfMass();
    out.push_back({f, std::fabs(p.Mass()), {c.X(), c.Y(), c.Z()}, int(BRepAdaptor_Surface(f).GetType())});
  }
  return out;
}

static double volume_of(const TopoDS_Shape &shape) {
  GProp_GProps p;
  BRepGProp::VolumeProperties(shape, p, 1e-9, false, false);
  return p.Mass();
}

static double diagonal(const TopoDS_Shape &shape) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, false, false);
  double a, b, c, d, e, f;
  box.Get(a, b, c, d, e, f);
  return norm({d - a, e - b, f - c});
}

static void facts(const TopoDS_Shape &shape) {
  auto faces = faces_of(shape);
  TopTools_IndexedMapOfShape edges, vertices, solids;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  TopExp::MapShapes(shape, TopAbs_VERTEX, vertices);
  TopExp::MapShapes(shape, TopAbs_SOLID, solids);
  double area = 0;
  for (auto &f : faces) area += f.area;
  printf("{\"volume\": %.17g, \"area\": %.17g, \"diag\": %.17g, \"solids\": %d, \"counts\": [%zu, %d, %d], \"valid\": %s, \"faces\": [",
         volume_of(shape), area, diagonal(shape), solids.Extent(), faces.size(), edges.Extent(), vertices.Extent(),
         BRepCheck_Analyzer(shape).IsValid() ? "true" : "false");
  for (size_t i = 0; i < faces.size(); i++)
    printf("%s{\"area\": %.17g, \"centroid\": [%.17g, %.17g, %.17g], \"type\": %d}", i ? ", " : "", faces[i].area,
           faces[i].center[0], faces[i].center[1], faces[i].center[2], faces[i].type);
  printf("], \"edges\": [");
  TopTools_IndexedMapOfShape numbered;
  TopExp::MapShapes(shape, TopAbs_FACE, numbered);
  TopTools_IndexedDataMapOfShapeListOfShape owners;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, owners);
  for (int i = 1; i <= edges.Extent(); i++) {
    TopoDS_Edge e = TopoDS::Edge(edges(i));
    double length = 0;
    if (!BRep_Tool::Degenerated(e)) {
      GProp_GProps p;
      BRepGProp::LinearProperties(e, p);
      length = p.Mass();
    }
    printf("%s{\"length\": %.17g, \"faces\": [", i > 1 ? ", " : "", length);
    bool first = true;
    if (const TopTools_ListOfShape *list = owners.Seek(edges(i)))
      for (TopTools_ListIteratorOfListOfShape it(*list); it.More(); it.Next(), first = false) printf("%s%d", first ? "" : ", ", numbered.FindIndex(it.Value()));
    printf("]}");
  }
  printf("]}\n");
}

// How another copy of the shape numbers its faces: how many faces, how many are the same
// face at the same number, and how many of the original's are found at some number.
static void compare(const char *name, const TopoDS_Shape &a, const TopoDS_Shape &b) {
  auto fa = faces_of(a), fb = faces_of(b);
  double d = diagonal(a);
  auto same = [&](const FaceFact &x, const FaceFact &y) {
    return x.type == y.type && std::fabs(x.area - y.area) <= 1e-6 * (x.area + 1e-12) && norm(sub(x.center, y.center)) <= 1e-6 * d;
  };
  size_t in_place = 0, found = 0;
  for (size_t i = 0; i < fa.size(); i++) {
    if (i < fb.size() && same(fa[i], fb[i])) in_place++;
    for (auto &y : fb)
      if (same(fa[i], y)) { found++; break; }
  }
  TopTools_IndexedMapOfShape va, vb;
  TopExp::MapShapes(a, TopAbs_VERTEX, va);
  TopExp::MapShapes(b, TopAbs_VERTEX, vb);
  double moved = 0;
  if (va.Extent() == vb.Extent())
    for (int i = 1; i <= va.Extent(); i++)
      moved = std::max(moved, BRep_Tool::Pnt(TopoDS::Vertex(va(i))).Distance(BRep_Tool::Pnt(TopoDS::Vertex(vb(i)))));
  printf("\"%s\": {\"faces\": [%zu, %zu], \"same_number\": %zu, \"found\": %zu, \"vertices\": [%d, %d], \"vertex_moved\": %.3g, \"same_bytes\": %s}",
         name, fa.size(), fb.size(), in_place, found, va.Extent(), vb.Extent(), moved, bin_of(a) == bin_of(b) ? "true" : "false");
}

static void trip(const string &path, const string &tmp) {
  TopoDS_Shape a = load(path);
  save(a, tmp + ".brep");
  save(a, tmp + ".step");
  save(a, tmp + ".bin");
  printf("{");
  compare("text", a, load(tmp + ".brep"));
  printf(", ");
  compare("step", a, load(tmp + ".step"));
  printf(", ");
  compare("binary", a, load(tmp + ".bin"));
  printf("}\n");
}

// ---- The mesh ---------------------------------------------------------------------------

struct Mesh {
  vector<V3> nodes;
  vector<std::array<int32_t, 10>> tets; // CalculiX's C3D10 order
  vector<std::array<int32_t, 6>> tris;
  vector<int32_t> face;
};

static Mesh read_mesh(const string &path) {
  std::ifstream in(path, std::ios::binary);
  char magic[8];
  int64_t n[3];
  in.read(magic, 8);
  in.read(reinterpret_cast<char *>(n), 24);
  if (!in || std::memcmp(magic, "SMSH0001", 8) != 0) throw Standard_Failure("not a mesh");
  Mesh m;
  m.nodes.resize(size_t(n[0]));
  m.tets.resize(size_t(n[1]));
  m.tris.resize(size_t(n[2]));
  m.face.resize(size_t(n[2]));
  in.read(reinterpret_cast<char *>(m.nodes.data()), n[0] * 24);
  in.read(reinterpret_cast<char *>(m.tets.data()), n[1] * 40);
  in.read(reinterpret_cast<char *>(m.tris.data()), n[2] * 24);
  in.read(reinterpret_cast<char *>(m.face.data()), n[2] * 4);
  if (!in) throw Standard_Failure("mesh cut short");
  return m;
}

// The tet10's Jacobian determinant at barycentric (l0..l3), its nodes in CalculiX's order:
// corners 0-3, then the middles of 01, 12, 20, 03, 13, 23.
static double det_at(const V3 *x, double l0, double l1, double l2, double l3) {
  // dN/dl for each node, and dx/dl_i = sum N_k,i x_k; r = l1, s = l2, t = l3, l0 = 1-r-s-t.
  const double d[10][4] = {
      {4 * l0 - 1, 0, 0, 0}, {0, 4 * l1 - 1, 0, 0}, {0, 0, 4 * l2 - 1, 0}, {0, 0, 0, 4 * l3 - 1},
      {4 * l1, 4 * l0, 0, 0}, {0, 4 * l2, 4 * l1, 0}, {4 * l2, 0, 4 * l0, 0},
      {4 * l3, 0, 0, 4 * l0}, {0, 4 * l3, 0, 4 * l1}, {0, 0, 4 * l3, 4 * l2}};
  V3 j[3] = {{0, 0, 0}, {0, 0, 0}, {0, 0, 0}};
  for (int k = 0; k < 10; k++)
    for (int i = 0; i < 3; i++) {
      double w = d[k][i + 1] - d[k][0];
      for (int c = 0; c < 3; c++) j[i][c] += w * x[k][c];
    }
  return dot(j[0], cross(j[1], j[2]));
}

static double surface_gap(const FaceFact &f, const BRepAdaptor_Surface &s, ShapeAnalysis_Surface &sas, const V3 &p) {
  gp_Pnt q(p[0], p[1], p[2]);
  double u, v;
  switch (s.GetType()) {
  case GeomAbs_Plane:
    return s.Plane().Distance(q);
  case GeomAbs_Cylinder:
    return std::fabs(gp_Lin(s.Cylinder().Axis()).Distance(q) - s.Cylinder().Radius());
  case GeomAbs_Sphere:
    return std::fabs(s.Sphere().Location().Distance(q) - s.Sphere().Radius());
  case GeomAbs_Cone: {
    ElSLib::Parameters(s.Cone(), q, u, v);
    return q.Distance(ElSLib::Value(u, v, s.Cone()));
  }
  case GeomAbs_Torus: {
    ElSLib::Parameters(s.Torus(), q, u, v);
    return q.Distance(ElSLib::Value(u, v, s.Torus()));
  }
  default:
    break;
  }
  sas.ValueOfUV(q, 1e-9);
  double gap = sas.Gap();
  if (gap > 1e-6) {
    BRepExtrema_DistShapeShape d(BRepBuilderAPI_MakeVertex(q).Vertex(), f.face);
    if (d.IsDone() && d.NbSolution() > 0) gap = std::min(gap, d.Value());
  }
  return gap;
}

struct Side {
  std::array<int32_t, 3> key;
  std::array<int32_t, 3> mids; // each opposite the key's corner
  int32_t tet;
};

static Side side(const int32_t *c, const int32_t *mid, int32_t tet) {
  // c: three corners; mid: the middles of c0c1, c1c2, c2c0.
  std::array<std::pair<int32_t, int32_t>, 3> p = {{{c[0], mid[1]}, {c[1], mid[2]}, {c[2], mid[0]}}};
  std::sort(p.begin(), p.end());
  return {{p[0].first, p[1].first, p[2].first}, {p[0].second, p[1].second, p[2].second}, tet};
}

static double at(vector<double> &v, double q) {
  if (v.empty()) return NAN;
  size_t i = std::min(v.size() - 1, size_t(q * double(v.size())));
  std::nth_element(v.begin(), v.begin() + long(i), v.end());
  return v[i];
}

static void json_num(const char *name, double v) {
  if (std::isfinite(v)) printf("\"%s\": %.9g, ", name, v);
  else printf("\"%s\": null, ", name);
}

static void check(const TopoDS_Shape &shape, Mesh m, bool swap) {
  auto faces = faces_of(shape);
  const double kernel_volume = volume_of(shape), diag = diagonal(shape);
  const int nf = int(faces.size());
  if (swap && nf > 1)
    for (auto &f : m.face) f = f == 1 ? 2 : f == 2 ? 1 : f; // the negative control: two numbers swapped
  const int64_t nn = int64_t(m.nodes.size());
  bool indices = true;
  for (auto &t : m.tets) for (int32_t i : t) indices &= i >= 0 && i < nn;
  for (auto &t : m.tris) for (int32_t i : t) indices &= i >= 0 && i < nn;
  if (!indices || m.tets.empty() || m.tris.empty()) {
    printf("{\"indices\": %s, \"tets\": %zu, \"tris\": %zu}\n", indices ? "true" : "false", m.tets.size(), m.tris.size());
    return;
  }

  // Topology: every side of a tet is another tet's, or exactly one boundary triangle's.
  static const int corner[4][3] = {{0, 1, 2}, {0, 1, 3}, {1, 2, 3}, {0, 2, 3}};
  static const int middle[4][3] = {{4, 5, 6}, {4, 8, 7}, {5, 9, 8}, {6, 9, 7}};
  vector<Side> sides, outer;
  sides.reserve(m.tets.size() * 4);
  vector<char> used(size_t(nn), 0);
  for (size_t t = 0; t < m.tets.size(); t++) {
    for (int32_t i : m.tets[t]) used[size_t(i)] = 1;
    for (int s = 0; s < 4; s++) {
      int32_t c[3], e[3];
      for (int k = 0; k < 3; k++) c[k] = m.tets[t][size_t(corner[s][k])], e[k] = m.tets[t][size_t(middle[s][k])];
      sides.push_back(side(c, e, int32_t(t)));
    }
  }
  auto less = [](const Side &a, const Side &b) { return a.key < b.key; };
  std::sort(sides.begin(), sides.end(), less);
  int64_t torn = 0, crowded = 0;
  vector<int32_t> root(m.tets.size());
  std::iota(root.begin(), root.end(), 0);
  auto find = [&](int32_t x) { while (root[size_t(x)] != x) x = root[size_t(x)] = root[size_t(root[size_t(x)])]; return x; };
  for (size_t i = 0; i < sides.size();) {
    size_t j = i;
    while (j < sides.size() && sides[j].key == sides[i].key) j++;
    if (j - i == 1) outer.push_back(sides[i]);
    else if (j - i == 2) {
      if (sides[i].mids != sides[i + 1].mids) torn++;
      root[size_t(find(sides[i].tet))] = find(sides[i + 1].tet);
    } else crowded++;
    i = j;
  }
  vector<Side> listed;
  for (size_t i = 0; i < m.tris.size(); i++) listed.push_back(side(m.tris[i].data(), m.tris[i].data() + 3, int32_t(i)));
  std::sort(listed.begin(), listed.end(), less);
  int64_t unlisted = 0, stray = 0, repeated = 0, mid_mismatch = 0;
  size_t a = 0, b = 0;
  while (a < outer.size() || b < listed.size()) {
    if (b + 1 < listed.size() && listed[b].key == listed[b + 1].key) { repeated++; b++; continue; }
    if (b == listed.size() || (a < outer.size() && outer[a].key < listed[b].key)) unlisted++, a++;
    else if (a == outer.size() || listed[b].key < outer[a].key) stray++, b++;
    else { if (outer[a].mids != listed[b].mids) mid_mismatch++; a++, b++; }
  }
  int64_t pieces = 0, orphans = 0;
  for (size_t i = 0; i < root.size(); i++) pieces += root[i] == int32_t(i);
  for (char u : used) orphans += !u;

  // Quality.
  static const double G = 0.58541019662496852, H = 0.13819660112501048;
  static const double at_nodes[10][4] = {{1, 0, 0, 0}, {0, 1, 0, 0}, {0, 0, 1, 0}, {0, 0, 0, 1}, {.5, .5, 0, 0},
                                         {0, .5, .5, 0}, {.5, 0, .5, 0}, {.5, 0, 0, .5}, {0, .5, 0, .5}, {0, 0, .5, .5}};
  static const double gauss[4][4] = {{G, H, H, H}, {H, G, H, H}, {H, H, G, H}, {H, H, H, G}};
  static const double sixth = 1.0 / 6;
  static const double cubic[4][4] = {{.5, sixth, sixth, sixth}, {sixth, .5, sixth, sixth}, {sixth, sixth, .5, sixth}, {sixth, sixth, sixth, .5}};
  double volume = 0, straight = 0, min_dihedral = 180, max_dihedral = 0;
  double worst_ratio = 1e300, worst_gauss = 1e300;
  int64_t bad_nodes = 0, bad_gauss = 0, bad_straight = 0, under5 = 0, under10 = 0, over170 = 0, past40 = 0;
  vector<double> ratios, shapes, mins, lengths;
  for (auto &t : m.tets) {
    V3 x[10];
    for (int k = 0; k < 10; k++) x[k] = m.nodes[size_t(t[size_t(k)])];
    double lo = 1e300, hi = -1e300, glo = 1e300;
    for (auto &l : at_nodes) { double d = det_at(x, l[0], l[1], l[2], l[3]); lo = std::min(lo, d), hi = std::max(hi, d); }
    for (auto &l : gauss) glo = std::min(glo, det_at(x, l[0], l[1], l[2], l[3]));
    double centre = det_at(x, .25, .25, .25, .25);
    double sum = -0.8 * centre;
    for (auto &l : cubic) sum += 0.45 * det_at(x, l[0], l[1], l[2], l[3]);
    volume += sum / 6;
    double v6 = dot(sub(x[1], x[0]), cross(sub(x[2], x[0]), sub(x[3], x[0])));
    straight += v6 / 6;
    double scale = std::max(hi, 1e-300);
    ratios.push_back(lo / scale);
    worst_ratio = std::min(worst_ratio, lo / scale);
    worst_gauss = std::min(worst_gauss, glo / scale);
    bad_nodes += lo <= 0;
    bad_gauss += glo <= 0;
    bad_straight += v6 <= 0;
    past40 += lo <= 0 || hi / lo > 40;
    static const int e[6][2] = {{0, 1}, {0, 2}, {0, 3}, {1, 2}, {1, 3}, {2, 3}};
    double l2 = 0;
    for (auto &p : e) { double q = norm(sub(x[p[0]], x[p[1]])); l2 += q * q; lengths.push_back(q); }
    shapes.push_back(v6 > 0 ? 12 * std::pow(v6 / 2, 2.0 / 3) / l2 : 0);
    V3 n[4];
    static const int opp[4][3] = {{1, 3, 2}, {0, 2, 3}, {0, 3, 1}, {0, 1, 2}};
    for (int k = 0; k < 4; k++) n[k] = cross(sub(x[opp[k][1]], x[opp[k][0]]), sub(x[opp[k][2]], x[opp[k][0]]));
    double tet_min = 180;
    for (int i = 0; i < 4; i++)
      for (int j = i + 1; j < 4; j++) {
        double c = -dot(n[i], n[j]) / (norm(n[i]) * norm(n[j]));
        double angle = std::acos(std::max(-1.0, std::min(1.0, c))) * 180 / M_PI;
        tet_min = std::min(tet_min, angle);
        max_dihedral = std::max(max_dihedral, angle);
        over170 += angle > 170;
      }
    mins.push_back(tet_min);
    min_dihedral = std::min(min_dihedral, tet_min);
    under5 += tet_min < 5;
    under10 += tet_min < 10;
  }

  // The face map: each triangle's nodes on the face it names, the triangles of a face
  // covering that face's area about its centre, and the nearest of all the faces to a
  // sample of triangles' middles being the face they name.
  vector<double> area(size_t(nf) + 1, 0);
  vector<V3> moment(size_t(nf) + 1, V3{0, 0, 0});
  vector<double> corner_gap(size_t(nf) + 1, 0), mid_gap(size_t(nf) + 1, 0), sag(size_t(nf) + 1, 0);
  vector<int64_t> count(size_t(nf) + 1, 0);
  int64_t out_of_range = 0;
  vector<std::unique_ptr<BRepAdaptor_Surface>> surfaces;
  vector<std::unique_ptr<ShapeAnalysis_Surface>> analyses;
  for (auto &f : faces) {
    surfaces.emplace_back(new BRepAdaptor_Surface(f.face));
    analyses.emplace_back(new ShapeAnalysis_Surface(BRep_Tool::Surface(f.face)));
  }
  int64_t mids_checked = 0, mids_off = 0;
  for (size_t i = 0; i < m.tris.size(); i++) {
    int f = m.face[i];
    if (f < 1 || f > nf) { out_of_range++; continue; }
    size_t k = size_t(f);
    count[k]++;
    V3 x[6];
    for (int q = 0; q < 6; q++) x[q] = m.nodes[size_t(m.tris[i][size_t(q)])];
    // Area and first moment by the 6-point degree-4 rule on the curved triangle.
    static const double A1 = 0.445948490915965, W1 = 0.223381589678011, A2 = 0.091576213509771, W2 = 0.109951743655322;
    const double pts[6][3] = {{A1, A1, W1}, {1 - 2 * A1, A1, W1}, {A1, 1 - 2 * A1, W1}, {A2, A2, W2}, {1 - 2 * A2, A2, W2}, {A2, 1 - 2 * A2, W2}};
    for (auto &p : pts) {
      double r = p[0], s = p[1], l = 1 - r - s;
      double N[6] = {l * (2 * l - 1), r * (2 * r - 1), s * (2 * s - 1), 4 * l * r, 4 * r * s, 4 * s * l};
      double R[6] = {1 - 4 * l, 4 * r - 1, 0, 4 * (l - r), 4 * s, -4 * s};
      double S[6] = {1 - 4 * l, 0, 4 * s - 1, -4 * r, 4 * r, 4 * (l - s)};
      V3 X{0, 0, 0}, dr{0, 0, 0}, ds{0, 0, 0};
      for (int q = 0; q < 6; q++)
        for (int c = 0; c < 3; c++) X[size_t(c)] += N[q] * x[q][size_t(c)], dr[size_t(c)] += R[q] * x[q][size_t(c)], ds[size_t(c)] += S[q] * x[q][size_t(c)];
      double w = p[2] * norm(cross(dr, ds)) / 2;
      area[k] += w;
      for (int c = 0; c < 3; c++) moment[k][size_t(c)] += w * X[size_t(c)];
    }
    for (int q = 0; q < 3; q++) corner_gap[k] = std::max(corner_gap[k], surface_gap(faces[k - 1], *surfaces[k - 1], *analyses[k - 1], x[q]));
    for (int q = 3; q < 6; q++) {
      double g = surface_gap(faces[k - 1], *surfaces[k - 1], *analyses[k - 1], x[q]);
      mid_gap[k] = std::max(mid_gap[k], g);
      mids_checked++;
      mids_off += g > 1e-6;
      V3 p = x[q - 3], r = x[(q - 2) % 3];
      sag[k] = std::max(sag[k], surface_gap(faces[k - 1], *surfaces[k - 1], *analyses[k - 1], {(p[0] + r[0]) / 2, (p[1] + r[1]) / 2, (p[2] + r[2]) / 2}));
    }
  }
  int64_t sampled = 0, agreed = 0;
  vector<Bnd_Box> boxes;
  for (auto &f : faces) { Bnd_Box box; BRepBndLib::Add(f.face, box, false); boxes.push_back(box); }
  size_t step = std::max<size_t>(1, m.tris.size() / 400);
  for (size_t i = 0; i < m.tris.size(); i += step) {
    int f = m.face[i];
    if (f < 1 || f > nf) continue;
    V3 x[6], c{0, 0, 0};
    for (int q = 0; q < 6; q++) x[q] = m.nodes[size_t(m.tris[i][size_t(q)])];
    for (int q = 0; q < 6; q++) for (size_t z = 0; z < 3; z++) c[z] += x[q][z] * (q < 3 ? -1.0 / 9 : 4.0 / 9);
    TopoDS_Vertex v = BRepBuilderAPI_MakeVertex(gp_Pnt(c[0], c[1], c[2])).Vertex();
    Bnd_Box vb;
    BRepBndLib::Add(v, vb);
    auto dist = [&](int g) { BRepExtrema_DistShapeShape d(v, faces[size_t(g)].face); return d.IsDone() && d.NbSolution() ? d.Value() : 1e300; };
    double own = dist(f - 1), best = own;
    for (int g = 0; g < nf; g++)
      if (g != f - 1 && boxes[size_t(g)].Distance(vb) <= best) best = std::min(best, dist(g));
    sampled++;
    agreed += own <= best + 1e-9 * diag;
  }
  double worst_area = 0, worst_center = 0, worst_corner = 0, worst_mid = 0, worst_sag = 0;
  int worst_area_face = 0;
  int64_t empty = 0;
  string empties;
  for (int f = 1; f <= nf; f++) {
    size_t k = size_t(f);
    if (!count[k]) { empty++; if (empty <= 10) empties += (empties.empty() ? "" : ", ") + std::to_string(f); continue; }
    double e = std::fabs(area[k] - faces[k - 1].area) / std::max(faces[k - 1].area, 1e-300);
    if (e > worst_area) worst_area = e, worst_area_face = f;
    V3 c = {moment[k][0] / area[k], moment[k][1] / area[k], moment[k][2] / area[k]};
    worst_center = std::max(worst_center, norm(sub(c, faces[k - 1].center)) / diag);
    worst_corner = std::max(worst_corner, corner_gap[k]);
    worst_mid = std::max(worst_mid, mid_gap[k]);
    worst_sag = std::max(worst_sag, sag[k]);
  }
  double total_area = 0, kernel_area = 0;
  for (auto v : area) total_area += v;
  for (auto &f : faces) kernel_area += f.area;
  double mean = 0;
  for (double l : lengths) mean += l;
  mean /= double(std::max<size_t>(1, lengths.size()));

  // What straightening alone would mend: the middles of each tetrahedron whose Jacobian isn't
  // positive at every node put halfway between their corners, again until none is left.
  auto least = [&](const std::array<int32_t, 10> &t) {
    V3 x[10];
    for (int k = 0; k < 10; k++) x[k] = m.nodes[size_t(t[size_t(k)])];
    double lo = 1e300;
    for (auto &l : at_nodes) lo = std::min(lo, det_at(x, l[0], l[1], l[2], l[3]));
    return lo;
  };
  static const int tips[6][2] = {{0, 1}, {1, 2}, {2, 0}, {0, 3}, {1, 3}, {2, 3}};
  vector<char> halfway(size_t(nn), 0);
  int64_t mended = 0, still_bad = 0;
  int rounds = 0;
  double mend_moved = 0;
  for (bool again = bad_nodes > 0; again; rounds++) {
    again = false;
    for (auto &t : m.tets) {
      if (least(t) > 0) continue;
      for (size_t k = 0; k < 6; k++) {
        size_t n = size_t(t[4 + k]);
        if (halfway[n]) continue;
        const V3 &a = m.nodes[size_t(t[size_t(tips[k][0])])], &b = m.nodes[size_t(t[size_t(tips[k][1])])];
        V3 half = {(a[0] + b[0]) / 2, (a[1] + b[1]) / 2, (a[2] + b[2]) / 2};
        mend_moved = std::max(mend_moved, norm(sub(half, m.nodes[n])));
        m.nodes[n] = half;
        halfway[n] = 1;
        mended++;
        again = true;
      }
    }
  }
  if (bad_nodes > 0) for (auto &t : m.tets) still_bad += least(t) <= 0;

  printf("{\"indices\": true, \"mended\": %lld, \"still_bad\": %lld, \"mend_rounds\": %d, ", (long long)mended, (long long)still_bad, rounds);
  json_num("mend_moved", mend_moved);
  printf("\"nodes\": %lld, \"tets\": %zu, \"tris\": %zu, \"faces\": %d, ", (long long)nn, m.tets.size(), m.tris.size(), nf);
  printf("\"torn\": %lld, \"crowded\": %lld, \"unlisted\": %lld, \"stray\": %lld, \"repeated\": %lld, \"mid_mismatch\": %lld, \"pieces\": %lld, \"orphans\": %lld, ",
         (long long)torn, (long long)crowded, (long long)unlisted, (long long)stray, (long long)repeated, (long long)mid_mismatch, (long long)pieces, (long long)orphans);
  json_num("volume", volume);
  json_num("volume_error", (volume - kernel_volume) / kernel_volume);
  json_num("straight_volume_error", (straight - kernel_volume) / kernel_volume);
  json_num("area_error", (total_area - kernel_area) / kernel_area);
  json_num("min_jacobian_ratio", worst_ratio);
  json_num("p1_jacobian_ratio", at(ratios, 0.01));
  json_num("min_gauss_ratio", worst_gauss);
  printf("\"bad_nodes\": %lld, \"bad_gauss\": %lld, \"bad_straight\": %lld, \"past40\": %lld, ", (long long)bad_nodes, (long long)bad_gauss, (long long)bad_straight, (long long)past40);
  json_num("min_dihedral", min_dihedral);
  json_num("p1_dihedral", at(mins, 0.01));
  json_num("max_dihedral", max_dihedral);
  printf("\"under5\": %lld, \"under10\": %lld, \"over170\": %lld, ", (long long)under5, (long long)under10, (long long)over170);
  json_num("min_shape", *std::min_element(shapes.begin(), shapes.end()));
  json_num("p1_shape", at(shapes, 0.01));
  json_num("mean_shape", std::accumulate(shapes.begin(), shapes.end(), 0.0) / double(shapes.size()));
  json_num("mean_edge", mean);
  json_num("max_edge", *std::max_element(lengths.begin(), lengths.end()));
  json_num("min_edge", *std::min_element(lengths.begin(), lengths.end()));
  json_num("diag", diag);
  printf("\"out_of_range\": %lld, \"empty_faces\": %lld, \"empties\": [%s], \"sampled\": %lld, \"agreed\": %lld, \"mids_checked\": %lld, \"mids_off\": %lld, \"worst_area_face\": %d, ",
         (long long)out_of_range, (long long)empty, empties.c_str(), (long long)sampled, (long long)agreed, (long long)mids_checked, (long long)mids_off, worst_area_face);
  json_num("worst_face_area_error", worst_area);
  json_num("worst_face_center_error", worst_center);
  json_num("corner_gap", worst_corner);
  json_num("mid_gap", worst_mid);
  json_num("mid_sag_if_straight", worst_sag);
  printf("\"face_tris\": [");
  for (int f = 1; f <= nf; f++) printf("%s%lld", f > 1 ? ", " : "", (long long)count[size_t(f)]);
  printf("]}\n");
}

static void bad(const string &dir) {
  // A box without its top: an open shell, as a solid.
  TopoDS_Shape box = BRepPrimAPI_MakeBox(40.0, 30.0, 20.0).Shape();
  {
    BRep_Builder b;
    TopoDS_Shell shell;
    b.MakeShell(shell);
    int i = 0;
    for (TopExp_Explorer e(box, TopAbs_FACE); e.More(); e.Next())
      if (++i != 6) b.Add(shell, e.Current());
    TopoDS_Solid solid;
    b.MakeSolid(solid);
    b.Add(solid, shell);
    save(solid, dir + "/bad_open.bin");
    save(shell, dir + "/bad_shell_only.bin");
  }
  save(box.Reversed(), dir + "/bad_inside_out.bin");
  // A prism whose bottom and top are a bow-tie: its sides cross.
  {
    auto polygon = [](vector<gp_Pnt> p) {
      BRepBuilderAPI_MakePolygon m;
      for (auto &q : p) m.Add(q);
      m.Close();
      return m.Wire();
    };
    gp_Pnt a(0, 0, 0), b(40, 0, 0), c(0, 30, 0), d(40, 30, 0), A(0, 0, 20), B(40, 0, 20), C(0, 30, 20), D(40, 30, 20);
    BRepBuilderAPI_Sewing sew(1e-6);
    vector<vector<gp_Pnt>> quads = {{a, b, c, d}, {A, B, C, D}, {a, b, B, A}, {b, c, C, B}, {c, d, D, C}, {d, a, A, D}};
    for (auto &q : quads) sew.Add(BRepBuilderAPI_MakeFace(polygon(q), true).Shape());
    sew.Perform();
    BRepBuilderAPI_MakeSolid solid;
    for (TopExp_Explorer e(sew.SewedShape(), TopAbs_SHELL); e.More(); e.Next()) solid.Add(TopoDS::Shell(e.Current()));
    if (solid.IsDone()) save(solid.Shape(), dir + "/bad_bowtie.bin");
  }
  // A solid whose shell holds two boxes that overlap.
  {
    BRep_Builder b;
    TopoDS_Shell shell;
    b.MakeShell(shell);
    for (TopExp_Explorer e(box, TopAbs_FACE); e.More(); e.Next()) b.Add(shell, e.Current());
    TopoDS_Shape other = BRepPrimAPI_MakeBox(gp_Pnt(20, 10, 5), 40.0, 30.0, 20.0).Shape();
    for (TopExp_Explorer e(other, TopAbs_FACE); e.More(); e.Next()) b.Add(shell, e.Current());
    TopoDS_Solid solid;
    b.MakeSolid(solid);
    b.Add(solid, shell);
    save(solid, dir + "/bad_overlapping.bin");
  }
  // Bytes that aren't a B-rep.
  { std::ofstream out(dir + "/bad_garbage.bin", std::ios::binary); for (int i = 0; i < 4096; i++) out.put(char(i * 37)); }
  { string b = bin_of(box); std::ofstream out(dir + "/bad_cut_short.bin", std::ios::binary); out.write(b.data(), std::streamsize(b.size() / 2)); }
}

// Two 60 x 40 x 8 plates in contact, a 9 mm clearance hole through both, and an M8 bolt with
// its nut in it (one solid, 0.5 mm clear of the holes, touching each plate on a ring from
// radius 4.5 to 6.5). Apart: a compound of the three as they are. Glued: OCCT's general fuse
// of them, their shared faces one face each, with each result face's bodies and faces by its
// history. Ring: the upper plate, its top face split by the head's circle.
static void joint(const string &dir) {
  auto turned = [](double r, double z, double h) { return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, z), gp::DZ()), r, h).Shape(); };
  auto plate = [&](double z) {
    return BRepAlgoAPI_Cut(BRepPrimAPI_MakeBox(gp_Pnt(-30, -20, z), 60.0, 40.0, 8.0).Shape(), turned(4.5, z - 1, 10)).Shape();
  };
  auto solid = [](const TopoDS_Shape &s) { TopExp_Explorer e(s, TopAbs_SOLID); return e.Current(); };
  vector<TopoDS_Shape> body = {solid(plate(0)), solid(plate(8)),
                               solid(BRepAlgoAPI_Fuse(BRepAlgoAPI_Fuse(turned(4, -6.5, 22.5), turned(6.5, 16, 5)).Shape(), turned(6.5, -6.5, 6.5)).Shape())};
  const char *name[3] = {"/joint_a.bin", "/joint_b.bin", "/joint_bolt.bin"};
  BRep_Builder b;
  TopoDS_Compound apart;
  b.MakeCompound(apart);
  BOPAlgo_Builder glue;
  for (size_t i = 0; i < 3; i++) {
    save(body[i], dir + name[i]);
    b.Add(apart, body[i]);
    glue.AddArgument(body[i]);
  }
  save(apart, dir + "/joint_apart.bin");
  glue.Perform();
  if (glue.HasErrors()) throw Standard_Failure("the general fuse failed");
  save(glue.Shape(), dir + "/joint_glued.bin");
  TopTools_IndexedMapOfShape result, solids;
  TopExp::MapShapes(glue.Shape(), TopAbs_FACE, result);
  TopExp::MapShapes(glue.Shape(), TopAbs_SOLID, solids);
  printf("{\"glued_solids\": %d, \"glued_faces\": %d, \"from\": [", solids.Extent(), result.Extent());
  bool first = true;
  for (size_t i = 0; i < 3; i++) {
    TopTools_IndexedMapOfShape own;
    TopExp::MapShapes(body[i], TopAbs_FACE, own);
    for (int f = 1; f <= own.Extent(); f++) {
      TopTools_ListOfShape now = glue.Modified(own(f));
      if (now.IsEmpty()) now.Append(own(f));
      for (TopTools_ListIteratorOfListOfShape it(now); it.More(); it.Next(), first = false)
        printf("%s[%zu, %d, %d]", first ? "" : ", ", i + 1, f, result.FindIndex(it.Value()));
    }
  }
  BRepAlgoAPI_Splitter split;
  TopTools_ListOfShape what, by;
  what.Append(body[1]);
  by.Append(BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(gp_Pnt(0, 0, 16), gp::DZ()), 6.5)).Shape());
  split.SetArguments(what);
  split.SetTools(by);
  split.Build();
  TopoDS_Shape ring = solid(split.Shape());
  save(ring, dir + "/joint_ring.bin");
  TopTools_IndexedMapOfShape own, ringed;
  TopExp::MapShapes(body[1], TopAbs_FACE, own);
  TopExp::MapShapes(ring, TopAbs_FACE, ringed);
  printf("], \"ring_from\": [");
  first = true;
  for (int f = 1; f <= own.Extent(); f++) {
    TopTools_ListOfShape now = split.Modified(own(f));
    if (now.IsEmpty()) now.Append(own(f));
    for (TopTools_ListIteratorOfListOfShape it(now); it.More(); it.Next(), first = false) printf("%s[%d, %d]", first ? "" : ", ", f, ringed.FindIndex(it.Value()));
  }
  printf("]}\n");
}

// The pieces of the solid's edges a mesher gave (three nodes and the edge's number each),
// against the solid's own edges and the mesh's facets.
static void pieces(const TopoDS_Shape &shape, const Mesh &m, const string &path, bool swap) {
  std::ifstream in(path, std::ios::binary);
  int64_t n = 0;
  in.read(reinterpret_cast<char *>(&n), 8);
  vector<std::array<int32_t, 4>> given(size_t(std::max<int64_t>(n, 0)));
  in.read(reinterpret_cast<char *>(given.data()), n * 16);
  if (!in) throw Standard_Failure("edge pieces cut short");
  if (swap) for (auto &p : given) p[3] = p[3] == 1 ? 2 : p[3] == 2 ? 1 : p[3];
  TopTools_IndexedMapOfShape edges, faces;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  TopExp::MapShapes(shape, TopAbs_FACE, faces);
  TopTools_IndexedDataMapOfShapeListOfShape owners;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, owners);
  using Ends = std::pair<int32_t, int32_t>;
  auto ends_of = [](int32_t a, int32_t b) { return Ends(std::min(a, b), std::max(a, b)); };
  std::map<Ends, vector<Ends>> sides; // a facet's side: each facet's face, and its middle there
  for (size_t i = 0; i < m.tris.size(); i++)
    for (size_t k = 0; k < 3; k++) sides[ends_of(m.tris[i][k], m.tris[i][(k + 1) % 3])].push_back({m.face[i], m.tris[i][k + 3]});
  std::set<std::pair<Ends, int32_t>> once;
  std::set<Ends> covered;
  vector<int64_t> count(size_t(edges.Extent()) + 1, 0);
  vector<double> length(size_t(edges.Extent()) + 1, 0);
  int64_t doubled = 0, out_of_range = 0, off_facets = 0, other_middle = 0, other_faces = 0, on_degenerate = 0;
  double end_gap = 0, middle_gap = 0;
  ShapeAnalysis_Curve near;
  for (auto &p : given) {
    Ends e = ends_of(p[0], p[1]);
    if (!once.insert({e, p[3]}).second) { doubled++; continue; }
    covered.insert(e);
    if (p[3] < 1 || p[3] > edges.Extent()) { out_of_range++; continue; }
    TopoDS_Edge edge = TopoDS::Edge(edges(p[3]));
    count[size_t(p[3])]++;
    if (BRep_Tool::Degenerated(edge)) { on_degenerate++; continue; }
    auto here = sides.find(e);
    if (here == sides.end()) { off_facets++; continue; }
    std::set<int32_t> facets_on, joined;
    for (auto &f : here->second) { facets_on.insert(f.first); other_middle += f.second != p[2]; }
    if (const TopTools_ListOfShape *list = owners.Seek(edges(p[3])))
      for (TopTools_ListIteratorOfListOfShape it(*list); it.More(); it.Next()) joined.insert(faces.FindIndex(it.Value()));
    other_faces += facets_on != joined;
    BRepAdaptor_Curve curve(edge);
    for (size_t k = 0; k < 3; k++) {
      const V3 &x = m.nodes[size_t(p[k])];
      gp_Pnt on;
      double at_parameter = 0;
      double gap = near.Project(curve, gp_Pnt(x[0], x[1], x[2]), 1e-9, on, at_parameter);
      (k < 2 ? end_gap : middle_gap) = std::max(k < 2 ? end_gap : middle_gap, gap);
    }
    const V3 &a = m.nodes[size_t(p[0])], &b = m.nodes[size_t(p[1])], &c = m.nodes[size_t(p[2])];
    length[size_t(p[3])] += norm({c[0] - a[0], c[1] - a[1], c[2] - a[2]}) + norm({b[0] - c[0], b[1] - c[1], b[2] - c[2]});
  }
  // Where two facets that share a side are on different faces, a piece must lie.
  int64_t between = 0, uncovered = 0;
  for (auto &s : sides) {
    bool differ = false;
    for (auto &f : s.second) differ |= f.first != s.second[0].first;
    between += differ;
    uncovered += differ && !covered.count(s.first);
  }
  int64_t real = 0, without = 0;
  double worst_length = 0;
  for (int e = 1; e <= edges.Extent(); e++) {
    if (BRep_Tool::Degenerated(TopoDS::Edge(edges(e)))) continue;
    real++;
    without += !count[size_t(e)];
    GProp_GProps g;
    BRepGProp::LinearProperties(edges(e), g);
    if (count[size_t(e)] && g.Mass() > 0) worst_length = std::max(worst_length, std::fabs(length[size_t(e)] / g.Mass() - 1));
  }
  printf("{\"pieces\": %zu, \"edges\": %lld, \"degenerate\": %lld, \"doubled\": %lld, \"out_of_range\": %lld, \"on_degenerate\": %lld, \"off_facets\": %lld, \"other_middle\": %lld, \"other_faces\": %lld, "
         "\"between_faces\": %lld, \"uncovered\": %lld, \"edges_without\": %lld, \"end_gap\": %.9g, \"middle_gap\": %.9g, \"worst_length_error\": %.9g}\n",
         given.size(), (long long)real, (long long)(edges.Extent() - real), (long long)doubled, (long long)out_of_range, (long long)on_degenerate, (long long)off_facets, (long long)other_middle,
         (long long)other_faces, (long long)between, (long long)uncovered, (long long)without, end_gap, middle_gap, worst_length);
}

// A copy whose closed faces (a cylinder's wall, a whole torus) are cut in two along each closed
// way, and which of the given solid's faces each of the copy's is a piece of.
static void split_closed(const string &in, const string &out) {
  TopoDS_Shape shape = load(in);
  ShapeUpgrade_ShapeDivideClosed tool(shape);
  tool.SetNbSplitPoints(1);
  tool.Perform();
  TopoDS_Shape result = tool.Result();
  if (result.IsNull()) result = shape;
  Handle(ShapeBuild_ReShape) context = tool.GetContext();
  TopTools_IndexedMapOfShape own, now, own_edges, now_edges;
  TopExp::MapShapes(shape, TopAbs_FACE, own);
  TopExp::MapShapes(result, TopAbs_FACE, now);
  TopExp::MapShapes(shape, TopAbs_EDGE, own_edges);
  TopExp::MapShapes(result, TopAbs_EDGE, now_edges);
  vector<int> from(size_t(now.Extent()), 0), edge_from(size_t(now_edges.Extent()), 0); // 0: a cut inside a face
  for (int f = 1; f <= own_edges.Extent(); f++) {
    TopoDS_Shape kept = context.IsNull() ? own_edges(f) : context->Apply(own_edges(f));
    for (TopExp_Explorer e(kept, TopAbs_EDGE); e.More(); e.Next())
      if (int g = now_edges.FindIndex(e.Current())) edge_from[size_t(g - 1)] = f;
  }
  for (int f = 1; f <= own.Extent(); f++) {
    TopoDS_Shape pieces = context.IsNull() ? own(f) : context->Apply(own(f));
    for (TopExp_Explorer e(pieces, TopAbs_FACE); e.More(); e.Next())
      if (int g = now.FindIndex(e.Current())) from[size_t(g - 1)] = f;
  }
  // A piece the tool's record doesn't reach: the face a point inside it lies on.
  int unrecorded = 0;
  Handle(IntTools_Context) inside = new IntTools_Context();
  for (int g = 1; g <= now.Extent(); g++) {
    if (from[size_t(g - 1)]) continue;
    unrecorded++;
    gp_Pnt p;
    gp_Pnt2d uv;
    if (BOPTools_AlgoTools3D::PointInFace(TopoDS::Face(now(g)), p, uv, inside)) continue;
    TopoDS_Vertex v = BRepBuilderAPI_MakeVertex(p).Vertex();
    double best = 1e-6;
    for (int f = 1; f <= own.Extent(); f++) {
      BRepExtrema_DistShapeShape d(v, own(f));
      if (d.IsDone() && d.NbSolution() && d.Value() < best) { best = d.Value(); from[size_t(g - 1)] = f; }
    }
  }
  save(result, out);
  printf("{\"valid\": %s, \"unrecorded\": %d, \"faces\": [%d, %d], \"from\": [", BRepCheck_Analyzer(result).IsValid() ? "true" : "false", unrecorded, own.Extent(), now.Extent());
  for (size_t i = 0; i < from.size(); i++) printf("%s%d", i ? ", " : "", from[i]);
  printf("], \"edge_from\": [");
  for (size_t i = 0; i < edge_from.size(); i++) printf("%s%d", i ? ", " : "", edge_from[i]);
  printf("]}\n");
}

int main(int argc, char **argv) {
  Message::DefaultMessenger()->ChangePrinters().Clear();
  vector<string> a(argv + 1, argv + argc);
  try {
    if (a.size() == 4 && a[0] == "step") {
      TopoDS_Shape shape = load(a[1]);
      TopTools_IndexedMapOfShape solids;
      TopExp::MapShapes(shape, TopAbs_SOLID, solids);
      for (int i = 1; i <= solids.Extent(); i++) save(solids(i), a[2] + "/" + a[3] + (solids.Extent() > 1 ? ".s" + std::to_string(i) : "") + ".bin");
      printf("%s: %d solids\n", a[3].c_str(), solids.Extent());
    } else if (a.size() == 2 && a[0] == "facts") facts(load(a[1]));
    else if (a.size() == 3 && a[0] == "convert") save(load(a[1]), a[2]);
    else if (a.size() == 3 && a[0] == "trip") trip(a[1], a[2]);
    else if (a.size() >= 3 && a[0] == "check") check(load(a[1]), read_mesh(a[2]), a.size() > 3);
    else if (a.size() >= 4 && a[0] == "pieces") pieces(load(a[1]), read_mesh(a[2]), a[3], a.size() > 4);
    else if (a.size() == 3 && a[0] == "split") split_closed(a[1], a[2]);
    else if (a.size() == 2 && a[0] == "bad") bad(a[1]);
    else if (a.size() == 2 && a[0] == "joint") joint(a[1]);
    else { fprintf(stderr, "usage\n"); return 2; }
  } catch (const Standard_Failure &e) {
    fprintf(stderr, "meshkit: %s: %s\n", e.DynamicType()->Name(), e.GetMessageString());
    return 1;
  } catch (const std::exception &e) {
    fprintf(stderr, "meshkit: %s\n", e.what());
    return 1;
  }
  return 0;
}
