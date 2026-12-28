// Temporary: how wide the joints of a boolean's solids are, and OCCT's own judge of a result.
//
//   joints gaps DIR...      each boolean's inputs as the kernel wrote them (a*.brep, t*.brep):
//                           every pair of faces, one of each of two solids, that lie on one
//                           another within a micrometre and run alike, and the farthest apart
//                           they are where they do, a JSON line each boolean
//   joints faulty DIR...    whether its result cuts itself (BOPAlgo_ArgumentAnalyzer, as
//                           FreeCAD's fuzzy test asks)
//   joints pair BASE TOOL MM|x...   the two fused and cut at each fuzzy value ("f" for FreeCAD's
//                           automatic one, "2f" for twice it), and the same asked of each

#include "silico-kernel/cpp/boolean.h"

#include <BOPAlgo_ArgumentAnalyzer.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <ElSLib.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_Surface.hxx>
#include <OSD.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ListOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <map>
#include <memory>
#include <sstream>
#include <string>
#include <vector>

namespace {

const double NEAR = 1e-3; // a joint wider isn't one that was meant to close

double now() {
  return std::chrono::duration<double>(std::chrono::steady_clock::now().time_since_epoch()).count();
}

const char *word(GeomAbs_SurfaceType t) {
  switch (t) {
  case GeomAbs_Plane: return "plane";
  case GeomAbs_Cylinder: return "cylinder";
  case GeomAbs_Cone: return "cone";
  case GeomAbs_Sphere: return "sphere";
  case GeomAbs_Torus: return "torus";
  case GeomAbs_BSplineSurface: return "bspline";
  case GeomAbs_BezierSurface: return "bezier";
  case GeomAbs_SurfaceOfRevolution: return "revolved";
  case GeomAbs_SurfaceOfExtrusion: return "extruded";
  default: return "other";
  }
}

struct Sample {
  gp_Pnt p;
  gp_Dir n;
};

struct Side {
  TopoDS_Face face;
  BRepAdaptor_Surface surface;
  Bnd_Box box;
  std::unique_ptr<BRepTopAdaptor_FClass2d> in;
  Handle(Geom_Surface) whole;
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  std::vector<Sample> samples;
  bool sampled = false;

  explicit Side(const TopoDS_Face &f) : face(f), surface(f, false) {
    BRepBndLib::AddOptimal(f, box, false, false);
    BRepTools::UVBounds(f, u0, u1, v0, v1);
    in = std::make_unique<BRepTopAdaptor_FClass2d>(f, 1e-9);
    whole = BRep_Tool::Surface(f);
  }

  bool at(double u, double v, Sample &s) const {
    gp_Vec du, dv;
    surface.D1(u, v, s.p, du, dv);
    const gp_Vec n = du.Crossed(dv);
    if (n.Magnitude() < 1e-12) {
      return false;
    }
    s.n = gp_Dir(n);
    return true;
  }

  // Points over it: along each edge, its ends among them, and a grid inside.
  void sample() {
    if (sampled) {
      return;
    }
    sampled = true;
    Sample s;
    int edges = 0;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More() && edges < 60; e.Next(), ++edges) {
      double first = 0, last = 0;
      const Handle(Geom2d_Curve) c = BRep_Tool::CurveOnSurface(TopoDS::Edge(e.Current()), face, first, last);
      if (c.IsNull()) {
        continue;
      }
      for (int k = 0; k <= 8; ++k) {
        const gp_Pnt2d q = c->Value(first + (last - first) * k / 8.0);
        if (at(q.X(), q.Y(), s)) {
          samples.push_back(s);
        }
      }
    }
    for (int i = 1; i < 8; ++i) {
      for (int k = 1; k < 8; ++k) {
        const gp_Pnt2d q(u0 + (u1 - u0) * i / 8.0, v0 + (v1 - v0) * k / 8.0);
        if (in->Perform(q) == TopAbs_IN && at(q.X(), q.Y(), s)) {
          samples.push_back(s);
        }
      }
    }
  }

  // How far `p` is from its surface, straight across it, and where on it that is.
  bool from(const gp_Pnt &p, double &d, Sample &s, double &u, double &v) const {
    switch (surface.GetType()) {
    case GeomAbs_Plane: ElSLib::Parameters(surface.Plane(), p, u, v); break;
    case GeomAbs_Cylinder: ElSLib::Parameters(surface.Cylinder(), p, u, v); break;
    case GeomAbs_Cone: ElSLib::Parameters(surface.Cone(), p, u, v); break;
    case GeomAbs_Sphere: ElSLib::Parameters(surface.Sphere(), p, u, v); break;
    case GeomAbs_Torus: ElSLib::Parameters(surface.Torus(), p, u, v); break;
    default: {
      const double wu = 1e-6 * (u1 - u0), wv = 1e-6 * (v1 - v0);
      GeomAPI_ProjectPointOnSurf to(p, whole, u0 - wu, u1 + wu, v0 - wv, v1 + wv, 1e-10);
      if (!to.IsDone() || to.NbPoints() == 0) {
        return false;
      }
      to.LowerDistanceParameters(u, v);
    }
    }
    if (!at(u, v, s)) {
      return false;
    }
    d = s.p.Distance(p);
    return true;
  }
};

