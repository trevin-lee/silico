// How the kernel builds an arc's edge: a profile's (bridge.cpp's make_faces) and a sweep's
// path's (sweep.h) alike, so the stress test's sweeps (tests/determinism/stress.cpp) build
// their paths' arcs as the kernel does.
//
// Header only, so the stress harness compiles it without the bridge. It calls no platform
// math function.

#pragma once

#include <BRep_Builder.hxx>
#include <ElCLib.hxx>
#include <Geom_Circle.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>

namespace silico_arc {

// An arc of the circle of `radius` in `frame`, from `from` to `to`, over the parameters
// [first, last] (first < last, any representative of the arc's range): the one way every arc
// edge is built. Its range is moved by whole turns to the one Geom_TrimmedCurve gives the
// same arc (ElCLib::AdjustPeriodic, with Geom_TrimmedCurve::SetTrim's precision): a revolve
// builds its surface on a Geom_TrimmedCurve of the edge's curve, whose domain is that
// adjusted range and which isn't periodic, so a face whose pcurves used another
// representative would lie outside its own surface: IntTools_FaceFace skips it (a cut
// through a revolved barrel came back unchanged, and "valid") and BRepBndLib::AddOptimal
// boxes it wrong. The precision is at most half the sweep, as SetTrim's, so an arc turning
// less than 1e-9 radians stays itself, where BRepLib_MakeEdge (a flat PConfusion) makes it a
// whole turn longer (a 0.05 mm arc of radius 100 m, a circle). The adjustment runs until it
// changes nothing, since SetTrim adjusts again from the range given: under 2e-9 radians, a
// start a turn up, rounded, can make the sweep a few ulps shorter, its precision with it, and
// the start then outside it (an arc from -5.549279854515954e-10 to 5.549273573009629e-10).
// It settles on the second run. Rust checks each end is on the circle where its parameter
// puts it, a whole turn being the same place.
inline TopoDS_Edge make_arc_edge(const gp_Ax2 &frame, double radius, TopoDS_Vertex from,
                                 TopoDS_Vertex to, double first, double last,
                                 double tolerance) {
  if (!(first < last)) {
    throw Standard_Failure("an arc's range must increase");
  }
  Handle(Geom_Circle) circle = new Geom_Circle(frame, radius);
  for (int run = 0;; ++run) {
    double u1 = first;
    double u2 = last;
    ElCLib::AdjustPeriodic(circle->FirstParameter(), circle->LastParameter(),
                           Min(Abs(u2 - u1) / 2.0, Precision::PConfusion()), u1, u2);
    if (u1 == first && u2 == last) {
      break;
    }
    if (run == 3) {
      throw Standard_Failure("an arc's range doesn't settle on one turn of its circle");
    }
    first = u1;
    last = u2;
  }
  BRep_Builder builder;
  TopoDS_Edge arc;
  builder.MakeEdge(arc, circle, tolerance);
  from.Orientation(TopAbs_FORWARD);
  to.Orientation(TopAbs_REVERSED);
  builder.Add(arc, from);
  builder.Add(arc, to);
  builder.Range(arc, first, last);
  return arc;
}
} // namespace silico_arc
