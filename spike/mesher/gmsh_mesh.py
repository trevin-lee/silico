# Temporary (docs/study/simulation-mesher.md's spike): one mesh by Gmsh's API, in a process
# of its own, as a worker would make it. argv[1] is a JSON job; the mesh goes to job["out"]
# and one JSON line to stdout.
import ctypes, json, sys, time

job = json.loads(sys.argv[1])
if job.get("lib"):  # the build against Silico's OCCT: its gmsh.py, then its library beside it
    sys.path.insert(0, job["lib"])
import numpy as np
import gmsh

t0 = time.perf_counter()
gmsh.initialize(["-noenv"], readConfigFiles=False, interruptible=False)
gmsh.option.setNumber("General.Terminal", 0)
gmsh.logger.start()
n = gmsh.option.setNumber
n("General.NumThreads", job.get("threads", 1))
n("Mesh.ElementOrder", 1)
n("Mesh.SecondOrderLinear", 0)
n("Mesh.Algorithm3D", job.get("algo3d", 1))
if "algo2d" in job:
    n("Mesh.Algorithm", job["algo2d"])
if job.get("max"):
    n("Mesh.MeshSizeMax", job["max"])
if job.get("min"):
    n("Mesh.MeshSizeMin", job["min"])
n("Mesh.MeshSizeFromCurvature", job.get("curvature", 0))
n("Mesh.HighOrderOptimize", job.get("ho", 0))
n("Mesh.Optimize", job.get("optimize", 1))
n("Mesh.OptimizeNetgen", job.get("netgen", 0))
for key, value in job.get("options", {}).items():
    n(key, value)

result = {"version": gmsh.option.getString("General.Version")}
if job.get("about"):
    result["about"] = gmsh.option.getString("General.BuildOptions")
marks = {}
def done(name, since):
    now = time.perf_counter()
    marks[name] = now - since
    return now

error = None
try:
    t = time.perf_counter()
    if job.get("pointer"):  # the kernel's binary B-rep, read by the same OCCT, handed over whole
        reader = ctypes.CDLL(job["pointer"])
        reader.read_bin.restype = ctypes.c_void_p
        shape = reader.read_bin(job["shape"].encode())
        if not shape:
            raise Exception("the shape can't be read")
        gmsh.model.occ.importShapesNativePointer(shape, highestDimOnly=False)
    else:
        gmsh.model.occ.importShapes(job["shape"], highestDimOnly=False)
    if job.get("glue"):  # Gmsh's own general fuse, the faces given too, so its map says what each became
        given = gmsh.model.occ.getEntities(3) + gmsh.model.occ.getEntities(2)
        _, became = gmsh.model.occ.fragment(given, [])
        result["glue"] = [[list(a), [list(x) for x in b]] for a, b in zip(given, became)]
    gmsh.model.occ.synchronize()
    t = done("load", t)
    result["entities"] = [len(gmsh.model.getEntities(d)) for d in range(4)]
    local = job.get("local", [])
    if local or job.get("cylinders"):
        fields = []
        f = gmsh.model.mesh.field
        for c in job.get("cylinders", []):  # a size inside a cylinder about Z, the shape untouched
            d = f.add("Cylinder")
            for k, v in dict(Radius=c["r"], XCenter=c["x"], YCenter=c["y"], ZCenter=c["z"], XAxis=0, YAxis=0, ZAxis=c["half"], VIn=c["size"], VOut=job["max"]).items():
                f.setNumber(d, k, v)
            fields.append(d)
        for item in local:
            d = f.add("Distance")
            if item["dim"] == 2:
                f.setNumbers(d, "SurfacesList", [item["tag"]])
            else:
                f.setNumbers(d, "CurvesList", [item["tag"]])
            f.setNumber(d, "Sampling", 100)
            h = f.add("Threshold")
            f.setNumber(h, "InField", d)
            f.setNumber(h, "SizeMin", item["size"])
            f.setNumber(h, "SizeMax", job["max"])
            f.setNumber(h, "DistMin", item.get("reach", item["size"]))
            f.setNumber(h, "DistMax", item.get("reach", item["size"]) + 5 * job["max"])
            fields.append(h)
        least = f.add("Min")
        f.setNumbers(least, "FieldsList", fields)
        f.setAsBackgroundMesh(least)
    for d, name in ((1, "edges"), (2, "surface"), (3, "volume")):
        if d == 3:  # the curved middles, and their optimizer, once, after the whole mesh
            n("Mesh.ElementOrder", 2)
        gmsh.model.mesh.generate(d)
        t = done(name, t)
