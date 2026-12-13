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
// as each maker built it and no element is renamed through a sewing. A closed loft with a
// hole has no ends: its solid is the outer ring's shell with the hole's ring's turned
// inside out as its cavity.
//
// Header only, so the stress harness compiles it without the bridge. It calls no platform
// math function: OCCT's own calls go through the libm shim, and the harness's are checked by
// check-math-imports.sh.

#pragma once

#include <BRepLib.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepTools_WireExplorer.hxx>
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

inline LoftSection wire_section(const TopoDS_Wire& outer) {
  LoftSection s;
  s.outer = outer;
  return s;
}
inline LoftSection holed_section(const TopoDS_Wire& outer, const TopoDS_Wire& hole) {
  LoftSection s;
  s.outer = outer;
  s.has_hole = true;
  s.hole = hole;
  return s;
}
inline LoftSection point_section(const TopoDS_Vertex& vertex) {
  LoftSection s;
  s.point = true;
  s.vertex = vertex;
  return s;
}

struct LoftInput {
  std::vector<LoftSection> sections;
  bool ruled = false;
  // The last section joined back to the first: three sections or more, none a point, ruled.
  bool closed = false;
};

// Why a loft wasn't built. `Malformed` is the request's own check, before OCCT: what would
// make OCCT read past a wire or build from nonsense (OCCT's ThruSections with matching off
// reads every section as the first's edge count). `NotDone` is OCCT's: `status` is its
// BRepFill_ThruSectionErrorStatus (left `Done` where OCCT caught its own throw inside the
// build), and `chain` the loft it was (0 the outer loops, 1 the holes). `NoEndFace`: OCCT
// built a loft but left an end that isn't a point without its face (it does where it finds
// no plane for the end's wire), so its shell is open; `chain` as for `NotDone`.
enum class LoftOutcome { Built, Malformed, NotDone, NoEndFace };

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
  // that end is a point or the loft is closed, never otherwise: that's `NoEndFace`);
  // without one, the outer maker's own.
  TopoDS_Shape first_face;
  TopoDS_Shape last_face;
};

namespace detail {

// Each edge of `wire` as it occurs in it: OCCT, with matching off, counts a section's edges
// so (TopExp_Explorer) and sizes its arrays by the count, checking no index.
inline int edge_count(const TopoDS_Wire& wire) {
  int n = 0;
  for (TopoDS_Iterator at(wire); at.More(); at.Next()) ++n;
  return n;
}

// What keeps `wire` from being one closed loop with each edge once, or "" if nothing does:
// not closed, an edge used twice, or edges the walk from its first edge doesn't reach (an
// edge out and back, and two loops in one wire, both read as closed to TopExp::Vertices).
inline std::string loop_problem(const TopoDS_Wire& wire) {
  if (wire.IsNull()) {
    return "isn't a closed wire";
  }
  TopoDS_Vertex first, last;
  TopExp::Vertices(wire, first, last);
  if (first.IsNull() || !first.IsSame(last)) {
    return "isn't a closed wire";
  }
  TopTools_IndexedMapOfShape edges;
  TopExp::MapShapes(wire, TopAbs_EDGE, edges);
  const int n = edge_count(wire);
  if (edges.Extent() != n) {
    return "uses an edge twice";
  }
  int walked = 0;
  for (BRepTools_WireExplorer at(wire); at.More(); at.Next()) ++walked;
  if (walked != n) {
    return "isn't one loop";
  }
  return "";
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
    if (const std::string problem = loop_problem(s.outer); !problem.empty()) {
      return "section " + std::to_string(i) + "'s outer loop " + problem;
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
      if (const std::string problem = loop_problem(s.hole); !problem.empty()) {
        return "section " + std::to_string(i) + "'s hole " + problem;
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
  // OCCT reads a wire that is an earlier one (the same TShape) as the loft closing on it,
  // so no loop may be another's: a closed loft adds its first wire again itself.
  for (size_t i = 0; i < n; ++i) {
    const LoftSection& s = in.sections[i];
    if (s.point) continue;
    for (size_t j = 0; j < i; ++j) {
      const LoftSection& t = in.sections[j];
      if (t.point) continue;
      if (s.outer.IsSame(t.outer) || (s.has_hole && (s.hole.IsSame(t.hole) || s.hole.IsSame(t.outer) || s.outer.IsSame(t.hole)))) {
        return "section " + std::to_string(i) + " has a loop of section " + std::to_string(j) + "'s";
      }
    }
    if (s.has_hole && s.hole.IsSame(s.outer)) {
      return "section " + std::to_string(i) + "'s hole is its outer loop";
    }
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
  // Every end that isn't a point has its face, in every chain: OCCT leaves one null (and its
  // shell open) where it finds no plane for the end's wire.
  if (!in.closed) {
    for (size_t chain = 0; chain < out.makers.size(); ++chain) {
      BRepOffsetAPI_ThruSections& m = *out.makers[chain];
      if ((!in.sections.front().point && m.FirstShape().IsNull()) || (!in.sections.back().point && m.LastShape().IsNull())) {
        out.outcome = LoftOutcome::NoEndFace;
        out.chain = int(chain);
        return out;
      }
    }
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
  TopoDS_Solid solid;
  b.MakeSolid(solid);
  if (in.closed) {
    // A closed loft has no ends: the outer loops' ring and the holes' ring are two closed
    // shells that share nothing, so the solid is the outer one's shell with the hole's
    // turned inside out as its cavity.
    for (TopoDS_Iterator s(outer.Shape()); s.More(); s.Next()) {
      b.Add(solid, s.Value());
    }
    for (TopoDS_Iterator s(inner.Shape()); s.More(); s.Next()) {
      b.Add(solid, s.Value().Reversed());
    }
    solid.Closed(true);
    out.solid = solid;
    out.outcome = LoftOutcome::Built;
    return out;
  }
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
  // Each end face as it lies in its solid, so the two face the same way. (A point section
  // never has a hole, so both ends of a holed loft are wires, each with its face.)
  for (int end = 0; end < 2; ++end) {
    TopoDS_Face o, h;
    for (const TopoDS_Face& f : detail::faces_of(outer.Shape())) {
      if (f.IsSame(ends[0][end])) o = f;
    }
    for (const TopoDS_Face& f : detail::faces_of(inner.Shape())) {
      if (f.IsSame(ends[1][end])) h = f;
    }
    if (o.IsNull() || h.IsNull()) {
      out.outcome = LoftOutcome::NoEndFace;
      out.chain = o.IsNull() ? 0 : 1;
      return out;
    }
    TopoDS_Face face = detail::end_face(o, h);
    b.Add(shell, face);
    (end == 0 ? out.first_face : out.last_face) = face;
  }
  shell.Closed(true);
  b.Add(solid, shell);
  solid.Closed(true);
  out.solid = solid;
  out.outcome = LoftOutcome::Built;
  return out;
}

}  // namespace silico_loft
