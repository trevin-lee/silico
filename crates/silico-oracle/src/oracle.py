# FreeCAD's side of the oracle (silico-oracle's freecad.rs runs it with freecadcmd): builds
# each case in the JSON file SILICO_ORACLE_CASES names, from the one SILICO_ORACLE_FIRST
# numbers (from 0), with the calls Silico's port notes name, measures it, and prints its
# outcome as a line, "SILICO_ORACLE_CASE <json>", as soon as it has it, so a crash on one
# case loses only that one. "SILICO_ORACLE_READY" comes first, once the cases are read. A
# measure case (silico-oracle's measures.rs) builds the bodies a pair of elements is in and
# measures the pair instead, its outcome "measured". A sketch-edit case (silico-oracle's
# sketch_edit.rs) builds a sketch, edits it with Sketcher's own calls, solves it, and gives
# the sketch as it is then, its outcome "edited". An expression row (silico-oracle's
# expressions.rs) has FreeCAD evaluate a text, its outcome "evaluated"; and a parametric case
# (silico-oracle's parametric.rs) builds a sketch-feature case whose fields and sketch
# dimensions FreeCAD's own expressions drive from a VarSet, its outcome "parametric".
import ctypes
import json
import math
import os
import random
import struct

import FreeCAD
import Part

V = FreeCAD.Vector

# Silico's primitive, FreeCAD's feature, and each value's property.
PRIMITIVES = {
    "box": ("Box", {"dx": "Length", "dy": "Width", "dz": "Height"}),
    "cylinder": ("Cylinder", {"radius": "Radius", "height": "Height"}),
    "sphere": ("Sphere", {"radius": "Radius"}),
    "cone": ("Cone", {"radius1": "Radius1", "radius2": "Radius2", "height": "Height"}),
    "torus": ("Torus", {"major_radius": "Radius1", "minor_radius": "Radius2"}),
}

CHAMFER_TYPES = {
    "equal": "Equal distance",
    "two_distances": "Two distances",
    "distance_angle": "Distance and Angle",
}


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def unit(v):
    # Scaled first, so a direction far longer than a millimetre doesn't overflow.
    largest = max(abs(c) for c in v)
    v = [c / largest for c in v]
    n = dot(v, v) ** 0.5
    return [c / n for c in v]


def edge_numbers(s, edges):
    """Each of `edges` as its number in `s`, from 1: a number as it is (Silico's numbering,
    which a case built the same way on both sides shares), or an edge as Silico describes
    it, found by its geometry (`element`), for a measure case's fillet or chamfer."""
    return [int(element(s, e)[len("Edge"):]) if isinstance(e, dict) else e for e in edges]


def edges(s, numbers):
    # Numbered from 1, as Silico numbers them; 0 or below is no edge (Python would take it
    # from the end).
    numbers = edge_numbers(s, numbers)
    for i in numbers:
        if i < 1:
            raise IndexError("there's no Edge%d" % i)
    return [s.Edges[i - 1] for i in numbers]


def newell(points):
    """The polygon's unit normal, by the right-hand rule of its corners' order."""
    n = [0.0, 0.0, 0.0]
    for i, p in enumerate(points):
        q = points[(i + 1) % len(points)]
        n[0] += (p[1] - q[1]) * (p[2] + q[2])
        n[1] += (p[2] - q[2]) * (p[0] + q[0])
        n[2] += (p[0] - q[0]) * (p[1] + q[1])
    return unit(n)


def face(points):
    return Part.Face(Part.makePolygon([V(*p) for p in points], True))


def build(doc, spec):
    (kind, a), = spec.items()
    if kind == "placed":
        return MAKE[a["shape"]](V(*a["position"]), a["values"])
    if kind in PRIMITIVES:
        feature, properties = PRIMITIVES[kind]
        o = doc.addObject("Part::" + feature, feature)
        for value, prop in properties.items():
            setattr(o, prop, a[value])
        doc.recompute()
        if not o.isValid():
            raise RuntimeError(o.getStatusString())
        return o.Shape.copy()
    if kind == "translate":
        s = build(doc, a["shape"]).copy()
        s.translate(V(*a["by"]))
        return s
    if kind in ("fuse", "cut", "common"):
        base = build(doc, a["base"])
        tool = build(doc, a["tool"])
        # FreeCAD 1.1.3's automatic fuzzy value (-1.0), as its PartDesign booleans and
        # Silico's run: with none given, Python's booleans use none (docs/ports/booleans.md).
        return getattr(base, kind)([tool], -1.0)
    if kind == "fillet":
        s = build(doc, a["shape"])
        return s.makeFillet(a["radius"], edges(s, a["edges"]))
    if kind == "chamfer":
        holder = doc.addObject("Part::Feature", "Shape")
        holder.Shape = build(doc, a["shape"])
        body = doc.addObject("PartDesign::Body", "Body")
        base = body.newObject("PartDesign::FeatureBase", "Base")
        base.BaseFeature = holder
        ch = body.newObject("PartDesign::Chamfer", "Chamfer")
        # Not refined: its default comes from the user's preferences (RefineModel), and
        # Silico's results are FreeCAD's unrefined ones.
        ch.Refine = False
        numbers = edge_numbers(holder.Shape, a["edges"])
        edges(holder.Shape, numbers)  # refuses an edge that isn't there
        ch.Base = (base, ["Edge%d" % i for i in numbers])
        (size_type, size), = a["size"].items()
        ch.ChamferType = CHAMFER_TYPES[size_type]
        ch.Size = size["distance"]
        if "other" in size:
            ch.Size2 = size["other"]
        if "angle" in size:
            ch.Angle = size["angle"]
        ch.FlipDirection = a.get("flip", False)
        doc.recompute()
        if ch.Shape.isNull() or not ch.isValid():
            raise RuntimeError(ch.getStatusString())
        # PartDesign's base feature drops a placement held in its shape (recompute syncs the
        # shape to the feature's own identity Placement, PartFeature.cpp:1548): put it back.
        # FreeCAD's 123a1c80e1 restores it only for a base made through Body.BaseFeature, not
        # this way, so this stays after an upgrade.
        r = ch.Shape.copy()
        r.Placement = holder.Placement.multiply(r.Placement)
        return r
    if kind == "extrude":
        points = a["profile"]
        normal = newell(points)
        direction = a.get("direction")
        if direction is None:
            vector = [c * a["length"] for c in normal]
        else:
            d = unit(direction)
            vector = [c * a["length"] / abs(dot(d, normal)) for c in d]
        return face(points).extrude(V(*vector))
    if kind == "brep":
        s = Part.Shape()
        s.read(a["path"])
        return s
    if kind == "revolve":
        return face(a["profile"]).revolve(V(*a["origin"]), V(*a["direction"]), a["angle"])
    if kind == "part_design":
        return part_design(doc, a["features"])
    raise ValueError("unknown operation " + kind)


# Silico's primitives as Part makes them at a position: the shape's geometry is placed, with
# no placement of its own for PartDesign's base feature to drop.
MAKE = {
    "box": lambda p, v: Part.makeBox(v[0], v[1], v[2], p),
    "cylinder": lambda p, v: Part.makeCylinder(v[0], v[1], p),
    "sphere": lambda p, v: Part.makeSphere(v[0], p),
    "cone": lambda p, v: Part.makeCone(v[0], v[1], v[2], p),
    "torus": lambda p, v: Part.makeTorus(v[0], v[1], p),
}


def recomputed(doc, o):
    doc.recompute()
    if not o.isValid():
        raise RuntimeError("%s: %s" % (o.Label, o.getStatusString()))
    return o


def sketch_axis(sketch, curves, line):
    """The sub-element a Revolution takes for a line of its sketch: a construction line's
    AxisN (N counting the sketch's construction line segments, from 0), any other line's
    edge of the sketch's shape, found by its ends."""
    index, g = curves[line]
    if g["construction"]:
        n = sum(1 for i, geo in enumerate(sketch.Geometry)
                if i < index and sketch.getConstruction(i) and isinstance(geo, Part.LineSegment))
        return "Axis%d" % n
    local = sketch.Placement.inverse()
    want = sorted([tuple(g["start"]), tuple(g["end"])])
    for i, e in enumerate(sketch.Shape.Edges):
        ends = sorted((local.multVec(v.Point).x, local.multVec(v.Point).y) for v in e.Vertexes)
        if len(ends) == 2 and all(abs(a - b) < 1e-9 for p, q in zip(ends, want) for a, b in zip(p, q)):
            return "Edge%d" % (i + 1)
    raise RuntimeError("line %s isn't an edge of its sketch" % line)


# Silico's pattern types, PartDesign's features.
PATTERNS = {
    "linear_pattern": "PartDesign::LinearPattern",
    "polar_pattern": "PartDesign::PolarPattern",
    "mirrored": "PartDesign::Mirrored",
}


def reference(origin, solids, datums, r):
    """A pattern's direction, axis, or plane, or a datum's support, as a link and its
    sub-element: one of the body's origin features, by its role; a construction plane's
    datum, whole; or an element of a feature's shape, found by its geometry as Silico's
    rebuild describes it (`element`), with the element itself."""
    if r["kind"] == "origin":
        return (origin[r["role"]], [""]), None
    if r["kind"] == "datum":
        return (datums[r["of"]], [""]), None
    o = solids[r["of"]]
    name = element(o.Shape, r["element"])
    return (o, [name]), o.Shape.getElement(name)


def attach(o, a):
    """A datum's or a sketch's AttachmentOffset and MapReversed, as its case's note gives
    them, worked by hand (silico-oracle's features.rs, `Attachment`)."""
    o.AttachmentOffset = FreeCAD.Placement(V(*a["offset"]), FreeCAD.Rotation(V(*a["axis"]), a["angle"]))
    o.MapReversed = a["reversed"]


def on_datum(sk, datum):
    """Refuses a sketch whose attachment moved it off its datum's plane: its origin on the
    plane and its normal along the datum's, so the sketch landing on Silico's frame shows
    the planes are one (docs/ports/construction-planes.md, section 7.8)."""
    n = datum.Placement.Rotation.multVec(V(0, 0, 1))
    z = sk.Placement.Rotation.multVec(V(0, 0, 1))
    off = dot(sk.Placement.Base - datum.Placement.Base, n)
    across = z.cross(n).Length
    if abs(off) > NEAR * max(1.0, datum.Placement.Base.Length) or across > NEAR:
        raise RuntimeError(
            "sketch %s is %r off its datum's plane and turned %r from its normal: its attachment moves it off the plane"
            % (sk.Label, off, across))


def turned(picked, r):
    """Whether FreeCAD's sense of the element `picked` points against Silico's, so its
    pattern's `Reversed` is turned round (docs/ports/patterns.md, decision 3), unless the
    reference says not (`corrected`, off only in a test of the difference): a planar face's
    surface axis against its outward normal; a straight edge's line, or a circle's axis, as
    its curve runs (the sketch's drawing), against Silico's `sense` (the profile's walk)."""
    if picked is None or not r["corrected"]:
        return False
    if picked.ShapeType == "Face":
        return surface_axis_inward(picked)
    if picked.ShapeType == "Edge" and r["sense"] is not None:
        curve = picked.Curve
        if isinstance(curve, Part.Line):
            return dot(curve.Direction, r["sense"]) < 0
        if isinstance(curve, Part.Circle):
            return dot(curve.Axis, r["sense"]) < 0
    return False


