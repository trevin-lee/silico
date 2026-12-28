// Temporary, on a branch that's never merged: why a boolean comes out wrong where faces meant
// to be flush are off by rounding.
//
//   causes DIR WANT AREA    DIR (its name ends in -f, -k, or -c) holds a boolean's inputs as
//                           the kernel wrote them (a0.brep, t1.brep, ...); WANT is its volume
//                           by hand, AREA the area of the faces that meet.
//
// It prints, at Silico's own fuzzy value f: which of the inputs' vertices, edges, and faces
// OCCT took for one though they're apart, and by how much of f; the points it made where they
// cross, with the tolerance it gave each, and which of those it took for one; the pairs it
// left apart though they're within 3 f; the pieces it cut each face into, and what the result
// keeps. Then the same boolean with the fuzzy value swept from none to 12 f, each stretch of it
// that's right, wrong, invalid, or refused by OCCT.

#include "silico-kernel/cpp/boolean.h"
#include "pieces.h"

#include <BOPAlgo_PaveFiller.hxx>
#include <BOPDS_CommonBlock.hxx>
#include <BOPDS_DS.hxx>
#include <BOPDS_Interf.hxx>
#include <BOPDS_PaveBlock.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <OSD.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TColStd_ListOfInteger.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopTools_ListOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <map>
#include <memory>
#include <string>
#include <vector>

