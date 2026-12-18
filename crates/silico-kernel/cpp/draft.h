// A draft's recipe (docs/ports/draft.md, section 7.1): one `BRepOffsetAPI_DraftAngle` on the
// solid, its faces added in increasing order, Silico's rule, so the order a file lists them
// in changes nothing (FreeCAD 1.1.3's PartDesign Draft adds them in the order they're
// listed), each with OCCT's tangent propagation on (`Flag`, decision 4), and none added
// after one OCCT refuses; then, before it's built, the faces the adds reached (listed, or by
// tangency: `ModifiedFaces`), and no build if one of them is among the caller's `pointed`,
// whose build would crash OCCT (break-it, M6.15); then the build. The stress test's drafts
// (tests/determinism/stress.cpp) are made through this, and so is the kernel's request
// (M6.15), so the stress test proves the kernel's own recipe. Each says what it reports of
// the maker (its status's words, its blamed element, its history) on its own side.
//
// Reading `ModifiedFaces` before the build changes nothing the build does: it fills a list
// of `Draft_Modification`'s own that every reader clears first.
//
// Header only, so the stress harness compiles it without the bridge. It calls no platform
// math function: OCCT's own calls go through the libm shim, and the harness's are checked by
// check-math-imports.sh.

#pragma once

#include <BRepOffsetAPI_DraftAngle.hxx>
#include <Draft_ErrorStatus.hxx>
#include <Standard_Failure.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopTools_ListOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>

#include <algorithm>
#include <vector>

namespace silico_draft {

// Where the recipe ended.
enum class DraftOutcome {
  AddRefused,    // OCCT refused `face`'s Add; no face was added after it
  Reached,       // every face added, but one the adds reached is among `pointed`: not built
  BuildRefused,  // every face added, and OCCT's build refused
  Built,         // the maker's Shape() is the draft
};

struct DraftBuild {
  DraftOutcome outcome = DraftOutcome::Built;
  int face = 0;  // AddRefused: the face whose Add OCCT refused
  Draft_ErrorStatus status = Draft_NoError;  // AddRefused and BuildRefused: OCCT's status
  TopoDS_Shape problem;  // AddRefused and BuildRefused: what OCCT blamed (may be null)
  // Once every face is added: the faces the adds reached, listed or by tangency, by number,
  // in increasing order.
  std::vector<int> reached;
};

// `faces` (numbered from 1 in `all`, the solid's `TopExp::MapShapes` faces; a set, so their
// order changes nothing) drafted on `maker`, a `BRepOffsetAPI_DraftAngle` of that solid, by
// `angle` (radians) about `neutral`, pulled along `pull`. The maker is the caller's, so it
// reads the result and its history (`ModifiedShape`, `Generated`) from it after. A face that
// isn't one of `all`'s throws, as a malformed request.
inline DraftBuild build_draft(BRepOffsetAPI_DraftAngle& maker, const TopTools_IndexedMapOfShape& all,
                              std::vector<int> faces, const gp_Dir& pull, double angle,
                              const gp_Pln& neutral, std::vector<int> pointed) {
  DraftBuild built;
  std::sort(faces.begin(), faces.end());
  for (int face : faces) {
    if (face < 1 || face > all.Extent()) {
      throw Standard_Failure("a face to draft isn't the shape's");
    }
    maker.Add(TopoDS::Face(all(face)), pull, angle, neutral, Standard_True);
    if (!maker.AddDone()) {
      built.outcome = DraftOutcome::AddRefused;
      built.face = face;
      built.status = maker.Status();
      built.problem = maker.ProblematicShape();
      return built;
    }
  }
  TopTools_IndexedMapOfShape modified;
  for (const TopoDS_Shape& face : maker.ModifiedFaces()) {
    modified.Add(face);
  }
  std::sort(pointed.begin(), pointed.end());
  bool stop = false;
  for (int i = 1; i <= all.Extent(); ++i) {
    if (modified.Contains(all(i))) {
      built.reached.push_back(i);
      stop = stop || std::binary_search(pointed.begin(), pointed.end(), i);
    }
  }
  if (stop) {
    built.outcome = DraftOutcome::Reached;
    return built;
  }
  maker.Build();
  if (!maker.IsDone()) {
    built.outcome = DraftOutcome::BuildRefused;
    built.status = maker.Status();
    built.problem = maker.ProblematicShape();
    return built;
  }
  built.outcome = DraftOutcome::Built;
  return built;
}

}  // namespace silico_draft