def surface_axis_inward(face):
    """Whether a planar face's surface axis, which LinearPattern's direction is
    (`adapt.Plane().Axis().Direction()`, LP:440), points against its outward normal, which
    Silico's is (docs/ports/patterns.md, decision 3): normalAt turns it for a reversed
    face."""
    u0, u1, v0, v1 = face.ParameterRange
    normal = face.normalAt((u0 + u1) / 2, (v0 + v1) / 2)
    return dot(face.Surface.Axis, normal) < 0


def pattern(body, origin, solids, datums, f):
    """A LinearPattern, PolarPattern, or Mirrored of `f`'s originals (by ID) or of the whole
    shape, unrefined."""
    # Made outside the body and added once it has its originals, as FreeCAD's own tests
    # make one: a Transformed in Features mode with none is taken for a MultiTransform's
    # child, which the body doesn't make its tip.
    o = body.Document.addObject(PATTERNS[f["kind"]], f["kind"])
    originals = f["originals"]
    if originals == "whole_shape":
        o.TransformMode = "Whole shape"
    else:
        o.Originals = [solids[i] for i in originals["features"]]
    body.addObject(o)
    # Not refined (design S8): its default comes from the user's preferences.
    o.Refine = False
    if f["kind"] == "linear_pattern":
        for n, d in enumerate(f["directions"]):
            suffix = "" if n == 0 else "2"
            link, picked = reference(origin, solids, datums, d["reference"])
            setattr(o, "Direction" + suffix, link)
            setattr(o, "Reversed" + suffix, d["reversed"] != turned(picked, d["reference"]))
            setattr(o, "Mode" + suffix, d["mode"])
            setattr(o, "Occurrences" + suffix, d["occurrences"])
            # Every gap the Offset (-1), as Silico spaces them. Spacings2's default is one
            # gap of 0 (1.1.3 declares it `({})`, a list of one 0.0), which puts direction
            # 2's first copy on the original unless it's set.
            setattr(o, "Spacings" + suffix, [-1.0] * (d["occurrences"] - 1))
            setattr(o, ("Length" if d["mode"] == "Extent" else "Offset") + suffix, d["length"])
    elif f["kind"] == "polar_pattern":
        link, picked = reference(origin, solids, datums, f["axis"])
        o.Axis = link
        o.Reversed = f["reversed"] != turned(picked, f["axis"])
        o.Mode = f["mode"]
        o.Occurrences = f["occurrences"]
        if f["mode"] == "Extent":
            o.Angle = f["angle"]
        else:
            o.Offset = f["angle"]
    else:
        o.MirrorPlane = reference(origin, solids, datums, f["plane"])[0]
    return o


def thickness(body, solids, f):
    """A Thickness of the faces `f` removes, each found in its feature's shape by its
    geometry as Silico's rebuild describes it (`element`): Skin mode, `Intersection` off,
    unrefined (docs/ports/shell.md, section 5)."""
    o = body.newObject("PartDesign::Thickness", "thickness")
    of = {r["of"] for r in f["faces"]}
    if len(of) != 1:
        raise ValueError("a thickness's faces are of one feature's shape")
    base = solids[of.pop()]
    o.Base = (base, [element(base.Shape, r["element"]) for r in f["faces"]])
    # Not refined (design S8): its default comes from the user's preferences.
    o.Refine = False
    o.Value = f["value"]
    o.Reversed = f["reversed"]
    o.Mode = "Skin"
    o.Join = f["join"]
    o.Intersection = False
    return o


def draft(body, origin, solids, datums, f):
    """A Draft of the faces `f` lists, each found in its feature's shape by its geometry as
    Silico's rebuild describes it (`element`), about `f`'s neutral plane (an origin plane, a
    construction plane's datum, or a planar face found alike), with no PullDirection, so the
    pull is the plane's normal: for a face, FreeCAD's its surface axis, Silico's its outward
    normal, so `Reversed` is turned round where the two differ (docs/ports/draft.md, decision
    1); a datum's is its own, never turned (section 7.13); unrefined."""
    o = body.newObject("PartDesign::Draft", "draft")
    of = {r["of"] for r in f["faces"]}
    if len(of) != 1:
        raise ValueError("a draft's faces are of one feature's shape")
    base = solids[of.pop()]
    o.Base = (base, [element(base.Shape, r["element"]) for r in f["faces"]])
    # Not refined (design S8): its default comes from the user's preferences.
    o.Refine = False
    o.Angle = f["angle"]
    link, picked = reference(origin, solids, datums, f["neutral"])
    o.NeutralPlane = link
    o.Reversed = f["reversed"] != turned(picked, f["neutral"])
    return o


def fillet(body, solids, f):
    """A Fillet of the edges `f` lists, each found in its feature's shape by its geometry as
    Silico's rebuild describes it (`element`), of one radius, unrefined."""
    o = body.newObject("PartDesign::Fillet", "fillet")
    of = {r["of"] for r in f["edges"]}
    if len(of) != 1:
        raise ValueError("a fillet's edges are of one feature's shape")
    base = solids[of.pop()]
    o.Base = (base, [element(base.Shape, r["element"]) for r in f["edges"]])
    # Not refined (design S8): its default comes from the user's preferences.
    o.Refine = False
    o.Radius = f["radius"]
    return o


def hole(body, sketches, f):
    """A Hole of `f`'s sketch's points and circles (docs/ports/hole.md, section 1):
    `BaseProfileType` 7 (circles', arcs', and lone points' holes), threads off, untapered,
    unrefined, the head cut's values custom so no table overwrites them; every property it
    sets but the profile read back after the recompute, so FreeCAD can't have changed one
    unseen."""
    o = body.newObject("PartDesign::Hole", "hole")
    o.Profile = sketches[f["sketch"]][0]
    want = {
        # Not refined (design S8): its default comes from the user's preferences.
        "Refine": False,
        "BaseProfileType": 7,
        "Threaded": False,
        "ModelThread": False,
        "ThreadType": "None",
        "Tapered": False,
        "Diameter": f["diameter"],
        "HoleCutType": f["hole_cut_type"],
    }
    if f["hole_cut_type"] != "None":
        want["HoleCutCustomValues"] = True
        if f["hole_cut_countersink_angle"] is not None:
            want["HoleCutCountersinkAngle"] = f["hole_cut_countersink_angle"]
        want["HoleCutDiameter"] = f["hole_cut_diameter"]
        if f["hole_cut_depth"] is not None:
            want["HoleCutDepth"] = f["hole_cut_depth"]
    want["DepthType"] = f["depth_type"]
    if f["depth"] is not None:
        want["Depth"] = f["depth"]
    want["DrillPoint"] = f["drill_point"]
    if f["drill_point_angle"] is not None:
        want["DrillPointAngle"] = f["drill_point_angle"]
    want["DrillForDepth"] = f["drill_for_depth"]
    want["Reversed"] = f["reversed"]
    # In this order: the thread off before the diameter, which a thread's size sets; the
    # diameter before the head cut, whose values FreeCAD fills in from it when they're not
    # above it; the depth type before the depth, which it sets through all.
    for prop, value in want.items():
        setattr(o, prop, value)
    drive(o, f)
    o = recomputed(body.Document, o)
    for prop, value in want.items():
        if prop in driven_properties(f):
            continue
        got = number(getattr(o, prop))
        if got != value:
            raise RuntimeError("the hole's %s is %r, not the %r it was given" % (prop, got, value))
    return o


# Silico's helix and helix cut, PartDesign's features.
HELICES = {
    "additive_helix": "PartDesign::AdditiveHelix",
    "subtractive_helix": "PartDesign::SubtractiveHelix",
}


def helix(body, sketches, f):
    """An AdditiveHelix or SubtractiveHelix of `f`'s sketch (docs/ports/helix.md, section 7.8):
    about a construction line of the sketch, `Mode` the extent's form with the two values it
    takes, `Angle` and `Growth` 0, `LeftHanded`, `Reversed`, unrefined; each property it sets
    read back after the recompute, so FreeCAD can't have changed one unseen. Refused where
    the line doesn't start at the profile's height, where FreeCAD's start offset (10000 times
    the profile face's box centre's distance from the line's start along the line, times the
    line's length: FreeCAD's axis direction is the line's end less its start, not a unit
    one, section 7.3) is 0, as
    Silico's is (elsewhere FreeCAD's path lies far along the axis and loses digits, section
    2's Delta); and where FreeCAD's boolean check of its shape finds a fault."""
    o = body.newObject(HELICES[f["kind"]], f["kind"])
    sk, curves = sketches[f["sketch"]]
    o.Profile = sk
    o.ReferenceAxis = (sk, [sketch_axis(sk, curves, f["axis"])])
    want = {
        # Not refined (design S8): its default comes from the user's preferences.
        "Refine": False,
        "Mode": f["mode"],
        "Angle": 0.0,
        "Growth": 0.0,
        "LeftHanded": f["left_handed"],
        "Reversed": f["reversed"],
        "Outside": False,
        # FreeCAD's default, which the kernel's recipe hard-codes (section 7.3): set, so a
        # changed default is read back as one.
        "Tolerance": 0.1,
    }
    # The mode before its values: each value FreeCAD derives is set read-only by it.
    for prop in ("pitch", "height", "turns"):
        if f[prop] is not None:
            want[prop.capitalize()] = f[prop]
    for prop, value in want.items():
        setattr(o, prop, value)
    drive(o, f)
    o = recomputed(body.Document, o)
    for prop, value in want.items():
        if prop in driven_properties(f):
            continue
        got = number(getattr(o, prop))
        if got != value:
            raise RuntimeError("the helix's %s is %r, not the %r it was given" % (prop, got, value))
    index, g = curves[f["axis"]]
    place = sk.getGlobalPlacement()
    start = place.multVec(V(g["start"][0], g["start"][1], 0))
    end = place.multVec(V(g["end"][0], g["end"][1], 0))
    direction = (end - start).normalize()
    # FreeCAD's profile centre is its profile face's box's (FeatureHelix.cpp's
    # getProfileCenterPoint, of getVerifiedFace): the face its wires make, not the sketch's
    # shape, which holds a point no curve uses as a vertex of its own.
    box = Part.makeFace(sk.Shape.Wires, "Part::FaceMakerBullseye").BoundBox
    off = (box.Center - start).dot(direction)
    # A few ulps of the profile's size: FreeCAD moves its path 10000 times this along the axis.
    if abs(off) > 1e-12 * max(1.0, box.DiagonalLength):
        raise RuntimeError("the helix's axis starts %r along it from its profile's centre, not at its height" % off)
    # FreeCAD's own check with its boolean check (Part's CheckGeometry, BOPAlgo's argument
    # analyzer): a helix whose turns touch or cross itself is valid to isValid() alone
    # (section 2's H5, H6), so a case is held to the stricter check, which raises.
    o.Shape.check(True)
    return o