namespace {

struct Inputs {
  TopTools_ListOfShape arguments, tools;
  std::vector<std::string> names;
};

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

int count(const TopoDS_Shape &s, TopAbs_ShapeEnum t) {
  TopTools_IndexedMapOfShape m;
  if (!s.IsNull()) {
    TopExp::MapShapes(s, t, m);
  }
  return m.Extent();
}

std::string at(const gp_Pnt &p) {
  char text[120];
  std::snprintf(text, sizeof text, "(%.7f, %.7f, %.7f)", p.X(), p.Y(), p.Z());
  return text;
}

double tolerance_of(const TopoDS_Shape &s) {
  return std::max({BRep_Tool::MaxTolerance(s, TopAbs_FACE), BRep_Tool::MaxTolerance(s, TopAbs_EDGE),
                   BRep_Tool::MaxTolerance(s, TopAbs_VERTEX)});
}

double apart(const TopoDS_Shape &a, const TopoDS_Shape &b) {
  const BRepExtrema_DistShapeShape d(a, b);
  return d.IsDone() ? d.Value() : -1;
}

// Where a shape is: a vertex's point, an edge's ends, a face's plane or its radius.
std::string where(const TopoDS_Shape &s) {
  if (s.ShapeType() == TopAbs_VERTEX) {
    return at(BRep_Tool::Pnt(TopoDS::Vertex(s)));
  }
  if (s.ShapeType() == TopAbs_EDGE) {
    if (BRep_Tool::Degenerated(TopoDS::Edge(s))) {
      return "a point";
    }
    const BRepAdaptor_Curve c(TopoDS::Edge(s));
    return at(c.Value(c.FirstParameter())) + " to " + at(c.Value(c.LastParameter()));
  }
  if (s.ShapeType() != TopAbs_FACE) {
    return "";
  }
  const BRepAdaptor_Surface f(TopoDS::Face(s), false);
  char text[160];
  if (f.GetType() == GeomAbs_Plane) {
    const gp_Dir n = f.Plane().Axis().Direction();
    const gp_Pnt o = f.Plane().Location();
    std::snprintf(text, sizeof text, "plane, normal (%.7f, %.7f, %.7f), at %.7f", n.X(), n.Y(), n.Z(),
                  n.X() * o.X() + n.Y() * o.Y() + n.Z() * o.Z());
  } else if (f.GetType() == GeomAbs_Cylinder) {
    std::snprintf(text, sizeof text, "cylinder, radius %.7f", f.Cylinder().Radius());
  } else {
    std::snprintf(text, sizeof text, "surface of kind %d", int(f.GetType()));
  }
  return text;
}

// What's around a piece: its box.
std::string box_of(const TopoDS_Shape &s) {
  Bnd_Box b;
  BRepBndLib::AddOptimal(s, b, false, false);
  if (b.IsVoid()) {
    return "nothing";
  }
  double x0, y0, z0, x1, y1, z1;
  b.Get(x0, y0, z0, x1, y1, z1);
  char text[200];
  std::snprintf(text, sizeof text, "x %.5f..%.5f y %.5f..%.5f z %.5f..%.5f", x0, x1, y0, y1, z0, z1);
  return text;
}

std::unique_ptr<BRepAlgoAPI_BooleanOperation> build(char op, const Inputs &in, double fuzzy) {
  std::unique_ptr<BRepAlgoAPI_BooleanOperation> m;
  if (op == 'f') {
    m = std::make_unique<BRepAlgoAPI_Fuse>();
  } else if (op == 'k') {
    m = std::make_unique<BRepAlgoAPI_Cut>();
  } else {
    m = std::make_unique<BRepAlgoAPI_Common>();
  }
  silico_boolean::set_up(*m, in.arguments, in.tools);
  if (fuzzy >= 0) {
    m->SetFuzzyValue(fuzzy);
  }
  m->Build();
  return m;
}

// What OCCT's intersection took for one, and what it left apart.
void intersection(const Inputs &in, double f) {
  BOPAlgo_PaveFiller filler;
  TopTools_ListOfShape all;
  for (const TopoDS_Shape &s : in.arguments) {
    all.Append(s);
  }
  for (const TopoDS_Shape &s : in.tools) {
    all.Append(s);
  }
  filler.SetArguments(all);
  filler.SetFuzzyValue(f);
  filler.SetNonDestructive(true);
  filler.SetRunParallel(false);
  filler.Perform();
  BOPDS_DS &ds = *filler.PDS();
  std::vector<std::string> name(ds.NbShapes());
  std::map<std::pair<int, int>, int> numbered;
  for (int i = 0; i < ds.NbShapes(); ++i) {
    const TopAbs_ShapeEnum t = ds.ShapeInfo(i).ShapeType();
    if (t != TopAbs_VERTEX && t != TopAbs_EDGE && t != TopAbs_FACE) {
      continue;
    }
    const int rank = i < ds.NbSourceShapes() ? ds.Rank(i) : -1;
    const char *kind = t == TopAbs_VERTEX ? "V" : t == TopAbs_EDGE ? "E" : "F";
    name[i] = (rank < 0 ? std::string("new") : in.names[rank]) + "." + kind +
              std::to_string(++numbered[{rank, int(t)}]);
  }
  const double least = 1.1e-7;
  std::printf("-- taken for one, though apart\n");
  const auto told = [&](const char *what, int i, int j) {
    const double d = apart(ds.Shape(i), ds.Shape(j));
    if (d > least) {
      std::printf("  %s %s and %s: %.4g mm = %.3f f; %s | %s\n", what, name[i].c_str(), name[j].c_str(),
                  d, d / f, where(ds.Shape(i)).c_str(), where(ds.Shape(j)).c_str());
    }
  };
  for (int n = 0; n < ds.InterfVV().Length(); ++n) {
    told("vertices", ds.InterfVV()(n).Index1(), ds.InterfVV()(n).Index2());
  }
  for (int n = 0; n < ds.InterfVE().Length(); ++n) {
    told("a vertex on an edge", ds.InterfVE()(n).Index1(), ds.InterfVE()(n).Index2());
  }
  for (int n = 0; n < ds.InterfVF().Length(); ++n) {
    told("a vertex in a face", ds.InterfVF()(n).Index1(), ds.InterfVF()(n).Index2());
  }
  // Stretches of edges that lie along each other or in a face.
  const BOPDS_VectorOfListOfPaveBlock &pool = ds.PaveBlocksPool();
  std::vector<const void *> seen;
  for (int n = 0; n < pool.Length(); ++n) {
    for (const Handle(BOPDS_PaveBlock) &pb : pool(n)) {
      if (!ds.IsCommonBlock(pb)) {
        continue;
      }
      const Handle(BOPDS_CommonBlock) cb = ds.CommonBlock(pb);
      if (std::find(seen.begin(), seen.end(), cb.get()) != seen.end()) {
        continue;
      }
      seen.push_back(cb.get());
      const TopoDS_Edge edge = TopoDS::Edge(ds.Shape(pb->OriginalEdge()));
      double from, to;
      pb->Range(from, to);
      const BRepAdaptor_Curve curve(edge);
      const TopoDS_Vertex middle = BRepBuilderAPI_MakeVertex(curve.Value(0.5 * (from + to))).Vertex();
      for (const Handle(BOPDS_PaveBlock) &other : cb->PaveBlocks()) {
        if (other == pb) {
          continue;
        }
        const double d = apart(middle, ds.Shape(other->OriginalEdge()));
        if (d > least) {
          std::printf("  edges %s and %s, at %s: %.4g mm = %.3f f\n", name[pb->OriginalEdge()].c_str(),
                      name[other->OriginalEdge()].c_str(), where(middle).c_str(), d, d / f);
        }
      }
      for (const int face : cb->Faces()) {
        const double d = apart(middle, ds.Shape(face));
        if (d > least) {
          std::printf("  an edge in a face, %s and %s, at %s: %.4g mm = %.3f f\n",
                      name[pb->OriginalEdge()].c_str(), name[face].c_str(), where(middle).c_str(), d, d / f);
        }
      }
    }
  }
  // Every vertex, the inputs' and the made, by the one it ended as.
  std::map<int, std::vector<int>> ended;
  for (int i = 0; i < ds.NbShapes(); ++i) {
    if (ds.ShapeInfo(i).ShapeType() != TopAbs_VERTEX) {
      continue;
    }
    int last = i, next = -1;
    for (int n = 0; n < 50 && ds.HasShapeSD(last, next) && next != last; ++n) {
      last = next;
    }
    ended[last].push_back(i);
  }
  std::printf("-- the points it made, and what each ended as\n");
  for (const auto &group : ended) {
    double most = 0;
    int a = -1, b = -1, made = 0;
    for (const int i : group.second) {
      made += i >= ds.NbSourceShapes() ? 1 : 0;
      for (const int j : group.second) {
        const double d = BRep_Tool::Pnt(TopoDS::Vertex(ds.Shape(i))).Distance(BRep_Tool::Pnt(TopoDS::Vertex(ds.Shape(j))));
        if (d > most) {
          most = d;
          a = i;
          b = j;
        }
      }
    }
    if (made == 0) {
      continue;
    }
    const TopoDS_Vertex v = TopoDS::Vertex(ds.Shape(group.first));
    std::printf("  %s %s tolerance %.4g = %.3f f", name[group.first].c_str(), where(v).c_str(),
                BRep_Tool::Tolerance(v), BRep_Tool::Tolerance(v) / f);
    if (group.second.size() > 1) {
      std::printf(", of %d points", int(group.second.size()));
      if (most > least) {
        std::printf(", the farthest two %.4g mm = %.3f f apart: %s and %s", most, most / f, name[a].c_str(), name[b].c_str());
      }
    }
    std::printf("\n");
    if (most > least && group.second.size() <= 8) {
      for (const int i : group.second) {
        const TopoDS_Vertex one = TopoDS::Vertex(ds.Shape(i));
        std::printf("      %s %s tolerance %.4g = %.3f f\n", name[i].c_str(), where(one).c_str(),
                    BRep_Tool::Tolerance(one), BRep_Tool::Tolerance(one) / f);
      }
    }
  }
  std::printf("-- left apart, though within 3 f\n");
  int shown = 0;
  for (auto one = ended.begin(); one != ended.end(); ++one) {
    for (auto two = std::next(one); two != ended.end(); ++two) {
      const TopoDS_Vertex v = TopoDS::Vertex(ds.Shape(one->first)), w = TopoDS::Vertex(ds.Shape(two->first));
      const double d = BRep_Tool::Pnt(v).Distance(BRep_Tool::Pnt(w));
      if (d <= 3 * f && ++shown <= 60) {
        std::printf("  %s and %s: %.4g mm = %.3f f; tolerances %.3f f, %.3f f; %s\n", name[one->first].c_str(),
                    name[two->first].c_str(), d, d / f, BRep_Tool::Tolerance(v) / f, BRep_Tool::Tolerance(w) / f,
                    where(v).c_str());
      }
    }
  }
  std::printf("  (%d in all)\n", shown);
}

// The pieces each face was cut into, and which the result keeps.
void pieces(BRepAlgoAPI_BooleanOperation &m, const Inputs &in, char op) {
  TopTools_IndexedMapOfShape kept;
  TopExp::MapShapes(m.Shape(), TopAbs_FACE, kept);
  const TopTools_DataMapOfShapeListOfShape &images = m.Builder()->Images();
  const TopTools_DataMapOfShapeShape &same = m.Builder()->ShapesSD();
  std::printf("-- each face's pieces\n");
  size_t n = 0;
  for (const TopTools_ListOfShape *list : {&in.arguments, &in.tools}) {
    for (const TopoDS_Shape &s : *list) {
      int number = 0;
      for (TopExp_Explorer e(s, TopAbs_FACE); e.More(); e.Next()) {
        ++number;
        TopTools_ListOfShape made;
        if (images.IsBound(e.Current())) {
          made = images.Find(e.Current());
        } else {
          made.Append(e.Current());
        }
        double total = 0;
        for (const TopoDS_Shape &piece : made) {
          total += area_of(piece);
        }
        const double whole = area_of(e.Current());
        std::printf("  %s.F%d, %s, area %.7f: %d pieces, %.7f in all%s\n", in.names[n].c_str(), number,
                    where(e.Current()).c_str(), whole, made.Extent(), total,
                    std::abs(total - whole) > 1e-4 * whole ? "  <== NOT THE FACE'S" : "");
        for (const TopoDS_Shape &piece : made) {
          std::printf("      area %.7f, %s, %d edges, tolerance %.3g%s%s\n", area_of(piece), box_of(piece).c_str(),
                      count(piece, TopAbs_EDGE), tolerance_of(piece), kept.Contains(piece) ? ", kept" : ", left out",
                      same.IsBound(piece) ? ", one with another input's" : "");
        }
      }
      ++n;
    }
  }
  const probe::Pieces c = probe::check_pieces(m, in.arguments, in.tools, op);
  std::printf("  by a point of each: %d wrong of %d, %d unsure\n", c.wrong, c.pieces, c.unsure);
  for (size_t k = 0; k < c.wrong_at.size() && k < 12; ++k) {
    std::printf("      wrong at %s, of %s\n", at(c.wrong_at[k].first).c_str(), in.names[c.wrong_at[k].second].c_str());
  }
}

void result(const TopoDS_Shape &r) {
  std::printf("-- the result: volume %.10g, %d solids, valid %d, tolerance %.4g\n", volume_of(r), count(r, TopAbs_SOLID),
              int(BRepCheck_Analyzer(r).IsValid()), tolerance_of(r));
  int number = 0;
  for (TopExp_Explorer e(r, TopAbs_FACE); e.More() && number < 40; e.Next()) {
    std::printf("  F%d, %s, area %.7f, %s\n", ++number, where(e.Current()).c_str(), area_of(e.Current()),
                box_of(e.Current()).c_str());
    if (count(r, TopAbs_FACE) <= 24) {
      for (TopExp_Explorer v(e.Current(), TopAbs_EDGE); v.More(); v.Next()) {
        std::printf("      %s, tolerance %.3g\n", where(v.Current()).c_str(), BRep_Tool::Tolerance(TopoDS::Edge(v.Current())));
      }
    }
  }
}

// The boolean as its fuzzy value goes up: each stretch that ends the same way.
void sweep(char op, const Inputs &in, double f, double want, double area) {
  std::printf("-- with the fuzzy value swept, in f\n");
  std::string last;
  double from = 0, value = 0, off = 0;
  const auto told = [&](double to) {
    if (!last.empty()) {
      std::printf("SWEEP %s from %.2f to %.2f f, e.g. volume %.10g, off %.4g\n", last.c_str(), from, to, value, off);
    }
  };
  double k = 0, before = 0;
  for (int n = 0; k <= 12.0001; ++n) {
    std::string how;
    double v = 0;
    try {
      OCC_CATCH_SIGNALS
      auto m = build(op, in, k * f);
      if (m->HasErrors() || !m->IsDone()) {
        how = "OCCT's error";
      } else {
        v = volume_of(m->Shape());
        const bool right = std::abs(v - want) <= area * 6 * std::max(1.0, k) * f + 1e-9 * want;
        const double tolerance = tolerance_of(m->Shape());
        how = !BRepCheck_Analyzer(m->Shape()).IsValid() ? "invalid"
              : !right                                  ? "WRONG"
              : tolerance > 100 * f                     ? "right volume, a tolerance over 100 f"
                                                        : "right";
      }
    } catch (const Standard_Failure &e) {
      how = std::string("threw ") + e.DynamicType()->Name();
    }
    if (how != last) {
      told(before);
      last = how;
      from = k;
      value = v;
      off = v - want;
    }
    before = k;
    k += k < 3 ? 0.05 : 0.25;
  }
  told(before);
}

} // namespace

