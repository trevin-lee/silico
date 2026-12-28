// Temporary, on a branch that's never merged: a tube cut by a slanted rod, at the fuzzy value
// Silico gives every boolean and at others, each result measured against its volume by
// integration and each piece of each face held against where the solids are.
//
//   slant tcl OUT            OCCT's own bugs/modalg_7/bug24905, by its script's steps: the
//                            booleans, their fuzzy value swept, and what the intersection made
//   slant cases FILE K N MODES   every Nth case from the Kth, a JSON line each
//   slant show FILE LINE s|0     what one case's intersection made (LINE from 1)
//   slant sweep FILE LINE        that case's cut and common as the fuzzy value goes up
//   slant real FILE...           each part (an OCCT B-rep) cut by a rod along each axis: the
//                                check of its pieces, and what it costs
//   slant write FILE LINE DIR    that case's two solids, bit for bit, for FreeCAD
//   slant judge N DIR...     each flagged boolean's inputs and result, as the kernel wrote
//                            them: the volume the inputs share, and where the result isn't
//                            what the operation says, by an N-sided grid of points
//   slant lines N DIR...     the same judged by lines: N along each axis through the box the
//                            inputs share, and N through the box round them, each asked how
//                            much of it is in the inputs' solids and in the result's
//
// A case is a tube along z from 0 to h (radii a < b), its seam `seam` degrees round from x,
// and a rod of radius r and length L about the line through (0, off, at) leaning `lean`
// degrees from z towards x, its seam `rodseam` degrees round from the lean's plane. Both are
// prisms of circles, as Silico's pads and pockets make them.

#include "silico-kernel/cpp/boolean.h"
#include "pieces.h"

#include <BOPAlgo_BOP.hxx>
#include <BOPAlgo_Builder.hxx>
#include <BOPAlgo_PaveFiller.hxx>
#include <BOPDS_Curve.hxx>
#include <BOPDS_DS.hxx>
#include <BOPDS_FaceInfo.hxx>
#include <BOPDS_Interf.hxx>
#include <BOPDS_PaveBlock.hxx>
#include <BOPTools_AlgoTools3D.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BinTools.hxx>
#include <Bnd_Box.hxx>
#include <ElCLib.hxx>
#include <Geom2d_Curve.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <IntCurvesFace_ShapeIntersector.hxx>
#include <IntTools_Context.hxx>
#include <IntTools_Curve.hxx>
#include <Message_Alert.hxx>
#include <Message_Report.hxx>
#include <OSD.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopTools_ListOfShape.hxx>
#include <TopTools_MapOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <iostream>
#include <memory>
#include <sstream>
#include <string>
#include <vector>

namespace {

double now() {
  return std::chrono::duration<double>(std::chrono::steady_clock::now().time_since_epoch())
      .count();
}

// A hollow or full cylinder, in closed form: where a point is against it needs no OCCT.
struct Round {
  gp_Pnt origin;
  gp_Dir axis;
  double inner, outer, low, high;
  // How far inside it a point is; below 0 outside.
  double inside(const gp_Pnt &p) const {
    const gp_Vec v(origin, p);
    const double t = v.Dot(gp_Vec(axis));
    const double rho = (v - gp_Vec(axis) * t).Magnitude();
    double m = std::min(std::min(t - low, high - t), outer - rho);
    return inner > 0 ? std::min(m, rho - inner) : m;
  }
  void turn(const gp_Trsf &t) {
    origin.Transform(t);
    axis.Transform(t);
  }
};

TopoDS_Wire circle(const gp_Ax2 &frame, double radius) {
  const TopoDS_Edge e = BRepBuilderAPI_MakeEdge(gp_Circ(frame, radius));
  return BRepBuilderAPI_MakeWire(e).Wire();
}

// The ring or disc on `frame`, `from` along its normal, swept to `to`.
TopoDS_Shape swept(const gp_Ax2 &frame, double inner, double outer, double from, double to) {
  const gp_Vec n(frame.Direction());
  const gp_Ax2 at = frame.Translated(n * from);
  BRepBuilderAPI_MakeFace face(gp_Pln(gp_Ax3(at)), circle(at, outer));
  if (inner > 0) {
    face.Add(TopoDS::Wire(circle(at, inner).Reversed()));
  }
  return BRepPrimAPI_MakePrism(face.Face(), n * (to - from)).Shape();
}

struct Pair {
  TopoDS_Shape shape[2];
  Round round[2];
};

struct Case {
  std::string tag;
  double b, a, h, r, off, lean, at, L, seam, rodseam, overlap;
};

Pair make(const Case &c) {
  const double rad = M_PI / 180;
  Pair p;
  gp_Ax2 tube(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0));
  tube.Rotate(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), c.seam * rad);
  p.shape[0] = swept(tube, c.a, c.b, 0, c.h);
  p.round[0] = {gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), c.a, c.b, 0, c.h};
  const gp_Dir u(std::sin(c.lean * rad), 0, std::cos(c.lean * rad));
  const gp_Dir x(std::cos(c.lean * rad), 0, -std::sin(c.lean * rad));
  const gp_Pnt o(0, c.off, c.at);
  gp_Ax2 rod(o, u, x);
  rod.Rotate(gp_Ax1(o, u), c.rodseam * rad);
  p.shape[1] = swept(rod, 0, c.r, -c.L / 2, c.L / 2);
  p.round[1] = {o, u, 0, c.r, -c.L / 2, c.L / 2};
  return p;
}

// bug24905.tcl's p1 and p2, by its steps.
Pair tcl() {
  const double rad = M_PI / 180;
  Pair p;
  // circle c1 0 0 0 0 -1 0 75: DRAW's circle takes the axes gp_Ax2 picks for the normal.
  p.shape[0] = swept(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, -1, 0)), 65, 75, 0, -1000);
  p.round[0] = {gp_Pnt(0, 0, 0), gp_Dir(0, -1, 0), 65, 75, -1000, 0};
  p.shape[1] = swept(gp_Ax2(gp_Pnt(50, 500, -2000), gp_Dir(0, 0, 1)), 0, 50, 0, 4000);
  p.round[1] = {gp_Pnt(50, 500, -2000), gp_Dir(0, 0, 1), 0, 50, 0, 4000};
  auto turn = [&](int i, const gp_Ax1 &axis, double degrees) {
    gp_Trsf t;
    t.SetRotation(axis, degrees * rad);
    p.shape[i] = BRepBuilderAPI_Transform(p.shape[i], t, Standard_False).Shape();
    p.round[i].turn(t);
  };
  const gp_Ax1 z(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
  turn(0, z, 180);
  turn(1, gp_Ax1(gp_Pnt(0, 500, 0), gp_Dir(1, 0, 0)), -77);
  turn(1, z, 180);
  return p;
}

