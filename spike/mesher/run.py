# Temporary (docs/study/simulation-mesher.md's spike): runs the experiments. Each mesh is made
# in a process of its own under a timeout, as a worker would be, then checked against the
# kernel's shape by meshkit. One JSON line a mesh; a summary at the end of each experiment.
#   python run.py SHAPES TOOLS OUT EXPERIMENT...
import concurrent.futures, hashlib, json, math, os, platform, shutil, subprocess, sys, threading, time, traceback

import numpy as np

SHAPES, TOOLS, OUT = (os.path.abspath(p) for p in sys.argv[1:4])
HERE = os.path.dirname(os.path.abspath(__file__))
MAC = sys.platform == "darwin"
SO = "dylib" if MAC else "so"
KIT = f"{TOOLS}/meshkit"
FORMS = f"{OUT}/forms"
KEEP = f"{OUT}/meshes"
SCRATCH = f"{OUT}/scratch"
for d in (FORMS, KEEP, SCRATCH):
    os.makedirs(d, exist_ok=True)
CPUS = os.cpu_count()
lock = threading.Lock()
count = 0
facts_of = {}


def kit(*args, timeout=900):
    r = subprocess.run([KIT, *args], capture_output=True, text=True, timeout=timeout)
    if r.returncode:
        raise RuntimeError(f"meshkit {args[0]}: exit {r.returncode}: {r.stderr.strip()[:300]}")
    return json.loads(r.stdout) if r.stdout.startswith("{") else r.stdout


def keys(group=None):
    out = []
    for name in sorted(os.listdir(SHAPES)):
        if name.endswith(".bin") and not name.startswith(("bad_", "joint_")):
            key = name[:-4]
            g = "nist" if key.startswith("nist") else "silico" if "." in key else "made"
            if group is None or g in group:
                out.append(key)
    return out


def facts(key):
    if key not in facts_of:
        facts_of[key] = kit("facts", f"{SHAPES}/{key}.bin")
    return facts_of[key]


def default_size(key):  # SolidWorks Simulation's, as GoEngineer gives it
    f = facts(key)
    return max(f["volume"] ** (1 / 3) / 10, math.sqrt(f["area"]) / 50)


def form(key, via):
    source = f"{SHAPES}/{key}.bin"
    if via == "pointer":
        return source
    path = f"{FORMS}/{key}." + {"text": "brep", "step": "step", "binary": "binary.brep"}[via]
    if not os.path.exists(path):
        tmp = f"{path}.{threading.get_ident()}" + os.path.splitext(path)[1]
        if via == "binary":  # Netgen picks its reader by the name, and this one reads both
            shutil.copy(source, tmp)
        else:
            kit("convert", source, tmp)
        os.replace(tmp, path)
    return path


splits = {}


def split(key, via):
    """The shape with its closed faces cut in two, and which of its own faces each piece is of."""
    with lock:
        gate = splits.setdefault(key, {"gate": threading.Lock()})
    path = f"{FORMS}/split-{key}"
    with gate["gate"]:
        if "from" not in gate:
            gate.update(kit("split", f"{SHAPES}/{key}.bin", f"{path}.bin"))
            shutil.copy(f"{path}.bin", f"{path}.brep")
    return f"{path}.bin" if via == "pointer" else f"{path}.brep", gate


def renumber(path, of):
    """A mesh's facets given the faces of the solid before it was split."""
    with open(path, "r+b") as f:
        nn, nt, nb = np.frombuffer(f.read(32), "<i8", 3, 8)
        at = int(32 + nn * 24 + nt * 40 + nb * 24)
        f.seek(at)
        face = np.frombuffer(f.read(int(nb) * 4), "<i4")
        f.seek(at)
        f.write(np.array([0, *of], "<i4")[face].tobytes())


def renumber_pieces(path, of):
    """An edge's pieces given the edges of the solid before it was split; the cuts' own are left out."""
    with open(path, "rb") as f:
        p = np.frombuffer(f.read()[8:], "<i4").reshape(-1, 4).copy()
    p[:, 3] = np.array([0, *of])[p[:, 3]]
    p = p[p[:, 3] > 0]
    with open(path, "wb") as f:
        f.write(np.array([len(p)], "<i8").tobytes() + np.ascontiguousarray(p, "<i4").tobytes())


def read_mesh(path):
    with open(path, "rb") as f:
        data = f.read()
    nn, nt, nb = np.frombuffer(data, "<i8", 3, 8)
    at = 32
    xyz = np.frombuffer(data, "<f8", nn * 3, at).reshape(-1, 3); at += nn * 24
    tets = np.frombuffer(data, "<i4", nt * 10, at).reshape(-1, 10); at += nt * 40
    tris = np.frombuffer(data, "<i4", nb * 6, at).reshape(-1, 6); at += nb * 24
    face = np.frombuffer(data, "<i4", nb, at)
    return xyz, tets, tris, face


