// The mesh worker's C++: see mesh.h. The settings are docs/study/simulation-mesher.md's (section
// 8), whose measurements are why each is what it is; changing one changes every mesh.

#include "silico-kernel/cpp/mesh.h"
#include "silico-kernel/cpp/bytes.h"
#include "silico-kernel/src/bin/silico-mesh-worker.rs.h"

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_BuilderAlgo.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <BinTools.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_DataMapOfShapeInteger.hxx>
#include <TopTools_IndexedDataMapOfShapeListOfShape.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopTools_ListOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>

#include <gmsh.h>

#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstdint>
#include <exception>
#include <istream>
#include <map>
#include <memory>
#include <new>
#include <numeric>
#include <set>
#include <stdexcept>
#include <string>
#include <tuple>
#include <utility>
#include <vector>

// third_party/gmsh/rand.c: what Gmsh draws its random numbers from.
extern "C" void silico_srand(unsigned seed);

namespace silico {
namespace {

using Tags = std::vector<std::pair<int, int>>;

// Gmsh's own numbers for its elements.
constexpr int LINE2 = 1, TRIANGLE3 = 2, LINE3 = 8, TRIANGLE6 = 9, TETRAHEDRON10 = 11;

// What this worker, or what it knows of Gmsh and OCCT, got wrong: a fault of Silico's, never the
// solid's.
struct Fault {
  const char *what;
};

// ---- The solid, as it's handed to Gmsh --------------------------------------------------

// What Gmsh is given, and which of the solid's faces and edges each of its own is or is a piece
// of, by number; none for an edge a cut made inside a face.
struct Given {
  TopoDS_Shape shape;
  TopTools_DataMapOfShapeInteger faces;
  TopTools_DataMapOfShapeInteger edges;
};

// Four arcs across a face that's a torus all the way round both ways, from its own edges to half
// way between them and on, which cut it in four; none for any other face. Gmsh can't be counted
// on to mesh a whole torus: most it refuses.
void cut_across(const TopoDS_Face &face, TopTools_ListOfShape &arcs) {
  if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Torus) {
    return;
  }
  double u1, u2, v1, v2;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  const double round = 2 * M_PI - 1e-6;
  if (u2 - u1 < round || v2 - v1 < round) {
    return;
  }
  const double u = (u1 + u2) / 2, v = (v1 + v2) / 2;
  const Handle(Geom_Surface) torus = BRep_Tool::Surface(face);
  const Handle(Geom_Curve) tube = torus->UIso(u), ring = torus->VIso(v);
  const std::tuple<Handle(Geom_Curve), double, double> halves[] = {
      {tube, v1, v}, {tube, v, v2}, {ring, u1, u}, {ring, u, u2}};
  for (const auto &[circle, from, to] : halves) {
    arcs.Append(BRepBuilderAPI_MakeEdge(circle, from, to).Edge());
  }
}

// Each of the solid's faces or edges, by number, for each piece it was `cut` into. Refused if a
// piece is two's: its facets would be given one's number for the other's.
void name_pieces(const TopTools_IndexedMapOfShape &own, BRepAlgoAPI_BuilderAlgo &cut,
                 TopTools_DataMapOfShapeInteger &names) {
  for (int number = 1; number <= own.Extent(); number++) {
    TopTools_ListOfShape pieces = cut.Modified(own(number));
    if (pieces.IsEmpty()) {
      pieces.Append(own(number));
    }
    for (const TopoDS_Shape &piece : pieces) {
      if (!names.Bind(piece, number) && names.Find(piece) != number) {
        throw Fault{"two of the solid's elements were cut into one piece"};
      }
    }
  }
}

// The solid as Gmsh is given it: as it is, or with each face that's a whole torus cut in four, so
// it has edges to start from. OCCT says what it cut each face and edge into, and a face it
// doesn't account for is refused, never looked for. One it can't cut is given as it is, and Gmsh
// says what it makes of it.
Given given_to_gmsh(const TopoDS_Shape &solid) {
  TopTools_IndexedMapOfShape faces, edges;
  TopExp::MapShapes(solid, TopAbs_FACE, faces);
  TopExp::MapShapes(solid, TopAbs_EDGE, edges);
  Given given;
  TopTools_ListOfShape together;
  together.Append(solid);
  for (int f = 1; f <= faces.Extent(); f++) {
    cut_across(TopoDS::Face(faces(f)), together);
  }
  if (together.Extent() > 1) {
    BRepAlgoAPI_BuilderAlgo cut;
    cut.SetArguments(together);
    cut.SetNonDestructive(true);
    cut.SetRunParallel(false);
    cut.Build();
    if (!cut.HasErrors() && cut.Modified(solid).Extent() == 1) {
      given.shape = cut.Modified(solid).First();
      name_pieces(faces, cut, given.faces);
      name_pieces(edges, cut, given.edges);
      for (TopExp_Explorer face(given.shape, TopAbs_FACE); face.More(); face.Next()) {
        if (!given.faces.IsBound(face.Current())) {
          throw Fault{"OCCT doesn't say which of the solid's faces one it cut was"};
        }
      }
      return given;
    }
  }
  given.shape = solid;
  for (int f = 1; f <= faces.Extent(); f++) {
    given.faces.Bind(faces(f), f);
  }
  for (int e = 1; e <= edges.Extent(); e++) {
    given.edges.Bind(edges(e), e);
  }
  return given;
}

// ---- Gmsh's numbers and the solid's -----------------------------------------------------

// The solid's face or edge each of Gmsh's is of, by Gmsh's number for it (none, for an edge a
// cut made), and the faces of the solid each of Gmsh's edges joins.
struct Numbers {
  std::map<int, uint32_t> face, edge;
  std::map<int, std::set<uint32_t>> joined;
};

// `given` imported, Gmsh's number for each element of it paired with the solid's own. Gmsh
// answers with its number for each solid, face, edge, and vertex in the order OCCT explores them,
// so exploring them again says which is which: never its own numbering, assumed to be OCCT's.
Numbers import(const Given &given) {
  Tags tags;
  gmsh::model::occ::importShapesNativePointer(&given.shape, tags, false);
  TopTools_IndexedDataMapOfShapeListOfShape joins;
  TopExp::MapShapesAndAncestors(given.shape, TopAbs_EDGE, TopAbs_FACE, joins);
  Numbers numbers;
  const auto pair_up = [](std::map<int, uint32_t> &all, int tag, uint32_t number) {
    if (!all.emplace(tag, number).second && all[tag] != number) {
      throw Fault{"Gmsh gave two of the solid's elements one number"};
    }
  };
  auto next = tags.begin();
  const std::pair<int, TopAbs_ShapeEnum> kinds[] = {
      {3, TopAbs_SOLID}, {2, TopAbs_FACE}, {1, TopAbs_EDGE}, {0, TopAbs_VERTEX}};
  for (const auto &[dimension, kind] : kinds) {
    for (TopExp_Explorer element(given.shape, kind); element.More(); element.Next(), ++next) {
      if (next == tags.end() || next->first != dimension) {
        throw Fault{"Gmsh took the solid's elements in another order than OCCT gives them"};
      }
      const TopoDS_Shape &shape = element.Current();
      if (kind == TopAbs_FACE) {
        pair_up(numbers.face, next->second, uint32_t(given.faces.Find(shape)));
      } else if (kind == TopAbs_EDGE) {
        const int *own = given.edges.Seek(shape);
        pair_up(numbers.edge, next->second, own ? uint32_t(*own) : 0);
        if (joins.Contains(shape)) {
          for (const TopoDS_Shape &face : joins.FindFromKey(shape)) {
            numbers.joined[next->second].insert(uint32_t(given.faces.Find(face)));
          }
        }
      }
    }
  }
  if (next != tags.end()) {
    throw Fault{"Gmsh took more elements than the solid has"};
  }
  gmsh::model::occ::synchronize();
  return numbers;
}

// ---- What stops a mesh ------------------------------------------------------------------

// Whether an allocation was refused since this was made. Gmsh catches what's thrown for one and
// throws another of its own that doesn't say so, or none.
class MemoryWatch {
public:
  MemoryWatch() {
    refused = false;
    before = std::set_new_handler([] {
      refused = true;
      std::set_new_handler(nullptr); // so the allocation, tried again, throws
    });
  }
  ~MemoryWatch() { std::set_new_handler(before); }
  // `words`: Gmsh's, or OCCT's, for what it threw; some of it asks malloc and says so itself.
  bool ran_out(const std::string &words) const {
    return refused || words.find("Out of memory") != std::string::npos ||
           words.find("Standard_OutOfMemory") != std::string::npos;
  }

private:
  static bool refused;
  std::new_handler before;
};
bool MemoryWatch::refused = false;

// Thrown from Gmsh's size callback, whose catch throws another in its place.
struct Stopped {};

// The fewest pieces the edges could be made in: each as long as `size` or shorter.
uint64_t fewest_pieces(const TopoDS_Shape &shape, double size) {
  TopTools_IndexedMapOfShape edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  double pieces = 0;
  for (int e = 1; e <= edges.Extent(); e++) {
    const TopoDS_Edge &edge = TopoDS::Edge(edges(e));
    if (!BRep_Tool::Degenerated(edge)) {
      GProp_GProps length;
      BRepGProp::LinearProperties(edge, length);
      pieces += std::floor(length.Mass() / size);
    }
  }
  return pieces < 1e18 ? uint64_t(pieces) : UINT64_C(1000000000000000000);
}

std::size_t count_nodes() {
  std::vector<std::size_t> tags;
  std::vector<double> at, parameters;
  gmsh::model::mesh::getNodes(tags, at, parameters, -1, -1, false, false);
  return tags.size();
}

std::size_t count_triangles() {
  std::vector<int> kinds;
  std::vector<std::vector<std::size_t>> triangles, nodes;
  gmsh::model::mesh::getElements(kinds, triangles, nodes, 2);
  return triangles.empty() ? 0 : triangles.front().size();
}

// ---- What Gmsh was at fault on ----------------------------------------------------------

// Every number `words` give right after `what`.
std::vector<int> numbers_after(const std::string &words, const std::string &what) {
  std::vector<int> found;
  for (size_t at = words.find(what); at != std::string::npos; at = words.find(what, at)) {
    at += what.size();
    int number = 0;
    for (; at < words.size() && std::isdigit(static_cast<unsigned char>(words[at])) != 0 &&
           number < 100000000;
         at++) {
      number = number * 10 + (words[at] - '0');
    }
    found.push_back(number);
  }
  return found;
}

// The solid's faces Gmsh names in `words`, a face by its number, an edge by the faces it joins;
// or, if it names none and failed at the faces, the one it had last said it was meshing.
std::set<uint32_t> faces_at_fault(const std::string &words, bool at_faces,
                                  const Numbers &numbers) {
  std::set<uint32_t> faces;
  const auto blame = [&](const std::string &said) {
    for (int tag : numbers_after(said, "surface ")) {
      if (const auto face = numbers.face.find(tag); face != numbers.face.end()) {
        faces.insert(face->second);
      }
    }
  };
  blame(words);
  for (int tag : numbers_after(words, "curve ")) {
    if (const auto edge = numbers.joined.find(tag); edge != numbers.joined.end()) {
      faces.insert(edge->second.begin(), edge->second.end());
    }
  }
  if (faces.empty() && at_faces) {
    std::vector<std::string> log;
    gmsh::logger::get(log);
    const auto last = std::find_if(log.rbegin(), log.rend(), [](const std::string &line) {
      return line.find("Meshing surface ") != std::string::npos;
    });
    if (last != log.rend()) {
      blame(*last);
    }
  }
  return faces;
}

// ---- The mesh, read back ----------------------------------------------------------------

// The nodes of every element of one kind on each of Gmsh's entities of `dimension`, `each` given
// the entity's number and the nodes of its elements, one after another, counted from 0 in the
// order of `place`. Refused if Gmsh made an element of another kind.
template <typename Each>
void read_elements(int dimension, int kind, const std::vector<uint32_t> &place, Each each) {
  Tags entities;
  gmsh::model::getEntities(entities, dimension);
  for (const auto &[_, tag] : entities) {
    std::vector<int> kinds;
    std::vector<std::vector<std::size_t>> elements, nodes;
    gmsh::model::mesh::getElements(kinds, elements, nodes, dimension, tag);
    for (size_t k = 0; k < kinds.size(); k++) {
      if (kinds[k] != kind) {
        throw Fault{"Gmsh made an element of another kind than it was asked for"};
      }
      std::vector<uint32_t> at(nodes[k].size());
      std::transform(nodes[k].begin(), nodes[k].end(), at.begin(),
                     [&](std::size_t node) { return place.at(node); });
      each(tag, at);
    }
  }
}

// Gmsh's mesh in the worker's terms.
void read_mesh(const Numbers &numbers, MeshOut &out) {
  std::vector<std::size_t> tags;
  std::vector<double> at, parameters;
  gmsh::model::mesh::getNodes(tags, at, parameters, -1, -1, false, false);
  std::vector<std::size_t> order(tags.size());
  std::iota(order.begin(), order.end(), std::size_t(0));
  std::sort(order.begin(), order.end(),
            [&](std::size_t a, std::size_t b) { return tags[a] < tags[b]; });
  // Each node's place by Gmsh's number for it. A number no node has reads as no place there is,
  // which the core refuses.
  std::vector<uint32_t> place(tags.empty() ? 0 : tags[order.back()] + 1, UINT32_MAX);
  for (std::size_t from : order) {
    place[tags[from]] = uint32_t(out.nodes_.size() / 3);
    out.nodes_.insert(out.nodes_.end(), &at[3 * from], &at[3 * from] + 3);
  }
  read_elements(3, TETRAHEDRON10, place, [&](int, const std::vector<uint32_t> &nodes) {
    for (size_t i = 0; i < nodes.size(); i += 10) {
      out.elements_.insert(out.elements_.end(), &nodes[i], &nodes[i] + 10);
      // Gmsh has the middle from the third corner to the fourth before the second's.
      std::swap(out.elements_.end()[-1], out.elements_.end()[-2]);
    }
  });
  const auto numbered = [&](int dimension, int kind, size_t each, uint32_t number_of_none,
                            const std::map<int, uint32_t> &number, std::vector<uint32_t> &into) {
    read_elements(dimension, kind, place, [&](int tag, const std::vector<uint32_t> &nodes) {
      const uint32_t own = number.at(tag);
      for (size_t i = 0; own != number_of_none && i < nodes.size(); i += each) {
        into.push_back(own);
        into.insert(into.end(), &nodes[i], &nodes[i] + each);
      }
    });
  };
  numbered(2, TRIANGLE6, 6, UINT32_MAX, numbers.face, out.facets_);
  numbered(1, LINE3, 3, 0, numbers.edge, out.pieces_); // none for an edge the solid hasn't
}

// What's made so far of the edges (`dimension` 1) or of the skin (2): where the corners are of each
// piece or triangle, one after another, and Gmsh's number for the edge or face each is of.
struct Made {
  std::vector<double> corners;
  std::vector<uint32_t> of;
};

Made made_so_far(int dimension) {
  std::vector<std::size_t> tags;
  std::vector<double> at, parameters;
  gmsh::model::mesh::getNodes(tags, at, parameters, -1, -1, false, false);
  const auto last = std::max_element(tags.begin(), tags.end());
  std::vector<uint32_t> place(tags.empty() ? 0 : *last + 1);
  for (std::size_t i = 0; i < tags.size(); i++) {
    place[tags[i]] = uint32_t(i);
  }
  Made made;
  read_elements(dimension, dimension == 1 ? LINE2 : TRIANGLE3, place,
                [&](int tag, const std::vector<uint32_t> &nodes) {
                  for (uint32_t node : nodes) {
                    made.corners.insert(made.corners.end(), &at[3 * size_t(node)],
                                        &at[3 * size_t(node)] + 3);
                  }
                  made.of.insert(made.of.end(), nodes.size() / size_t(dimension + 1),
                                 uint32_t(tag));
                });
  return made;
}

// ---- The mesh ---------------------------------------------------------------------------

// How far a mesh got, for what stopped it.
struct Progress {
  int dimension = 0;           // what's being meshed: 1, the edges; 2, the faces; 3, the volume
  std::size_t stopped_at = 0;  // the corners made when the worker stopped it, if it did
  Numbers numbers;
};

// Gmsh started, with every setting but its elements' order. It's left as it is after, since a
// process meshes one solid, and taking a mesh of a million nodes apart takes a second. Another in
// the same process starts as the first did.
void start_gmsh(const MeshHow &how) {
  silico_srand(1);
  if (gmsh::isInitialized() != 0) {
    gmsh::clear();
  } else {
    // Its settings are those below, and no file's or variable's. (It looks for its flags from the
    // first word on, but takes that one for a program's name, and refuses this one after it.)
    std::string flag = "-noenv";
    char *words[] = {flag.data(), nullptr};
    gmsh::initialize(1, words, false, false);
    gmsh::option::setNumber("General.Terminal", 0); // it logs, and the worker reads that
    gmsh::logger::start();
  }
  const std::pair<const char *, double> settings[] = {
      {"General.NumThreads", 1},
      {"Mesh.Algorithm3D", 1},
      {"Mesh.MeshSizeMax", how.size},
      {"Mesh.MeshSizeMin", how.least},
      // Gmsh keeps it as an int.
      {"Mesh.MeshSizeFromCurvature", std::min<double>(how.per_turn, INT32_MAX)},
      // Along an edge, for which Gmsh takes its root as the slope. In faces and in the volume it
      // would spread the sizes at the rim, whatever the growth: `beside` answers for those.
      {"Mesh.SmoothRatio", (1 + how.growth) * (1 + how.growth)},
      {"Mesh.MeshSizeExtendFromBoundary", 0},
      {"Mesh.Optimize", 1},
      {"Mesh.OptimizeNetgen", 1},
      {"Mesh.SecondOrderLinear", 0}, // middles on the curved faces
      {"Mesh.HighOrderOptimize", 0}, // the core straightens what folds
  };
  for (const auto &[option, value] : settings) {
    gmsh::option::setNumber(option, value);
  }
}

// `solid` meshed, into `out`; or as far as `progress` says, and what Gmsh, OCCT, or the size
// callback threw. `beside` is told what's made, and says how large the next may be beside it.
void mesh(const TopoDS_Shape &solid, const MeshHow &how, Beside &beside, Progress &progress,
          MeshOut &out) {
  const auto stop = [&out](MeshEnd end, uint64_t nodes) {
    out.end_ = end;
    out.count_ = nodes;
  };
  const Given given = given_to_gmsh(solid);
  if (const uint64_t pieces = fewest_pieces(given.shape, how.size); pieces > how.most_nodes) {
    return stop(MeshEnd::Stopped, pieces);
  }
  start_gmsh(how);
  progress.numbers = import(given);
  // Each vertex is given the size asked for: at one with none, Gmsh takes a tenth of the solid's.
  Tags vertices;
  gmsh::model::getEntities(vertices, 0);
  gmsh::model::mesh::setSize(vertices, how.size);
  // Asked for the size at each point where Gmsh thinks of putting a node: what Gmsh had worked
  // out, or less, beside what's small. It's also what stops a mesh: the corners alone past the
  // cap are a mesh several times past it, and one far past it would take all the memory there
  // is before it was done.
  std::size_t cleared = 0; // the corners of a mesh thrown away, whose numbers Gmsh goes on from
  const auto size_at = [&](int dimension, int tag, double x, double y, double z, double size) {
    std::size_t corners = 0;
    gmsh::model::mesh::getMaxNodeTag(corners);
    corners -= std::min(corners, cleared);
    if (corners > how.most_nodes) {
      progress.stopped_at = corners;
      throw Stopped();
    }
    if (progress.dimension > 1) {
      return beside.size_at(x, y, z, size);
    }
    // At an edge's end Gmsh asks for the vertex and for the edge, and takes the less.
    return dimension == 1 ? beside.size_along(uint32_t(tag), x, y, z, size) : size;
  };
  gmsh::model::mesh::setSizeCallback(size_at);
  // Corners first: the middles are put in once, when the whole mesh is made.
  gmsh::option::setNumber("Mesh.ElementOrder", 1);
  progress.dimension = 1;
  gmsh::model::mesh::generate(1);
  const auto edges_made = [&beside] {
    const Made made = made_so_far(1);
    beside.edges_made({made.corners.data(), made.corners.size()}, {made.of.data(), made.of.size()});
  };
  // Each edge was made without a thought for the others, so they're all made again.
  edges_made();
  gmsh::model::mesh::getMaxNodeTag(cleared);
  gmsh::model::mesh::clear();
  gmsh::model::mesh::generate(1);
  edges_made();
  progress.dimension = 2;
  gmsh::model::mesh::generate(2);
  progress.dimension = 3;
  const Made skin_made = made_so_far(2);
  beside.skin_made({skin_made.corners.data(), skin_made.corners.size()});
  // A closed skin has three sides to every two triangles, and each side a middle.
  if (const uint64_t skin = count_nodes() + count_triangles() * 3 / 2; skin > how.most_nodes) {
    return stop(MeshEnd::Stopped, skin);
  }
  gmsh::option::setNumber("Mesh.ElementOrder", 2);
  gmsh::model::mesh::generate(3);
  if (const uint64_t nodes = count_nodes(); nodes > how.most_nodes) {
    return stop(MeshEnd::TooMany, nodes);
  }
  std::vector<int> kinds;
  gmsh::model::mesh::getElementTypes(kinds, 3);
  if (kinds.empty()) {
    // It leaves the inside of a skin that isn't closed empty, and says nothing.
    std::string words;
    gmsh::logger::getLastError(words);
    throw std::runtime_error(words);
  }
  read_mesh(progress.numbers, out);
  out.end_ = MeshEnd::Meshed;
}

} // namespace