double fuzzy_of(const Pair &p) {
  Bnd_Box box;
  BRepBndLib::Add(p.shape[0], box, false);
  BRepBndLib::Add(p.shape[1], box, false);
  return silico_boolean::BooleanFuzzy * std::sqrt(box.SquareExtent()) * Precision::Confusion();
}

// 1e-6 of the diagonal of the box both parts' boxes share.
double tight_of(const Pair &p) {
  double l[2][3], h[2][3];
  for (int i = 0; i < 2; ++i) {
    Bnd_Box box;
    BRepBndLib::Add(p.shape[i], box, false);
    box.Get(l[i][0], l[i][1], l[i][2], h[i][0], h[i][1], h[i][2]);
  }
  double d = 0;
  for (int k = 0; k < 3; ++k) {
    const double w = std::max(0.0, std::min(h[0][k], h[1][k]) - std::max(l[0][k], l[1][k]));
    d += w * w;
  }
  return silico_boolean::BooleanFuzzy * std::sqrt(d) * Precision::Confusion();
}

int count(const TopoDS_Shape &s, TopAbs_ShapeEnum t) {
  TopTools_IndexedMapOfShape m;
  if (!s.IsNull()) {
    TopExp::MapShapes(s, t, m);
  }
  return m.Extent();
}

double volume_of(const TopoDS_Shape &s) {
  GProp_GProps v;
  BRepGProp::VolumeProperties(s, v, 1e-9);
  return v.Mass();
}

double area_of(const TopoDS_Shape &s) {
  GProp_GProps a;
  BRepGProp::SurfaceProperties(s, a, 1e-9);
  return a.Mass();
}

// Of the face's points on a grid of its parameters, how many are in the other solid and how
// many out of it, those within `skin` of its surface left out.
std::pair<int, int> where(const TopoDS_Face &f, const Round &other, int n, double skin) {
  double u0, u1, v0, v1;
  BRepTools::UVBounds(f, u0, u1, v0, v1);
  const BRepAdaptor_Surface s(f);
  const BRepTopAdaptor_FClass2d inside(f, 1e-9);
  int in = 0, out = 0;
  for (int i = 0; i < n; ++i) {
    for (int j = 0; j < n; ++j) {
      const gp_Pnt2d q(u0 + (u1 - u0) * (i + 0.5) / n, v0 + (v1 - v0) * (j + 0.5) / n);
      if (inside.Perform(q) != TopAbs_IN) {
        continue;
      }
      const double m = other.inside(s.Value(q.X(), q.Y()));
      if (std::abs(m) <= skin) {
        continue;
      }
      ++(m > 0 ? in : out);
    }
  }
  return {in, out};
}

std::string warnings_of(const Handle(Message_Report) &report) {
  std::string all;
  for (const Handle(Message_Alert) &a : report->GetAlerts(Message_Warning)) {
    all += (all.empty() ? "" : ",") + std::string(a->GetMessageKey());
  }
  return all;
}

// The checks a boolean could make of itself, on one result (`cut` or common) of A and B: a
// point inside each piece of each face it split, held against the other solid. `points` of
// one point a face; how many said the piece is on the wrong side, and how many couldn't tell.
struct Checked {
  int faces = 0, wrong = 0, unsure = 0;
  double seconds = 0;
};

Checked point_check(BRepAlgoAPI_BooleanOperation &maker, const Pair &p, bool cut, double f) {
  Checked c;
  const double t = now();
  Handle(IntTools_Context) ctx = new IntTools_Context;
  TopTools_IndexedMapOfShape result;
  TopExp::MapShapes(maker.Shape(), TopAbs_FACE, result);
  for (int i = 0; i < 2; ++i) {
    const TopoDS_Solid other =
        TopoDS::Solid(TopExp_Explorer(p.shape[1 - i], TopAbs_SOLID).Current());
    for (TopExp_Explorer e(p.shape[i], TopAbs_FACE); e.More(); e.Next()) {
      for (const TopoDS_Shape &piece : maker.Modified(e.Current())) {
        if (!result.Contains(piece)) {
          continue;
        }
        ++c.faces;
        gp_Pnt at;
        gp_Pnt2d uv;
        if (BOPTools_AlgoTools3D::PointInFace(TopoDS::Face(piece), at, uv, ctx) != 0) {
          ++c.unsure;
          continue;
        }
        BRepClass3d_SolidClassifier &k = ctx->SolidClassifier(other);
        k.Perform(at, f + 1e-7);
        const TopAbs_State want = cut && i == 0 ? TopAbs_OUT : TopAbs_IN;
        if (k.State() == TopAbs_ON) {
          ++c.unsure;
        } else if (k.State() != want) {
          ++c.wrong;
        }
      }
    }
  }
  c.seconds = now() - t;
  return c;
}

// How far the pieces of a solid's faces are, in area, from the faces they're pieces of: each
// face's own difference, added up without its sign.
double area_defect(const BOPAlgo_Builder &builder, const TopoDS_Shape &s) {
  double d = 0;
  for (TopExp_Explorer e(s, TopAbs_FACE); e.More(); e.Next()) {
    const TopTools_ListOfShape *pieces = builder.Images().Seek(e.Current());
    if (pieces == nullptr) {
      continue;
    }
    double a = 0;
    TopTools_MapOfShape seen;
    for (const TopoDS_Shape &piece : *pieces) {
      if (seen.Add(piece)) {
        a += area_of(piece);
      }
    }
    d += std::abs(a - area_of(e.Current()));
  }
  return d;
}

std::unique_ptr<BRepAlgoAPI_BooleanOperation> build(char op, const Pair &p, double f) {
  std::unique_ptr<BRepAlgoAPI_BooleanOperation> m;
  if (op == 'f') {
    m = std::make_unique<BRepAlgoAPI_Fuse>();
  } else if (op == 'k') {
    m = std::make_unique<BRepAlgoAPI_Cut>();
  } else {
    m = std::make_unique<BRepAlgoAPI_Common>();
  }
  TopTools_ListOfShape a, t;
  a.Append(p.shape[0]);
  t.Append(p.shape[1]);
  silico_boolean::set_up(*m, a, t);
  if (f >= 0) {
    m->SetFuzzyValue(f);
  }
  m->Build();
  return m;
}