def run(spec, check=True, keep=None, then=None):
    """One mesh: `mesher`, `build`, `via`, `shape`, `timeout`, `mem` (GiB, Linux), `env`, `job`."""
    global count
    with lock:
        count += 1
        mine = count
    row = {"system": platform.system(), "machine": platform.machine(), **spec}
    out = f"{SCRATCH}/{mine}.mesh"
    job = dict(spec.get("job", {}), out=out)
    try:
        if spec.get("split"):
            path, cut = split(spec["shape"], spec["via"])
            row["cut"] = [cut["valid"], cut["faces"], cut["from"].count(0), cut["unrecorded"]]
        else:
            path = spec.get("path") or form(spec["shape"], spec["via"])
    except Exception as e:
        return {**row, "outcome": "unconverted", "why": str(e)[:300], "wall": 0, "rss_mb": 0, "exit": None, "made": None}
    job["shape"] = path
    if spec["build"] == "recipe":
        job["lib"] = f"{TOOLS}/gmsh" if spec["mesher"] == "gmsh" else f"{TOOLS}/netgen/python"
        if not os.path.isdir(job["lib"]):
            return {**row, "outcome": "not built", "wall": 0, "rss_mb": 0, "exit": None, "made": None}
    if spec["via"] == "pointer":
        job["pointer"] = f"{TOOLS}/libreadbin.{SO}"
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1", OMP_NUM_THREADS=str(job.get("threads", 1) or 1), **spec.get("env", {}))
    argv = [sys.executable, f"{HERE}/{spec['mesher']}_mesh.py", json.dumps(job)]
    if spec.get("mem"):
        argv = ["bash", "-c", f'ulimit -v {int(spec["mem"] * 1048576)}; exec "$@"', "cap", *argv]
    with open(f"{out}.out", "w+") as so, open(f"{out}.err", "w+") as se:
        t = time.monotonic()
        p = subprocess.Popen(argv, stdout=so, stderr=se, env=env)
        limit, killed = t + spec.get("timeout", 300), False
        while True:
            pid, status, usage = os.wait4(p.pid, os.WNOHANG)
            if pid:
                break
            if not killed and time.monotonic() > limit:
                p.kill()
                killed = True
            time.sleep(0.005 if time.monotonic() - t < 5 else 0.05)
        p.returncode = os.waitstatus_to_exitcode(status)
        row["wall"] = round(time.monotonic() - t, 3)
        so.seek(0), se.seek(0)
        said, err = so.read(), se.read()
    row["rss_mb"] = round(usage.ru_maxrss / (1048576 if MAC else 1024), 1)
    row["exit"] = p.returncode
    if err.strip():
        row["stderr"] = err.strip()[-400:]
    line = said.strip().splitlines()[-1] if said.strip() else ""
    try:
        row["made"] = json.loads(line)
    except ValueError:
        row["made"] = None
        if line:
            row["stdout"] = line[-300:]
    have = os.path.exists(out)
    if killed:
        row["outcome"] = "timeout"
    elif p.returncode < 0:
        row["outcome"] = f"signal {-p.returncode}"
    elif p.returncode or row["made"] is None:
        row["outcome"] = f"exit {p.returncode}"
    elif row["made"]["error"]:
        row["outcome"] = "refused"
    elif not row["made"].get("tets"):
        row["outcome"] = "no volume"
    else:
        row["outcome"] = "meshed"
    if have:
        if spec.get("split") and row["outcome"] == "meshed":
            renumber(out, cut["from"])
            if job.get("pieces"):
                renumber_pieces(f"{out}.edges", cut["edge_from"])
        with open(out, "rb") as f:
            data = f.read()
        row["sha"] = hashlib.sha256(data).hexdigest()
        n = np.frombuffer(data, "<i8", 1, 8)[0]
        row["sha_links"] = hashlib.sha256(data[8:32] + data[32 + int(n) * 24:]).hexdigest()
        if check and row["outcome"] == "meshed":
            try:
                row["check"] = kit("check", f"{SHAPES}/{spec['shape']}.bin", out)
            except Exception as e:
                row["check_error"] = str(e)[:300]
        if job.get("pieces") and row["outcome"] == "meshed":
            with open(f"{out}.edges", "rb") as f:
                row["sha_edges"] = hashlib.sha256(f.read()).hexdigest()
            try:
                row["pieces"] = kit("pieces", f"{SHAPES}/{spec['shape']}.bin", out, f"{out}.edges", *(["swap"] if spec.get("swap") else []))
            except Exception as e:
                row["pieces_error"] = str(e)[:300]
        if then and row["outcome"] == "meshed":
            row["then"] = then(out)
        if keep:
            shutil.copy(out, f"{KEEP}/{keep}.mesh")
    for f in (out, f"{out}.edges", f"{out}.out", f"{out}.err"):
        if os.path.exists(f):
            os.remove(f)
    return row


def good(row):  # a mesh CalculiX can take: closed, whole, every Jacobian positive, every face covered
    c = row.get("check")
    if row["outcome"] != "meshed" or not c or not c["indices"]:
        return False
    return not any(c[k] for k in ("torn", "crowded", "unlisted", "stray", "repeated", "mid_mismatch", "orphans", "bad_nodes", "bad_gauss", "out_of_range", "empty_faces")) and c["agreed"] == c["sampled"] and abs(c["volume_error"]) < 0.02


def everything(name, specs, workers=None, **kw):
    path = f"{OUT}/{name}.jsonl"
    rows = []
    t = time.monotonic()
    with open(path, "a") as log, concurrent.futures.ThreadPoolExecutor(workers or CPUS) as pool:
        for row in pool.map(lambda s: run(s, **{**kw, **s.pop("_", {})}), specs):
            rows.append(row)
            log.write(json.dumps(row) + "\n")
            log.flush()
    print(f"== {name}: {len(rows)} runs in {time.monotonic() - t:.0f} s", flush=True)
    return rows


def note(name, data):
    with open(f"{OUT}/{name}.jsonl", "a") as log:
        log.write(json.dumps(data) + "\n")


def num(v, d=3):
    return "-" if v is None else f"{v:.{d}g}" if isinstance(v, float) else str(v)


def table(rows, columns):
    print("| " + " | ".join(columns) + " |\n|" + "---|" * len(columns))
    for r in rows:
        print("| " + " | ".join(num(r.get(c)) for c in columns) + " |")
    print(flush=True)


