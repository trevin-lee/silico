// How the kernel builds a loop or a path from a sketch's curves: a profile's loops
// (bridge.cpp's make_faces), a sweep's path (sweep.h's make_path), and the stress test's
// profiles (tests/determinism/stress.cpp) alike, so the stress test's sweeps are built from
// the kernel's own wires. Each point is one vertex, shared by the curves that meet there;
// each curve is one edge, walked forward.
//
// Header only, so the stress harness compiles it without the bridge. It calls no platform
// math function.

#pragma once

#include "silico-kernel/cpp/arc.h"

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom_Circle.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <Standard_OutOfRange.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include <cstdint>
#include <string>
#include <vector>

namespace silico_wire {

// One curve, in walking order: a line from point `start` to point `end`; an arc of the circle
// of `radius` in `frame`, counter-clockwise about its z from point `start` at parameter
// `first` to point `end` at `last` (an arc walked clockwise in its sketch comes with its
// frame's z reversed); or a whole circle in `frame`, a loop by itself, from its point at
// parameter 0, where its one vertex is.
struct WireCurve {
  enum Kind { Line, Arc, Circle } kind = Line;
  uint32_t start = 0;
  uint32_t end = 0;
  gp_Ax2 frame;
  double radius = 0;
  double first = 0;
  double last = 0;
};

// A vertex at each point, at OCCT's tolerance.
inline std::vector<TopoDS_Vertex> make_vertices(const std::vector<gp_Pnt> &points) {
  BRep_Builder builder;
  std::vector<TopoDS_Vertex> vertices;
  vertices.reserve(points.size());
  for (const gp_Pnt &p : points) {
    TopoDS_Vertex vertex;
    builder.MakeVertex(vertex, p, Precision::Confusion());
    vertices.push_back(vertex);
  }
  return vertices;
}

// `curve`'s edge, between `vertices` its points name (a circle's own vertex is OCCT's, at its
// parameter 0). `of` says whose curve it is, for OCCT's refusals: "the profile", "the path".
inline TopoDS_Edge make_edge(const WireCurve &curve, const std::vector<TopoDS_Vertex> &vertices,
                             const char *of) {
  auto vertex = [&](uint32_t n) -> const TopoDS_Vertex & {
    if (n >= vertices.size()) {
      throw Standard_OutOfRange((std::string("a curve of ") + of +
                                 " names a point that isn't there")
                                    .c_str());
    }
    return vertices[n];
  };
  switch (curve.kind) {
  case WireCurve::Line: {
    BRepBuilderAPI_MakeEdge line(vertex(curve.start), vertex(curve.end));
    if (!line.IsDone()) {
      throw Standard_Failure((std::string("a line of ") + of + " couldn't be built").c_str());
    }
    return line.Edge();
  }
  case WireCurve::Arc:
    return silico_arc::make_arc_edge(curve.frame, curve.radius, vertex(curve.start),
                                     vertex(curve.end), curve.first, curve.last,
                                     Precision::Confusion());
  case WireCurve::Circle: {
    BRepBuilderAPI_MakeEdge whole(new Geom_Circle(curve.frame, curve.radius));
    if (!whole.IsDone()) {
      throw Standard_Failure((std::string("a circle of ") + of + " couldn't be built").c_str());
    }
    return whole.Edge();
  }
  }
  throw Standard_Failure((std::string("a curve of ") + of + " of an unknown kind").c_str());
}

// A wire of `edges`, in order, closed when its last edge ends where its first starts.
inline TopoDS_Wire make_wire(const std::vector<TopoDS_Edge> &edges) {
  BRep_Builder builder;
  TopoDS_Wire wire;
  builder.MakeWire(wire);
  for (const TopoDS_Edge &edge : edges) {
    builder.Add(wire, edge);
  }
  wire.Closed(BRep_Tool::IsClosed(wire));
  return wire;
}

} // namespace silico_wire
