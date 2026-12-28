# Temporary: each of NIST's STEP files as FreeCAD reads it (`s.read`, as the corpus does), a
# text B-rep of the whole and one of each solid in it, and what else the file holds.
#   SPLIT_FROM=DIR SPLIT_TO=DIR freecadcmd split.py
import collections, glob, json, os
import Part

source, target = os.environ["SPLIT_FROM"], os.environ["SPLIT_TO"]
for kind in ("whole", "solids"):
    os.makedirs(os.path.join(target, kind), exist_ok=True)
for path in sorted(glob.glob(source + "/*.stp")):
    name = os.path.basename(path)[:-4]
    said = {"file": name}
    try:
        s = Part.Shape()
        s.read(path)
        s.exportBrep(os.path.join(target, "whole", name + ".brep"))
        held = []
        for n, solid in enumerate(s.Solids):
            solid.exportBrep(os.path.join(target, "solids", "%s.%d.brep" % (name, n)))
            kinds = collections.Counter(type(f.Surface).__name__ for f in solid.Faces)
            held.append({"faces": len(solid.Faces), "volume": solid.Volume, "closed": solid.isClosed(),
                         "valid": solid.isValid(), "surfaces": dict(sorted(kinds.items()))})
        said.update(type=s.ShapeType, solids=held,
                    loose_shells=len(s.Shells) - sum(len(x.Shells) for x in s.Solids),
                    loose_faces=len(s.Faces) - sum(len(x.Faces) for x in s.Solids),
                    loose_edges=len(s.Edges) - sum(len(x.Edges) for x in s.Solids))
    except Exception as e:
        said["error"] = str(e) or type(e).__name__
    print("SPLIT " + json.dumps(said), flush=True)