// `op`'s result as a JSON object's text, checked every way.
std::string result_of(char op, const Pair &p, double f, double want, double base) {
  std::ostringstream o;
  o.precision(12);
  try {
    OCC_CATCH_SIGNALS
    double t = now();
    auto m = build(op, p, f);
    const double took = now() - t;
    if (m->HasErrors() || !m->IsDone()) {
      std::ostringstream why;
      m->DumpErrors(why);
      std::string w = why.str();
      std::replace(w.begin(), w.end(), '\n', ' ');
      std::replace(w.begin(), w.end(), '"', '\'');
      return "{\"error\":\"" + w + "\"}";
    }
    const TopoDS_Shape s = m->Shape();
    t = now();
    const double v = volume_of(s);
    const double measured = now() - t;
    t = now();
    const bool valid = BRepCheck_Analyzer(s).IsValid();
    const double checked = now() - t;
    o << "{\"v\":" << v << ",\"off\":" << (v - want) << ",\"rel\":" << (v / want - 1)
      << ",\"valid\":" << (valid ? "true" : "false") << ",\"solids\":" << count(s, TopAbs_SOLID)
      << ",\"faces\":" << count(s, TopAbs_FACE) << ",\"edges\":" << count(s, TopAbs_EDGE)
      << ",\"vertices\":" << count(s, TopAbs_VERTEX) << ",\"warn\":\""
      << warnings_of(m->GetReport()) << "\",\"t\":" << took << ",\"t_measure\":" << measured
      << ",\"t_check\":" << checked;
    if (op != 'f') {
      const Checked c = point_check(*m, p, op == 'k', std::max(f, 0.0));
      o << ",\"points\":" << c.faces << ",\"points_wrong\":" << c.wrong
        << ",\"points_unsure\":" << c.unsure << ",\"t_points\":" << c.seconds;
    }
    const probe::Pieces whole = probe::check_pieces(*m, p.shape[0], p.shape[1], op);
    o << ",\"pieces\":" << whole.pieces << ",\"pieces_wrong\":" << whole.wrong
      << ",\"pieces_unsure\":" << whole.unsure << ",\"t_whole\":" << whole.seconds;
    if (op == 'k') {
      t = now();
      const double da = area_defect(*m->Builder(), p.shape[0]);
      const double db = area_defect(*m->Builder(), p.shape[1]);
      o << ",\"area_a\":" << da << ",\"area_b\":" << db << ",\"t_area\":" << (now() - t);
    }
    (void)base;
    o << "}";
    return o.str();
  } catch (const Standard_Failure &e) {
    return std::string("{\"error\":\"") + e.DynamicType()->Name() + "\"}";
  } catch (const std::exception &e) {
    return std::string("{\"error\":\"std\"}");
  }
}

const char *names[2] = {"tube", "rod"};

std::string face_name(const Pair &p, const TopoDS_Shape &f) {
  for (int i = 0; i < 2; ++i) {
    int n = 0;
    for (TopExp_Explorer e(p.shape[i], TopAbs_FACE); e.More(); e.Next(), ++n) {
      if (e.Current().IsSame(f)) {
        const BRepAdaptor_Surface s(TopoDS::Face(f));
        std::ostringstream o;
        o << names[i] << "." << n
          << (s.GetType() == GeomAbs_Cylinder
                  ? " wall r" + std::to_string(int(std::lround(s.Cylinder().Radius())))
                  : std::string(" end"));
        return o.str();
      }
    }
  }
  return "?";
}

std::string edge_name(const Pair &p, const TopoDS_Shape &x) {
  for (int i = 0; i < 2; ++i) {
    for (TopExp_Explorer f(p.shape[i], TopAbs_FACE); f.More(); f.Next()) {
      for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
        if (e.Current().IsSame(x)) {
          const TopoDS_Edge edge = TopoDS::Edge(x);
          const bool seam = BRep_Tool::IsClosed(edge, TopoDS::Face(f.Current()));
          return std::string(seam ? "seam of " : "edge of ") + face_name(p, f.Current());
        }
      }
    }
  }
  return "?";
}

void point(const gp_Pnt &q) { std::printf("(%.5f, %.5f, %.5f)", q.X(), q.Y(), q.Z()); }

void show_piece(const Pair &p, int side, const TopoDS_Face &piece, const char *indent) {
  const auto [in, out] = where(piece, p.round[1 - side], 160, 0.05);
  double u0, u1, v0, v1;
  BRepTools::UVBounds(piece, u0, u1, v0, v1);
  std::printf("%sarea %.3f, u %.6f..%.6f v %.4f..%.4f, wires %d, edges %d, grid points in the "
              "other solid %d, out %d%s\n",
              indent, area_of(piece), u0, u1, v0, v1, count(piece, TopAbs_WIRE),
              count(piece, TopAbs_EDGE), in, out,
              in > 0 && out > 0 ? "  <== ON BOTH SIDES" : "");
}

// The edges a face is bounded by, as they run on it.
void show_edges(const TopoDS_Face &piece) {
  for (TopExp_Explorer w(piece, TopAbs_WIRE); w.More(); w.Next()) {
    std::printf("      a wire:\n");
    for (TopExp_Explorer e(w.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge edge = TopoDS::Edge(e.Current());
      double a, b;
      const Handle(Geom2d_Curve) c = BRep_Tool::CurveOnSurface(edge, piece, a, b);
      std::printf("        %s tol %.3g length %.4f", edge.Orientation() == TopAbs_FORWARD ? "+" : "-",
                  BRep_Tool::Tolerance(edge),
                  BRep_Tool::Degenerated(edge) ? 0.0
                                               : GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(edge)));
      if (!c.IsNull()) {
        const gp_Pnt2d p = c->Value(a), m = c->Value((a + b) / 2), q = c->Value(b);
        std::printf(" on the face (%.7f, %.4f) (%.7f, %.4f) (%.7f, %.4f)", p.X(), p.Y(), m.X(),
                    m.Y(), q.X(), q.Y());
      }
      std::printf("%s\n", BRep_Tool::IsClosed(edge, piece) ? " seam" : "");
    }
  }
}

