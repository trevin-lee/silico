# Temporary (docs/study/simulation-mesher.md's spike): one mesh by Netgen, in a process of its
# own, driven as FreeCAD 1.1.3's netgentools.py drives it.
import contextlib, io, json, os, sys, time

job = json.loads(sys.argv[1])
if job.get("lib"):
    sys.path.insert(0, job["lib"])
import numpy as np
from netgen import occ, meshing
import netgen.config
import pyngcore as ngcore

FINENESS = {  # FreeCAD's netgentools.py get_meshing_parameters
    "VeryCoarse": dict(curvaturesafety=1, segmentsperedge=0.3, grading=0.7, closeedgefac=0.5),
    "Coarse": dict(curvaturesafety=1.5, segmentsperedge=0.5, grading=0.5, closeedgefac=1),
    "Moderate": dict(curvaturesafety=2, segmentsperedge=1, grading=0.3, closeedgefac=2),
    "Fine": dict(curvaturesafety=3, segmentsperedge=2, grading=0.2, closeedgefac=3.5),
    "VeryFine": dict(curvaturesafety=5, segmentsperedge=3, grading=0.1, closeedgefac=5),
}
t0 = time.perf_counter()
from loaded import loaded
result = {"version": netgen.config.version}
marks, error, mesh = {}, None, None
def done(name, since):
    now = time.perf_counter()
    marks[name] = now - since
    return now
meshing.SetMessageImportance(job.get("verbosity", 0))
try:
    t = time.perf_counter()
    geo = occ.OCCGeometry(job["shape"])
    shape = geo.shape
    result["entities"] = [len(shape.vertices), len(shape.edges), len(shape.faces), len(shape.solids)]
    for item in job.get("local", []):
        # The whole shape's faces and edges, as FreeCAD's netgentools.py reaches them.
        kind = {2: shape.faces.faces, 1: shape.edges.edges}[item["dim"]]
        kind[item["tag"] - 1].maxh = item["size"]
    if job.get("local"):
        geo = occ.OCCGeometry(shape)
    if job.get("glue"):  # Netgen's own general fuse, each face carrying a name through it
        for i, face in enumerate(shape.faces.faces, 1):
            face.name = f"f{i}"
        shape = occ.Glue(shape)
        result["glue"] = [face.name for face in shape.faces.faces]
        geo = occ.OCCGeometry(shape)
    if job.get("heal"):
        geo.Heal()
    t = done("load", t)
    params = dict(FINENESS[job.get("fineness", "Moderate")], optsteps3d=job.get("optsteps3d", 5))
    if job.get("max"):
        params["maxh"] = job["max"]
    if job.get("min"):
        params["minh"] = job["min"]
    params.update(job.get("options", {}))
    threads = job.get("threads", 1)
    if threads:
        ngcore.SetNumThreads(threads)
    with ngcore.TaskManager() if threads else contextlib.nullcontext():
        mp = meshing.MeshingParameters(**params)
        for x, y, z, h in job.get("points", []):  # a size about each point, the shape untouched
            mp.RestrictH(x=x, y=y, z=z, h=h)
        if job.get("whole"):
            mesh = geo.GenerateMesh(mp=mp)
        else:  # the skin first, so a face it couldn't mesh is known by number before the volume is tried
            mesh = geo.GenerateMesh(mp=mp, perfstepsend=4)
            t = done("surface", t)
            skin = mesh.Elements2D().NumPy()
            corners, owner = skin["nodes"][:, :3].astype(np.int64), skin["index"].astype(np.int64)
            sides = np.sort(np.concatenate([corners[:, [0, 1]], corners[:, [1, 2]], corners[:, [2, 0]]]), axis=1)
            _, place, uses = np.unique(sides, axis=0, return_inverse=True, return_counts=True)
            open_faces = set(np.tile(owner, 3)[uses[place.ravel()] == 1].tolist()) | (set(range(1, len(mesh.FaceDescriptors()) + 1)) - set(owner.tolist()))
            if open_faces:
                result["open_faces"] = sorted(open_faces)[:20]
                raise Exception(f"the skin is open at faces {result['open_faces']}")
            geo.GenerateMesh(mp=mp, mesh=mesh, perfstepsstart=5)
        t = done("volume", t)
        mesh.SecondOrder()
        t = done("second_order", t)
except Exception as e:
    error = str(e) or type(e).__name__
result["error"] = error
t = time.perf_counter()
if mesh is not None:
    xyz = np.asarray(mesh.Coordinates(), dtype=np.float64).reshape(-1, 3)
    tri, tet = mesh.Elements2D().NumPy(), mesh.Elements3D().NumPy()
    tris = tri["nodes"][:, :6].astype(np.int64) - 1
    tets = tet["nodes"][:, :10].astype(np.int64) - 1
    # Netgen's TET10: middles of 01, 02, 03, 12, 13, 23; TRIG6: middles of 12, 02, 01.
    tets = tets[:, [0, 1, 2, 3, 4, 7, 5, 6, 8, 9]]
    tris = tris[:, [0, 1, 2, 5, 3, 4]]
    if len(tets):
        a, b, c, d = (xyz[tets[:, k]] for k in range(4))
        v = np.einsum("ij,ij->i", b - a, np.cross(c - a, d - a))
        result["flipped"] = bool(np.median(v) < 0)
        if result["flipped"]:  # corners 1 and 2 swapped, and the middles that go with them
            tets = tets[:, [0, 2, 1, 3, 6, 5, 4, 7, 9, 8]]
    faces = tri["index"].astype(np.int64)
    if job.get("bodies"):
        result["sides"] = [[int(d.domin), int(d.domout)] for d in mesh.FaceDescriptors()]
    if (tri["np"] != 6).any() or (len(tet) and (tet["np"] != 10).any()):
        result["error"] = result["error"] or "elements that aren't tri6 or tet10"
    with open(job["out"], "wb") as out:
        out.write(b"SMSH0001" + np.array([len(xyz), len(tets), len(tris)], "<i8").tobytes())
        for a, kind in ((xyz, "<f8"), (tets, "<i4"), (tris, "<i4"), (faces, "<i4")):
            out.write(np.ascontiguousarray(a, kind).tobytes())
        if job.get("bodies"):  # after the rest: each tetrahedron's solid
            out.write(tet["index"].astype("<i4").tobytes())
    if job.get("pieces"):  # each three-node piece of an edge: its ends, its middle, and the edge's number
        seg = mesh.Elements1D().NumPy()
        lines = np.column_stack([seg["nodes"][:, :3].astype(np.int64) - 1, seg["edgenr"].astype(np.int64)])
        with open(job["out"] + ".edges", "wb") as out:
            out.write(np.array([len(lines)], "<i8").tobytes() + np.ascontiguousarray(lines, "<i4").tobytes())
    result["nodes"], result["tets"], result["tris"] = len(xyz), len(tets), len(tris)
done("read", t)
result["occt"] = loaded("TKernel")
marks["total"] = time.perf_counter() - t0
result["seconds"] = marks
print(json.dumps(result), flush=True)