def flat(row):
    c, m = row.get("check") or {}, row.get("made") or {}
    s = m.get("seconds") or {}
    return {**{k: v for k, v in row.items() if not isinstance(v, dict)}, **c, "s": s.get("total"), "left": f"{m.get('nodes')}/{m.get('tets')}", "why": (m.get("error") or row.get("check_error") or row.get("stderr") or "")[-90:].replace("\n", " ").replace("|", "/"), "good": good(row)}


G = dict(mesher="gmsh", build="recipe", via="pointer")
N = dict(mesher="netgen", build="recipe", via="binary")
STUDY = ["box", "cylinder", "bracket", "enclosure", "plate15"]
PARTS = ["nist_ctc_01_asme1_ap203", "nist_ctc_05_asme1_rd", "nist_ftc_06_asme1_rd"]  # NIST's smaller ones


def smoke():
    rows = []
    for shape in ("box", "bracket", "torus"):
        h = default_size(shape)
        for build in ("recipe", "stock"):
            rows += [dict(mesher="gmsh", build=build, via="text", shape=shape, job=dict(max=h, about=True)),
                     dict(mesher="netgen", build=build, via="binary", shape=shape, job=dict(max=h))]
        rows += [dict(G, shape=shape, job=dict(max=h)), dict(G, shape=shape, job=dict(max=h, ho=1)), dict(N, shape=shape, job=dict(max=h, whole=True))]
    rows = everything("smoke", rows)
    table([flat(r) for r in rows], ["mesher", "build", "via", "shape", "outcome", "good", "nodes", "s", "rss_mb", "volume_error", "min_jacobian_ratio", "min_dihedral", "mid_gap", "why"])
    print("Netgen in two calls gives what it gives in one:", [(s, len({r.get("sha") for r in rows if r["mesher"] == "netgen" and r["build"] == "recipe" and r["shape"] == s}) == 1) for s in ("box", "bracket", "torus")])
    for top, _, names in sorted(os.walk(TOOLS)):
        for name in sorted(names):
            if os.path.getsize(f"{top}/{name}") > 100_000 and not os.path.islink(f"{top}/{name}"):
                print(f"{os.path.relpath(f'{top}/{name}', TOOLS)}: {os.path.getsize(f'{top}/{name}') / 1e6:.1f} MB")
    for r in rows:
        print(r["mesher"], r["build"], r["via"], (r["made"] or {}).get("occt"), (r["made"] or {}).get("entities"), r["outcome"], r.get("stderr"), (r["made"] or {}).get("about"))


def handover():
    trips, order = [], []
    def one(key):
        t = kit("trip", f"{SHAPES}/{key}.bin", f"{SCRATCH}/trip-{key}")
        for e in (".brep", ".step", ".bin"):
            os.remove(f"{SCRATCH}/trip-{key}{e}")
        j = f"{SHAPES}/{key}.json"
        kernel = None
        if os.path.exists(j):  # the kernel's own face list, by its numbers, against meshkit's
            with open(j) as f:
                a = json.load(f)["faces"]
            b, d = facts(key)["faces"], facts(key)["diag"]
            kernel = len(a) == len(b) and all(
                abs(x["area"] - y["area"]) <= 1e-6 * y["area"] and math.dist(x["centroid"], y["centroid"]) <= 1e-6 * d for x, y in zip(a, b))
        return {"shape": key, "kernel": kernel, **t}
    with concurrent.futures.ThreadPoolExecutor(CPUS) as pool:
        for r in pool.map(one, keys()):
            trips.append(r)
            note("handover", r)
    print(f"{len(trips)} shapes; the kernel's face list is meshkit's, number for number, on "
          f"{sum(r['kernel'] is True for r in trips)} of {sum(r['kernel'] is not None for r in trips)}")
    for via in ("text", "step", "binary"):
        n = [r for r in trips]
        print(f"{via}: same face count {sum(r[via]['faces'][0] == r[via]['faces'][1] for r in n)}, every face at its number "
              f"{sum(r[via]['same_number'] == r[via]['faces'][0] == r[via]['faces'][1] for r in n)}, same bytes {sum(r[via]['same_bytes'] for r in n)}, "
              f"of {len(n)}; most a vertex moved {max(r[via]['vertex_moved'] for r in n):.3g}")
        bad = [(r["shape"], r[via]["faces"], r[via]["same_number"], r[via]["found"]) for r in n if not (r[via]["same_number"] == r[via]["faces"][0] == r[via]["faces"][1])]
        print("  not: ", bad[:40])
    shapes = STUDY + ["torus", "cone_apex", "sphere"] + PARTS
    ways = [("gmsh", b, v) for b in ("recipe", "stock") for v in ("text", "step")] + [("gmsh", "recipe", "pointer")] + [
        ("netgen", b, v) for b in ("recipe", "stock") for v in ("text", "step", "binary")]
    rows = everything("handover_mesh", [dict(mesher=m, build=b, via=v, shape=s, job=dict(max=default_size(s))) for s in shapes for m, b, v in ways])
    out = []
    for m, b, v in ways:
        mine = [r for r in rows if (r["mesher"], r["build"], r["via"]) == (m, b, v)]
        c = [r["check"] for r in mine if r.get("check")]
        out.append({"mesher": m, "build": b, "via": v, "shapes": len(mine), "meshed": sum(r["outcome"] == "meshed" for r in mine),
                    "faces right": sum(not x["out_of_range"] and not x["empty_faces"] and x["agreed"] == x["sampled"] and x["faces"] and x["corner_gap"] < 1e-3 for x in c if x["indices"]),
                    "corner gap": max((x["corner_gap"] for x in c if x["indices"]), default=None), "worst area": max((x["worst_face_area_error"] for x in c if x["indices"]), default=None),
                    "load s": sum((r["made"] or {}).get("seconds", {}).get("load", 0) for r in mine)})
    table(out, list(out[0]))
    # The negative control: two face numbers swapped must be caught.
    caught = []
    for base in (G, N):
        for s in STUDY:
            r = run(dict(base, shape=s, job=dict(max=default_size(s))), check=False, then=lambda p, s=s: kit("check", f"{SHAPES}/{s}.bin", p, "swap"))
            c = r["then"]
            caught.append((base["mesher"], s, c["agreed"] < c["sampled"], num(c["corner_gap"]), num(c["worst_face_area_error"])))
    print("faces 1 and 2 swapped:", caught)