// Everything the intersection made, and which piece of which face is where.
void dump(const Pair &p, double f) {
  std::printf("\n=== the intersection at a fuzzy value of %g\n", f);
  BOPAlgo_PaveFiller filler;
  TopTools_ListOfShape all;
  all.Append(p.shape[0]);
  all.Append(p.shape[1]);
  filler.SetArguments(all);
  filler.SetFuzzyValue(f);
  filler.SetNonDestructive(true);
  filler.SetRunParallel(false);
  filler.Perform();
  std::printf("filler's warnings: %s\n", warnings_of(filler.GetReport()).c_str());
  BOPDS_DS &ds = *filler.PDS();
  auto vertex = [&](int i) {
    const TopoDS_Vertex v = TopoDS::Vertex(ds.Shape(i));
    std::printf("v%d ", i);
    point(BRep_Tool::Pnt(v));
    std::printf(" tol %.3g", BRep_Tool::Tolerance(v));
  };
  auto name = [&](int i) {
    const TopoDS_Shape s = ds.Shape(i);
    return s.ShapeType() == TopAbs_FACE   ? face_name(p, s)
           : s.ShapeType() == TopAbs_EDGE ? edge_name(p, s)
                                          : std::string("vertex");
  };
  std::printf("-- edge/edge\n");
  for (int i = 0; i < ds.InterfEE().Length(); ++i) {
    const BOPDS_InterfEE &x = ds.InterfEE()(i);
    int a, b;
    x.Indices(a, b);
    std::printf("  %s x %s: ", name(a).c_str(), name(b).c_str());
    x.HasIndexNew() ? vertex(x.IndexNew()) : void(std::printf("no vertex"));
    std::printf("\n");
  }
  std::printf("-- edge/face\n");
  for (int i = 0; i < ds.InterfEF().Length(); ++i) {
    const BOPDS_InterfEF &x = ds.InterfEF()(i);
    int a, b;
    x.Indices(a, b);
    std::printf("  %s x %s: ", name(a).c_str(), name(b).c_str());
    x.HasIndexNew() ? vertex(x.IndexNew()) : void(std::printf("no vertex (an edge in the face)"));
    std::printf("\n");
  }
  std::printf("-- vertex/face %d, vertex/edge %d, vertex/vertex %d\n", ds.InterfVF().Length(),
              ds.InterfVE().Length(), ds.InterfVV().Length());
  std::printf("-- face/face\n");
  for (int i = 0; i < ds.InterfFF().Length(); ++i) {
    BOPDS_InterfFF &x = ds.InterfFF()(i);
    int a, b;
    x.Indices(a, b);
    const BOPDS_VectorOfCurve &curves = x.Curves();
    if (curves.Length() == 0 && x.Points().Length() == 0) {
      continue;
    }
    std::printf("  %s x %s: %d curves, %d points%s\n", name(a).c_str(), name(b).c_str(),
                curves.Length(), x.Points().Length(), x.TangentFaces() ? ", tangent" : "");
    for (int c = 0; c < curves.Length(); ++c) {
      const BOPDS_Curve &curve = curves(c);
      const IntTools_Curve &ic = curve.Curve();
      double t0 = 0, t1 = 0;
      gp_Pnt q0, q1;
      if (!ic.Curve().IsNull() && ic.Bounds(t0, t1, q0, q1)) {
        std::printf("    curve %d type %d tol %.3g tangential %.3g from ", c, int(ic.Type()),
                    curve.Tolerance(), curve.TangentialTolerance());
        point(q0);
        std::printf(" to ");
        point(q1);
      } else {
        std::printf("    curve %d type %d unbounded", c, int(ic.Type()));
      }
      std::printf(", %d blocks\n", curve.PaveBlocks().Extent());
      for (const Handle(BOPDS_PaveBlock) &pb : curve.PaveBlocks()) {
        int v1, v2, e = -1;
        pb->Indices(v1, v2);
        std::printf("      ");
        vertex(v1);
        std::printf(" -> ");
        vertex(v2);
        const bool made = pb->HasEdge(e);
        const Handle(BOPDS_PaveBlock) real = ds.RealPaveBlock(pb);
        int re = -1;
        real->HasEdge(re);
        if (made && e >= 0) {
          const TopoDS_Edge edge = TopoDS::Edge(ds.Shape(e));
          BRepAdaptor_Curve ac(edge);
          std::printf(" edge %d (real %d) length %.4f tol %.3g mid ", e, re,
                      GCPnts_AbscissaPoint::Length(ac), BRep_Tool::Tolerance(edge));
          point(ac.Value((ac.FirstParameter() + ac.LastParameter()) / 2));
        } else {
          std::printf(" NO EDGE");
        }
        std::printf("\n");
      }
    }
  }
  std::printf("-- each face's section edges\n");
  for (int i = 0; i < ds.NbSourceShapes(); ++i) {
    if (ds.Shape(i).ShapeType() == TopAbs_FACE && ds.HasFaceInfo(i)) {
      const BOPDS_FaceInfo &fi = ds.FaceInfo(i);
      std::printf("  %s: section %d, in %d, on %d; vertices of sections %d, in %d\n",
                  name(i).c_str(), fi.PaveBlocksSc().Extent(), fi.PaveBlocksIn().Extent(),
                  fi.PaveBlocksOn().Extent(), fi.VerticesSc().Extent(), fi.VerticesIn().Extent());
    }
  }
  for (const char op : {'c', 'k', 'f'}) {
    auto m = build(op, p, f);
    if (m->HasErrors()) {
      std::printf("-- %c: errors\n", op);
      continue;
    }
    if (op == 'c') {
      std::printf("-- each face's pieces (one builder's images)\n");
      for (int i = 0; i < 2; ++i) {
        for (TopExp_Explorer e(p.shape[i], TopAbs_FACE); e.More(); e.Next()) {
          const TopTools_ListOfShape *pieces = m->Builder()->Images().Seek(e.Current());
          std::printf("  %s (area %.3f): %d pieces\n", face_name(p, e.Current()).c_str(),
                      area_of(e.Current()), pieces ? pieces->Extent() : 0);
          if (pieces) {
            for (const TopoDS_Shape &piece : *pieces) {
              show_piece(p, i, TopoDS::Face(piece), "    ");
              show_edges(TopoDS::Face(piece));
            }
          }
        }
        for (TopExp_Explorer e(p.shape[i], TopAbs_SOLID); e.More(); e.Next()) {
          const TopTools_ListOfShape *cells = m->Builder()->Images().Seek(e.Current());
          std::printf("  %s's cells: %d\n", names[i], cells ? cells->Extent() : 0);
          if (cells) {
            for (const TopoDS_Shape &cell : *cells) {
              std::printf("    a cell of %d faces, volume %.3f\n", count(cell, TopAbs_FACE),
                          volume_of(cell));
            }
          }
        }
      }
    }
    std::printf("-- the %s: volume %.4f, warnings %s\n",
                op == 'c' ? "common" : op == 'k' ? "cut" : "fuse", volume_of(m->Shape()),
                warnings_of(m->GetReport()).c_str());
    TopTools_IndexedMapOfShape faces;
    TopExp::MapShapes(m->Shape(), TopAbs_FACE, faces);
    for (int i = 0; i < 2; ++i) {
      for (TopExp_Explorer e(p.shape[i], TopAbs_FACE); e.More(); e.Next()) {
        for (const TopoDS_Shape &piece : m->Modified(e.Current())) {
          if (faces.Contains(piece)) {
            std::printf("  of %s: ", face_name(p, e.Current()).c_str());
            show_piece(p, i, TopoDS::Face(piece), "");
          }
        }
      }
    }
  }
}

