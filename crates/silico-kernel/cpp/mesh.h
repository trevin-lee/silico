// The mesh worker's C++ (docs/design/simulation.md, 4.1 and 5): one solid meshed with ten-node
// tetrahedra by Gmsh (third_party/gmsh), with the settings docs/study/simulation-mesher.md chose.
// Its own file and bridge, linked into silico-mesh-worker alone, so no other worker carries Gmsh.
//
// mesh_solid throws where it can't read the B-rep: bridge.h's trycatch turns it into a Rust Err.
// What Gmsh fails at it doesn't throw, but says (MeshOut::end).
#pragma once

#include "silico-kernel/cpp/bridge.h"

#include <cstdint>
#include <memory>
#include <string>
#include <vector>

#include "rust/cxx.h"

namespace silico {

enum class MeshEnd : uint8_t;
struct MeshHow;
struct Beside;

// How a mesh ended, and what it left. Meshed: its nodes, three numbers each; its elements, ten
// nodes each in CalculiX's order; its facets, a face of the solid and six nodes each; and its
// edges' pieces, an edge of the solid and three nodes each. Nodes are counted from 0, faces and
// edges from 1, as TopExp::MapShapes numbers them in the B-rep given. Otherwise: how many nodes
// there were, for too many or stopped; the faces that couldn't be cut for it, in increasing order,
// for uncut; and for failed, the words Gmsh or OCCT threw, what Gmsh had logged, the surfaces of
// its own that facets crossing are on, those it left with no triangles, whether it was at the
// faces, and what its numbers are of the solid's, in pairs: a surface and its face, a curve and its
// edge (0 for one a cut made), and a curve and a face it joins.
class MeshOut {
public:
  MeshEnd end() const { return end_; }
  const std::string &words() const { return words_; }
  const std::vector<std::string> &log() const { return log_; }
  bool in_faces() const { return in_faces_; }
  rust::Slice<const uint32_t> uncut() const { return {uncut_.data(), uncut_.size()}; }
  rust::Slice<const uint32_t> crossed() const { return {crossed_.data(), crossed_.size()}; }
  rust::Slice<const uint32_t> bare() const { return {bare_.data(), bare_.size()}; }
  rust::Slice<const uint32_t> faces() const { return {faces_.data(), faces_.size()}; }
  rust::Slice<const uint32_t> edges() const { return {edges_.data(), edges_.size()}; }
  rust::Slice<const uint32_t> joined() const { return {joined_.data(), joined_.size()}; }
  uint64_t count() const { return count_; }
  rust::Slice<const double> nodes() const { return {nodes_.data(), nodes_.size()}; }
  rust::Slice<const uint32_t> elements() const { return {elements_.data(), elements_.size()}; }
  rust::Slice<const uint32_t> facets() const { return {facets_.data(), facets_.size()}; }
  rust::Slice<const uint32_t> pieces() const { return {pieces_.data(), pieces_.size()}; }

  MeshEnd end_{};
  std::string words_;
  std::vector<std::string> log_;
  bool in_faces_ = false;
  std::vector<uint32_t> uncut_, crossed_, bare_, faces_, edges_, joined_;
  uint64_t count_ = 0;
  std::vector<double> nodes_;
  std::vector<uint32_t> elements_;
  std::vector<uint32_t> facets_;
  std::vector<uint32_t> pieces_;
};

// The solid of a binary B-rep (the checksum Silico appends already checked and taken off, and
// already known to be one solid) meshed as `how` asks, each element no larger than `beside` lets
// it be.
std::unique_ptr<MeshOut> mesh_solid(rust::Slice<const uint8_t> brep, const MeshHow &how,
                                    Beside &beside);

} // namespace silico
