// The mesh worker's C++: see mesh.h. The settings are docs/study/simulation-mesher.md's (section
// 8, and section 4 for what holds the elements' growth), which has why each is what it is; changing
// one changes every mesh.

#include "silico-kernel/cpp/mesh.h"
#include "silico-kernel/cpp/bytes.h"
#include "silico-kernel/cpp/cuts.h"
#include "silico-kernel/src/bin/silico-mesh-worker.rs.h"

#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <BinTools.hxx>
#include <GProp_GProps.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedDataMapOfShapeListOfShape.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>

#include <gmsh.h>

#include <algorithm>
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

// ---- Gmsh's numbers and the solid's -----------------------------------------------------

// The solid's face or edge each of Gmsh's is of, by Gmsh's number for it (0, for an edge a cut
// made), and the faces of the solid each of Gmsh's edges joins.
struct Numbers {
  std::map<int, uint32_t> face, edge;
  std::map<int, std::set<uint32_t>> joined;
};

// `given` imported, Gmsh's number for each element of it paired with the solid's own. Gmsh
// answers with its number for each solid, face, edge, and vertex in the order OCCT explores them,
// so exploring them again says which is which: never its own numbering, assumed to be OCCT's.
Numbers import(const Cut &given) {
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
class RefusedAllocations {
public:
  RefusedAllocations() {
    refused = false;
    before = std::set_new_handler([] {
      refused = true;
      std::set_new_handler(nullptr); // so the allocation, tried again, throws
    });
  }
  ~RefusedAllocations() { std::set_new_handler(before); }
  // `words`: Gmsh's, or OCCT's, for what it threw; some of it asks malloc and says so itself.
  bool ran_out(const std::string &words) const {
    return refused || words.find("Out of memory") != std::string::npos ||
           words.find("Standard_OutOfMemory") != std::string::npos;
  }

private:
  static bool refused;
  std::new_handler before;
};
bool RefusedAllocations::refused = false;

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

// Gmsh's errors since it was started, first to last.
std::vector<std::string> errors() {
  const std::string error = "Error: ";
  std::vector<std::string> log, found;
  gmsh::logger::get(log);
  for (const std::string &line : log) {
    if (line.rfind(error, 0) == 0) {
      found.push_back(line.substr(error.size()));
    }
  }
  return found;
}

// ---- The mesh, read back ----------------------------------------------------------------

// Gmsh's nodes, in the order of its numbers for them: where each is, one after another, and each
// one's place among them by its number.
class Nodes {
public:
  Nodes() {
    std::vector<std::size_t> tags;
    std::vector<double> given, parameters;
    gmsh::model::mesh::getNodes(tags, given, parameters, -1, -1, false, false);
    std::vector<std::size_t> order(tags.size());
    std::iota(order.begin(), order.end(), std::size_t(0));
    std::sort(order.begin(), order.end(),
              [&](std::size_t a, std::size_t b) { return tags[a] < tags[b]; });
    places.assign(tags.empty() ? 0 : tags[order.back()] + 1, NONE);
    at.reserve(given.size());
    for (std::size_t from : order) {
      places[tags[from]] = uint32_t(at.size() / 3);
      at.insert(at.end(), &given[3 * from], &given[3 * from] + 3);
    }
  }
  uint32_t place(std::size_t tag) const {
    if (tag >= places.size() || places[tag] == NONE) {
      throw Fault{"Gmsh gave an element a node that isn't in its mesh"};
    }
    return places[tag];
  }

  std::vector<double> at;

private:
  static constexpr uint32_t NONE = UINT32_MAX;
  std::vector<uint32_t> places;
};

// The nodes of every element of one kind on each of Gmsh's entities of `dimension`, `each` given
// the entity's number and the places of its elements' nodes, one after another. Refused if Gmsh
// made an element of another kind.
template <typename Each>
void read_elements(int dimension, int kind, const Nodes &nodes, Each each) {
  Tags entities;
  gmsh::model::getEntities(entities, dimension);
  for (const auto &[_, tag] : entities) {
    std::vector<int> kinds;
    std::vector<std::vector<std::size_t>> elements, of;
    gmsh::model::mesh::getElements(kinds, elements, of, dimension, tag);
    for (size_t k = 0; k < kinds.size(); k++) {
      if (kinds[k] != kind) {
        throw Fault{"Gmsh made an element of another kind than it was asked for"};
      }
      std::vector<uint32_t> places(of[k].size());
      std::transform(of[k].begin(), of[k].end(), places.begin(),
                     [&](std::size_t node) { return nodes.place(node); });
      each(tag, places);
    }
  }
}

// Gmsh's mesh in the worker's terms.
void read_mesh(const Numbers &numbers, MeshOut &out) {
  Nodes nodes;
  read_elements(3, TETRAHEDRON10, nodes, [&](int, const std::vector<uint32_t> &of) {
    for (size_t i = 0; i < of.size(); i += 10) {
      out.elements_.insert(out.elements_.end(), &of[i], &of[i] + 10);
      // Gmsh has the middle from the third corner to the fourth before the second's.
      std::swap(out.elements_.end()[-1], out.elements_.end()[-2]);
    }
  });
  const auto numbered = [&](int dimension, int kind, size_t each, uint32_t number_of_none,
                            const std::map<int, uint32_t> &number, std::vector<uint32_t> &into) {
    read_elements(dimension, kind, nodes, [&](int tag, const std::vector<uint32_t> &of) {
      const uint32_t own = number.at(tag);
      for (size_t i = 0; own != number_of_none && i < of.size(); i += each) {
        into.push_back(own);
        into.insert(into.end(), &of[i], &of[i] + each);
      }
    });
  };
  numbered(2, TRIANGLE6, 6, UINT32_MAX, numbers.face, out.facets_);
  numbered(1, LINE3, 3, 0, numbers.edge, out.pieces_); // none for an edge the solid hasn't
  out.nodes_ = std::move(nodes.at);
}

// What's made so far of the edges (`dimension` 1) or of the skin (2): where the corners are of each
// piece or triangle, one after another, and Gmsh's number for the edge or face each is of.
struct Made {
  std::vector<double> corners;
  std::vector<uint32_t> of;
};

Made made_so_far(int dimension) {
  const Nodes nodes;
  Made made;
  read_elements(dimension, dimension == 1 ? LINE2 : TRIANGLE3, nodes,
                [&](int tag, const std::vector<uint32_t> &corners) {
                  for (uint32_t corner : corners) {
                    const double *at = &nodes.at[3 * size_t(corner)];
                    made.corners.insert(made.corners.end(), at, at + 3);
                  }
                  made.of.insert(made.of.end(), corners.size() / size_t(dimension + 1),
                                 uint32_t(tag));
                });
  return made;
}

// ---- The mesh ---------------------------------------------------------------------------

// How far a mesh got, for what stopped it.
struct Progress {
  int dimension = 0;          // what's being meshed: 1, the edges; 2, the faces; 3, the volume
  std::size_t stopped_at = 0; // the corners it was sure of when the worker stopped it, if it did
  Numbers numbers;
  std::vector<uint32_t> bare; // the surfaces Gmsh left with no triangles
};

// Gmsh started, with every setting but its elements' order. It's left as it is after, since the
// core has a process mesh one solid, and taking a mesh of a million nodes apart takes a second. One
// asked for another starts Gmsh anew: a mesh stopped part way leaves it locked, and each after it
// would be given back empty, with nothing said.
void start_gmsh(const MeshHow &how) {
  silico_srand(1);
  if (gmsh::isInitialized() != 0) {
    gmsh::logger::stop();
    gmsh::finalize();
  }
  // Its settings are those below, and no file's or variable's. (It looks for its flags from the
  // first word on, but takes that one for a program's name, and refuses this one after it.)
  std::string flag = "-noenv";
  char *words[] = {flag.data(), nullptr};
  gmsh::initialize(1, words, false, false);
  gmsh::option::setNumber("General.Terminal", 0); // it logs, and the worker reads that
  gmsh::logger::start();
  const std::pair<const char *, double> settings[] = {
      {"General.NumThreads", 1},
      {"General.AbortOnError", 2}, // it throws its first error
      {"Mesh.Algorithm3D", 1},
      {"Mesh.MeshSizeMax", how.size},
      {"Mesh.MeshSizeMin", how.least},
      // Gmsh keeps it as an int.
      {"Mesh.MeshSizeFromCurvature", std::min<double>(how.per_turn, INT32_MAX)},
      // Along an edge, for which Gmsh takes its root as the slope. In faces and in the volume it
      // would spread the sizes at the rim, whatever the growth: `beside` answers for those.
      {"Mesh.SmoothRatio", (1 + how.growth) * (1 + how.growth)},
      {"Mesh.MeshSizeExtendFromBoundary", 0},
      // A face it got wrong is made again with each of its edges cut in two, one time more than
      // this at most. As Gmsh comes that's eleven, each far longer than the last, and on a few
      // faces every one is wrong. At 0 it cuts them and then doesn't make the face again, and so
      // refuses some it can mesh.
      {"Mesh.MaxRetries", 1},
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
  const Cut given = cut_for_mesher(solid, how.least);
  if (!given.uncut.empty()) {
    out.uncut_ = given.uncut;
    return stop(MeshEnd::Uncut, 0);
  }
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
  // is before it was done. They're counted by Gmsh's highest number, so with them the points it
  // tried and threw away, which are far fewer than the middles still to come.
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
  // Each edge was made without a thought for the others, so they're all made again, beside what
  // the others were the first time. So none hangs on which were made again before it.
  edges_made();
  gmsh::model::mesh::getMaxNodeTag(cleared);
  gmsh::model::mesh::clear();
  gmsh::model::mesh::generate(1);
  edges_made();
  progress.dimension = 2;
  gmsh::model::mesh::generate(2);
  // Out of tries, it leaves a face it got wrong bare, or one beside it whose edges it had cut, and
  // reports no error. It would go on to fill a skin with a hole in it, which never comes to a mesh
  // and can take it longer than all the rest.
  for (const auto &[tag, face] : progress.numbers.face) {
    std::vector<int> kinds;
    gmsh::model::mesh::getElementTypes(kinds, 2, tag);
    if (kinds.empty()) {
      progress.bare.push_back(uint32_t(tag));
    }
  }
  if (!progress.bare.empty()) {
    throw std::runtime_error("it couldn't get the triangles right on every face");
  }
  progress.dimension = 3;
  const Made skin_made = made_so_far(2);
  beside.skin_made({skin_made.corners.data(), skin_made.corners.size()});
  // A closed skin has three sides to every two triangles, and each side a middle.
  if (const uint64_t skin = count_nodes() + count_triangles() * 3 / 2; skin > how.most_nodes) {
    return stop(MeshEnd::Stopped, skin);
  }
  gmsh::option::setNumber("Mesh.ElementOrder", 2);
  // Here it goes on from an error to say which faces it was on, and does nothing more.
  gmsh::option::setNumber("General.AbortOnError", 1);
  gmsh::model::mesh::generate(3);
  if (const auto said = errors(); !said.empty()) {
    throw std::runtime_error(said.front());
  }
  if (const uint64_t nodes = count_nodes(); nodes > how.most_nodes) {
    return stop(MeshEnd::TooMany, nodes);
  }
  std::vector<int> kinds;
  gmsh::model::mesh::getElementTypes(kinds, 3);
  if (kinds.empty()) {
    // It leaves the inside of a skin that isn't closed empty, and says nothing.
    throw std::runtime_error("");
  }
  read_mesh(progress.numbers, out);
  out.end_ = MeshEnd::Meshed;
}

// What Gmsh has to say of a mesh it failed at, in its own numbers, and whose those are.
void say_what_failed(const Progress &progress, MeshOut &out) {
  for (const auto &[tag, face] : progress.numbers.face) {
    out.faces_.insert(out.faces_.end(), {uint32_t(tag), face});
  }
  for (const auto &[tag, edge] : progress.numbers.edge) {
    out.edges_.insert(out.edges_.end(), {uint32_t(tag), edge});
  }
  for (const auto &[tag, faces] : progress.numbers.joined) {
    for (uint32_t face : faces) {
      out.joined_.insert(out.joined_.end(), {uint32_t(tag), face});
    }
  }
  gmsh::logger::get(out.log_);
  out.in_faces_ = progress.dimension == 2;
  out.bare_ = progress.bare;
  // Where facets cross it names one face of the two, and keeps the corners of what crosses.
  std::vector<std::size_t> corners;
  gmsh::model::mesh::getLastNodeError(corners);
  for (std::size_t corner : corners) {
    std::vector<double> at, parameters;
    int dimension = 0, tag = 0;
    gmsh::model::mesh::getNode(corner, at, parameters, dimension, tag);
    if (dimension == 2) {
      out.crossed_.push_back(uint32_t(tag));
    }
  }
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
  const RefusedAllocations memory;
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
    if (progress.dimension > 0) { // before then, it was OCCT, and Gmsh has nothing to say
      say_what_failed(progress, *out);
    }
  }
  return out;
}

} // namespace silico