except Exception as e:
    error = str(e) or type(e).__name__
    result["at_fault"] = [list(map(int, x)) for x in gmsh.model.mesh.getLastEntityError()][:20]
log = gmsh.logger.get()
result["log_errors"] = [l for l in log if l.startswith("Error")][:5]
result["log_warnings"] = [l for l in log if l.startswith("Warning")][:5]
result["warnings"] = sum(l.startswith("Warning") for l in log)
result["error"] = error
t = time.perf_counter()
try:
    tags, xyz, _ = gmsh.model.mesh.getNodes()
    order = np.argsort(tags, kind="stable")
    tags, xyz = np.asarray(tags)[order], np.asarray(xyz).reshape(-1, 3)[order]
    place = np.zeros(int(tags.max()) + 1 if len(tags) else 1, dtype=np.int64) - 1
    place[tags] = np.arange(len(tags))
    tets, tris, faces, bodies = [], [], [], []
    for dim, tag in gmsh.model.getEntities(3):
        types, _, nodes = gmsh.model.mesh.getElements(3, tag)
        for k, x in zip(types, nodes):
            if k == 11:
                tets.append(place[np.asarray(x).reshape(-1, 10)][:, [0, 1, 2, 3, 4, 5, 6, 7, 9, 8]])
                bodies.append(np.full(len(tets[-1]), tag))
    for dim, tag in gmsh.model.getEntities(2):
        types, _, nodes = gmsh.model.mesh.getElements(2, tag)
        for k, x in zip(types, nodes):
            if k == 9:
                tris.append(place[np.asarray(x).reshape(-1, 6)])
                faces.append(np.full(len(tris[-1]), tag))
    tets = np.concatenate(tets) if tets else np.zeros((0, 10))
    tris = np.concatenate(tris) if tris else np.zeros((0, 6))
    faces = np.concatenate(faces) if faces else np.zeros(0)
    with open(job["out"], "wb") as out:
        out.write(b"SMSH0001" + np.array([len(xyz), len(tets), len(tris)], "<i8").tobytes())
        for a, kind in ((xyz, "<f8"), (tets, "<i4"), (tris, "<i4"), (faces, "<i4")):
            out.write(np.ascontiguousarray(a, kind).tobytes())
        if job.get("bodies"):  # after the rest: each tetrahedron's solid
            out.write(np.concatenate(bodies).astype("<i4").tobytes())
    if job.get("pieces"):  # each three-node piece of an edge: its ends, its middle, and the edge's number
        lines = [np.zeros((0, 4), dtype=np.int64)]
        for dim, tag in gmsh.model.getEntities(1):
            types, _, nodes = gmsh.model.mesh.getElements(1, tag)
            for k, x in zip(types, nodes):
                if k == 8:
                    at = place[np.asarray(x).reshape(-1, 3)]
                    lines.append(np.column_stack([at, np.full(len(at), tag)]))
        lines = np.concatenate(lines)
        with open(job["out"] + ".edges", "wb") as out:
            out.write(np.array([len(lines)], "<i8").tobytes() + np.ascontiguousarray(lines, "<i4").tobytes())
    result["nodes"], result["tets"], result["tris"] = len(xyz), len(tets), len(tris)
except Exception as e:
    result["error"] = result["error"] or f"reading the mesh: {e}"
done("read", t)
from loaded import loaded
result["occt"] = loaded("TKernel")
marks["total"] = time.perf_counter() - t0
result["seconds"] = marks
print(json.dumps(result), flush=True)