int run_tcl() {
  const double tube = M_PI * (75.0 * 75.0 - 65.0 * 65.0) * 1000.0;
  const double rod = M_PI * 2500.0 * 4000.0;
  const double common = 857818.1411213, cut = tube - common, fuse = tube + rod - common;
  const Case drawn{"drawn", 75, 65, 1000, 50, 50, 13, 500, 4000, 0, 0, common};
  for (int which = 0; which < 2; ++which) {
    const Pair p = which == 0 ? tcl() : make(drawn);
    std::printf("\n######## %s\n", which == 0 ? "bug24905 by its script" : "as Silico draws it");
    std::printf("volumes %.6f %.6f\n", volume_of(p.shape[0]) - tube, volume_of(p.shape[1]) - rod);
    const double f = fuzzy_of(p), tight = tight_of(p);
    std::printf("Silico's fuzzy value %.6g, the shared box's %.6g\n", f, tight);
    for (const double v : {-1.0, 0.0}) {
      std::printf("P common f=%g %s\n", v, result_of('c', p, v, common, tube).c_str());
      std::printf("P cut f=%g %s\n", v, result_of('k', p, v, cut, tube).c_str());
      std::printf("P fuse f=%g %s\n", v, result_of('f', p, v, fuse, tube).c_str());
    }
    // The fuzzy value swept, eight a decade and a few round ones.
    std::vector<double> sweep;
    for (int k = -56; k <= -12; ++k) {
      sweep.push_back(std::pow(10.0, k / 8.0));
    }
    sweep.push_back(tight);
    sweep.push_back(f);
    std::sort(sweep.begin(), sweep.end());
    for (const double v : sweep) {
      std::printf("S f=%.6g common %s\n", v, result_of('c', p, v, common, tube).c_str());
    }
    dump(p, 0.0);
    dump(p, f);
    std::fflush(stdout);
  }
  return 0;
}

// Line `n` (from 1) of the cases in `file`.
Case read_case(const char *file, int n) {
  std::ifstream in(file);
  std::string line;
  for (int i = 0; i < n; ++i) {
    std::getline(in, line);
  }
  std::istringstream row(line);
  Case c;
  row >> c.tag >> c.b >> c.a >> c.h >> c.r >> c.off >> c.lean >> c.at >> c.L >> c.seam >>
      c.rodseam >> c.overlap;
  std::printf("%s\n", line.c_str());
  return c;
}

int run_show(const char *file, int n, bool silicos) {
  const Pair p = make(read_case(file, n));
  dump(p, silicos ? fuzzy_of(p) : 0.0);
  return 0;
}

int run_sweep(const char *file, int n) {
  const Case c = read_case(file, n);
  const Pair p = make(c);
  const double tube = M_PI * (c.b * c.b - c.a * c.a) * c.h;
  std::vector<double> sweep{0.0, fuzzy_of(p), tight_of(p)};
  for (int k = -56; k <= -12; ++k) {
    sweep.push_back(std::pow(10.0, k / 8.0));
  }
  std::sort(sweep.begin(), sweep.end());
  for (const double v : sweep) {
    std::printf("S f=%.6g cut %s\n", v, result_of('k', p, v, tube - c.overlap, tube).c_str());
    std::printf("S f=%.6g common %s\n", v, result_of('c', p, v, c.overlap, tube).c_str());
  }
  return 0;
}

int run_real(int n, char **files) {
  for (int i = 0; i < n; ++i) {
    TopoDS_Shape part;
    BRep_Builder builder;
    if (!BRepTools::Read(part, files[i], builder)) {
      std::printf("R {\"part\":\"%s\",\"error\":\"unread\"}\n", files[i]);
      continue;
    }
    if (part.ShapeType() != TopAbs_SOLID) {
      TopExp_Explorer e(part, TopAbs_SOLID);
      if (!e.More()) {
        continue;
      }
      part = e.Current();
    }
    Bnd_Box box;
    BRepBndLib::Add(part, box, false);
    double low[3], high[3];
    box.Get(low[0], low[1], low[2], high[0], high[1], high[2]);
    const double across = std::sqrt(box.SquareExtent());
    const double whole = volume_of(part);
    // Off the middle, so the rod's wall is on no plane of the part's.
    const gp_Pnt mid(low[0] + 0.4637 * (high[0] - low[0]), low[1] + 0.4637 * (high[1] - low[1]),
                     low[2] + 0.4637 * (high[2] - low[2]));
    for (int axis = 0; axis < 3; ++axis) {
      const gp_Dir along(axis == 0, axis == 1, axis == 2);
      Pair p;
      p.shape[0] = part;
      p.shape[1] = swept(gp_Ax2(mid, along), 0, across / 17, -across, across);
      for (const char op : {'k', 'c', 'f'}) {
        std::ostringstream o;
        o.precision(12);
        o << "R {\"part\":\"" << files[i] << "\",\"axis\":" << axis << ",\"op\":\"" << op << "\"";
        try {
          OCC_CATCH_SIGNALS
          double t = now();
          auto m = build(op, p, -1.0);
          o << ",\"t\":" << (now() - t);
          if (m->HasErrors()) {
            o << ",\"error\":\"failed\"";
          } else {
            const probe::Pieces c = probe::check_pieces(*m, p.shape[0], p.shape[1], op);
            t = now();
            const bool valid = BRepCheck_Analyzer(m->Shape()).IsValid();
            const double t_check = now() - t;
            o << ",\"faces\":" << count(part, TopAbs_FACE) << ",\"pieces\":" << c.pieces
              << ",\"asked\":" << c.asked << ",\"wrong\":" << c.wrong << ",\"kept_wrong\":" << c.kept_wrong
              << ",\"unsure\":" << c.unsure << ",\"t_pieces\":" << c.seconds << ",\"t_check\":" << t_check
              << ",\"valid\":" << (valid ? "true" : "false") << ",\"v\":" << volume_of(m->Shape())
              << ",\"whole\":" << whole << ",\"rod\":" << volume_of(p.shape[1]) << ",\"warn\":\""
              << warnings_of(m->GetReport()) << "\"";
          }
        } catch (const Standard_Failure &e) {
          o << ",\"error\":\"" << e.DynamicType()->Name() << "\"";
        }
        std::printf("%s}\n", o.str().c_str());
        std::fflush(stdout);
      }
    }
  }
  return 0;
}

int run_write(const char *file, int n, const std::string &dir) {
  const Pair p = make(read_case(file, n));
  const bool a = BinTools::Write(p.shape[0], (dir + "/tube.bin").c_str());
  const bool b = BinTools::Write(p.shape[1], (dir + "/rod.bin").c_str());
  return a && b ? 0 : 1;
}

