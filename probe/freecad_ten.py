# Temporary: the documents that go wrong in Silico, built in FreeCAD 1.1.3 as a user would:
# each pad a sketch and a PartDesign Pad, a pattern or a mirror PartDesign's, a box or a cylinder
# PartDesign's own primitive or the Part workbench's, and each boolean PartDesign's (in one
# body, or the Boolean feature between two) and the Part workbench's. At FreeCAD's own settings,
# and again with its refining off, as Silico builds. And the same booleans on Silico's very
# solids (its B-reps, KEPT), by Part's own call at the fuzzy value FreeCAD picks and at others.
#   TEN=DIR KEPT=FILE freecadcmd freecad_ten.py
# KEPT is probe/kept.py's: NAME FEATURE OP DIR and more. A number the document gives as an expression is
# rounded to a nanometre as its field is, but in a document named "-full", which has it in full.
import json, math, os, sys
import FreeCAD as App
import Part

V = App.Vector


def say(what, **k):
    print("T " + json.dumps(dict(what=what, **k)), flush=True)


def told(shape):
    if shape.isNull():
        return dict(volume=0, solids=0, null=True)
    return dict(volume=shape.Volume, solids=len(shape.Solids), faces=len(shape.Faces), valid=shape.isValid(),
                tolerance=max([x.Tolerance for x in shape.Faces + shape.Edges + shape.Vertexes] or [0]))


class Built:
    def __init__(self, name, refine, part):
        self.name, self.refine, self.part = name, refine, part
        self.doc = App.newDocument("ten")
        self.full = name.endswith("-full")
        text = json.load(open(os.path.join(os.environ["TEN"], name + ".silico")))
        self.features = {f["id"]: f for f in text["features"]}
        self.order = [f["id"] for f in text["features"]]
        self.size = text["parameters"][0]["value"]
        self.made = {}  # by ID: (the object, the body it's in or None)
        self.planes = {}

    def number(self, x):
        if not isinstance(x, str):
            return float(x)
        v = eval(x[1:], {"__builtins__": {}}, {"L": self.size, "sqrt": math.sqrt})
        return v if self.full else round(v * 1e6) / 1e6

    def finish(self, o, id):
        if self.refine is not None and hasattr(o, "Refine"):
            o.Refine = self.refine
        # What it says of itself, and what the report view would show (its own lines, before).
        sys.stdout.flush()
        self.doc.recompute()
        sys.stdout.flush()
        say("feature", doc=self.name, how="part" if self.part else "partdesign", refine=getattr(o, "Refine", None),
            feature=id, type=o.TypeId, state=[str(s) for s in o.State], ok=o.isValid(), status=o.getStatusString(), **told(o.Shape))
        return o

    def body(self):
        return self.doc.addObject("PartDesign::Body", "Body")

    def sketch(self, body, id):
        f = self.features[id]
        s = body.newObject("Sketcher::SketchObject", "Sketch")
        at = {p["id"]: V(p["x"], p["y"], 0) for p in f["points"]}
        for line in f["lines"]:
            s.addGeometry(Part.LineSegment(at[line["from"]], at[line["to"]]), False)
        plane = f["plane"]
        if isinstance(plane, dict):
            # On the top of the pad it names, where a sketch attached to that face would be.
            on = self.made[plane["face"].split(".")[0]][0].Shape
            s.Placement = App.Placement(V(0, 0, on.BoundBox.ZMax if on.isNull() else max(x.Z for x in on.Vertexes)), App.Rotation())
        elif plane != "xy":
            raise ValueError(plane)
        return s

    def primitive(self, body, f, cut=False):
        kind = {"box": "Box", "cylinder": "Cylinder"}[f["type"]]
        if body is None:
            o = self.doc.addObject("Part::" + kind, kind)
        else:
            o = body.newObject("PartDesign::" + ("Subtractive" if cut else "Additive") + kind, kind)
        for silicos, freecads in (("length", "Length"), ("width", "Width"), ("height", "Height"), ("radius", "Radius")):
            if silicos in f:
                setattr(o, freecads, self.number(f[silicos]))
        o.Placement = App.Placement(V(*[self.number(x) for x in f["position"]]), App.Rotation())
        return o

    def build(self):
        used_later = {f.get("tool") for f in self.features.values()}
        for id in self.order:
            f = self.features[id]
            kind = f["type"]
            if kind == "sketch":
                continue
            if kind == "plane":
                self.planes[id] = f["method"]
                continue
            if kind in ("box", "cylinder"):
                if self.part or id not in used_later:
                    body = None if self.part else self.body()
                    self.made[id] = (self.finish(self.primitive(body, f), id), body)
                else:
                    # PartDesign's tool: made where it's used, in the base's body or its own.
                    self.made[id] = (None, None)
                continue
            if kind == "pad":
                body = self.made[f["base"]][1] if "base" in f else self.body()
                s = self.sketch(body, f["sketch"])
                o = body.newObject("PartDesign::Pad", "Pad")
                o.Profile = s
                o.Length = self.number(f["extent"]["length"])
                self.made[id] = (self.finish(o, id), body)
                s.Visibility = False
            elif kind in ("polar_pattern", "mirror"):
                base, body = self.made[f["base"]]
                name = "PolarPattern" if kind == "polar_pattern" else "Mirrored"
                o = self.doc.addObject("PartDesign::" + name, name)
                o.Originals = [base]
                body.addObject(o)
                if kind == "polar_pattern":
                    z = next(a for a in body.Origin.OriginFeatures if a.Role == "Z_Axis")
                    o.Axis = (z, [""])
                    o.Angle = 360
                    o.Occurrences = f["count"]
                else:
                    angle = math.radians(self.planes[f["plane"]]["angle"])
                    plane = body.newObject("PartDesign::Plane", "DatumPlane")
                    plane.Placement = App.Placement(V(0, 0, 0), App.Rotation(V(0, 0, 1), V(math.sin(angle), -math.cos(angle), 0)))
                    self.doc.recompute()
                    o.MirrorPlane = (plane, [""])
                self.made[id] = (self.finish(o, id), body)
            elif kind in ("fuse", "cut", "common"):
                base, body = self.made[f["base"]]
                tool, other = self.made[f["tool"]]
                if self.part:
                    o = self.doc.addObject({"fuse": "Part::Fuse", "cut": "Part::Cut", "common": "Part::Common"}[kind], kind.title())
                    o.Base, o.Tool = body or base, other or tool
                    self.made[id] = (self.finish(o, id), None)
                    continue
                want = self.features[f["tool"]]
                if tool is None and kind != "common":
                    o = self.primitive(body, want, kind == "cut")
                else:
                    if tool is None:
                        other = self.body()
                        self.finish(self.primitive(other, want), f["tool"])
                    o = self.doc.addObject("PartDesign::Boolean", "Boolean")
                    body.addObject(o)
                    o.setObjects([other])
                    o.Type = {"fuse": "Fuse", "cut": "Cut", "common": "Common"}[kind]
                self.made[id] = (self.finish(o, id), body)
            else:
                raise ValueError(kind)


