"""How repeatable CalculiX is, and what it costs (docs/study/simulation-solver.md).

`python3 measure.py repeat CCX THREADS OUT`: each model solved again and again, on one thread
and on THREADS, its results compared as the doubles CalculiX held; one run of each kept in OUT.
`python3 measure.py compare A B`: two such directories, from two machines or two builds.
`python3 measure.py speed CCX SHAPE CELLS SOLVER THREADS [TIMEOUT [GIGABYTES]]`: one solve.
"""

import hashlib
import json
import os
import shutil
import sys

from cases import cantilever, cylinder, le10, ring
from fea import Deck, Mesh, doubles, environment, frd_lines, num, read_frd, read_rout, run


def keeping_all(deck):
    """The deck with its restart file written, which holds its results in full."""
    return deck.replace("*STATIC", "*RESTART, WRITE\n*STATIC", 1)


def solved_by(deck, solver):
    return deck.replace("*STATIC", f"*STATIC, SOLVER={solver}", 1)


def models():
    yield "cantilever", keeping_all(cantilever((40, 4, 4), 0.3)[0])
    yield "LE10", keeping_all(le10((24, 32, 8), "C3D10")[0])
    yield "cylinder", keeping_all(cylinder((16, 32, 2), "C3D20R")[0])


def results(ran):
    displacements, stresses = read_rout(ran.path(".rout"))
    return {"displacements": displacements, "stresses": stresses, "frd": b"".join(frd_lines(ran.path(".frd")))}


def apart(a, b):
    """How far two runs of doubles are apart: the largest difference over the largest value,
    and how many differ."""
    a, b = doubles(a), doubles(b)
    if len(a) != len(b):
        return "different lengths"
    peak = max(map(abs, a), default=0.0)
    far = max((abs(p - q) for p, q in zip(a, b)), default=0.0)
    return {"over peak": far / peak if peak else far, "differ": sum(p != q for p, q in zip(a, b)), "of": len(a)}


def lines_apart(a, b):
    a, b = a.splitlines(), b.splitlines()
    return {"lines differ": sum(p != q for p, q in zip(a, b)) + abs(len(a) - len(b)), "of": max(len(a), len(b))}


def repeat(ccx, threads, out):
    os.makedirs(out, exist_ok=True)
    ways = [
        ("1 thread", environment(1), None, 5),
        (f"{threads} threads", environment(threads), None, 15),
        (f"{threads} threads, 1 solving", environment(threads, CCX_NPROC_EQUATION_SOLVER=1), None, 5),
        (f"1 thread, {threads} solving", environment(1, CCX_NPROC_EQUATION_SOLVER=threads), None, 10),
        ("scaling, 1 thread", environment(1), "ITERATIVE SCALING", 3),
        (f"scaling, {threads} threads", environment(threads), "ITERATIVE SCALING", 3),
        ("Cholesky, 1 thread", environment(1), "ITERATIVE CHOLESKY", 3),
        (f"Cholesky, {threads} threads", environment(threads), "ITERATIVE CHOLESKY", 3),
    ]
    for name, deck in models():
        print(json.dumps({"model": name, "deck": hashlib.sha256(deck.encode()).hexdigest()}), flush=True)
        baseline = None
        for way, env, solver, times in ways:
            first, seen, worst, seconds = None, {}, {}, []
            for _ in range(times):
                ran = run(ccx, solved_by(deck, solver) if solver else deck, env=env, timeout=900)
                if ran.code != 0:
                    print(json.dumps({"model": name, "way": way, "ended": ran.ended(), "said": ran.said[-300:]}), flush=True)
                    break
                seconds.append(round(ran.seconds, 2))
                got = results(ran)
                shutil.rmtree(ran.directory)
                first = first or got
                for part, raw in got.items():
                    seen.setdefault(part, set()).add(hashlib.sha256(raw).hexdigest())
                    if raw != first[part]:
                        gap = lines_apart(first[part], raw) if part == "frd" else apart(first[part], raw)
                        if part not in worst or list(gap.values())[0] > list(worst[part].values())[0]:
                            worst[part] = gap
            if first is None:
                continue
            baseline = baseline or first
            row = {
                "model": name, "way": way, "runs": len(seconds), "seconds": seconds,
                "different results": {part: len(hashes) for part, hashes in seen.items()},
                "worst between runs": worst,
                "from 1 thread's": {
                    part: "identical" if first[part] == baseline[part]
                    else (lines_apart if part == "frd" else apart)(baseline[part], first[part]) for part in first},
            }
            print(json.dumps(row), flush=True)
            for part, raw in first.items():
                with open(os.path.join(out, f"{name}.{way.replace(', ', '-').replace(' ', '-')}.{part}"), "wb") as f:
                    f.write(raw)
    deck = ring((40, 4, 4))[0].replace("*FREQUENCY", "*FREQUENCY, STORAGE=YES")
    for way, env, times in ((("1 thread", environment(1), 5), (f"{threads} threads", environment(threads), 10))):
        seen, first = {}, None
        for _ in range(times):
            ran = run(ccx, deck, env=env)
            got = {"frd": b"".join(frd_lines(ran.path(".frd")))}
            for part in ("dat", "eig"):
                with open(ran.path("." + part), "rb") as f:
                    got[part] = f.read()
            shutil.rmtree(ran.directory)
            first = first or got
            for part, raw in got.items():
                seen.setdefault(part, set()).add(hashlib.sha256(raw).hexdigest())
        print(json.dumps({"model": "frequency", "way": way, "runs": times, "different results": {p: len(h) for p, h in seen.items()}}), flush=True)
        for part, raw in first.items():
            with open(os.path.join(out, f"frequency.{way.replace(' ', '-')}.{part}"), "wb") as f:
                f.write(raw)


