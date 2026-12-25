"""How repeatable CalculiX is, and what it costs (docs/study/simulation-solver.md).

`python3 measure.py repeat CCX THREADS OUT`: each model solved again and again, on one thread
and on THREADS, its results compared as the doubles CalculiX held; one run of each kept in OUT.
It fails if a run isn't sound, or if one thread gives two answers.
`python3 measure.py compare A B`: two such directories, from two machines or two builds.
`python3 measure.py studies CCX`: a line for each of a few dozen generated studies, the hash of its
deck and of every double of its results but the estimate of their error, on one thread. Two
machines agree if the lines do. Of those loaded at their nodes alone, also the worst any force or
total misses by, in what rounding is worth there. It fails if that's over what cases.py allows,
or if a run isn't sound.
`python3 measure.py speed CCX SHAPE CELLS SOLVER THREADS [TIMEOUT [GIGABYTES]]`: one solve.
"""

import hashlib
import json
import math
import os
import random
import shutil
import struct
import sys

from cases import MOST_MISS, MOST_ROUNDING, cantilever, cylinder, le10, ring
from fea import Deck, Mesh, doubles, environment, frd_lines, misses, num, read_frd, read_frd_doubles, read_rout, run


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
    good = True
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
                if not ran.sound():
                    print(json.dumps({"model": name, "way": way, "ended": ran.ended(), "said": ran.said[-300:]}), flush=True)
                    good = False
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
            good &= way != "1 thread" or all(len(hashes) == 1 for hashes in seen.values())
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
            good &= ran.sound()
            got = {"frd": b"".join(frd_lines(ran.path(".frd")))}
            for part in ("dat", "eig"):
                with open(ran.path("." + part), "rb") as f:
                    got[part] = f.read()
            shutil.rmtree(ran.directory)
            first = first or got
            for part, raw in got.items():
                seen.setdefault(part, set()).add(hashlib.sha256(raw).hexdigest())
        good &= way != "1 thread" or all(len(hashes) == 1 for hashes in seen.values())
        print(json.dumps({"model": "frequency", "way": way, "runs": times, "different results": {p: len(h) for p, h in seen.items()}}), flush=True)
        for part, raw in first.items():
            with open(os.path.join(out, f"frequency.{way.replace(' ', '-')}.{part}"), "wb") as f:
                f.write(raw)
    return good


def generated():
    """Studies drawn from one seed: blocks pushed out of shape and pulled any way, under a
    pressure besides, or their own weight; thick cylinders; and blocks' frequencies, held and free."""
    draw = random.Random(20261224)
    some = lambda low, high: round(draw.uniform(low, high), 3)
    metals = [(210000.0, 0.3, 7.85e-9), (70000.0, 0.33, 2.7e-9), (110000.0, 0.34, 4.43e-9), (2300.0, 0.35, 1.05e-9)]

    def block(most):
        size, cells = [some(5, 120) for _ in range(3)], tuple(draw.randint(2, most) for _ in range(3))
        bends = [some(-0.08, 0.08) for _ in range(6)]
        shape = lambda t, a, b, c, d: t + c * math.sin(math.pi * t) + d * a * b * (1 - t)
        place = lambda u, v, w: (
            size[0] * shape(u, v, w, bends[0], bends[1]), size[1] * shape(v, w, u, bends[2], bends[3]), size[2] * shape(w, u, v, bends[4], bends[5]))
        return Mesh(cells, place, "C3D10")

    full = lambda cards: [*cards, "*NODE OUTPUT, DOUBLE", "U, RF", "*ELEMENT OUTPUT, DOUBLE", "S", "*END STEP"]
    for at in range(36):
        mesh = block(7)
        young, poisson, density = draw.choice(metals)
        deck = Deck(mesh).material(young, poisson, density).nodes("HELD", mesh.plane(0, 0)).add("*BOUNDARY", "HELD, 1, 3")
        end = mesh.shared(mesh.plane(0, 1), 1.0)
        pull = [some(-900, 900) for _ in range(3)]
        cards = ["*CLOAD", *(f"{n}, {axis}, {num(f * p)}" for n, f in end.items() if f for axis, p in enumerate(pull, 1))]
        if at % 3 == 1:
            cards += ["*DLOAD", *(f"{e}, P{face}, {num(0.25 * (1 + at))}" for e, face, _ in mesh.faces(mesh.plane(2, 1)))]
        elif at % 3 == 2:
            cards += ["*DLOAD", "EALL, GRAV, 9810., 0., 0., -1."]
        yield f"block {at}", len(mesh.xyz), deck.add("*STEP", "*STATIC", *full(cards)).text()
    for at in range(6):
        cells = (draw.randint(2, 6), draw.randint(4, 14), 2)
        text = cylinder(cells, draw.choice(("C3D10", "C3D20R")))[0]
        yield f"cylinder {at}", text[: text.index("*ELEMENT")].count("\n") - 1, text.replace("*NODE FILE", "*NODE OUTPUT, DOUBLE").replace("*EL FILE", "*ELEMENT OUTPUT, DOUBLE")
    for at in range(12):
        mesh = block(5)
        deck = Deck(mesh).material(*draw.choice(metals))
        if at % 2:
            deck.nodes("HELD", mesh.plane(0, 0)).add("*BOUNDARY", "HELD, 1, 3")
        yield f"modes {at}{', held' if at % 2 else ', free'}", len(mesh.xyz), deck.add("*STEP", "*FREQUENCY, STORAGE=YES", "12", "*NODE FILE", "U", "*END STEP").text()


def studies(ccx):
    good = True
    short = lambda raw: hashlib.sha256(raw).hexdigest()[:16]
    for name, nodes, deck in generated():
        ran = run(ccx, deck, threads=1, timeout=900)
        row = {"study": name, "nodes": nodes, "deck": short(deck.encode())}
        if not ran.sound():
            good, row["ended"] = False, ran.ended()
        elif "*FREQUENCY" in deck:
            # Its eigenvalues, their shapes, and both matrices.
            with open(ran.path(".eig"), "rb") as f:
                row["eig"] = short(f.read())
        else:
            # But for ccx's estimate of the stress's error: it takes the platform's sines, so it's
            # the platform's own, and Silico doesn't read it.
            found, _ = read_frd_doubles(ran.path(".frd"))
            for block, values in sorted((block, values) for block, values in found.items() if block != "ERROR"):
                row[block] = short(b"".join(struct.pack(f"<i{len(v)}d", n, *v) for n, v in sorted(values.items())))
            if "*CLOAD" in deck and "*DLOAD" not in deck:
                missed = misses(deck, found)
                rounding = missed.pop("rounding")
                row["roundings"] = round(max(missed.values()), 3)
                good &= row["roundings"] <= MOST_MISS and rounding <= MOST_ROUNDING
        shutil.rmtree(ran.directory)
        print(json.dumps(row), flush=True)
    return good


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
        sys.exit(not repeat(ccx, int(rest[1]), rest[2]))
    elif what == "studies":
        sys.exit(not studies(ccx))
    elif what == "speed":
        speed(ccx, rest[1], int(rest[2]), rest[3], int(rest[4]), *(float(x) for x in rest[5:]))


if __name__ == "__main__":
    main()