def pipe(body, sketches, f):
    """An AdditivePipe or SubtractivePipe (docs/ports/sweep.md, section 1): its Profile the
    sweep's sketch and its Spine every edge of the path's sketch, Mode Standard (Silico's follow) or
    Fixed (fixed), Transition and Transformation FreeCAD's defaults, Transformed and Constant
    (a smooth path reaches no corner), unrefined; each property it sets read back after the
    recompute, so FreeCAD can't have changed one unseen."""
    o = body.newObject("PartDesign::SubtractivePipe" if f["subtractive"] else "PartDesign::AdditivePipe", "pipe")
    o.Profile = sketches[f["profile"]][0]
    # The spine is the path sketch's edges, its curves that aren't construction, as Silico's
    # path is: the whole sketch's shape holds each lone point as a vertex too, which
    # FeaturePipe's buildPipePath refuses ("Element in spine is neither an edge nor a wire").
    spine = sketches[f["spine"]][0]
    o.Spine = (spine, ["Edge%d" % (i + 1) for i in range(len(spine.Shape.Edges))])
    want = {
        # Not refined (design S8): its default comes from the user's preferences.
        "Refine": False,
        "Mode": f["mode"],
        "Transition": "Transformed",
        "Transformation": "Constant",
    }
    for prop, value in want.items():
        setattr(o, prop, value)
    o = recomputed(body.Document, o)
    for prop, value in want.items():
        got = getattr(o, prop)
        if got != value:
            raise RuntimeError("the pipe's %s is %r, not the %r it was given" % (prop, got, value))
    return o


def another(value):
    """A number other than `value`, a property's or a constraint's: a count one more, anything
    else three quarters of it, or 1 for 0. Smaller, so an angle isn't held at its bound of a
    whole turn."""
    if isinstance(value, int):
        return value + 1
    return 0.75 * value or 1.0


def number(value):
    """A property's value as a number, its unit left out."""
    return value.Value if hasattr(value, "Value") else value


def driven_properties(f):
    """The properties of `f`'s FreeCAD feature that expressions drive."""
    return {d["property"] for d in f.get("expressions", [])}


def drive(o, f):
    """`o`, FreeCAD's feature for `f`, each of its properties an expression drives bound to
    it, set first to another number than the one Silico worked out for it, so only FreeCAD's
    own engine can bring it to its value (parametric.rs compares what it holds then)."""
    for d in f.get("expressions", []):
        sent = number(getattr(o, d["property"]))
        setattr(o, d["property"], another(sent))
        moved(d["property"], sent, number(getattr(o, d["property"])))
        o.setExpression(d["property"], d["text"])
    return o


def moved(what, sent, now):
    if now == sent:
        raise RuntimeError("%s still holds %r, so its expression couldn't be seen to drive it" % (what, sent))


def bound(o, wanted):
    """Refuses `o`, a feature or a sketch of a parametric case, unless FreeCAD's engine has one
    expression on each of `wanted`, its driven properties, and on no other: one that has none
    holds the number it was sent, which may be Silico's own."""
    # A path is written with a dot before it where it goes into a property.
    has = sorted(path.lstrip(".") for path, _ in o.ExpressionEngine)
    if has != sorted(wanted):
        raise RuntimeError("FreeCAD's expressions are on %s, not on %s" % (has, sorted(wanted)))


def add_constraints(s, constraints):
    """`constraints` (sketch.rs's freecad_sketch's) added to the sketch `s`, named where they
    have a name, each that isn't driving made a reference and left out of FreeCAD's solves."""
    import Sketcher

    if constraints:
        s.addConstraint([
            Sketcher.Constraint(*([c["kind"]] + c["ints"] + ([c["value"]] if c["value"] is not None else [])))
            for c in constraints
        ])
    for i, c in enumerate(constraints):
        if c["name"] is not None:
            s.renameConstraint(i, c["name"])
        if not c["driving"]:
            s.setDriving(i, False)
    references_off(s)


def constrain(sk, f):
    """A parametric case's sketch's constraints, each dimension an expression drives set first
    to another value than Silico's, which moves the sketch, and bound, as `drive` does a
    property. A case with none has its curves where the document stores them."""
    if not f.get("constraints"):
        return
    add_constraints(sk, f["constraints"])
    for i, c in enumerate(f["constraints"]):
        if c["bound"] is not None:
            sent = number(sk.getDatum(i))
            sk.setDatum(i, another(c["value"]))
            moved(c["bound"]["property"], sent, number(sk.getDatum(i)))
            sk.setExpression(c["bound"]["property"], c["bound"]["text"])


def constrained(sk, f):
    """Refuses a parametric case's sketch whose constraints leave it free, or that FreeCAD
    doesn't solve cleanly: its place would then be where the solve started, not what its
    dimensions say."""
    if not f.get("constraints"):
        return
    state = solve_state(sk)
    if state["code"] != 0 or state["dof"] != 0 or state["redundant"] or state["partially_redundant"]:
        raise RuntimeError("the sketch %s isn't fully defined, or doesn't solve: %s" % (f["id"], json.dumps(state)))


def part_design(doc, features, driven=None):
    """A sketch-feature or pattern case (silico-oracle's features.rs): its features in one
    PartDesign body, sketches attached to the body's origin planes, or to a construction
    plane's datum (a PartDesign::Plane), with their curves where
    the document stores them (and each point no curve holds as a point of its own), and
    FreeCAD's Pad, Pocket, Revolution, Groove, LinearPattern, PolarPattern, Mirrored,
    Thickness, Hole, AdditiveHelix, SubtractiveHelix, Draft, AdditiveLoft, SubtractiveLoft,
    AdditivePipe, SubtractivePipe, and Fillet, each unrefined. The last
    feature's shape. A parametric case's features carry their `expressions`, and its sketches
    their `constraints`, which FreeCAD's engine drives (`drive`, `constrain`); what each
    driven property holds at the end goes in `driven`, if it's given."""
    body = doc.addObject("PartDesign::Body", "Body")
    origin = {o.Role: o for o in body.Origin.OriginFeatures}
    sketches = {}
    # Each feature that makes a solid, by its ID: an original, or what an element is of.
    solids = {}
    # Each construction plane's datum, by the plane's ID.
    datums = {}
    last = None
    for f in features:
        kind = f["kind"]
        if kind == "primitive":
            if last is not None:
                raise ValueError("a primitive is only a body's first feature")
            holder = doc.addObject("Part::Feature", "Shape")
            holder.Shape = MAKE[f["shape"]](V(*f["position"]), f["values"])
            base = body.newObject("PartDesign::FeatureBase", "Base")
            base.BaseFeature = holder
            last = solids[f["id"]] = recomputed(doc, base)
        elif kind == "datum":
            o = body.newObject("PartDesign::Plane", "DatumPlane")
            o.AttachmentSupport = [reference(origin, solids, datums, r)[0] for r in f["support"]]
            o.MapMode = f["mode"]
            if f["at"] is not None:
                o.MapPathParameter = f["at"]
            attach(o, f["attachment"])
            drive(o, f)
            datums[f["id"]] = recomputed(doc, o)
        elif kind in ("sketch", "sketch_on_datum"):
            sk = body.newObject("Sketcher::SketchObject", "Sketch")
            if kind == "sketch":
                sk.AttachmentSupport = (origin[f["plane"]], [""])
            else:
                sk.AttachmentSupport = (datums[f["datum"]], [""])
                attach(sk, f["attachment"])
            sk.MapMode = "FlatFace"
            curves = {}
            for g in f["geometry"]:
                c = g["curve"]
                if c == "line":
                    geo = Part.LineSegment(V(g["start"][0], g["start"][1], 0), V(g["end"][0], g["end"][1], 0))
                elif c == "point":
                    geo = Part.Point(V(g["at"][0], g["at"][1], 0))
                else:
                    circle = Part.Circle(V(g["center"][0], g["center"][1], 0), V(0, 0, 1), g["radius"])
                    geo = circle if c == "circle" else Part.ArcOfCircle(circle, g["from"], g["to"])
                curves[g["id"]] = (sk.addGeometry(geo, g["construction"]), g)
            constrain(sk, f)
            sketches[f["id"]] = (recomputed(doc, sk), curves)
            constrained(sk, f)
            if kind == "sketch_on_datum":
                on_datum(sk, datums[f["datum"]])
        elif kind in ("pad", "pocket"):
            o = body.newObject("PartDesign::Pad" if kind == "pad" else "PartDesign::Pocket", kind)
            o.Profile = sketches[f["sketch"]][0]
            # Not refined (design S8): its default comes from the user's preferences.
            o.Refine = False
            o.SideType = f["side_type"]
            o.Type = f["method"]
            if f["side_type"] == "Two sides":
                o.Type2 = "Length"
            o.Length = f["length"]
            o.Length2 = f["length2"]
            o.Reversed = f["reversed"]
            drive(o, f)
            last = solids[f["id"]] = recomputed(doc, o)
        elif kind in ("revolution", "groove"):
            o = body.newObject("PartDesign::Revolution" if kind == "revolution" else "PartDesign::Groove", kind)
            sk, curves = sketches[f["sketch"]]
            o.Profile = sk
            (where, axis), = f["axis"].items()
            o.ReferenceAxis = (sk, [axis if where == "sketch" else sketch_axis(sk, curves, axis)])
            o.Refine = False
            o.Type = "Angle"
            o.Angle = f["angle"]
            o.Midplane = f["midplane"]
            o.Reversed = f["reversed"]
            drive(o, f)
            last = solids[f["id"]] = recomputed(doc, o)
        elif kind in PATTERNS:
            last = solids[f["id"]] = recomputed(doc, drive(pattern(body, origin, solids, datums, f), f))
        elif kind == "thickness":
            last = solids[f["id"]] = recomputed(doc, drive(thickness(body, solids, f), f))
        elif kind == "hole":
            last = solids[f["id"]] = hole(body, sketches, f)
        elif kind in HELICES:
            last = solids[f["id"]] = helix(body, sketches, f)
        elif kind == "draft":
            last = solids[f["id"]] = recomputed(doc, drive(draft(body, origin, solids, datums, f), f))
        elif kind == "fillet":
            last = solids[f["id"]] = recomputed(doc, drive(fillet(body, solids, f), f))
        elif kind == "loft":
            # PartDesign's loft: its first section the Profile and the rest its Sections, in
            # order, each the sketch the case file draws, never re-walked by the harness.
            o = body.newObject("PartDesign::SubtractiveLoft" if f["subtractive"] else "PartDesign::AdditiveLoft", "loft")
            o.Profile = sketches[f["sections"][0]][0]
            o.Sections = [sketches[section][0] for section in f["sections"][1:]]
            o.Ruled = f["ruled"]
            o.Closed = f["closed"]
            o.Refine = False
            last = solids[f["id"]] = recomputed(doc, o)
        elif kind == "pipe":
            last = solids[f["id"]] = pipe(body, sketches, f)
        else:
            raise ValueError("unknown feature " + kind)
    if last is None or body.Tip != last:
        raise RuntimeError("the body's tip isn't the case's feature")
    if driven is not None:
        made = dict(solids, **datums)
        made.update({i: sk for i, (sk, _) in sketches.items()})
        for f in features:
            driven.extend(read_back(made[f["id"]], f))
    return last.Shape.copy()