def compare(one, other):
    for name in sorted(set(os.listdir(one)) | set(os.listdir(other))):
        paths = [os.path.join(d, name) for d in (one, other)]
        if not all(map(os.path.exists, paths)):
            print(json.dumps({"file": name, "only in": one if os.path.exists(paths[0]) else other}))
            continue
        a, b = (open(p, "rb").read() for p in paths)
        if a == b:
            print(json.dumps({"file": name, "identical": True, "bytes": len(a)}))
        elif name.endswith((".displacements", ".stresses")):
            print(json.dumps({"file": name, "identical": False, **(apart(a, b) if len(a) == len(b) else {"bytes": [len(a), len(b)]})}))
        elif name.endswith((".frd", ".dat")):
            print(json.dumps({"file": name, "identical": False, **lines_apart(a, b)}))
        else:
            print(json.dumps({"file": name, "identical": False, "bytes": [len(a), len(b)]}))


SHAPES = {
    # A solid block, the most a direct solver fills in for its nodes; and a wall two elements
    # through, nearer a bracket or a housing.
    "block": lambda n: ((n, n, n), (100.0, 100.0, 100.0)),
    "wall": lambda n: ((n, n, 2), (100.0, 100.0, 200.0 / n)),
}


def speed(ccx, shape, cells, solver, threads, timeout=1800, gigabytes=None):
    counts, size = SHAPES[shape](cells)
    mesh = Mesh(counts, lambda u, v, w: tuple(s * t for s, t in zip(size, (u, v, w))), "C3D10")
    deck = Deck(mesh).material(210000.0, 0.3).nodes("HELD", mesh.plane(0, 0)).add("*BOUNDARY", "HELD, 1, 3")
    pull = [f"{n}, 3, {num(-f)}" for n, f in mesh.shared(mesh.plane(0, 1), 1000.0).items() if f]
    deck.add("*STEP", f"*STATIC, SOLVER={solver}", "*CLOAD", *pull, "*NODE FILE", "U", "*EL FILE", "S", "*END STEP")
    ran = run(ccx, deck.text(), threads=threads, timeout=timeout, memory=int(gigabytes * 2**30) if gigabytes else None)
    tip = mesh.at[(2 * counts[0], counts[1], counts[2])]
    row = {
        "shape": shape, "nodes": len(mesh.xyz), "elements": len(mesh.elements), "solver": solver, "threads": threads,
        "ended": ran.ended(), "finished": ran.finished(), "seconds": round(ran.seconds, 1), "peak MB": round(ran.peak / 1e6),
        "deck MB": round(os.path.getsize(ran.path(".inp")) / 1e6, 1),
    }
    if ran.code == 0:
        row["frd MB"] = round(os.path.getsize(ran.path(".frd")) / 1e6, 1)
        row["tip"] = read_frd(ran.path(".frd"))[0]["DISP"][tip][2]
        row["said"] = [line.strip() for line in ran.said.splitlines() if "# of iterations" in line or "cpu(s)" in line or "error condition" in line]
    else:
        row["said"] = (ran.said + ran.errors).strip().splitlines()[-4:]
    shutil.rmtree(ran.directory)
    print(json.dumps(row), flush=True)


def main():
    what, rest = sys.argv[1], sys.argv[2:]
    if what == "compare":
        return compare(*rest)
    ccx = shutil.which(rest[0]) or os.path.abspath(rest[0])
    if what == "repeat":
        repeat(ccx, int(rest[1]), rest[2])
    elif what == "speed":
        speed(ccx, rest[1], int(rest[2]), rest[3], int(rest[4]), *(float(x) for x in rest[5:]))


if __name__ == "__main__":
    main()