say("version", version=App.Version()[:3], occt=Part.OCC_VERSION)
names = sorted(x[:-7] for x in os.listdir(os.environ["TEN"]) if x.endswith(".silico"))
for name in names:
    for refine in (None, False):
        for part in (False, True):
            try:
                Built(name, refine, part).build()
            except Exception as e:
                say("failed", doc=name, how="part" if part else "partdesign", refine=refine, error=str(e) or type(e).__name__)
            for d in list(App.listDocuments()):
                App.closeDocument(d)

for line in open(os.environ["KEPT"]):
    name, feature, op, where = line.split()[:4]
    try:
        inputs = []
        for n in range(2000):
            for side in "at":
                path = os.path.join(where, "%s%d.brep" % (side, n))
                if os.path.exists(path):
                    s = Part.Shape()
                    s.importBrep(path)
                    inputs.append(s)
                    break
            else:
                break
        base, tools = inputs[0], inputs[1:]
        call = {"f": base.fuse, "k": base.cut, "c": base.common}[op]
        box = App.BoundBox(inputs[0].BoundBox)
        for s in tools:
            box.add(s.BoundBox)
        f = 1e-6 * box.DiagonalLength
        for what, fuzzy in (("FreeCAD's own", -1.0), ("none", 0.0), ("half", f / 2), ("twice", 2 * f)):
            say("silicos", doc=name, feature=feature, op=op, fuzzy=what, f=f, **told(call(tools, fuzzy)))
    except Exception as e:
        say("failed", doc=name, feature=feature, error=str(e) or type(e).__name__)
say("done")
