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
// there were, for too many or stopped; the words Gmsh or OCCT threw; and the faces Gmsh was at
// fault on, in increasing order, for failed.
class MeshOut {
public:
  MeshEnd end() const { return end_; }
  const std::string &words() const { return words_; }
  rust::Slice<const uint32_t> at_fault() const { return {at_fault_.data(), at_fault_.size()}; }
  uint64_t count() const { return count_; }
  rust::Slice<const double> nodes() const { return {nodes_.data(), nodes_.size()}; }
  rust::Slice<const uint32_t> elements() const { return {elements_.data(), elements_.size()}; }
  rust::Slice<const uint32_t> facets() const { return {facets_.data(), facets_.size()}; }
  rust::Slice<const uint32_t> pieces() const { return {pieces_.data(), pieces_.size()}; }

  MeshEnd end_{};
  std::string words_;
  std::vector<uint32_t> at_fault_;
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