// Every point of a grid asked of the inputs and of the result, by nothing of the boolean's
// and nothing of the pieces' check: over the box the inputs share, what they share; and over
// the box round the inputs, the volume of the cells where the result is wrong, and the box
// round those.
int run_judge(int n, int count_of, char **dirs) {
  using In = std::vector<std::unique_ptr<BRepClass3d_SolidClassifier>>;
  for (int d = 0; d < count_of; ++d) {
    const std::string dir = dirs[d];
    const char op = dir.back();
    std::vector<TopoDS_Shape> shapes[2];
    TopoDS_Shape result;
    BRep_Builder builder;
    for (int i = 0; i < 2000; ++i) {
      TopoDS_Shape s;
      const std::string a = dir + "/a" + std::to_string(i) + ".brep";
      const std::string t = dir + "/t" + std::to_string(i) + ".brep";
      if (std::ifstream(a).good() && BRepTools::Read(s, a.c_str(), builder)) {
        shapes[0].push_back(s);
      } else if (std::ifstream(t).good() && BRepTools::Read(s, t.c_str(), builder)) {
        shapes[1].push_back(s);
      } else {
        break;
      }
    }
    if (!BRepTools::Read(result, (dir + "/r.brep").c_str(), builder)) {
      std::printf("J {\"flag\":\"%s\",\"error\":\"unread\"}\n", dir.c_str());
      continue;
    }
    std::ostringstream o;
    o.precision(12);
    o << "J {\"flag\":\"" << dir.substr(dir.rfind('/') + 1) << "\",\"op\":\"" << op << "\",\"n\":" << n;
    try {
      OCC_CATCH_SIGNALS
      In in[2], in_result;
      double low[2][3], high[2][3], volume[2] = {0, 0};
      for (int k = 0; k < 2; ++k) {
        Bnd_Box box;
        for (const TopoDS_Shape &s : shapes[k]) {
          BRepBndLib::Add(s, box, false);
          in[k].push_back(std::make_unique<BRepClass3d_SolidClassifier>(s));
          volume[k] += volume_of(s);
        }
        box.Get(low[k][0], low[k][1], low[k][2], high[k][0], high[k][1], high[k][2]);
      }
      for (TopExp_Explorer e(result, TopAbs_SOLID); e.More(); e.Next()) {
        in_result.push_back(std::make_unique<BRepClass3d_SolidClassifier>(e.Current()));
      }
      const auto inside = [](In &solids, const gp_Pnt &at) {
        for (auto &c : solids) {
          c->Perform(at, 1e-7);
          if (c->State() == TopAbs_IN) {
            return true;
          }
        }
        return false;
      };
      double shared = 0, off = 0, extra = 0;
      double from[3] = {0, 0, 0}, to[3] = {0, 0, 0}, bad_low[3], bad_high[3];
      for (int pass = 0; pass < 2; ++pass) {
        double cell = 1, step[3];
        bool none = false;
        for (int k = 0; k < 3; ++k) {
          from[k] = pass == 0 ? std::max(low[0][k], low[1][k])
                    : op == 'k' ? low[0][k]
                                : std::min(low[0][k], low[1][k]);
          to[k] = pass == 0 ? std::min(high[0][k], high[1][k])
                  : op == 'k' ? high[0][k]
                              : std::max(high[0][k], high[1][k]);
          none = none || to[k] <= from[k];
          step[k] = (to[k] - from[k]) / n;
          cell *= step[k];
          if (pass == 1) {
            bad_low[k] = to[k];
            bad_high[k] = from[k];
          }
        }
        for (int i = 0; i < n * n * n && !none; ++i) {
          const int at[3] = {i / (n * n), i / n % n, i % n};
          double p[3];
          for (int k = 0; k < 3; ++k) {
            p[k] = from[k] + (at[k] + 0.5) * step[k];
          }
          const gp_Pnt point(p[0], p[1], p[2]);
          const bool a = inside(in[0], point);
          if (pass == 0) {
            shared += a && inside(in[1], point) ? cell : 0;
            continue;
          }
          const bool t = inside(in[1], point);
          const bool want = op == 'k' ? a && !t : op == 'c' ? a && t : a || t;
          const bool got = inside(in_result, point);
          if (want != got) {
            off += cell;
            extra += got ? cell : 0;
            for (int k = 0; k < 3; ++k) {
              bad_low[k] = std::min(bad_low[k], p[k]);
              bad_high[k] = std::max(bad_high[k], p[k]);
            }
          }
        }
      }
      const double v = volume_of(result);
      const double want = op == 'k' ? volume[0] - shared : op == 'c' ? shared : volume[0] + volume[1] - shared;
      o << ",\"a\":" << volume[0] << ",\"b\":" << volume[1] << ",\"v\":" << v << ",\"shared\":" << shared
        << ",\"want\":" << want << ",\"off\":" << off << ",\"extra\":" << extra;
      if (off > 0) {
        o << ",\"where\":[" << bad_low[0] << "," << bad_low[1] << "," << bad_low[2] << "," << bad_high[0]
          << "," << bad_high[1] << "," << bad_high[2] << "]";
      }
    } catch (const Standard_Failure &e) {
      o << ",\"error\":\"" << e.DynamicType()->Name() << "\"";
    }
    std::printf("%s}\n", o.str().c_str());
    std::fflush(stdout);
  }
  return 0;
}

// The stretches of a line that are in something, in order.
using Spans = std::vector<std::pair<double, double>>;

bool within(const Spans &spans, double t) {
  for (const auto &s : spans) {
    if (t > s.first && t < s.second) {
      return true;
    }
  }
  return false;
}

// The solids of a boolean's input or result, and nothing else it holds (a file's loose
// surfaces), asked where a line is in them.
struct Lined {
  std::vector<std::unique_ptr<IntCurvesFace_ShapeIntersector>> hits;
  std::vector<std::unique_ptr<BRepClass3d_SolidClassifier>> in;
  std::vector<Bnd_Box> boxes;
  Bnd_Box box;
  std::vector<TopoDS_Shape> faces;
  double volume = 0;
  bool lost = false; // the last line's crossings couldn't be found

  void add(const TopoDS_Shape &shape) {
    for (TopExp_Explorer e(shape, TopAbs_SOLID); e.More(); e.Next()) {
      hits.push_back(std::make_unique<IntCurvesFace_ShapeIntersector>());
      hits.back()->Load(e.Current(), 1e-7);
      in.push_back(std::make_unique<BRepClass3d_SolidClassifier>(e.Current()));
      boxes.emplace_back();
      BRepBndLib::Add(e.Current(), boxes.back(), false);
      box.Add(boxes.back());
      volume += volume_of(e.Current());
      for (TopExp_Explorer f(e.Current(), TopAbs_FACE); f.More(); f.Next()) {
        faces.push_back(f.Current());
      }
    }
  }