def read_back(o, f):
    """What each property of `o`, FreeCAD's feature or sketch for `f`, that an expression
    drives holds, for parametric.rs to compare with the document's."""
    held = [(d, getattr(o, d["property"])) for d in f["expressions"]]
    held += [(c["bound"], o.getDatum(c["name"])) for c in f["constraints"] if c["bound"] is not None]
    bound(o, [d["property"] for d, _ in held])
    return [{"feature": f["id"], "path": d["path"], "holds": answer(value)} for d, value in held]


# Silico's kinds of curve and surface (silico-oracle's measures.rs), as FreeCAD's types.
CURVES = {"line": "Part::GeomLine", "circle": "Part::GeomCircle", "ellipse": "Part::GeomEllipse"}
SURFACES = {
    "plane": "Part::GeomPlane",
    "cylinder": "Part::GeomCylinder",
    "cone": "Part::GeomCone",
    "sphere": "Part::GeomSphere",
    "torus": "Part::GeomToroid",
}

# How near FreeCAD's element must be to Silico's description of it, in mm (relative to the
# larger of 1 and the size measured): both are the same OCCT's geometry of the same solid.
NEAR = 1e-6


def near(a, b, size=1.0):
    return abs(a - b) <= NEAR * max(1.0, abs(size))


def on(shape, p):
    return shape.distToShape(Part.Vertex(V(*p)))[0] <= NEAR * max(1.0, *(abs(c) for c in p))


def element(s, signature):
    """The sub-element of `s` that `signature` describes, as Silico's rebuild describes it
    (silico-oracle's measures.rs, `Element`), by its name in `s` ("Face3"): a vertex at its
    point; an edge on its kind of curve, of its length, with its ends and middle on it; a
    face on its kind of surface, of its area, with its centre of area. Exactly one must fit:
    the two builds needn't number their elements alike."""
    (kind, d), = signature.items()
    if kind == "vertex":
        prefix, elements = "Vertex", s.Vertexes
        fits = lambda v: on(v, d["point"])
    elif kind == "edge":
        prefix, elements = "Edge", s.Edges
        fits = lambda e: (e.Curve.TypeId == CURVES[d["curve"]] and near(e.Length, d["length"], d["length"])
                          and all(on(e, d[k]) for k in ("start", "end", "middle")))
    elif kind == "face":
        prefix, elements = "Face", s.Faces
        fits = lambda f: (f.Surface.TypeId == SURFACES[d["surface"]] and near(f.Area, d["area"], d["area"])
                          and all(near(a, b, b) for a, b in zip(f.CenterOfMass, d["centroid"])))
    else:
        raise ValueError("unknown element " + kind)
    found = [i for i, x in enumerate(elements) if fits(x)]
    if len(found) != 1:
        raise RuntimeError("%d of its %ss fit %s" % (len(found), kind, json.dumps(signature)))
    return "%s%d" % (prefix, found[0] + 1)


def measure_pair(doc, m):
    """A measure case (silico-oracle's measures.rs): each body the pair is in built as a
    Part::Feature, each element found in it by its geometry, and the pair measured by
    MeasureDistance or MeasureAngle as the GUI's Measure tool makes them; for a distance,
    also distToShape's least distance, how far Silico's witness points are from the
    elements they're on, and the distance from one's centre to the other (centre_to)."""
    bodies = {}
    for body, spec in sorted(m["bodies"].items()):
        o = doc.addObject("Part::Feature", "Body")
        o.Shape = build(doc, spec)
        bodies[body] = o
    picked = [(bodies[e["body"]], element(bodies[e["body"]].Shape, e["element"])) for e in m["elements"]]
    kind = m["kind"]
    if kind not in ("distance", "angle"):
        raise ValueError("unknown measure " + kind)
    o = doc.addObject("Measure::MeasureDistance" if kind == "distance" else "Measure::MeasureAngle", "Measure")
    o.Element1 = (picked[0][0], [picked[0][1]])
    o.Element2 = (picked[1][0], [picked[1][1]])
    doc.recompute()
    if not o.isValid():
        raise RuntimeError(o.getStatusString())
    out = {"elements": [name for _, name in picked]}
    if kind == "angle":
        out["angle"] = o.Angle.Value
        return out
    shapes = [b.Shape.getElement(name) for b, name in picked]
    out["distance"] = o.Distance.Value
    out["from"] = list(o.Position1)
    out["to"] = list(o.Position2)
    out["dist_to_shape"] = shapes[0].distToShape(shapes[1])[0]
    out["center_to_element"] = centre_to(shapes)
    if m["witness"] is not None:
        out["witness"] = [shape.distToShape(Part.Vertex(V(*p)))[0] for shape, p in zip(shapes, m["witness"])]
    return out


def centre(shape):
    """A vertex's point, or a circle's or arc's centre; None for any other element."""
    if shape.ShapeType == "Vertex":
        return shape.Point
    if shape.ShapeType == "Edge" and isinstance(shape.Curve, Part.Circle):
        return shape.Curve.Center
    return None


def flat(shape):
    """A planar face or a straight edge."""
    if shape.ShapeType == "Face":
        return isinstance(shape.Surface, Part.Plane)
    return shape.ShapeType == "Edge" and isinstance(shape.Curve, Part.Line)


def centre_to(shapes):
    """Where one element has a centre (a vertex's point, a circle's or arc's centre) and the
    other is a planar face or a straight edge, the centre made a vertex and its least
    distance to the other: a vertex's own least distance, or a circle's centre as
    Measurement::circleCenterDistance builds it (BRepBuilderAPI_MakeVertex, then
    BRepExtrema_DistShapeShape; Measurement.cpp); else None."""
    for this, other in (shapes, shapes[::-1]):
        point = centre(this)
        if point is not None and flat(other):
            return Part.Vertex(point).distToShape(other)[0]
    return None


def measure(s):
    # An empty result (a common of shapes that don't overlap) is refused by Silico, which
    # FreeCAD returns as a shape with nothing in it: the same outcome, a failure.
    if s.isNull() or not s.Faces:
        raise RuntimeError("the result is empty")
    b = s.optimalBoundingBox(False, False)
    bounds = [[b.XMin, b.YMin, b.ZMin], [b.XMax, b.YMax, b.ZMax]] if b.isValid() else None
    # The center of the whole shape's volume, as Silico measures it: a real part can carry
    # shells and faces beside its solids, which count in its volume too.
    center = None
    if s.Solids and s.Volume != 0:
        center = list(s.CenterOfGravity)
    return {
        "volume": s.Volume,
        "area": s.Area,
        "bounds": bounds,
        "center": center,
        "faces": len(s.Faces),
        "edges": len(s.Edges),
        "vertices": len(s.Vertexes),
        "valid": s.isValid(),
    }


# Sketch edits (silico-oracle's sketch_edit.rs; docs/ports/sketch-edit.md, "The oracle"). A
# case is a sketch in FreeCAD's model (sketch.rs's freecad_sketch), each constraint named
# "s_" and its Silico ID, and an edit made with Sketcher's own calls: delGeometries, the
# vertex Delete's delConstraintOnPoint, Coincident constraints, split, and trim. Where the
# port note says Silico deliberately differs from FreeCAD 1.1.3, the result is brought to
# the note's form after the edit, and the note's anchor is listed in "applied": everything
# else is FreeCAD's own. Geometry is followed by its geometry ID, which edits keep (a split
# or trim's start-side piece keeps the curve's; a delete renumbers indices, not IDs).

GEO_UNDEF = -2000
# Within this of each other, two places are one (the gate's floor, LENGTH_TOLERANCE).
EDIT_TOLERANCE = 1e-7
POSITIONS = {"line": (1, 2), "arc": (1, 2, 3), "circle": (3,), "point": (1,)}
DIMENSIONS = ("Distance", "DistanceX", "DistanceY", "Radius", "Diameter", "Angle")


def sketch_geometry(g):
    k = g["kind"]
    if k == "point":
        return Part.Point(V(g["at"][0], g["at"][1], 0))
    if k == "line":
        return Part.LineSegment(V(g["start"][0], g["start"][1], 0), V(g["end"][0], g["end"][1], 0))
    c = Part.Circle(V(g["center"][0], g["center"][1], 0), V(0, 0, 1), g["radius"])
    if k == "circle":
        return c
    return Part.ArcOfCircle(c, g["from"], g["to"])


def curve_kind(geo):
    if isinstance(geo, Part.LineSegment):
        return "line"
    if isinstance(geo, Part.ArcOfCircle):
        return "arc"
    if isinstance(geo, Part.Circle):
        return "circle"
    if isinstance(geo, Part.Point):
        return "point"
    return type(geo).__name__


def refs_of(c):
    """A constraint's references, [geometry, position] each, position 0 for a whole curve."""
    refs = []
    for g, pos in ((c.First, c.FirstPos), (c.Second, c.SecondPos), (c.Third, c.ThirdPos)):
        if g == GEO_UNDEF:
            break
        refs.append([g, int(pos)])
    return refs


def gid(s, g):
    """Geometry `g`'s ID, which edits keep; the root point and axes (negative) as they are."""
    return s.getGeometryId(g) if g >= 0 else g


def index_of(s, geometry_id):
    if geometry_id < 0:
        return geometry_id
    for i in range(len(s.Geometry)):
        if s.getGeometryId(i) == geometry_id:
            return i
    return None


def captured(s, i):
    """Constraint i, its references by geometry ID, to put back after an edit."""
    c = s.Constraints[i]
    return {
        "kind": c.Type,
        "refs": [[gid(s, g), pos] for g, pos in refs_of(c)],
        "value": c.Value,
        "name": c.Name,
        "driving": c.Driving,
    }


def put_back(s, cap, refs=None):
    """Adds `cap` again, with `refs` (by index) in place of its own if given."""
    import Sketcher

    if refs is None:
        refs = [[index_of(s, g), pos] for g, pos in cap["refs"]]
    ints = []
    for g, pos in refs:
        ints.append(g)
        if pos:
            ints.append(pos)
    value = [cap["value"]] if cap["kind"] in DIMENSIONS else []
    i = s.addConstraint(Sketcher.Constraint(cap["kind"], *(ints + value)))
    if cap["name"]:
        s.renameConstraint(i, cap["name"])
    if not cap["driving"]:
        s.setDriving(i, False)
        s.setActive(i, False)
    return i


def angle_on(c, g, positioned=False):
    """Whether `c` is an angle naming curve `g` (with a position, FreeCAD's start-point form
    that Silico's `reversed` is, if `positioned`): one an edit takes off before 1.1.3's own
    edit and puts back as the note has it (put_angle_back)."""
    refs = refs_of(c)
    return (c.Type == "Angle" and any(r[0] == g for r in refs)
            and (not positioned or any(r[1] != 0 for r in refs)))


def put_angle_back(s, cap, curve, pieces):
    """The angle `cap` put back on each of `pieces` (geometry IDs) in place of `curve` (the
    edited curve's ID), its positions as they were: split's on its first piece
    (#se-split-angle-segfault), trim's on every line piece (#se-trim-a-positioned-angle).
    Only the copy on `curve` itself keeps the angle's name (Silico's ID): FreeCAD refuses a
    name twice, and Silico gives each other piece's copy a new ID."""
    for piece in pieces:
        own = cap if piece == curve else dict(cap, name="")
        put_back(s, own, [[index_of(s, piece if r == curve else r), pos] for r, pos in cap["refs"]])


