// Temporary (docs/study/simulation-mesher.md's spike): the kernel's binary B-rep as a
// TopoDS_Shape in the mesher's own process, for Gmsh's importShapesNativePointer.
#include <BinTools.hxx>
#include <Standard_Failure.hxx>
#include <TopoDS_Shape.hxx>
#include <fstream>

extern "C" __attribute__((visibility("default"))) void *read_bin(const char *path) {
  static TopoDS_Shape shape;
  try {
    std::ifstream in(path, std::ios::binary);
    BinTools::Read(shape, in);
  } catch (...) {
    return nullptr;
  }
  return shape.IsNull() ? nullptr : &shape;
}