struct Joint {
  int near = 0;
  double wide = 0;
  Bnd_Box box;
};

// The part of `a` that's over `b`: how far from it, and whether they run alike all over it.
bool over(Side &a, Side &b, Joint &j) {
  a.sample();
  Bnd_Box room = b.box;
  room.Enlarge(2 * NEAR);
  int inside = 0, near = 0;
  double wide = 0;
  Bnd_Box box;
  for (const Sample &s : a.samples) {
    if (room.IsOut(s.p)) {
      continue;
    }
    double d = 0, u = 0, v = 0;
    Sample q;
    if (!b.from(s.p, d, q, u, v) || d > 50 * NEAR) {
      continue;
    }
    gp_Vec du, dv;
    gp_Pnt p;
    b.surface.D1(u, v, p, du, dv);
    const double across = std::max(du.Magnitude(), dv.Magnitude());
    const TopAbs_State state = b.in->TestOnRestriction(gp_Pnt2d(u, v), 2 * NEAR / std::max(across, 1e-3));
    if (state == TopAbs_OUT) {
      continue;
    }
    ++inside;
    if (d <= NEAR && std::abs(s.n.Dot(q.n)) > 1 - 1e-5) {
      ++near;
      wide = std::max(wide, d);
      box.Add(s.p);
    }
  }
  // Two that only cross, or touch along a line, have more of them apart.
  if (near < 4 || near < 0.9 * inside) {
    return false;
  }
  double x0, y0, z0, x1, y1, z1;
  box.Get(x0, y0, z0, x1, y1, z1);
  const double sides[3] = {x1 - x0, y1 - y0, z1 - z0};
  int broad = 0;
  for (const double w : sides) {
    broad += w > 20 * NEAR ? 1 : 0;
  }
  if (broad < 2) {
    return false; // along a line
  }
  j.near += near;
  j.wide = std::max(j.wide, wide);
  j.box.Add(box);
  return true;
}

std::vector<TopoDS_Shape> inputs(const std::string &dir) {
  std::vector<TopoDS_Shape> all;
  BRep_Builder builder;
  for (int i = 0; i < 2000; ++i) {
    bool read = false;
    for (const char *side : {"/a", "/t"}) {
      const std::string file = dir + side + std::to_string(i) + ".brep";
      TopoDS_Shape s;
      if (std::ifstream(file).good() && BRepTools::Read(s, file.c_str(), builder)) {
        all.push_back(s);
        read = true;
        break;
      }
    }
    if (!read) {
      break;
    }
  }
  return all;
}

int run_gaps(int n, char **dirs) {
  for (int k = 0; k < n; ++k) {
    const std::string dir = dirs[k];
    std::ostringstream o;
    o.precision(6);
    o << "G {\"flag\":\"" << dir.substr(dir.rfind('/') + 1) << "\"";
    const double start = now();
    try {
      OCC_CATCH_SIGNALS
      const std::vector<TopoDS_Shape> solids = inputs(dir);
      std::vector<std::vector<std::unique_ptr<Side>>> faces(solids.size());
      std::vector<Bnd_Box> boxes(solids.size());
      Bnd_Box round;
      for (size_t i = 0; i < solids.size(); ++i) {
        for (TopExp_Explorer e(solids[i], TopAbs_FACE); e.More(); e.Next()) {
          faces[i].push_back(std::make_unique<Side>(TopoDS::Face(e.Current())));
          boxes[i].Add(faces[i].back()->box);
        }
        round.Add(boxes[i]);
        boxes[i].Enlarge(NEAR);
      }
      int joints = 0;
      std::vector<double> wide;
      std::map<std::string, double> kinds;
      double most = 0, broad = 0;
      std::string of;
      for (size_t i = 0; i < solids.size(); ++i) {
        for (size_t m = i + 1; m < solids.size(); ++m) {
          if (boxes[i].IsOut(boxes[m])) {
            continue;
          }
          for (const auto &a : faces[i]) {
            Bnd_Box room = a->box;
            room.Enlarge(NEAR);
            for (const auto &b : faces[m]) {
              if (room.IsOut(b->box)) {
                continue;
              }
              Joint j;
              const bool one = over(*a, *b, j), two = over(*b, *a, j);
              if (!one && !two) {
                continue;
              }
              ++joints;
              wide.push_back(j.wide);
              std::string kind = std::string(word(a->surface.GetType())) + "-" + word(b->surface.GetType());
              kinds[kind] = std::max(kinds[kind], j.wide);
              if (j.wide >= most) {
                most = j.wide;
                of = kind;
                broad = std::sqrt(j.box.SquareExtent());
              }
            }
          }
        }
      }
      std::sort(wide.rbegin(), wide.rend());
      o << ",\"solids\":" << solids.size() << ",\"across\":" << std::sqrt(round.SquareExtent()) << ",\"joints\":" << joints
        << ",\"most\":" << most << ",\"of\":\"" << of << "\",\"broad\":" << broad << ",\"wide\":[";
      for (size_t i = 0; i < wide.size() && i < 24; ++i) {
        o << (i > 0 ? "," : "") << wide[i];
      }
      o << "],\"kinds\":{";
      bool first = true;
      for (const auto &q : kinds) {
        o << (first ? "\"" : ",\"") << q.first << "\":" << q.second;
        first = false;
      }
      o << "}";
    } catch (const Standard_Failure &e) {
      o << ",\"error\":\"" << e.DynamicType()->Name() << "\"";
    }
    std::printf("%s,\"took\":%.3f}\n", o.str().c_str(), now() - start);
    std::fflush(stdout);
  }
  return 0;
}