def drop(s, indices):
    if indices:
        s.delConstraints(sorted(set(indices)))


def named(s, name):
    return any(c.Name == name for c in s.Constraints)


def round_parameter(geo, point, first):
    """The angle of `point` about round `geo`'s centre, in [first, first + 2 pi)."""
    a = math.atan2(point.y - geo.Center.y, point.x - geo.Center.x)
    while a < first:
        a += 2 * math.pi
    while a >= first + 2 * math.pi:
        a -= 2 * math.pi
    return a


def contact(geo, other):
    """Where round or line `geo` touches `other` tangentially: the foot of a round's centre
    on a line, or the point of `geo` on the line through two rounds' centres, on the side
    of the other round, or away from it when `geo` lies inside it."""
    kind, okind = curve_kind(geo), curve_kind(other)
    if kind == "line" and okind in ("arc", "circle"):
        return foot(geo, other.Center)
    if okind == "line":
        f = foot(other, geo.Center)
        d = f - geo.Center
        return geo.Center + d * (geo.Radius / d.Length) if d.Length > 0 else f
    d = other.Center - geo.Center
    if d.Length == 0:
        return None
    if geo.Radius < other.Radius and abs(d.Length - (other.Radius - geo.Radius)) <= EDIT_TOLERANCE:
        d = d * -1
    return geo.Center + d * (geo.Radius / d.Length)


def foot(line, p):
    a, b = line.StartPoint, line.EndPoint
    u = b - a
    t = (p - a).dot(u) / u.dot(u)
    return a + u * t


class EditRefused(Exception):
    """FreeCAD's own edit call raised: its refusal. Anything else that raises is the harness's."""


# What a call raises when the harness calls it wrongly (a wrong argument, a missing name), never
# FreeCAD refusing the edit: these surface as the harness's own failure.
HARNESS_ERRORS = (TypeError, AttributeError, NameError, KeyError, AssertionError, ImportError)


def edit_call(call, *args):
    """Calls FreeCAD's edit `call`; what it raises is FreeCAD's refusal, but for an error of
    the harness's own (HARNESS_ERRORS), which is the harness's failure."""
    shuffle_heap()
    try:
        return call(*args)
    except HARNESS_ERRORS:
        raise
    except Exception as e:
        raise EditRefused(str(e) or type(e).__name__)


def edit_delete(s, e, applied):
    import Sketcher

    gone = [i for i, c in enumerate(s.Constraints) if c.Name in set(e["constraints"])]
    if gone:
        edit_call(s.delConstraints, sorted(set(gone)))
    # An end-to-end tangency deleted whose ends nothing else joins: Silico's removal leaves
    # the point shared (sketch-edit.md#se-in-silico-a-constraint-is-removed), so the ends are joined
    # again, a note form.
    for g1, p1, g2, p2 in e["rejoin"]:
        s.addConstraint(Sketcher.Constraint("Coincident", g1, p1, g2, p2))
    if e["geometries"]:
        edit_call(s.delGeometries, sorted(e["geometries"]))
    # 1.1.3 moves an endpoint-to-edge Tangent on a deleted end onto its neighbour as a
    # malformed Coincident(point, edge) (sketch-edit.md#se-an-endpoint-to-edge-tangent-on); Silico
    # removes the tangency with its curve (#se-a-tangent-at-naming-the-deleted).
    bad = [i for i, c in enumerate(s.Constraints)
           if c.Type == "Coincident" and (c.FirstPos == 0 or c.SecondPos == 0)]
    if bad:
        drop(s, bad)
        applied.append("se-an-endpoint-to-edge-tangent-on")


def edit_unjoin(s, e, applied):
    g, pos = e["geometry"], e["position"]
    # An end-to-end tangency between the curve and another at the point: Silico removes it,
    # since they no longer meet (sketch-edit.md#se-a-tangent-at-between-the-detached); the vertex
    # Delete keeps it, and with it the joint, which FreeCAD unjoins by deleting the tangency.
    ends = [i for i, c in enumerate(s.Constraints)
            if c.Type in ("Tangent", "Perpendicular") and c.FirstPos != 0 and c.SecondPos != 0
            and ((c.First == g and c.FirstPos == pos) or (c.Second == g and c.SecondPos == pos))]
    if ends:
        drop(s, ends)
        applied.append("se-a-tangent-at-between-the-detached")
    joined = any(c.Type == "Coincident" and [g, pos] in refs_of(c) for c in s.Constraints)
    if ends and not joined:
        return
    # The vertex Delete drops the curve's own length (0358ff7ce2), which Silico keeps
    # (sketch-edit.md#se-the-same-commit-also-drops-the, #se-on-a-point-with-no-coincidence): put
    # back.
    lengths = [captured(s, i) for i, c in enumerate(s.Constraints)
               if c.Type in ("Distance", "DistanceX", "DistanceY") and c.First == g
               and c.FirstPos == 0 and c.Second == GEO_UNDEF]
    edit_call(s.delConstraintOnPoint, g, pos)
    for cap in lengths:
        if not named(s, cap["name"]):
            put_back(s, cap)
            applied.append("se-every-dimension-of-the-detached-curve")


def edit_vertex_delete(s, e, applied):
    # The Gui's Delete on a curve's end (sketch-edit.md#se-freecad-s-gui-delete-on-a to
    # #se-on-any-curve-s-end-it), as it is: no note form.
    edit_call(s.delConstraintOnPoint, e["geometry"], e["position"])


def edit_merge(s, e, applied):
    import Sketcher

    for g1, p1, g2, p2 in e["coincidences"]:
        # The Coincident command's substitution (substituteConstraintCombinationsCoincident,
        # Gui/CommandConstraints.cpp, from 180d722a53; sketch-edit.md#se-tangency-substitution): two
        # ends joined whose curves have an edge Tangent get an end-to-end Tangent in its place.
        tangents = [i for i, c in enumerate(s.Constraints)
                    if c.Type == "Tangent" and c.Third == GEO_UNDEF and c.FirstPos == 0
                    and c.SecondPos == 0 and sorted([c.First, c.Second]) == sorted([g1, g2])]
        if tangents and p1 in (1, 2) and p2 in (1, 2):
            edit_call(s.delConstraint, tangents[0])
            edit_call(s.addConstraint, Sketcher.Constraint("Tangent", g1, p1, g2, p2))
            applied.append("se-tangency-substitution")
        else:
            edit_call(s.addConstraint, Sketcher.Constraint("Coincident", g1, p1, g2, p2))