int main(int argc, char **argv) {
  if (argc < 4) {
    return 2;
  }
  OSD::SetSignal(Standard_False);
  const std::string dir = argv[1];
  const char op = dir.back();
  const double want = std::atof(argv[2]), area = std::atof(argv[3]);
  Inputs in;
  BRep_Builder builder;
  for (int i = 0; i < 2000; ++i) {
    TopoDS_Shape s;
    const std::string a = dir + "/a" + std::to_string(i) + ".brep", t = dir + "/t" + std::to_string(i) + ".brep";
    if (std::ifstream(a).good() && BRepTools::Read(s, a.c_str(), builder)) {
      in.arguments.Append(s);
      in.names.push_back("base" + (i > 0 ? std::to_string(i) : std::string()));
    } else if (std::ifstream(t).good() && BRepTools::Read(s, t.c_str(), builder)) {
      in.tools.Append(s);
      in.names.push_back("tool" + std::to_string(i));
    } else {
      break;
    }
  }
  if (in.arguments.IsEmpty() || in.tools.IsEmpty()) {
    std::printf("unread: %s\n", dir.c_str());
    return 1;
  }
  int ended = 0;
  try {
    OCC_CATCH_SIGNALS
    auto m = build(op, in, -1);
    const double f = m->FuzzyValue();
    std::printf("-- %c of %d and %d, f %.6g, want %.10g\n", op, in.arguments.Extent(), in.tools.Extent(), f, want);
    result(m->Shape());
    pieces(*m, in, op);
    intersection(in, f);
    std::fflush(stdout);
    sweep(op, in, f, want, area);
  } catch (const Standard_Failure &e) {
    std::printf("threw %s: %s\n", e.DynamicType()->Name(), e.GetMessageString());
    ended = 1;
  }
  std::fflush(stdout);
  return ended;
}
