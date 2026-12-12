// A loft's solid (docs/ports/loft.md, section 7, decision 3): FreeCAD 1.1.3's call,
// `BRepOffsetAPI_ThruSections` with `SetMaxDegree(5)`, ruled or smoothed, but with OCCT's
// own matching off (`CheckCompatibility(false)`): the core sends every section's loops
// already matched and cut, each walked from the start and in the direction it chose, so OCCT
// neither re-picks the walks nor cuts by its polar method. The stress test's lofts
// (tests/determinism/stress.cpp) build through this, and the kernel's request (M6.L2) will
// too, so the stress test proves the kernel's own recipe.
//
// One `ThruSections` for the sections' outer loops and one for their holes, each a solid
// made by OCCT on its own shell's end wires (`PerformPlan`, OCCT's `MakeSolid`). A loft
// with a hole is assembled from the two without sewing or a boolean: the outer solid's
// walls, the hole solid's walls turned to face into the hole, and each end a face of the
// outer solid's end face's plane bounded by both solids' end wires, so every edge is shared
// as each maker built it and no element is renamed through a sewing.
//
// Header only, so the stress harness compiles it without the bridge. It calls no platform
// math function: OCCT's own calls go through the libm shim, and the harness's are checked by
// check-math-imports.sh.

#pragma once

#include <BRepLib.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <TopTools_IndexedMapOfShape.hxx>

#include <memory>
#include <string>
#include <vector>