def edit_split(s, e, applied):
    import Sketcher

    g = e["geometry"]
    at = [V(p[0], p[1], 0) for p in e["at"]]
    kind = curve_kind(s.Geometry[g])
    if kind not in ("line", "arc", "circle"):
        # 1.1.3 segfaults splitting a point (sketch-edit.md#se-split-index-refusals): what it does
        # is the case's.
        edit_call(s.split, g, at[0])
        return
    if kind == "circle" and len(at) != 2:
        # A circle split at one position: 1.1.3's one arc, whose ends aren't joined
        # (#se-a-circle-gives-one-arc-from), which Silico refuses (decision 3,
        # #se-splitting-a-circle).
        edit_call(s.split, g, at[0])
        return
    original = s.Geometry[g].copy()
    keep = gid(s, g)
    ids_before = {gid(s, i) for i in range(len(s.Geometry))}
    # What 1.1.3 does otherwise than the note's Silico column, taken off before the split
    # and put back after as the note has it: an angle, on which 1.1.3 segfaults
    # (#se-split-angle-segfault); an `on` or point-to-line distance, which it drops
    # (#se-split-on-dropped); a symmetric about the curve, which it drops
    # (#se-split-symmetric-about-the-line); and a tangency at the curve's end, which it makes a
    # Coincident (#se-constraints-on-the-curve-s-ends, #se-split-tangent-at-an-end); a circle's or
    # arc's edge tangency, which 1.1.3 drops (c823a6b270, #se-c823a6b270); and a tangent_on onto the
    # curve, which 1.1.3 puts on both of a line's pieces and drops from a round's
    # (#se-tangent-on-onto-the-split-curve).
    held = []
    for i, c in enumerate(s.Constraints):
        refs = refs_of(c)
        if [g, 0] not in refs and not any(r[0] == g for r in refs):
            continue
        if angle_on(c, g):
            held.append((i, "angle"))
        elif c.Type == "PointOnObject" and refs[1] == [g, 0]:
            held.append((i, "on"))
        elif c.Type == "Distance" and len(refs) == 2 and refs[0][1] != 0 and refs[1] == [g, 0]:
            held.append((i, "on"))
        elif c.Type == "Symmetric" and len(refs) == 3 and refs[2] == [g, 0]:
            held.append((i, "symmetric"))
        elif c.Type == "Tangent" and any(r[0] == g and r[1] in (1, 2) for r in refs):
            held.append((i, "end"))
        elif (c.Type == "Tangent" and kind in ("arc", "circle") and len(refs) == 2
              and all(r[1] == 0 for r in refs)):
            held.append((i, "round_tangent"))
        elif c.Type == "Tangent" and len(refs) == 2 and refs[1] == [g, 0] and refs[0][1] != 0:
            held.append((i, "onto"))
    caps = [(captured(s, i), rule) for i, rule in held]
    drop(s, [i for i, _ in held])
    edit_call(s.split, g, at[0])
    if kind == "circle":
        first = index_of(s, keep)
        arc = s.Geometry[first]
        if arc.LastParameter - arc.FirstParameter < math.pi:
            # 1.1.3's split of a circle can leave an arc whose two parameters are one, not a
            # full turn apart (at 293.8 degrees, for one: OCCT folds the turn's end back onto
            # its start), and its second split then fails ("U1 == U2"). The arc of a full turn
            # the note has it make (#se-a-circle-gives-one-arc-from) in its place; setting the
            # geometry gives every piece a new ID, so each gets its own back.
            ids = [gid(s, i) for i in range(len(s.Geometry))]
            turn = Part.ArcOfCircle(Part.Circle(arc.Center, V(0, 0, 1), arc.Radius),
                                    arc.FirstParameter, arc.FirstParameter + 2 * math.pi)
            geometry = list(s.Geometry)
            geometry[first] = turn
            s.Geometry = geometry
            for i, geometry_id in enumerate(ids):
                s.setGeometryId(i, geometry_id)
            applied.append("se-a-circle-gives-one-arc-from")
        edit_call(s.split, first, at[1])
    g = index_of(s, keep)
    new = [gid(s, i) for i in range(len(s.Geometry)) if gid(s, i) not in ids_before]
    if len(new) != 1 or g is None:
        return
    piece = index_of(s, new[0])
    split_at = s.getPoint(g, 2) if kind != "circle" else s.getPoint(g, 2)
    if kind == "line":
        ts = original.parameter(split_at)
        which = lambda point: g if original.parameter(point) < ts else piece
        span = lambda t: g if 0 <= t <= ts else (piece if ts < t <= original.LastParameter else g)
        param = lambda point: original.parameter(point)
    elif kind == "circle":
        # A circle's two arcs, by angle about its centre, whatever range each one's
        # parameters run over (the second's needn't run on from the first's): the
        # start-side piece holds an angle within its sweep, the other piece the rest.
        def within(geo, t):
            a0, a1 = geo.FirstParameter, geo.LastParameter
            return (t - a0) % (2 * math.pi) <= (a1 - a0) % (2 * math.pi)

        param = lambda point: math.atan2(point.y - original.Center.y, point.x - original.Center.x)
        which = lambda point: g if within(s.Geometry[g], param(point)) else piece
        span = lambda t: g if within(s.Geometry[g], t) else piece
    else:
        first = s.Geometry[g].FirstParameter
        last = s.Geometry[piece].LastParameter
        ts = s.Geometry[g].LastParameter
        which = lambda point: g if original.parameter(point) < ts else piece
        param = lambda point: round_parameter(original, point, first)
        span = lambda t: g if t <= ts else (piece if t <= last else g)
    if kind == "circle":
        # A circle splits at two positions into two arcs that meet at both (decision 3,
        # sketch-edit.md#se-splitting-a-circle); 1.1.3's first split leaves an arc whose ends aren't
        # joined (#se-a-circle-gives-one-arc-from).
        s.addConstraint(Sketcher.Constraint("Coincident", g, 1, piece, 2))
        applied.append("se-splitting-a-circle")
    if kind == "line":
        # Line pieces held collinear by an end-to-end Tangent at the split point, as main
        # since 6d06b61c7e; 1.1.3 joins them with a Coincident (decision 1,
        # #se-split-lines-main-tangent to #se-split-lines-113-coincident,
        # #se-a-split-line-s-two-pieces).
        joint = [i for i, c in enumerate(s.Constraints) if c.Type == "Coincident"
                 and sorted(map(tuple, refs_of(c))) == sorted([(g, 2), (piece, 1)])]
        if joint:
            drop(s, joint)
            s.addConstraint(Sketcher.Constraint("Tangent", g, 2, piece, 1))
            applied.append("se-a-split-line-s-two-pieces")
        # Direction constraints on the start-side piece only, which 1.1.3 copies to both
        # (decision 1, #se-split-direction-constraints to #se-split-perpendicular).
        on_g = {(c.Type, tuple(map(tuple, [r for r in refs_of(c) if r != [g, 0]])))
                for c in s.Constraints if [g, 0] in refs_of(c)}
        copies = [i for i, c in enumerate(s.Constraints)
                  if c.Type in ("Horizontal", "Vertical", "Parallel", "Perpendicular")
                  and [piece, 0] in refs_of(c)
                  and (c.Type, tuple(map(tuple, [r for r in refs_of(c) if r != [piece, 0]]))) in on_g]
        if copies:
            drop(s, copies)
            applied.append("se-split-direction-constraints")
    # An edge tangency, which 1.1.3 copies to both pieces, to the piece whose span holds the
    # contact, else the start-side one (decision 2, #se-split-edge-tangent,
    # #se-a-constraint-that-no-piece-can).
    both = []
    for i, c in enumerate(s.Constraints):
        refs = refs_of(c)
        if c.Type == "Tangent" and len(refs) == 2 and all(r[1] == 0 for r in refs) and [piece, 0] in refs:
            other = [r[0] for r in refs if r != [piece, 0]]
            if other and any(c2.Type == "Tangent" and sorted(map(tuple, refs_of(c2))) == sorted([(g, 0), (other[0], 0)])
                             for c2 in s.Constraints):
                both.append((i, other[0]))
    wrong = []
    for i, other in both:
        point = contact(original, s.Geometry[other]) if other >= 0 else None
        holder = span(param(point)) if point is not None else g
        if holder == piece:
            wrong += [j for j, c2 in enumerate(s.Constraints) if c2.Type == "Tangent"
                      and sorted(map(tuple, refs_of(c2))) == sorted([(g, 0), (other, 0)])]
        else:
            wrong.append(i)
    if wrong:
        drop(s, wrong)
        applied.append("se-split-edge-tangent")
    # The constraints taken off, put back as the note has them.
    for cap, rule in caps:
        refs = [[index_of(s, r), pos] for r, pos in cap["refs"]]
        if rule == "angle":
            put_angle_back(s, cap, keep, [keep])
            applied.append("se-split-angle-segfault")
        elif rule == "on":
            point_ref = refs[0]
            point = s.getPoint(point_ref[0], point_ref[1])
            meets = [pos for pos in ((1, 2) if kind == "circle" else (2,))
                     if (s.getPoint(g, pos) - point).Length <= EDIT_TOLERANCE]
            if meets and cap["kind"] == "PointOnObject":
                # A point held on the curve at the split position is the split point,
                # shared, its `on` implied (#se-splitting-at-a-point-the-sketch).
                s.addConstraint(Sketcher.Constraint("Coincident", g, meets[0], point_ref[0], point_ref[1]))
                applied.append("se-splitting-at-a-point-the-sketch")
            else:
                refs[1] = [which(point), 0]
                put_back(s, cap, refs)
                applied.append("se-split-on-dropped")
        elif rule == "symmetric":
            refs[2] = [g, 0]
            put_back(s, cap, refs)
            applied.append("se-split-symmetric-about-the-line")
        elif rule == "round_tangent":
            # To the piece whose span holds the contact, else the start-side one (decision
            # 2, #se-split-edge-tangent, #se-a-constraint-that-no-piece-can).
            other = [r for r in refs if r[0] != g][0][0]
            point = contact(original, s.Geometry[other]) if other >= 0 else None
            holder = span(param(point)) if point is not None else g
            refs = [[holder, 0] if r == [g, 0] else r for r in refs]
            put_back(s, cap, refs)
            applied.append("se-c823a6b270")
        elif rule == "onto":
            # To the piece holding its point, as main's findPieceContainingPoint
            # (#se-tangent-on-onto-the-split-curve).
            point = s.getPoint(refs[0][0], refs[0][1])
            # At the split point itself, an end-to-end tangency there: the point is shared.
            meets = [pos for pos in ((1, 2) if kind == "circle" else (2,))
                     if (s.getPoint(g, pos) - point).Length <= EDIT_TOLERANCE]
            refs[1] = [g, meets[0]] if meets else [which(point), 0]
            put_back(s, cap, refs)
            applied.append("se-tangent-on-onto-the-split-curve")
        elif rule == "end":
            # The outer ends: the curve's start stays the start-side piece's, its end is now
            # the other piece's.
            refs = [[piece, 2] if (r == [g, 2] and kind != "circle") else r for r in refs]
            put_back(s, cap, refs)
            applied.append("se-split-tangent-at-an-end")


def edit_trim(s, e, applied):
    import Sketcher

    g = e["geometry"]
    keep = gid(s, g)
    ids_before = {gid(s, i) for i in range(len(s.Geometry))}
    geo = s.Geometry[g]
    kind = curve_kind(geo)
    ends = [s.getPoint(g, pos) for pos in (1, 2)] if kind in ("line", "arc") else []
    # Cutter ends held on the curve, by a PointOnObject or an endpoint-to-edge Tangent: the
    # only ones Silico's pieces share (decision 5, #se-the-piece-s-end-is-the,
    # #se-trim-s-the-cut-is-the).
    held = set()
    for c in s.Constraints:
        if c.Type in ("PointOnObject", "Tangent") and c.FirstPos in (1, 2) and c.Second == g and c.SecondPos == 0:
            held.add((gid(s, c.First), int(c.FirstPos)))
    joined = {frozenset([(gid(s, a), pa), (gid(s, b), pb)])
              for c in s.Constraints if c.Type == "Coincident"
              for (a, pa), (b, pb) in [refs_of(c)]}
    about = [captured(s, i) for i, c in enumerate(s.Constraints)
             if c.Type == "Symmetric" and len(refs_of(c)) == 3 and refs_of(c)[2] == [g, 0]]
    # An angle with positions (Silico's `reversed`) on the line, and the ends of it it names,
    # where they are before the trim (#se-trim-a-positioned-angle).
    angles = [(captured(s, i), [s.getPoint(g, pos) for r, pos in refs_of(c) if r == g and pos])
              for i, c in enumerate(s.Constraints) if angle_on(c, g, positioned=True)]
    edit_call(s.trim, g, V(e["pick"][0], e["pick"][1], 0))
    g = index_of(s, keep)
    if g is None:
        return
    pieces = {keep} | {gid(s, i) for i in range(len(s.Geometry)) if gid(s, i) not in ids_before}
    # Where the end such an angle names survives the trim, 1.1.3 keeps the angle, unchanged,
    # on the start-side piece only, which keeps the curve's ID (transferConstraints never
    # moves an angle, e66849378b): its position is as it was, and is that piece's end at the
    # cut only in a middle trim where the point it names is b's end. Silico has it on every
    # piece, so FreeCAD's, found by its name (Silico's ID, which the original keeps), is taken
    # off and the angle put on each. Where the end is removed, FreeCAD's own handling stands,
    # and is compared (#se-trim-a-positioned-angle).
    if kind == "line":
        now = [s.getPoint(index_of(s, p), pos) for p in pieces for pos in (1, 2)]
        for cap, ends_named in angles:
            if not all(any((q - end).Length <= EDIT_TOLERANCE for q in now) for end in ends_named):
                continue
            drop(s, [i for i, c in enumerate(s.Constraints) if cap["name"] and c.Name == cap["name"]])
            put_angle_back(s, cap, keep, sorted(pieces))
            applied.append("se-trim-a-positioned-angle")
    # A new end at a cut joined to the cutter's end by 1.1.3's 5e-5 mm test, where no
    # constraint held that end on the curve: Silico gives the piece a new point on the
    # cutter instead (decision 5, #se-the-piece-s-end-is-the, #se-trim-s-the-cut-is-the).
    swap = []
    for i, c in enumerate(s.Constraints):
        if c.Type != "Coincident":
            continue
        (a, pa), (b, pb) = refs_of(c)
        ka, kb = (gid(s, a), pa), (gid(s, b), pb)
        if frozenset([ka, kb]) in joined:
            continue
        for (pg, pp), (og, op) in ((ka, kb), (kb, ka)):
            if pg in pieces and og not in pieces and og >= 0 and (og, op) not in held:
                at = s.getPoint(index_of(s, pg), pp)
                if any((at - end).Length <= EDIT_TOLERANCE for end in ends):
                    continue
                swap.append((i, index_of(s, pg), pp, index_of(s, og)))
                break
    if swap:
        drop(s, [i for i, *_ in swap])
        for _, pg, pp, og in swap:
            s.addConstraint(Sketcher.Constraint("PointOnObject", pg, pp, og))
        applied.append("se-trim-s-the-cut-is-the")
    # An edge tangency with the cutter a new end is at, which 1.1.3 makes that end's, no other
    # piece getting it, but leaves on both of a line's pieces where its tie-break holds the end
    # `on` another cutter there. Silico's rule holds the end by the tangency, but where a cutter's
    # end is held on the curve there (#se-of-cuts-within-1e-7-mm, ranks 1 and 2): so the other
    # piece's copy comes off. Where 1.1.3 holds the end by a tangency, another cutter's touching
    # there is on both pieces on both sides, and stays; and where two touch there, which of them
    # Silico takes isn't told here, and both stay.
    if kind == "line" and len(pieces) == 2:
        far = index_of(s, next(p for p in pieces if p != keep))
        at_held = [s.getPoint(index_of(s, r), pos) for r, pos in held
                   if r >= 0 and curve_kind(s.Geometry[index_of(s, r)]) != "point"]
        tangent = {}
        for i, c in enumerate(s.Constraints):
            refs = refs_of(c)
            if c.Type == "Tangent" and len(refs) == 2 and all(pos == 0 for _, pos in refs):
                for (piece, _), (cutter, _) in (refs, refs[::-1]):
                    if piece in (g, far):
                        tangent.setdefault(cutter, {}).setdefault(piece, []).append(i)
        copies = []
        for piece, pos, other in ((g, 2, far), (far, 1, g)):
            end = s.getPoint(piece, pos)
            ons = [refs_of(c)[1][0] for c in s.Constraints
                   if c.Type == "PointOnObject" and refs_of(c)[0] == [piece, pos]]
            there = []
            for cutter, on in tangent.items():
                curve = s.Geometry[cutter]
                if (len(on) == 2 and (contact(s.Geometry[piece], curve) - end).Length <= EDIT_TOLERANCE
                        and curve.toShape().distToShape(Part.Vertex(end))[0] <= EDIT_TOLERANCE):
                    there.append(cutter)
            if (len(there) == 1 and ons and there[0] not in ons
                    and not any((q - end).Length <= EDIT_TOLERANCE for q in at_held)):
                copies += tangent[there[0]][other]
        if copies:
            drop(s, copies)
            applied.append("se-of-cuts-within-1e-7-mm")
    # A cutter's perpendicular, which 1.1.3 makes an end-to-edge perpendicular at its cut
    # (#se-a-perpendicular-with-the-cutter): Silico's is the perpendicular between the directions
    # and the new end's on the cutter, which together are FreeCAD's
    # (#se-a-perpendicular-with-a-cutter).
    ends = [(i, refs_of(c)) for i, c in enumerate(s.Constraints)
            if c.Type == "Perpendicular" and len(refs_of(c)) == 2
            and refs_of(c)[0][1] != 0 and refs_of(c)[1][1] == 0
            and gid(s, refs_of(c)[0][0]) in pieces]
    if ends:
        caps = [captured(s, i) for i, _ in ends]
        drop(s, [i for i, _ in ends])
        for cap, (_, ((pg, pp), (og, _))) in zip(caps, ends):
            put_back(s, cap, [[index_of(s, cap["refs"][0][0]), 0], [index_of(s, cap["refs"][1][0]), 0]])
            s.addConstraint(Sketcher.Constraint("PointOnObject", index_of(s, cap["refs"][0][0]), pp, index_of(s, cap["refs"][1][0])))
        applied.append("se-a-perpendicular-with-a-cutter")
    # A line only shortened keeps a symmetric about it, which 1.1.3 drops
    # (#se-a-line-only-shortened-keeps-a).
    if len(pieces) == 1 and kind == "line":
        for cap in about:
            if not named(s, cap["name"]) and all(index_of(s, r) is not None for r, _ in cap["refs"]):
                put_back(s, cap)
                applied.append("se-a-line-only-shortened-keeps-a")