std::unique_ptr<MeshOut> mesh_solid(rust::Slice<const uint8_t> brep, const MeshHow &how,
                                    Beside &beside) {
  ByteStreamBuf buffer(reinterpret_cast<const char *>(brep.data()), brep.size());
  std::istream in(&buffer);
  TopoDS_Shape solid;
  BinTools::Read(solid, in);
  if (solid.IsNull()) {
    throw Standard_Failure("not a B-rep");
  }
  auto out = std::make_unique<MeshOut>();
  const MemoryWatch memory;
  Progress progress;
  try {
    mesh(solid, how, beside, progress, *out);
    return out;
  } catch (const Fault &fault) {
    out->end_ = MeshEnd::Fault;
    out->words_ = fault.what;
    return out;
  } catch (const std::exception &e) {
    out->words_ = e.what();
  } catch (const Standard_Failure &e) {
    out->words_ = std::string(e.DynamicType()->Name()) + ": " + e.GetMessageString();
  } catch (...) {
    // A Stopped that came through as it was, or a number of Gmsh's.
  }
  if (progress.stopped_at > 0) {
    out->end_ = MeshEnd::Stopped;
    out->count_ = progress.stopped_at;
  } else if (memory.ran_out(out->words_)) {
    out->end_ = MeshEnd::OutOfMemory;
  } else {
    out->end_ = MeshEnd::Failed;
    const auto faces = faces_at_fault(out->words_, progress.dimension == 2, progress.numbers);
    out->at_fault_.assign(faces.begin(), faces.end());
  }
  return out;
}

} // namespace silico