namespace silico_loft {

// FreeCAD 1.1.3's `makeElementLoft`: the smoothed surface's greatest degree.
constexpr int MaxDegree = 5;

// One section: a closed wire (its outer loop) and at most one hole, or a point. The core
// sends each loop matched with the section before's: as many edges, its walk starting in the
// first section's start column and running the same way round, so OCCT's i-th edge of every
// section bounds one wall.
struct LoftSection {
  bool point = false;
  TopoDS_Vertex vertex;  // when `point`
  TopoDS_Wire outer;     // when not
  bool has_hole = false;
  TopoDS_Wire hole;      // when `has_hole`
};

struct LoftInput {
  std::vector<LoftSection> sections;
  bool ruled = false;
  // The last section joined back to the first: three sections or more, none a point, ruled.
  bool closed = false;
};

// Why a loft wasn't built. `Malformed` is the request's own check, before OCCT: what would
// make OCCT read past a wire or build from nonsense (OCCT's ThruSections with matching off
// reads every section as the first's edge count). `NotDone` is OCCT's: `status` is its
// BRepFill_ThruSectionErrorStatus, and `chain` the loft it was (0 the outer loops, 1 the
// holes).
enum class LoftOutcome { Built, Malformed, NotDone };

struct LoftBuild {
  LoftOutcome outcome = LoftOutcome::Malformed;
  std::string problem;  // what was malformed
  int chain = 0;
  int status = 0;
  TopoDS_Shape solid;
  // The makers, outer loops first, kept for their history (GeneratedFace, FirstShape,
  // LastShape): every wall face of `solid` is one of theirs.
  std::vector<std::unique_ptr<BRepOffsetAPI_ThruSections>> makers;
  // With a hole, the end faces made here: the first section's and the last's (null where
  // that end is a point or the loft is closed); without one, the outer maker's own.
  TopoDS_Shape first_face;
  TopoDS_Shape last_face;
};

namespace detail {

inline int edge_count(const TopoDS_Wire& wire) {
  TopTools_IndexedMapOfShape edges;
  TopExp::MapShapes(wire, TopAbs_EDGE, edges);
  return edges.Extent();
}

inline bool closed_wire(const TopoDS_Wire& wire) {
  TopoDS_Vertex first, last;
  TopExp::Vertices(wire, first, last);
  return !first.IsNull() && first.IsSame(last);
}

// Checks what OCCT, with matching off, takes on trust. Empty when the input is well formed.
inline std::string malformed(const LoftInput& in) {
  const size_t n = in.sections.size();
  if (n < 2) {
    return "a loft takes two sections or more";
  }
  if (in.closed && n < 3) {
    return "a closed loft takes three sections or more";
  }
  if (in.closed && !in.ruled) {
    // OCCT smooths a closed loft with a surface that isn't periodic, creased where it closes
    // (docs/ports/loft.md, section 2, M6.L1's probes; decision 6): only a ruled one is built.
    return "a closed loft must be ruled";
  }
  int edges = -1, hole_edges = -1, holes = -1;
  bool any_point = false;
  for (size_t i = 0; i < n; ++i) {
    const LoftSection& s = in.sections[i];
    if (s.point) {
      if (s.vertex.IsNull()) {
        return "section " + std::to_string(i) + " is a point with no vertex";
      }
      if (i != 0 && i + 1 != n) {
        return "section " + std::to_string(i) + " is a point between two others";
      }
      if (in.closed) {
        return "section " + std::to_string(i) + " is a point in a closed loft";
      }
      if (s.has_hole) {
        return "section " + std::to_string(i) + " is a point with a hole";
      }
      any_point = true;
      continue;
    }
    if (s.outer.IsNull() || !closed_wire(s.outer)) {
      return "section " + std::to_string(i) + "'s outer loop isn't a closed wire";
    }
    const int e = edge_count(s.outer);
    if (edges >= 0 && e != edges) {
      return "section " + std::to_string(i) + "'s outer loop has " + std::to_string(e) + " edges, not " +
             std::to_string(edges);
    }
    edges = e;
    const int h = s.has_hole ? 1 : 0;
    if (holes >= 0 && h != holes) {
      return "section " + std::to_string(i) + " has " + std::to_string(h) + " holes, not " + std::to_string(holes);
    }
    holes = h;
    if (s.has_hole) {
      if (s.hole.IsNull() || !closed_wire(s.hole)) {
        return "section " + std::to_string(i) + "'s hole isn't a closed wire";
      }
      const int he = edge_count(s.hole);
      if (hole_edges >= 0 && he != hole_edges) {
        return "section " + std::to_string(i) + "'s hole has " + std::to_string(he) + " edges, not " +
               std::to_string(hole_edges);
      }
      hole_edges = he;
    }
  }
  if (edges < 0) {
    return "every section is a point";
  }
  if (holes == 1 && any_point) {
    return "a point section with sections that have a hole";
  }
  return "";
}

// The faces of `solid` with their orientations in it.
inline std::vector<TopoDS_Face> faces_of(const TopoDS_Shape& solid) {
  std::vector<TopoDS_Face> out;
  for (TopExp_Explorer at(solid, TopAbs_FACE); at.More(); at.Next()) {
    out.push_back(TopoDS::Face(at.Current()));
  }
  return out;
}

// `face` (as it lies in its solid) with no wires but its own, and `hole`'s wires (as its face
// lies in its solid) turned round, so the hole's loop bounds it from inside: both faces face
// out of their solids at the same end of the loft, so the hole's loop, which runs round its
// own face's outside, runs the other way in this one.
inline TopoDS_Face end_face(const TopoDS_Face& face, const TopoDS_Face& hole) {
  BRep_Builder b;
  TopoDS_Face out = TopoDS::Face(face.EmptyCopied());
  for (TopoDS_Iterator w(face); w.More(); w.Next()) {
    b.Add(out, w.Value());
  }
  for (TopoDS_Iterator w(hole); w.More(); w.Next()) {
    b.Add(out, w.Value().Reversed());
  }
  for (TopExp_Explorer e(out, TopAbs_EDGE); e.More(); e.Next()) {
    BRepLib::BuildPCurveForEdgeOnPlane(TopoDS::Edge(e.Current()), out);
  }
  return out;
}

}  // namespace detail

inline LoftBuild build_loft(const LoftInput& in) {
  LoftBuild out;
  out.problem = detail::malformed(in);
  if (!out.problem.empty()) {
    out.outcome = LoftOutcome::Malformed;
    return out;
  }
  const bool hole = [&] {
    for (const LoftSection& s : in.sections) {
      if (!s.point) return s.has_hole;
    }
    return false;
  }();
  for (int chain = 0; chain < (hole ? 2 : 1); ++chain) {
    auto maker = std::make_unique<BRepOffsetAPI_ThruSections>(true, in.ruled);
    maker->SetMaxDegree(MaxDegree);
    maker->CheckCompatibility(false);
    for (const LoftSection& s : in.sections) {
      if (s.point) {
        maker->AddVertex(s.vertex);
      } else {
        maker->AddWire(chain == 0 ? s.outer : s.hole);
      }
    }
    if (in.closed) {
      // The first wire again: OCCT closes a loft whose last wire is its first.
      const LoftSection& s = in.sections.front();
      maker->AddWire(chain == 0 ? s.outer : s.hole);
    }
    maker->Build();
    if (!maker->IsDone()) {
      out.outcome = LoftOutcome::NotDone;
      out.chain = chain;
      out.status = int(maker->GetStatus());
      return out;
    }
    out.makers.push_back(std::move(maker));
  }
  BRepOffsetAPI_ThruSections& outer = *out.makers.front();
  if (!hole) {
    out.solid = outer.Shape();
    out.first_face = outer.FirstShape();
    out.last_face = outer.LastShape();
    out.outcome = LoftOutcome::Built;
    return out;
  }
  BRepOffsetAPI_ThruSections& inner = *out.makers.back();
  BRep_Builder b;
  TopoDS_Shell shell;
  b.MakeShell(shell);
  const TopoDS_Shape ends[2][2] = {{outer.FirstShape(), outer.LastShape()}, {inner.FirstShape(), inner.LastShape()}};
  for (const TopoDS_Face& f : detail::faces_of(outer.Shape())) {
    if (f.IsSame(ends[0][0]) || f.IsSame(ends[0][1])) {
      continue;
    }
    b.Add(shell, f);
  }
  for (const TopoDS_Face& f : detail::faces_of(inner.Shape())) {
    if (f.IsSame(ends[1][0]) || f.IsSame(ends[1][1])) {
      continue;
    }
    b.Add(shell, f.Reversed());
  }
  // Each end face as it lies in its solid, so the two face the same way.
  for (int end = 0; end < 2; ++end) {
    if (ends[0][end].IsNull() || ends[1][end].IsNull()) {
      continue;  // a closed loft has no ends
    }
    TopoDS_Face o, h;
    for (const TopoDS_Face& f : detail::faces_of(outer.Shape())) {
      if (f.IsSame(ends[0][end])) o = f;
    }
    for (const TopoDS_Face& f : detail::faces_of(inner.Shape())) {
      if (f.IsSame(ends[1][end])) h = f;
    }
    if (o.IsNull() || h.IsNull()) {
      out.outcome = LoftOutcome::NotDone;
      out.chain = o.IsNull() ? 0 : 1;
      out.status = -1;
      return out;
    }
    TopoDS_Face face = detail::end_face(o, h);
    b.Add(shell, face);
    (end == 0 ? out.first_face : out.last_face) = face;
  }
  shell.Closed(true);
  TopoDS_Solid solid;
  b.MakeSolid(solid);
  b.Add(solid, shell);
  solid.Closed(true);
  out.solid = solid;
  out.outcome = LoftOutcome::Built;
  return out;
}

}  // namespace silico_loft