bool faulty(const TopoDS_Shape &shape) {
  BOPAlgo_ArgumentAnalyzer check;
  check.SetShape1(BRepBuilderAPI_Copy(shape).Shape());
  check.SelfInterMode() = true;
  check.Perform();
  return check.HasFaulty();
}

double volume(const TopoDS_Shape &s) {
  GProp_GProps v;
  BRepGProp::VolumeProperties(s, v, 1e-9);
  return v.Mass();
}

std::string told(const TopoDS_Shape &s) {
  std::ostringstream o;
  o.precision(12);
  int solids = 0, faces = 0;
  for (TopExp_Explorer e(s, TopAbs_SOLID); e.More(); e.Next()) {
    ++solids;
  }
  for (TopExp_Explorer e(s, TopAbs_FACE); e.More(); e.Next()) {
    ++faces;
  }
  o << "\"v\":" << (solids > 0 ? volume(s) : 0.0) << ",\"solids\":" << solids << ",\"faces\":" << faces
    << ",\"valid\":" << (BRepCheck_Analyzer(s).IsValid() ? "true" : "false")
    << ",\"faulty\":" << (faces > 0 && faulty(s) ? "true" : "false");
  return o.str();
}

int run_faulty(int n, char **dirs) {
  for (int k = 0; k < n; ++k) {
    const std::string dir = dirs[k];
    std::string said;
    try {
      OCC_CATCH_SIGNALS
      TopoDS_Shape r;
      BRep_Builder builder;
      if (!BRepTools::Read(r, (dir + "/r.brep").c_str(), builder)) {
        said = "\"error\":\"unread\"";
      } else {
        said = told(r);
      }
    } catch (const Standard_Failure &e) {
      said = std::string("\"error\":\"") + e.DynamicType()->Name() + "\"";
    }
    std::printf("Y {\"flag\":\"%s\",%s}\n", dir.substr(dir.rfind('/') + 1).c_str(), said.c_str());
    std::fflush(stdout);
  }
  return 0;
}

int run_pair(int n, char **words) {
  TopoDS_Shape a, t;
  BRep_Builder builder;
  if (!BRepTools::Read(a, words[0], builder) || !BRepTools::Read(t, words[1], builder)) {
    std::printf("H {\"error\":\"unread\"}\n");
    return 1;
  }
  Bnd_Box box;
  BRepBndLib::Add(a, box, false);
  BRepBndLib::Add(t, box, false);
  const double f = 1e-6 * std::sqrt(box.SquareExtent());
  std::printf("H {\"f\":%.6g,\"base\":%.12g,\"tool\":%.12g}\n", f, volume(a), volume(t));
  for (int k = 2; k < n; ++k) {
    const std::string w = words[k];
    const double value = w.back() == 'f' ? f * (w.size() > 1 ? std::atof(w.c_str()) : 1) : std::atof(w.c_str());
    for (const char op : {'f', 'k'}) {
      std::string said;
      const double start = now();
      try {
        OCC_CATCH_SIGNALS
        std::unique_ptr<BRepAlgoAPI_BooleanOperation> m;
        if (op == 'f') {
          m = std::make_unique<BRepAlgoAPI_Fuse>();
        } else {
          m = std::make_unique<BRepAlgoAPI_Cut>();
        }
        TopTools_ListOfShape arguments, tools;
        arguments.Append(a);
        tools.Append(t);
        silico_boolean::set_up(*m, arguments, tools);
        m->SetFuzzyValue(value);
        m->Build();
        said = m->HasErrors() || !m->IsDone() ? "\"error\":\"not done\"" : told(m->Shape());
      } catch (const Standard_Failure &e) {
        said = std::string("\"error\":\"") + e.DynamicType()->Name() + "\"";
      }
      std::printf("H {\"at\":\"%s\",\"value\":%.6g,\"op\":\"%c\",%s,\"took\":%.3f}\n", w.c_str(), value, op, said.c_str(), now() - start);
      std::fflush(stdout);
    }
  }
  return 0;
}

} // namespace

int main(int argc, char **argv) {
  OSD::SetSignal(false);
  const std::string mode = argc > 1 ? argv[1] : "";
  if (mode == "gaps") {
    return run_gaps(argc - 2, argv + 2);
  }
  if (mode == "faulty") {
    return run_faulty(argc - 2, argv + 2);
  }
  if (mode == "pair" && argc > 4) {
    return run_pair(argc - 2, argv + 2);
  }
  std::fprintf(stderr, "joints gaps|faulty|pair ...\n");
  return 2;
}