VARIANTS = {  # `floor`: the least size, a fraction of the size asked for; `nist`: NIST's parts too
    "gmsh": dict(G, nist=True, job={}),
    "gmsh curv": dict(G, nist=True, job=dict(curvature=12)),
    "gmsh curv floor": dict(G, nist=True, floor=5, job=dict(curvature=12)),
    "gmsh curv floor ho2": dict(G, nist=True, floor=5, job=dict(curvature=12, ho=2)),
    "gmsh curv floor hxt": dict(G, nist=True, floor=5, job=dict(curvature=12, algo3d=10)),
    "gmsh curv floor ngopt": dict(G, nist=True, floor=5, job=dict(curvature=12, netgen=1)),
    "netgen": dict(N, nist=True, job={}),
    "netgen floor": dict(N, nist=True, floor=5, job={}),
    "netgen floor 20": dict(N, nist=True, floor=20, job={}),
    "netgen fine": dict(N, job=dict(fineness="Fine")),
    "gmsh stock": dict(G, build="stock", via="text", job={}),
    "netgen stock": dict(N, build="stock", job={}),
}


def quality():
    silico, nist = keys(["made", "silico"]), keys(["nist"])
    specs = []
    for v, base in VARIANTS.items():
        base = dict(base)
        floor, shapes = base.pop("floor", None), silico + (nist if base.pop("nist", False) else [])
        for s in shapes:
            h = default_size(s)
            specs.append(dict(base, variant=v, shape=s, h=h, timeout=300, job=dict(base["job"], max=h, **({"min": h / floor} if floor else {}))))
    rows = everything("quality", specs)
    summary = []
    for v in VARIANTS:
        for groups, label in ((("made", "silico"), "Silico"), (("nist",), "NIST")):
            chosen = set(keys(groups))
            mine = [r for r in rows if r["variant"] == v and r["shape"] in chosen]
            if not mine:
                continue
            c = [r["check"] for r in mine if r.get("check") and r["check"]["indices"]]
            q = lambda k, f: f([x[k] for x in c if x.get(k) is not None], default=None)
            summary.append({"variant": v, "set": label, "shapes": len(mine), "meshed": sum(r["outcome"] == "meshed" for r in mine), "good": sum(map(good, mine)),
                            "inverted": sum(x["bad_nodes"] > 0 for x in c), "inv. at C3D10": sum(x["bad_gauss"] > 0 for x in c), "past40": sum(x["past40"] > 0 for x in c),
                            "mended": sum(x["bad_nodes"] > 0 and not x["still_bad"] for x in c), "most mids straightened": max((x["mended"] for x in c), default=None), "most moved": q("mend_moved", max),
                            "dihedral min": q("min_dihedral", min), "med p1 dihedral": float(np.median([x["p1_dihedral"] for x in c])) if c else None,
                            "med min dihedral": float(np.median([x["min_dihedral"] for x in c])) if c else None,
                            "med min J": float(np.median([x["min_jacobian_ratio"] for x in c])) if c else None,
                            "worst |dV|": max((abs(x["volume_error"]) for x in c), default=None), "mid gap": q("mid_gap", max),
                            "nodes": sum(x["nodes"] for x in c), "s": sum((r["made"] or {}).get("seconds", {}).get("total", r["wall"]) for r in mine), "most s": max(r["wall"] for r in mine)})
    table(summary, list(summary[0]))
    for v in VARIANTS:
        wrong = [r for r in rows if r["variant"] == v and not good(r)]
        print(f"-- {v}: {len(wrong)} not good")
        table([flat(r) for r in wrong], ["shape", "outcome", "wall", "nodes", "bad_nodes", "bad_gauss", "bad_straight", "mended", "still_bad", "mend_moved", "unlisted", "torn", "orphans", "empty_faces", "empties", "sampled", "agreed", "volume_error", "why"])
    print("-- the study's shapes")
    table([flat(r) for r in rows if r["shape"] in STUDY], ["variant", "shape", "nodes", "tets", "min_jacobian_ratio", "p1_jacobian_ratio", "min_gauss_ratio", "min_dihedral", "p1_dihedral", "max_dihedral", "mean_shape", "volume_error", "straight_volume_error", "corner_gap", "mid_gap", "mid_sag_if_straight", "s", "rss_mb"])
    print("-- NIST")
    table([flat(r) for r in rows if r["shape"].startswith("nist") and r["variant"] in ("gmsh", "gmsh curv floor ho2", "netgen", "netgen floor")], ["variant", "shape", "faces", "outcome", "good", "nodes", "bad_nodes", "min_jacobian_ratio", "min_dihedral", "p1_dihedral", "volume_error", "mid_gap", "s", "rss_mb", "why"])


BEST = dict(G, floor=5, job=dict(curvature=12, netgen=1))
WHOLE = ["torus", "sketch-features.r0000013", "sketch-features.r0000014", "sketch-features.g0000001", "sweeps.e0000019", "sweeps.e0000020",
         "cone_apex", "naming-scheme-10.k0000006", "lofts.k0000001"]  # what either refused, once each