  // Where `line` is in them, from `from` to `to`, both past every solid: between its first
  // crossing and its second, its third and its fourth, unless one is on an edge or two are
  // together or their count is odd (or `sure` is asked for), when each stretch is classified.
  Spans along(const gp_Lin &line, double from, double to, bool sure) {
    Spans all;
    lost = false;
    for (size_t i = 0; i < hits.size(); ++i) {
      if (boxes[i].IsOut(line)) {
        continue;
      }
      hits[i]->Perform(line, from, to);
      if (!hits[i]->IsDone()) {
        lost = true;
        continue;
      }
      const int n = hits[i]->NbPnt();
      std::vector<double> at;
      bool clean = !sure && n % 2 == 0;
      for (int k = 1; k <= n; ++k) {
        at.push_back(hits[i]->WParameter(k));
        clean = clean && hits[i]->State(k) == TopAbs_IN;
      }
      std::sort(at.begin(), at.end());
      for (size_t k = 1; k < at.size(); ++k) {
        clean = clean && at[k] - at[k - 1] > 1e-5;
      }
      if (clean) {
        for (size_t k = 0; k + 1 < at.size(); k += 2) {
          all.emplace_back(at[k], at[k + 1]);
        }
        continue;
      }
      at.insert(at.begin(), from);
      at.push_back(to);
      for (size_t k = 1; k < at.size(); ++k) {
        if (at[k] - at[k - 1] > 1e-6) {
          // By two of three points: OCCT's classifier may err at one (near a round's axis,
          // say, where every way out meets the seam).
          int inside = 0, asked = 0;
          for (const double share : {0.5, 0.29, 0.73}) {
            in[i]->Perform(ElCLib::Value(at[k - 1] + share * (at[k] - at[k - 1]), line), 1e-7);
            inside += in[i]->State() == TopAbs_IN ? 1 : 0;
            if (++asked == 2 && inside != 1) {
              break;
            }
          }
          if (inside >= 2) {
            all.emplace_back(at[k - 1], at[k]);
          }
        }
      }
    }
    return all;
  }
};

double turned(double x) { return x - std::floor(x); }

int run_lines(int n, int count_of, char **dirs) {
  for (int d = 0; d < count_of; ++d) {
    const std::string dir = dirs[d];
    const char op = dir.back();
    std::ostringstream o;
    o.precision(12);
    o << "L {\"flag\":\"" << dir.substr(dir.rfind('/') + 1) << "\",\"op\":\"" << op << "\"";
    const double start = now();
    try {
      OCC_CATCH_SIGNALS
      Lined a, t, r;
      BRep_Builder builder;
      TopoDS_Shape result;
      for (int i = 0; i < 2000; ++i) {
        TopoDS_Shape s;
        const std::string first = dir + "/a" + std::to_string(i) + ".brep";
        const std::string second = dir + "/t" + std::to_string(i) + ".brep";
        if (std::ifstream(first).good() && BRepTools::Read(s, first.c_str(), builder)) {
          a.add(s);
        } else if (std::ifstream(second).good() && BRepTools::Read(s, second.c_str(), builder)) {
          t.add(s);
        } else {
          break;
        }
      }
      if (!BRepTools::Read(result, (dir + "/r.brep").c_str(), builder) || a.hits.empty() || t.hits.empty()) {
        std::printf("%s,\"error\":\"unread\"}\n", o.str().c_str());
        std::fflush(stdout);
        continue;
      }
      r.add(result);
      double low[2][3], high[2][3], round_low[3], round_high[3];
      a.box.Get(low[0][0], low[0][1], low[0][2], high[0][0], high[0][1], high[0][2]);
      t.box.Get(low[1][0], low[1][1], low[1][2], high[1][0], high[1][1], high[1][2]);
      Bnd_Box round = a.box;
      round.Add(t.box);
      round.Add(r.box);
      round.Get(round_low[0], round_low[1], round_low[2], round_high[0], round_high[1], round_high[2]);
      Bnd_Box inputs = a.box;
      inputs.Add(t.box);
      // A stretch a flush face's fuzzy value could make isn't a fault: on a small part, one a
      // few times as long; and none whose middle lies as near a face of an input's as that.
      const double fuzzy = 1e-6 * std::sqrt(inputs.SquareExtent());
      const double limit = std::min(1e-3, 20 * fuzzy);
      TopoDS_Compound faces;
      builder.MakeCompound(faces);
      for (const Lined *side : {&a, &t}) {
        for (const TopoDS_Shape &face : side->faces) {
          builder.Add(faces, face);
        }
      }
      int lines = 0, bad = 0, asked_again = 0, lost = 0, deep_bad = 0, sounded = 0, alone = 0;
      double deep = 0;
      double most = 0, off = 0, want_volume = 0, got_volume = 0, at_most[4] = {0, 0, 0, -1};
      struct Asked {
        double worst = 0, wrong = 0, want = 0, got = 0, worst_at = 0;
        bool gone = false, again = false;
      };
      // Along one line from `p`: the longest stretch the result has wrong, and how long each is.
      const auto ask = [&](const double *p, int axis) {
        Asked q;
        const gp_Lin line(gp_Pnt(p[0], p[1], p[2]), gp_Dir(axis == 0, axis == 1, axis == 2));
        const double far = round_high[axis] - round_low[axis] + 2;
        // Asked again, every stretch classified, where the crossings alone find it wrong.
        for (int sure = 0; sure < 2; ++sure) {
          const Spans sa = a.along(line, 0, far, sure == 1), st = t.along(line, 0, far, sure == 1),
                      sr = r.along(line, 0, far, sure == 1);
          q.gone = a.lost || t.lost || r.lost;
          std::vector<double> ends{0, far};
          for (const Spans *s : {&sa, &st, &sr}) {
            for (const auto &e : *s) {
              ends.push_back(e.first);
              ends.push_back(e.second);
            }
          }
          std::sort(ends.begin(), ends.end());
          q.worst = q.wrong = q.want = q.got = 0;
          for (size_t e = 1; e < ends.size(); ++e) {
            const double length = ends[e] - ends[e - 1];
            if (length <= 0) {
              continue;
            }
            const double mid = 0.5 * (ends[e] + ends[e - 1]);
            const bool in_a = within(sa, mid), in_t = within(st, mid);
            const bool want = op == 'k' ? in_a && !in_t : op == 'c' ? in_a && in_t : in_a || in_t;
            const bool got = within(sr, mid);
            q.want += want ? length : 0;
            q.got += got ? length : 0;
            if (want != got) {
              q.wrong += length;
              if (length > q.worst) {
                q.worst = length;
                q.worst_at = mid;
              }
            }
          }
          if (q.gone || q.worst <= limit) {
            break;
          }
          q.again = true;
        }
        return q;
      };
      // How far the middle of its worst stretch is from any face of an input's.
      const auto depth_of = [&](const double *p, int axis, double worst_at) {
        double q[3] = {p[0], p[1], p[2]};
        q[axis] += worst_at;
        BRepBuilderAPI_MakeVertex middle(gp_Pnt(q[0], q[1], q[2]));
        const BRepExtrema_DistShapeShape to(middle.Vertex(), faces);
        return to.IsDone() ? to.Value() : -1;
      };
      for (int pass = 0; pass < 2; ++pass) {
        // The box the inputs share, a little wider, then the box round what the result may hold.
        double from[3], to[3];
        bool none = false;
        for (int k = 0; k < 3; ++k) {
          from[k] = pass == 0 ? std::max(low[0][k], low[1][k]) : op == 'f' ? round_low[k] : low[0][k];
          to[k] = pass == 0 ? std::min(high[0][k], high[1][k]) : op == 'f' ? round_high[k] : high[0][k];
          none = none || to[k] < from[k];
          const double wider = 0.02 * (to[k] - from[k]) + 1e-3;
          from[k] -= wider;
          to[k] += wider;
        }
        for (int axis = 0; axis < 3 && !none; ++axis) {
          const int u = (axis + 1) % 3, v = (axis + 2) % 3;
          const double area = (to[u] - from[u]) * (to[v] - from[v]);
          for (int k = 0; k < n; ++k) {
            double p[3];
            p[axis] = round_low[axis] - 1;
            // Points spread evenly over the box's side (the R2 sequence), begun elsewhere for
            // each pass and axis.
            p[u] = from[u] + (to[u] - from[u]) * turned(0.137 + 0.311 * (3 * pass + axis) + k * 0.7548776662466927);
            p[v] = from[v] + (to[v] - from[v]) * turned(0.719 + 0.173 * (3 * pass + axis) + k * 0.5698402909980532);
            Asked q = ask(p, axis);
            asked_again += q.again ? 1 : 0;
            if (q.gone) {
              ++lost;
              continue;
            }
            const double worst = q.worst, wrong = q.wrong, want_length = q.want, got_length = q.got, worst_at = q.worst_at;
            ++lines;
            bad += worst > limit ? 1 : 0;
            if (worst > limit && sounded < 40) {
              ++sounded;
              const double depth = depth_of(p, axis, worst_at);
              if (depth < 0 || depth > 5 * fuzzy) {
                // A fault as deep has room for the line moved a hair to find it too: one none
                // of its four neighbours finds is the line's own error (it grazes a seam).
                bool held = false;
                for (int side = 0; side < 4 && !held; ++side) {
                  double moved[3] = {p[0], p[1], p[2]};
                  const int w = side < 2 ? u : v;
                  moved[w] += (side % 2 == 0 ? 3e-4 : -3e-4) * (to[w] - from[w]);
                  const Asked n = ask(moved, axis);
                  if (!n.gone && n.worst > limit) {
                    const double near = depth_of(moved, axis, n.worst_at);
                    held = near < 0 || near > 5 * fuzzy;
                  }
                }
                deep_bad += held ? 1 : 0;
                alone += held ? 0 : 1;
                deep = held ? std::max(deep, depth) : deep;
              } else {
                deep = std::max(deep, depth);
              }
            }
            if (worst > most) {
              most = worst;
              p[axis] += worst_at;
              std::copy(p, p + 3, at_most);
              at_most[3] = axis;
            }
            if (pass == 1) {
              off += wrong * area / (3.0 * n);
              want_volume += want_length * area / (3.0 * n);
              got_volume += got_length * area / (3.0 * n);
            }
          }
        }
      }
      o << ",\"solids\":[" << a.hits.size() << "," << t.hits.size() << "," << r.hits.size() << "],\"a\":" << a.volume
        << ",\"b\":" << t.volume << ",\"v\":" << r.volume << ",\"lines\":" << lines << ",\"again\":" << asked_again << ",\"lost\":" << lost
        << ",\"limit\":" << limit << ",\"bad\":" << bad << ",\"deep_bad\":" << deep_bad << ",\"alone\":" << alone << ",\"deep\":" << deep
        << ",\"most\":" << most << ",\"at\":[" << at_most[0] << "," << at_most[1] << ","
        << at_most[2] << "," << at_most[3] << "],\"off\":" << off << ",\"want\":" << want_volume
        << ",\"got\":" << got_volume;
    } catch (const Standard_Failure &e) {
      o << ",\"error\":\"" << e.DynamicType()->Name() << "\"";
    }
    std::printf("%s,\"took\":%.3f}\n", o.str().c_str(), now() - start);
    std::fflush(stdout);
  }
  return 0;
}