# A nudged case's (src/sketch_edit_nudge.rs) random numbers, seeded by its nudge, and the
# blocks its shuffled heap holds; none for a case as it is.
NUDGE = None
HELD = []


def nudged(job, seed):
    """`job` nudged by `seed`: each number FreeCAD draws it from a unit in its last place up,
    down, or as it is, equal numbers alike; and, from here on, a shuffled heap (shuffle_heap)."""
    global NUDGE
    NUDGE = random.Random(seed)
    moved = {}

    def nudge(v):
        if isinstance(v, list):
            return [nudge(x) for x in v]
        if not isinstance(v, float):
            return v
        if v not in moved:
            moved[v] = math.nextafter(v, NUDGE.choice((-math.inf, v, math.inf)))
        return moved[v]

    drawn = [{k: nudge(v) for k, v in g.items()} for g in job["geometry"]]
    return dict(job, geometry=drawn)


def shuffle_heap():
    """Has the next blocks of a number's size come in a random order of address: FreeCAD 1.1.3
    makes each of a sketch's unknowns a block of its own and solves them in their blocks' order
    (sketcher.md, "Determinism"), so its next solve takes them in another. Blocks as many as any
    sketch here has are made, every other one held (so that those freed are never joined into
    one, and handed out in order again), and the rest freed in a random order. Nothing for a
    case as it is."""
    if NUDGE is None:
        return
    libc = ctypes.CDLL(None)
    libc.malloc.restype = ctypes.c_void_p
    libc.malloc.argtypes = [ctypes.c_size_t]
    libc.free.argtypes = [ctypes.c_void_p]
    for block in HELD:
        libc.free(block)
    blocks = [libc.malloc(8) for _ in range(3000)]
    HELD[:] = blocks[1::2]
    freed = blocks[0::2]
    NUDGE.shuffle(freed)
    for block in freed:
        libc.free(block)


def sketch_edit_outcome(doc, job):
    """A sketch-edit case's outcome: "edited", FreeCAD's edit refusing ("failed"), or the
    harness's own code failing around it ("harness"), never taken for FreeCAD's refusal."""
    try:
        return json.dumps({"edited": sketch_edit(doc, job)}, allow_nan=False)
    except EditRefused as e:
        return json.dumps({"failed": str(e)})
    except Exception as e:
        return json.dumps({"harness": "%s: %s" % (type(e).__name__, e)})


def edit_extend(s, e, applied):
    # FreeCAD's own extend (SketchObject::extend): a line's end through moveGeometry's drag,
    # an arc's range written by setRange, each then solved (sketch-edit.md section 7).
    edit_call(s.extend, e["geometry"], e["increment"], e["position"])
    # Where FreeCAD's own extend left the moving end, before anything here writes it: the
    # drag's frame, short of the target where the constraints hold the end, which the
    # harness's SETTLES_OTHERWISE limit reads (sketch-edit.md#se-extend-built).
    at = s.getPoint(e["geometry"], e["position"])
    dragged = [at.x, at.y]
    if e["target"] is None:
        return dragged
    # A line's moving end, written at the request's target after the drag, as decision (3)
    # writes Silico's (sketch-edit.md#se-extend-built), at each of FreeCAD's places that are
    # Silico's point, so both solves start alike; the rest of FreeCAD's drag frame as it left it. An
    # arc is set as Silico's model takes one from its points (arc_from_points): the radius
    # from its centre to its start, the angles of its start and end. The geometry list set
    # whole is a property change, which FreeCAD takes without a solve; a point's copy loses
    # its geometry ID and construction, so each is set back as it was.
    at = V(e["target"][0], e["target"][1], 0)
    ids = [(i, s.getGeometryId(i)) for i in range(len(s.Geometry))]
    construction = [s.getConstruction(i) for i in range(len(s.Geometry))]
    geos = s.Geometry
    for g, pos in e["places"]:
        geo = geos[g]
        kind = curve_kind(geo)
        if kind == "line" and pos == 1:
            geo.StartPoint = at
        elif kind == "line" and pos == 2:
            geo.EndPoint = at
        elif kind == "circle" and pos == 3:
            geo.Center = at
        elif kind == "arc" and pos in (1, 2, 3):
            c, a, b = geo.Center, geo.StartPoint, geo.EndPoint
            c, a, b = [at if pos == p else q for p, q in ((3, c), (1, a), (2, b))]
            start = math.atan2(a.y - c.y, a.x - c.x)
            end = math.atan2(b.y - c.y, b.x - c.x)
            if end < start:
                end += 2 * math.pi
            geo.Center = c
            geo.Radius = math.hypot(a.x - c.x, a.y - c.y)
            geo.setParameterRange(start, end)
        elif kind == "point" and pos == 1:
            geo.X, geo.Y = at.x, at.y
        else:
            raise RuntimeError("extend: geometry %d's position %d (a %s) can't be written" % (g, pos, kind))
    s.Geometry = geos
    s.setGeometryIds(ids)
    for i, was in enumerate(construction):
        if s.getConstruction(i) != was:
            s.setConstruction(i, was)
    applied.append("se-extend-built")
    return dragged


SKETCH_EDITS = {
    "delete": edit_delete,
    "unjoin": edit_unjoin,
    "vertex_delete": edit_vertex_delete,
    "merge": edit_merge,
    "split": edit_split,
    "trim": edit_trim,
    "extend": edit_extend,
}


def solve_state(s):
    shuffle_heap()
    code = s.solve()
    return {
        "code": code,
        "dof": s.DoF,
        "conflicting": list(s.ConflictingConstraints),
        "redundant": list(s.RedundantConstraints),
        "partially_redundant": list(s.PartiallyRedundantConstraints),
        "malformed": list(s.MalformedConstraints),
    }


def geometry_now(s):
    out = []
    for i, geo in enumerate(s.Geometry):
        kind = curve_kind(geo)
        points = {}
        for pos in POSITIONS.get(kind, ()):
            p = s.getPoint(i, pos)
            points[str(pos)] = [p.x, p.y]
        out.append({
            "id": s.getGeometryId(i),
            "kind": kind,
            "points": points,
            "radius": geo.Radius if kind in ("arc", "circle") else None,
            "construction": bool(s.getConstruction(i)),
        })
    return out


def built(doc, name, geometry, job):
    """A sketch of `geometry` with the job's construction and constraints, as given."""
    s = doc.addObject("Sketcher::SketchObject", name)
    for g, construction in zip(geometry, job["construction"]):
        s.addGeometry(sketch_geometry(g), construction)
    add_constraints(s, job["constraints"])
    return s


def references_off(s):
    """Each reference (non-driving) constraint of `s` made inactive, so FreeCAD 1.1.3's solves
    and drags leave it out, as FreeCAD main (92894ea3a8) and Silico do, which evaluate a
    reference from the solved geometry; 1.1.3 solves for its value, which pulls free geometry
    toward it (sketcher.md, "Reference constraints"; sketch-edit.md#se-references-left-out).
    Its value is measured after the solve (reference_value)."""
    for i, c in enumerate(s.Constraints):
        if not c.Driving and c.IsActive:
            s.setActive(i, False)


def reference_value(s, c):
    """Reference `c`'s value measured from `s`'s geometry, as FreeCAD main and Silico evaluate
    one after the solve: a distance, a line's length, between two points, or from a point to a
    line, or its x or y part. The only references the sketch-edit cases make are lengths,
    which an edit can carry to such a distance; another kind is the harness's failure, never a
    value."""
    refs = refs_of(c)
    point = lambda g, pos: s.getPoint(g, pos)
    line = lambda g: g >= 0 and curve_kind(s.Geometry[g]) == "line"
    if c.Type == "Distance":
        if len(refs) == 1 and refs[0][1] == 0 and line(refs[0][0]):
            a, b = point(refs[0][0], 1), point(refs[0][0], 2)
            return math.hypot(b.x - a.x, b.y - a.y)
        if len(refs) == 2 and refs[0][1] != 0 and refs[1][1] != 0:
            a, b = point(*refs[0]), point(*refs[1])
            return math.hypot(b.x - a.x, b.y - a.y)
        if len(refs) == 2 and refs[0][1] != 0 and refs[1][1] == 0 and line(refs[1][0]):
            q = point(*refs[0])
            a, b = point(refs[1][0], 1), point(refs[1][0], 2)
            return abs((b.x - a.x) * (q.y - a.y) - (b.y - a.y) * (q.x - a.x)) / math.hypot(b.x - a.x, b.y - a.y)
    if c.Type in ("DistanceX", "DistanceY"):
        axis = (lambda v: v.x) if c.Type == "DistanceX" else (lambda v: v.y)
        if len(refs) == 1 and refs[0][1] == 0 and line(refs[0][0]):
            return axis(point(refs[0][0], 2)) - axis(point(refs[0][0], 1))
        if len(refs) == 1 and refs[0][1] != 0:
            return axis(point(*refs[0]))
        if len(refs) == 2 and refs[0][1] != 0 and refs[1][1] != 0:
            return axis(point(*refs[1])) - axis(point(*refs[0]))
    raise RuntimeError("reference %r (%s, %s) isn't one the harness measures" % (c.Name, c.Type, refs))