WAYS = [("gmsh", BEST, 5, False), ("gmsh split", BEST, 5, True), ("netgen", N, 10, False), ("netgen split", N, 10, True)]


def lines(name, rows, by):
    out = []
    for v in dict.fromkeys(r[by] for r in rows):
        for nist in (False, True):
            mine = [r for r in rows if r[by] == v and r["shape"].startswith("nist") == nist]
            c = [r["check"] for r in mine if r.get("check") and r["check"]["indices"]]
            if mine:
                out.append({by: v, "set": "NIST" if nist else "Silico", "shapes": len(mine), "meshed": sum(r["outcome"] == "meshed" for r in mine), "good": sum(map(good, mine)),
                            "mended": sum(x["bad_nodes"] > 0 and not x["still_bad"] for x in c), "still bad": sum(x["still_bad"] > 0 for x in c),
                            "med nodes": float(np.median([x["nodes"] for x in c])) if c else None, "s": sum(r["wall"] for r in mine), "not": [f"{r['shape']}: {r['outcome']}" for r in mine if r["outcome"] != "meshed"]})
    print(name)
    table(out, list(out[0]))


def rescue():
    """What each refused, tried otherwise: Gmsh's other surface algorithms, and closed faces cut in two, on every shape."""
    rows = everything("rescue", [dict(BEST, variant=f"algo2d {a}", shape=s, h=default_size(s), timeout=60, job=dict(BEST["job"], max=default_size(s), min=default_size(s) / 5, algo2d=a))
                                 for a in (1, 5, 7) for s in WHOLE])
    table([flat(r) for r in rows], ["variant", "shape", "outcome", "good", "nodes", "wall", "why"])
    specs = []
    for v, base, floor in (("gmsh split", BEST, 5), ("netgen split", N, 20)):
        for s in keys():
            h = default_size(s)
            specs.append(dict(base, variant=v, shape=s, h=h, split=True, timeout=300, job=dict(base["job"] if "job" in base else {}, max=h, min=h / floor)))
    lines("split", everything("split", specs), "variant")


def robust(base, name):
    """Other sizes, on NIST's solids and the harder of Silico's: does an answer depend on the size asked for?"""
    hard = [s for s in keys(["made", "silico"]) if s.startswith(("holes.", "thin_wall", "cusp", "small_step"))] + ["bracket", "enclosure", "plate15"] + WHOLE
    specs = []
    for times, floor in ((2, 5), (0.5, 5), (1, 3), (1, 10)):
        for s in hard + keys(["nist"]):
            h = default_size(s) * times
            specs.append(dict(base, variant=f"{base['mesher']} x{times} /{floor}", shape=s, h=h, timeout=300, job=dict(base.get("job", {}), max=h, min=h / floor)))
    lines(name, everything(name, specs), "variant")


def robust_gmsh():
    robust(BEST, "robust_gmsh")


def robust_netgen():
    robust(N, "robust_netgen")


def everywhere():
    """The ways left standing, on every shape and on both platforms: the edges' pieces, and the same bytes in two processes."""
    specs, control = [], []
    for v, base, floor, cut in WAYS:
        job = dict(base.get("job", {}), pieces=True)
        spec = lambda s, **kw: dict(base, variant=v, shape=s, h=default_size(s), split=cut, timeout=300, job=dict(job, max=default_size(s), min=default_size(s) / floor), **kw)
        specs += [spec(s, times=k) for k in range(1 if MAC else 2) for s in keys()]
        control += [spec(s, swap=True) for s in STUDY]
    rows = everything("everywhere", specs)
    lines("everywhere", [r for r in rows if not r["times"]], "variant")
    out = []
    for v in dict.fromkeys(r["variant"] for r in rows):
        mine = [r for r in rows if r["variant"] == v]
        p = [r["pieces"] for r in mine if r.get("pieces")]
        by = {}
        for r in mine:
            by.setdefault(r["shape"], set()).add((r["outcome"], r.get("sha") if r["outcome"] == "meshed" else None, r.get("sha_edges")))
        out.append({"variant": v, "checked": len(p), "broken": sum("pieces_error" in r for r in mine), **{k: sum(x[k] for x in p) for k in ("pieces", "doubled", "out_of_range", "on_degenerate", "off_facets", "other_middle", "other_faces", "between_faces", "uncovered", "edges_without")},
                    **{k: max((x[k] for x in p), default=None) for k in ("end_gap", "middle_gap", "worst_length_error")}, "shapes that differ run to run": [s for s, x in by.items() if len(x) > 1]})
    table(out, list(out[0]))
    for r in rows:
        x = r.get("pieces")
        if "pieces_error" in r or (x and any(x[k] for k in ("doubled", "out_of_range", "on_degenerate", "off_facets", "other_middle", "other_faces", "uncovered", "edges_without"))):
            print(r["variant"], r["shape"], r.get("pieces_error"), x)
    print("edges 1 and 2 swapped:", [(r["mesher"], r["shape"], r.get("pieces")) for r in everything("everywhere_swapped", control)])