int run_cases(const char *file, int k, int n, const std::string &modes) {
  std::ifstream in(file);
  std::string line;
  for (int i = 0; std::getline(in, line); ++i) {
    if (i % n != k || line.empty()) {
      continue;
    }
    std::istringstream row(line);
    Case c;
    row >> c.tag >> c.b >> c.a >> c.h >> c.r >> c.off >> c.lean >> c.at >> c.L >> c.seam >>
        c.rodseam >> c.overlap;
    const double tube = M_PI * (c.b * c.b - c.a * c.a) * c.h;
    std::ostringstream o;
    o << "{\"n\":" << i << ",\"tag\":\"" << c.tag << "\",\"case\":\"" << line.substr(c.tag.size() + 1)
      << "\"";
    std::replace(line.begin(), line.end(), '\t', ' ');
    try {
      OCC_CATCH_SIGNALS
      const Pair p = make(c);
      const double f = fuzzy_of(p), tight = tight_of(p);
      o << ",\"f\":" << f << ",\"tight\":" << tight;
      for (const char m : modes) {
        // Fixed, whatever the size, in nanometres: A 2, B 5, C 10, D 20.
        const double v = m == '0' ? 0.0 : m == 's' ? f : m == 't' ? tight : m == 'd' ? f / 10
                         : m == 'A' ? 2e-6 : m == 'B' ? 5e-6 : m == 'C' ? 1e-5 : m == 'D' ? 2e-5 : 2 * f;
        o << ",\"cut_" << m << "\":" << result_of('k', p, v, tube - c.overlap, tube);
        o << ",\"common_" << m << "\":" << result_of('c', p, v, c.overlap, tube);
      }
    } catch (const Standard_Failure &e) {
      o << ",\"error\":\"" << e.DynamicType()->Name() << "\"";
    }
    o << "}";
    std::string text = o.str();
    std::replace(text.begin(), text.end(), '\t', ' ');
    std::cout << text << std::endl;
  }
  return 0;
}

} // namespace

int main(int argc, char **argv) {
  OSD::SetSignal(Standard_False);
  const std::string mode = argc > 1 ? argv[1] : "";
  if (mode == "tcl") {
    return run_tcl();
  }
  if (mode == "cases" && argc == 6) {
    return run_cases(argv[2], std::atoi(argv[3]), std::atoi(argv[4]), argv[5]);
  }
  if (mode == "show" && argc == 5) {
    return run_show(argv[2], std::atoi(argv[3]), std::string(argv[4]) == "s");
  }
  if (mode == "sweep" && argc == 4) {
    return run_sweep(argv[2], std::atoi(argv[3]));
  }
  if (mode == "real" && argc > 2) {
    return run_real(argc - 2, argv + 2);
  }
  if (mode == "judge" && argc > 3) {
    return run_judge(std::atoi(argv[2]), argc - 3, argv + 3);
  }
  if (mode == "lines" && argc > 3) {
    return run_lines(std::atoi(argv[2]), argc - 3, argv + 3);
  }
  if (mode == "write" && argc == 5) {
    return run_write(argv[2], std::atoi(argv[3]), argv[4]);
  }
  std::cerr << "slant tcl | slant cases FILE K N MODES\n";
  return 2;
}