def placed_solve(doc, job, name, geometry):
    """The sketch drawn as `geometry` has it and solved, for points merged from apart once they're
    merged there: FreeCAD's solve from Silico's start, the merged points where Silico's merge
    places them (sketch-edit.md#se-the-first-point-the-request-names), or from Silico's answer,
    where its solve left them; and the geometry it leaves. None where FreeCAD refuses that
    merge. An extend changes no constraint, so its answer is drawn and solved alone."""
    p = built(doc, name, geometry, job)
    if job["edit"]["kind"] == "merge":
        try:
            edit_merge(p, job["edit"], [])
        except EditRefused:
            return None
    return {"solve": solve_state(p), "geometry": geometry_now(p)}


def also_redundant(doc, s, after):
    """Where the last solve of `s` names one constraint redundant, F: each other constraint j
    (index from 1) that's a redundancy beside it, which a copy of `s` without j shows: its solve
    names F again, alone, at the same degrees of freedom, and without both j and F it solves
    clean at those degrees of freedom. Which of the two a solve names follows PlaneGCS's
    pivots, which Silico's shared points order otherwise (sketch-edit.md#se-which-of-a-redundant-set).
    Empty otherwise."""
    if len(after["redundant"]) != 1 or after["conflicting"] or after["malformed"]:
        return []
    named = after["redundant"][0]
    geometry = [g.copy() for g in s.Geometry]
    construction = [s.getConstruction(i) for i in range(len(geometry))]
    constraints = list(s.Constraints)

    def without(left_out):
        t = doc.addObject("Sketcher::SketchObject", "Without")
        for g, c in zip(geometry, construction):
            t.addGeometry(g.copy(), c)
        kept = [c for i, c in enumerate(constraints) if i + 1 not in left_out]
        if kept:
            t.addConstraint(kept)
        references_off(t)
        d = solve_state(t)
        doc.removeObject(t.Name)
        return d

    out = []
    for j in range(1, len(constraints) + 1):
        if j == named:
            continue
        alone = without({j})
        again = named - 1 if j < named else named
        if alone["redundant"] != [again] or alone["conflicting"] or alone["malformed"] or alone["dof"] != after["dof"]:
            continue
        both = without({j, named})
        clean = both["code"] == 0 and not (both["redundant"] or both["partially_redundant"] or both["conflicting"] or both["malformed"])
        if clean and both["dof"] == after["dof"]:
            out.append(j)
    return out


def sketch_edit(doc, job):
    s = built(doc, "S", job["geometry"], job)
    before = solve_state(s)
    ids_before = [s.getGeometryId(i) for i in range(len(s.Geometry))]
    applied = []
    # An extend gives where its own edit left the moving end; the other edits give nothing.
    dragged = SKETCH_EDITS[job["edit"]["kind"]](s, job["edit"], applied)
    references_off(s)
    edited = geometry_now(s)
    after = solve_state(s)
    return {
        "before": before,
        "ids_before": ids_before,
        "edited": edited,
        "geometry": geometry_now(s),
        "constraints": [
            {
                "kind": c.Type,
                "refs": refs_of(c),
                "value": c.Value if c.Driving else reference_value(s, c),
                "driving": c.Driving,
                "name": c.Name,
            }
            for c in s.Constraints
        ],
        "after": after,
        "also_redundant": also_redundant(doc, s, after),
        "applied": sorted(set(applied)),
        "placed": placed_solve(doc, job, "Placed", job["edit"]["placed"]) if job["edit"].get("placed") else None,
        "answered": placed_solve(doc, job, "Answered", job["edit"]["answer"]) if job["edit"].get("answer") else None,
        "dragged_end": dragged,
    }


# Expressions (silico-oracle's expressions.rs and parametric.rs; docs/ports/expressions.md,
# section 8).

# A Silico parameter's kind, or a field's, as the FreeCAD property that takes one. A length
# is a Distance: a Length holds nothing below 0 when Python sets it, and Silico's `length`
# does; `size` is a field that takes no length below 0, a box's.
PROPERTIES = {
    "length": "App::PropertyDistance",
    "size": "App::PropertyLength",
    "angle": "App::PropertyAngle",
    "number": "App::PropertyFloat",
    "proportion": "App::PropertyFloat",
    "count": "App::PropertyInteger",
}


def bits(x):
    """The double `x` as its sixteen hexadecimal digits: no decimal between the two sides,
    and an infinity or a NaN as any other."""
    return struct.pack(">d", x).hex()


def answer(value):
    """What FreeCAD holds or an expression gave: a quantity's value and its unit's eight
    exponents (mm, kg, s, A, K, mol, cd, deg), a number with none, a truth value, or another
    kind of value by its type."""
    if isinstance(value, bool):
        return {"truth": value}
    if isinstance(value, (int, float)):
        try:
            return {"gives": {"bits": bits(float(value)), "unit": [0] * 8}}
        except OverflowError:
            # A whole number past every double, which FreeCAD's are exact to.
            return {"other": type(value).__name__}
    if isinstance(value, FreeCAD.Units.Quantity):
        return {"gives": {"bits": bits(value.Value), "unit": list(value.Unit.Signature)}}
    return {"other": type(value).__name__}


def parameters(doc, named):
    """A document's parameters as a VarSet's properties, each a number or an expression over
    the others in FreeCAD's words. An expression's property holds 0 until FreeCAD's engine
    works it out. An angle is written as an expression too: Python can't set an Angle past a
    whole turn, which a Silico parameter may be, and FreeCAD's engine can."""
    o = doc.addObject("App::VarSet", "Parameters")
    for p in named:
        o.addProperty(PROPERTIES[p["kind"]], p["name"], "Parameters", "")
    for p in named:
        if p["expression"] is not None:
            o.setExpression(p["name"], p["expression"])
        elif p["kind"] == "angle":
            o.setExpression(p["name"], "%r deg" % float(p["value"]))
        else:
            setattr(o, p["name"], p["value"])
    doc.recompute()
    if not o.isValid():
        raise RuntimeError(o.getStatusString())
    for p in named:
        if p["expression"] is None and number(getattr(o, p["name"])) != p["value"]:
            raise RuntimeError("the parameter %s holds %r, not %r" % (p["name"], getattr(o, p["name"]), p["value"]))
    return o


def refused(e):
    """What FreeCAD said in raising `e`, and in raising what `e` came of, which is what it has
    to say where Python found it had raised and returned a value too."""
    said = str(e) or type(e).__name__
    return {"refused": said if e.__cause__ is None else "%s: %s" % (said, e.__cause__)}


def evaluated(o, into, text):
    """What FreeCAD's expression engine gives for `text` among the VarSet `o`'s properties:
    its value (evalExpression), or, for a row that's `into` a kind of field, what a property
    of that kind holds once the text is bound to it and the document recomputed; or its
    refusal, whichever step it comes from."""
    try:
        if into is None:
            return answer(o.evalExpression(text))
        # A property of its own for each text: one keeps a foreign unit it was given (P4).
        name = "result%d" % len(o.PropertiesList)
        o.addProperty(PROPERTIES[into], name, "Row", "")
        try:
            o.setExpression(name, text)
            o.Document.recompute()
            if not o.isValid():
                return {"refused": o.getStatusString()}
            return answer(getattr(o, name))
        finally:
            o.setExpression(name, None)
            o.Document.recompute()
    except Exception as e:
        return refused(e)


def printed(o, text):
    """The text FreeCAD prints for `text` (its ExpressionEngine's, from Expression.toString:
    what its file holds too, for a text that names nothing), and what that text gives when
    it's read back."""
    o.addProperty("App::PropertyQuantity", "printed", "Row", "")
    o.setExpression("printed", text)
    text, = [t for path, t in o.ExpressionEngine if path.lstrip(".") == "printed"]
    return {"text": text, "reads_back": evaluated(o, None, text)}


def expression_row(doc, job):
    try:
        o = parameters(doc, job["parameters"])
    except Exception as e:
        return {"answers": [refused(e) for _ in job["texts"]], "printed": None}
    return {
        "answers": [evaluated(o, job["into"], text) for text in job["texts"]],
        "printed": printed(o, job["texts"][0]) if job["printed"] else None,
    }


def parametric(doc, job):
    """A parametric case (silico-oracle's parametric.rs): the document's parameters as a
    VarSet, then its features as part_design builds them, driven by expressions over it; the
    shape's measures, and what each parameter and each driven property holds."""
    p = parameters(doc, job["parameters"])
    driven = []
    shape = part_design(doc, job["features"], driven)
    return {
        "measured": measure(shape),
        "parameters": [answer(getattr(p, q["name"])) for q in job["parameters"]],
        "fields": driven,
    }


with open(os.environ["SILICO_ORACLE_CASES"], encoding="utf-8") as f:
    cases = json.load(f)[int(os.environ["SILICO_ORACLE_FIRST"]):]
# Each line begins on a line of its own: FreeCAD's recompute progress ends without one.
print("\nSILICO_ORACLE_READY", flush=True)
for case in cases:
    doc = FreeCAD.newDocument()
    try:
        # Written here, so a measure that isn't finite (a shape too large to measure) is
        # the case's failure.
        if "measure" in case:
            outcome = json.dumps({"measured": measure_pair(doc, case["measure"])}, allow_nan=False)
        elif "sketch_edit" in case:
            job = case["sketch_edit"]
            if case["nudge"] is not None:
                job = nudged(job, case["nudge"])
            outcome = sketch_edit_outcome(doc, job)
        elif "expression" in case:
            outcome = json.dumps({"evaluated": expression_row(doc, case["expression"])}, allow_nan=False)
        elif "parametric" in case:
            outcome = json.dumps({"parametric": parametric(doc, case["parametric"])}, allow_nan=False)
        else:
            shape = build(doc, case["shape"])
            if case.get("brep"):
                # For Silico's kernel to measure precisely (silico-oracle's precise.rs).
                shape.exportBrep(case["brep"])
            outcome = json.dumps({"built": measure(shape)}, allow_nan=False)
    except Exception as e:
        outcome = json.dumps({"failed": str(e) or type(e).__name__})
    FreeCAD.closeDocument(doc.Name)
    print("\nSILICO_ORACLE_CASE " + outcome, flush=True)