def determinism():
    shapes = STUDY + ["torus"] + PARTS[::2]
    ways = {
        "gmsh recipe": dict(G, job={}), "gmsh recipe curv": dict(G, job=dict(curvature=12)), "gmsh recipe ho1": dict(G, job=dict(ho=1)), "gmsh recipe curv ho2": dict(G, job=dict(ho=2, curvature=12)), "gmsh recipe ngopt": dict(G, job=dict(netgen=1)), "gmsh recipe hxt": dict(G, job=dict(algo3d=10)),
        "gmsh recipe libc rand": dict(G, job={}, env={"SPIKE_RAND": "libc"}),
        "gmsh stock": dict(G, build="stock", via="text", job={}), "gmsh stock hxt": dict(G, build="stock", via="text", job=dict(algo3d=10)),
        "netgen recipe": dict(N, job={}), "netgen stock": dict(N, build="stock", job={}),
    }
    specs = []
    for w, base in ways.items():
        for s in shapes:
            for threads, times in ((1, 5), (2, 2), (4, 3)):
                for k in range(times):
                    keep = f"{w.replace(' ', '-')}.{s}.t{threads}" if k == 0 and threads == 1 else None
                    specs.append(dict(base, way=w, shape=s, times=k, job=dict(base["job"], max=default_size(s), threads=threads), _=dict(keep=keep)))
            if base["mesher"] == "netgen":  # no task manager at all
                specs.append(dict(base, way=w, shape=s, times=0, job=dict(base["job"], max=default_size(s), threads=0)))
    rows = everything("determinism", specs, workers=max(1, CPUS // 2), check=False)
    out = []
    for w in ways:
        for s in shapes:
            mine = [r for r in rows if r["way"] == w and r["shape"] == s]
            by = {t: {r.get("sha") for r in mine if r["job"]["threads"] == t} for t in (0, 1, 2, 4)}
            out.append({"way": w, "shape": s, "runs": len(mine), "meshed": sum(r["outcome"] == "meshed" for r in mine), "at 1": len(by[1]), "at 2": len(by[2]), "at 4": len(by[4]),
                        "threads agree": len(by[1] | by[2] | by[4]) == 1, "no pool too": (by[0] | by[1]) == by[1] if by[0] else None, "sha": min(map(str, by[1]))[:12]})
    table(out, list(out[0]))


def sizes(path):
    xyz, tets, tris, face = read_mesh(path)
    sides = np.sort(np.concatenate([tris[:, [0, 1]], tris[:, [1, 2]], tris[:, [2, 0]]]), axis=1)
    owner = np.tile(face, 3)
    length = np.linalg.norm(xyz[sides[:, 0]] - xyz[sides[:, 1]], axis=1)
    order = np.lexsort((owner, sides[:, 1], sides[:, 0]))
    sides, owner, length = sides[order], owner[order], length[order]
    pair = np.all(sides[1:] == sides[:-1], axis=1) & (owner[1:] != owner[:-1])
    border = {}
    for a, b, l in zip(owner[:-1][pair], owner[1:][pair], length[:-1][pair]):
        border.setdefault(f"{min(a, b)}-{max(a, b)}", []).append(float(l))
    e = np.concatenate([np.linalg.norm(xyz[tets[:, a]] - xyz[tets[:, b]], axis=1) for a, b in ((0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3))])
    return {"mean": float(e.mean()), "most": float(e.max()), "least": float(e.min()), "faces": {int(f): float(length[owner == f].mean()) for f in np.unique(face)},
            "border": {k: [len(v), sum(v) / len(v)] for k, v in border.items()}}


def sizing():
    specs = []
    pick = {}
    for s in ("bracket", "plate15", "cylinder"):
        f = facts(s)
        wall = min((i for i, x in enumerate(f["faces"], 1) if x["type"] == 1), key=lambda i: f["faces"][i - 1]["area"])
        rim = next(i for i, e in enumerate(f["edges"], 1) if wall in e["faces"] and len(set(e["faces"])) == 2 and f["faces"][[x for x in e["faces"] if x != wall][0] - 1]["type"] == 0)
        plane = max((i for i, x in enumerate(f["faces"], 1) if x["type"] == 0), key=lambda i: f["faces"][i - 1]["area"])
        pick[s] = dict(wall=wall, rim=rim, plane=plane, rim_faces="-".join(map(str, sorted(set(f["edges"][rim - 1]["faces"])))), rim_length=f["edges"][rim - 1]["length"])
        h = default_size(s)
        for base in (G, N):
            for k in (1, 0.5, 0.25):
                specs.append(dict(base, what=f"global {k:g}h", shape=s, h=h * k, job=dict(max=h * k)))
            for what, dim, tag in (("face wall", 2, wall), ("face plane", 2, plane), ("edge rim", 1, rim)):
                specs.append(dict(base, what=f"{what} h/4", shape=s, h=h / 4, job=dict(max=h, local=[dict(dim=dim, tag=tag, size=h / 4)])))
        for c in (6, 12, 24):
            specs.append(dict(G, what=f"curvature {c}", shape=s, h=h, job=dict(max=h, curvature=c)))
        for c in (1, 2, 3, 5):
            specs.append(dict(N, what=f"curvature {c}", shape=s, h=h, job=dict(max=h, options=dict(curvaturesafety=c))))
        for g in (0.1, 0.3, 0.7):
            specs.append(dict(N, what=f"grading {g}", shape=s, h=h, job=dict(max=h, options=dict(grading=g))))
    rows = everything("sizing", specs, then=sizes)
    out = []
    for r in rows:
        p, t = pick[r["shape"]], r.get("then") or {}
        rim = t.get("border", {}).get(p["rim_faces"], [None, None])
        out.append({"mesher": r["mesher"], "shape": r["shape"], "what": r["what"], "outcome": r["outcome"], "asked": r["h"], "mean": t.get("mean"), "most": t.get("most"),
                    "wall": t.get("faces", {}).get(p["wall"]), "plane": t.get("faces", {}).get(p["plane"]), "rim": rim[1], "rim segs": rim[0],
                    "nodes": (r["made"] or {}).get("nodes"), "area_error": (r.get("check") or {}).get("area_error"), "good": good(r)})
    table(out, list(out[0]))
    print(pick)


def failures():
    kit("bad", SHAPES)
    specs = []
    for name in sorted(os.listdir(SHAPES)):
        if name.startswith("bad_") and name.endswith(".bin"):
            for base in (dict(G), dict(G, build="stock", via="text"), dict(N), dict(N, build="stock")):
                specs.append(dict(base, what="bad", shape=name[:-4], timeout=60, job=dict(max=5)))
    for s in [k for k in keys(["made"]) if k.startswith(("thin", "small", "cusp", "needle"))]:
        h = default_size(s)
        for base in (G, N):
            for k in (1, 0.25):
                specs.append(dict(base, what=f"hard {k:g}h", shape=s, timeout=120, job=dict(max=h * k)))
    rows = everything("failures", specs)
    table([flat(r) for r in rows], ["mesher", "build", "what", "shape", "outcome", "exit", "good", "wall", "rss_mb", "left", "volume_error", "min_dihedral", "bad_nodes", "empty_faces", "why"])
    if not MAC:
        rows = everything("failures_memory", [dict(base, what=f"{m} GiB", shape="bracket", mem=m, timeout=240, job=dict(max=default_size("bracket") / 24)) for base in (G, N) for m in (1, 2, 4)], workers=1, check=False)
        table([flat(r) for r in rows], ["mesher", "what", "outcome", "exit", "wall", "rss_mb", "why"])
    rows = everything("failures_kill", [dict(base, what="killed at 5 s", shape="bracket", timeout=5, job=dict(max=default_size("bracket") / 24)) for base in (G, N)], workers=1, check=False)
    table([flat(r) for r in rows], ["mesher", "what", "outcome", "exit", "wall", "rss_mb", "sha"])


def fit(base, shape, target):
    f = facts(shape)
    h = (12 * f["volume"] / target) ** (1 / 3)
    for _ in range(5):
        r = run(dict(base, shape=shape, timeout=1800, job=dict(base["job"], max=h)), check=False)
        n = (r["made"] or {}).get("nodes")
        print("fit", base["mesher"], shape, target, num(h), n, r["wall"], flush=True)
        if not n:
            return None
        if abs(n / target - 1) < 0.12:
            break
        h *= (n / target) ** (1 / 3)
    return h


def speed(targets=(10_000, 100_000, 500_000)):
    out = []
    nist = [k for k in keys(["nist"]) if "ctc_01" in k or "ctc-01" in k][:1]
    for shape in ["bracket", *nist]:
        for base in (dict(G, job={}), dict(N, job={})):
            for target in targets:
                h = fit(base, shape, target)
                if h is None:
                    continue
                if base["mesher"] == "gmsh":
                    ways = [("recipe 1", dict(G, job={})), ("recipe 1 ho2", dict(G, job=dict(ho=2))), ("recipe 1 hxt", dict(G, job=dict(algo3d=10))),
                            ("stock 1", dict(G, build="stock", via="text", job={})), (f"stock {CPUS}", dict(G, build="stock", via="text", job=dict(threads=CPUS))),
                            (f"stock {CPUS} hxt", dict(G, build="stock", via="text", job=dict(algo3d=10, threads=CPUS)))]
                else:
                    ways = [("recipe 1", dict(N, job={})), (f"recipe {CPUS}", dict(N, job=dict(threads=CPUS))), ("stock 1", dict(N, build="stock", job={})), (f"stock {CPUS}", dict(N, build="stock", job=dict(threads=CPUS)))]
                specs = [dict(b, way=w, target=target, shape=shape, timeout=1800, job=dict(b["job"], max=h)) for w, b in ways]
                for r in everything("speed", specs, workers=1):
                    s = (r["made"] or {}).get("seconds", {})
                    out.append({"mesher": r["mesher"], "way": r["way"], "shape": shape, "target": target, "h": h, "outcome": r["outcome"], "good": good(r), "nodes": (r["made"] or {}).get("nodes"), "tets": (r["made"] or {}).get("tets"),
                                "wall": r["wall"], **{k: s.get(k) for k in ("load", "edges", "surface", "volume", "second_order", "read")}, "rss_mb": r["rss_mb"]})
                table(out, list(out[-1]))


def names():
    """The faces of the bracket's stages by name: numbers move, and each name's triangles don't."""
    stages = sorted(k for k in keys(["made"]) if k.startswith("bracket_"))
    have = {}
    for s in stages:
        with open(f"{SHAPES}/{s}.json") as f:
            have[s] = json.load(f)["faces"]
    for base in (G, N):
        rows = {s: run(dict(base, shape=s, job=dict(max=default_size(s))), then=lambda p: {int(f): int(n) for f, n in zip(*np.unique(read_mesh(p)[3], return_counts=True))}) for s in stages}
        for a, b in zip(stages, stages[1:]):
            ia = {f["name"]: i for i, f in enumerate(have[a], 1)}
            ib = {f["name"]: i for i, f in enumerate(have[b], 1)}
            both = [n for n in ia if n in ib]
            moved = [(n, ia[n], ib[n], rows[a]["then"].get(ia[n]), rows[b]["then"].get(ib[n])) for n in both if ia[n] != ib[n]]
            row = {"mesher": base["mesher"], "from": a, "to": b, "names in both": len(both), "numbers moved": len(moved), "good": [good(rows[a]), good(rows[b])], "example": moved[:3]}
            note("names", row)
            print(row, flush=True)


def owners(path):
    """What each face's triangles bound: how many tetrahedra share each, and of which bodies."""
    with open(path, "rb") as f:
        data = f.read()
    xyz, tets, tris, face = read_mesh(path)
    body = np.frombuffer(data, "<i4", len(tets), 32 + len(xyz) * 24 + len(tets) * 40 + len(tris) * 28)
    sides = np.sort(np.concatenate([tets[:, c] for c in ([0, 1, 2], [0, 1, 3], [1, 2, 3], [0, 2, 3])]), axis=1).astype(np.int64)
    of = np.tile(body, 4)
    n = len(xyz)
    code = (sides[:, 0] * n + sides[:, 1]) * n + sides[:, 2]
    order = np.argsort(code, kind="stable")
    code, of = code[order], of[order]
    t = np.sort(tris[:, :3], axis=1).astype(np.int64)
    want = (t[:, 0] * n + t[:, 1]) * n + t[:, 2]
    lo, hi = np.searchsorted(code, want, "left"), np.searchsorted(code, want, "right")
    out = {}
    for f in np.unique(face):
        pick = face == f
        sets = {tuple(sorted(of[a:b].tolist())) for a, b in zip(lo[pick], hi[pick])}
        out[int(f)] = [int(pick.sum()), sorted(sets)]
    used = {int(b): set(np.unique(tets[body == b]).tolist()) for b in np.unique(body)}
    shared = {f"{a}-{b}": len(used[a] & used[b]) for a in used for b in used if a < b}
    return {"faces": out, "bodies": {str(b): int((body == b).sum()) for b in used}, "nodes shared": shared}


def under_head(path):
    """The upper plate's top facets under the bolt's head: a ring from 4.5 to 6.5, 69.115 mm2."""
    xyz, _, tris, face = read_mesh(path)
    x = xyz[tris[:, :3]]
    top = np.all(np.abs(x[:, :, 2] - 16) < 1e-9, axis=1)
    x = x[top]
    r = np.hypot(x[:, :, 0], x[:, :, 1])
    area = np.linalg.norm(np.cross(x[:, 1] - x[:, 0], x[:, 2] - x[:, 0]), axis=1) / 2
    edge = np.mean([np.linalg.norm(x[:, a] - x[:, b], axis=1) for a, b in ((0, 1), (1, 2), (2, 0))], axis=0)
    middle = np.hypot(*x.mean(axis=1)[:, :2].T)
    under, whole = middle < 6.5, np.all(r < 6.5 + 1e-6, axis=1)
    return {"facets": int(under.sum()), "edge there": float(edge[under].mean()) if under.any() else None, "edge past it": float(edge[middle > 12].mean()),
            "area by middles": float(area[under].sum()), "area wholly under": float(area[whole].sum()), "labels": sorted(map(int, np.unique(face[top]))), "crossing": int((np.any(r < 6.5 - 1e-6, axis=1) & np.any(r > 6.5 + 1e-6, axis=1)).sum())}


def joint():
    """Two plates in contact and a bolt through them (asked for after the rest)."""
    made = kit("joint", SHAPES)
    note("joint", made)
    print(made)
    h, fine = 4.0, 0.5
    specs = []
    for base in (dict(G), dict(G, build="stock", via="text"), dict(N), dict(N, build="stock")):
        for shape in ("joint_a", "joint_b", "joint_bolt", "joint_apart", "joint_glued"):
            specs.append(dict(base, what=shape, shape=shape, timeout=120, job=dict(max=h, bodies=True), _=dict(then=owners)))
        specs.append(dict(base, what="glued by the mesher", shape="joint_glued", path=form("joint_apart", base["via"]), timeout=120, job=dict(max=h, bodies=True, glue=True), _=dict(then=owners)))
        ring = next(i for i, f in enumerate(facts("joint_ring")["faces"], 1) if abs(f["area"] - math.pi * (6.5**2 - 4.5**2)) < 1e-3)
        specs.append(dict(base, what="ring: nothing asked", shape="joint_b", timeout=120, job=dict(max=h), _=dict(then=under_head)))
        specs.append(dict(base, what="ring: imprinted", shape="joint_ring", timeout=120, job=dict(max=h, local=[dict(dim=2, tag=ring, size=fine)]), _=dict(then=under_head)))
        n = int(6.5 / fine) + 1
        points = [[i * fine, j * fine, 16, fine] for i in range(-n, n + 1) for j in range(-n, n + 1) if 4.5 <= math.hypot(i * fine, j * fine) <= 6.5]
        field = dict(cylinders=[dict(r=6.5, x=0, y=0, z=16, half=1, size=fine)]) if base["mesher"] == "gmsh" else dict(points=points)
        specs.append(dict(base, what="ring: a size field", shape="joint_b", timeout=120, job=dict(max=h, **field), _=dict(then=under_head)))
    rows = everything("joint", specs)
    table([flat(r) for r in rows], ["mesher", "build", "what", "outcome", "good", "nodes", "tets", "faces", "pieces", "stray", "unlisted", "empty_faces", "sampled", "agreed", "worst_face_area_error", "volume_error", "min_dihedral", "bad_nodes", "why"])
    for r in rows:
        print(r["mesher"], r["build"], r["what"], r.get("then"), (r["made"] or {}).get("glue"), (r["made"] or {}).get("sides"))


failed = []
started = time.monotonic()
print(platform.platform(), CPUS, "CPUs", sys.version.split()[0], flush=True)
for name in sys.argv[4:]:
    try:  # one experiment's fault leaves the rest to run
        globals()[name]()
    except Exception:
        failed.append(name)
        traceback.print_exc()
    print(f"==== {name} done at {time.monotonic() - started:.0f} s", flush=True)
if failed:
    sys.exit("experiments that broke: " + ", ".join(failed))
