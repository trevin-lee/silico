"""A preloaded bolted joint in CalculiX against a hand calculation
(docs/study/simulation-solver.md).

`python3 bolted.py check CCX [THREADS]`: every joint, against its values by hand.
`python3 bolted.py repeat CCX THREADS OUT`: one joint solved again and again.

Two round plates and one bolt, meshed whole, in second-order tetrahedra unless said. Step 1
pulls the bolt to its preload; step 2 locks it there; each step after pulls the plates apart
with more of the service load.

By hand, for a bolt of stiffness kb and plates of kc between its heads, the service load
brought in at the plates' faces under the heads: locked, the bolt holds the preload F0; a
service load F then takes F0 + f F through the bolt and leaves F0 - (1 - f) F clamping the
plates, f = kb/(kb + kc); the plates part at F0/(1 - f), and past it the bolt takes all of F.
"""

import hashlib
import json
import math
import os
import re
import shutil
import sys

from fea import Deck, cross, doubles, environment, frd_lines, norm, num, rout_records, run, sub, triple

STEEL = 210000.0
SHANK, HOLE = 5.0, 5.5


class Joint:
    """The joint's mesh, body by body: node numbers are shared inside a body alone, so the
    plates and the bolt meet only through ties or contact."""

    def __init__(self, plate, grip, head, thick, around=4, layers=4, kind="C3D10"):
        # `around` divides a quarter turn; the plates are `grip`/2 thick each.
        self.plate, self.grip, self.head, self.thick, self.kind = plate, grip, head, thick, kind
        self.numbers, self.xyz, self.elements, self.bodies = {}, {}, [], []
        self.corner_of = {}
        half = grip / 2
        rows = lambda low, high, n: [low + (high - low) * i / n for i in range(n + 1)]
        heads = max(2, layers // 2)
        shank = rows(0, grip, 2 * layers)
        whole = rows(-thick, 0, heads)[:-1] + shank + rows(grip, grip + thick, heads)[1:]
        core = self.core(around)
        size = SHANK * math.pi / 2 / around
        self.stack("bolt", core, whole)
        collar = self.ring([SHANK, HOLE, *self.grade(HOLE, head, size)[1:]], around)
        self.stack("bolt", collar, rows(-thick, 0, heads))
        self.stack("bolt", collar, rows(grip, grip + thick, heads))
        radii = self.grade(HOLE, head, size)
        if plate > head:
            radii += self.grade(head, plate, size)[1:]
        wall = self.ring(radii, around)
        self.stack("lower", wall, rows(0, half, layers))
        self.stack("upper", wall, rows(half, grip, layers))
        self.finish()

    @staticmethod
    def grade(low, high, size):
        """Radii from `low` to `high`, in steps growing with the arc they make."""
        n = max(1, round(math.log(high / low) / math.log(1 + size / SHANK)))
        return [low * (high / low) ** (i / n) for i in range(n + 1)]

    def core(self, around):
        """The shank's section: a square inside a ring, each cell as four points."""
        n, m = around, max(2, around // 2)
        a = 0.45 * SHANK
        square = lambda i, j: (a * (2 * i / n - 1), a * (2 * j / n - 1))
        cells = [[square(i, j), square(i + 1, j), square(i + 1, j + 1), square(i, j + 1)] for i in range(n) for j in range(n)]
        rim = [(i, 0) for i in range(n)] + [(n, j) for j in range(n)] + [(n - i, n) for i in range(n)] + [(0, n - j) for j in range(n)]
        for at in range(4 * n):
            pair = []
            for k in (at, (at + 1) % (4 * n)):
                inner, angle = square(*rim[k]), (k / n - 1.5) * math.pi / 2
                outer = (SHANK * math.cos(angle), SHANK * math.sin(angle))
                pair.append([tuple(p + (q - p) * s / m for p, q in zip(inner, outer)) for s in range(m + 1)])
            cells += [[pair[0][s], pair[0][s + 1], pair[1][s + 1], pair[1][s]] for s in range(m)]
        return cells

    def ring(self, radii, around):
        spot = lambda r, k: (r * math.cos((k / around - 1.5) * math.pi / 2), r * math.sin((k / around - 1.5) * math.pi / 2))
        return [
            [spot(p, k), spot(q, k), spot(q, (k + 1) % (4 * around)), spot(p, (k + 1) % (4 * around))]
            for p, q in zip(radii, radii[1:]) for k in range(4 * around)
        ]

    def number(self, body, point):
        key = (body, *(round(c, 7) + 0.0 for c in point))
        if key not in self.numbers:
            self.numbers[key] = len(self.numbers) + 1
            self.xyz[self.numbers[key]] = point
        return self.numbers[key]

    def stack(self, body, cells, heights):
        for low, high in zip(heights, heights[1:]):
            for cell in cells:
                hexa = [self.number(body, (*p, low)) for p in cell] + [self.number(body, (*p, high)) for p in cell]
                if self.kind != "C3D10":
                    self.elements.append(hexa)
                    self.bodies.append(body)
                    continue
                # Twelve tetrahedra about the cell's middle, each face cut from its least node,
                # so neighbours cut a face they share alike.
                middle = self.number(body, tuple(sum(self.xyz[n][c] for n in hexa) / 8 for c in range(3)))
                for face in ((0, 1, 2, 3), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)):
                    quad = [hexa[c] for c in face]
                    turn = quad.index(min(quad))
                    q = quad[turn:] + quad[:turn]
                    for tri in ((q[0], q[1], q[2]), (q[0], q[2], q[3])):
                        self.elements.append([*tri, middle])
                        self.bodies.append(body)

    def finish(self):
        self.corners = len(self.xyz)
        mids = {}
        pairs = [(0, 1), (1, 2), (2, 0), (0, 3), (1, 3), (2, 3)] if self.kind == "C3D10" else []
        if self.kind == "C3D20R":
            pairs = [(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7)]
        rounds = (SHANK, HOLE, self.head, self.plate)
        for body, element in zip(self.bodies, self.elements):
            p = [self.xyz[n] for n in element[:4]]
            if self.kind == "C3D10" and triple(sub(p[1], p[0]), sub(p[2], p[0]), sub(p[3], p[0])) < 0:
                element[1], element[2] = element[2], element[1]
            for i, j in pairs:
                key = tuple(sorted((element[i], element[j])))
                if key not in mids:
                    a, b = self.xyz[key[0]], self.xyz[key[1]]
                    x, y, z = ((s + t) / 2 for s, t in zip(a, b))
                    for r in rounds:
                        # Between two nodes on a cylinder, on the cylinder.
                        if abs(math.hypot(*a[:2]) - r) < 1e-6 and abs(math.hypot(*b[:2]) - r) < 1e-6:
                            x, y = (c * r / math.hypot(x, y) for c in (x, y))
                    mids[key] = len(self.xyz) + 1
                    self.xyz[mids[key]] = (x, y, z)
                element.append(mids[key])

    def faces(self, body, height, above, low=0.0, high=math.inf):
        """The element faces of `body` flat at `height`, of elements over it (`above`) or
        under it, whose middles are from `low` to `high` off the axis: element, face number,
        and nodes."""
        if self.kind == "C3D10":
            sides = [(0, 1, 2, 4, 5, 6), (0, 3, 1, 7, 8, 4), (1, 3, 2, 8, 9, 5), (2, 3, 0, 9, 7, 6)]
            corners, count = 3, 4
        else:
            sides = [(0, 1, 2, 3), (4, 7, 6, 5), (0, 4, 5, 1), (1, 5, 6, 2), (2, 6, 7, 3), (3, 7, 4, 0)]
            corners, count = 4, 8
        found = []
        for number, (of, element) in enumerate(zip(self.bodies, self.elements), 1):
            if of != body or (sum(self.xyz[n][2] for n in element[:count]) / count > height) != above:
                continue
            for face, side in enumerate(sides, 1):
                on = [element[c] for c in side]
                if all(abs(self.xyz[n][2] - height) < 1e-6 for n in on[:corners]):
                    x, y = (sum(self.xyz[n][c] for n in on[:corners]) / corners for c in range(2))
                    if low <= math.hypot(x, y) <= high:
                        found.append((number, face, on))
        return found

    def spread(self, faces, total):
        """`total` as even traction over flat faces: the forces on their nodes."""
        forces, area = {}, 0.0
        for _, _, on in faces:
            if self.kind == "C3D10":
                a, b, c = (self.xyz[n] for n in on[:3])
                size, takes = norm(cross(sub(b, a), sub(c, a))) / 2, on[3:]
            else:
                a, b, c, d = (self.xyz[n] for n in on)
                size, takes = norm(cross(sub(c, a), sub(d, b))) / 2, on
            area += size
            for n in takes:
                forces[n] = forces.get(n, 0.0) + size / len(takes)
        return {n: total * share / area for n, share in sorted(forces.items())}

    def nearest(self, body, point):
        at = [n for (of, *_), n in self.numbers.items() if of == body]
        return min(at, key=lambda n: (round(math.dist(self.xyz[n], point), 6), n))


def deck(joint, preload, services, meets, stiff_heads, guided, load_to, slope=50 * STEEL, mu=0.2, keep=False, step="1., 1."):
    """The joint's deck. `meets` is `tied` (by *TIE), `SURFACE TO SURFACE` or `NODE TO
    SURFACE` (contact with friction), or `welded` contact (`TIED` contact springs)."""
    grip = joint.grip
    d = Deck()
    d.add("*NODE, NSET=NALL", *(f"{n}, {num(x)}, {num(y)}, {num(z)}" for n, (x, y, z) in joint.xyz.items()))
    hold = len(joint.xyz) + 1
    d.add(f"{hold}, 0, 0, {num(grip / 2)}")
    middle = lambda e: sum(joint.xyz[n][2] for n in e[:4]) / 4
    ends = lambda e, body: body == "bolt" and not 0 < middle(e) < grip
    for name, want in (("SOFT", False), ("HEADS", True)):
        d.add(f"*ELEMENT, TYPE={joint.kind}, ELSET={name}")
        for number, (body, e) in enumerate(zip(joint.bodies, joint.elements), 1):
            if ends(e, body) == want:
                fields = [str(n) for n in (number, *e)]
                d.add(*(", ".join(fields[at : at + 12]) + ("," if at + 12 < len(fields) else "") for at in range(0, len(fields), 12)))
    d.add("*NSET, NSET=HOLD", f"{hold},")
    d.add("*MATERIAL, NAME=STEEL", "*ELASTIC", f"{num(STEEL)}, 0.3", "*MATERIAL, NAME=STIFF", "*ELASTIC", f"{num(STEEL * (100 if stiff_heads else 1))}, 0.3")
    d.add("*SOLID SECTION, ELSET=SOFT, MATERIAL=STEEL", "*SOLID SECTION, ELSET=HEADS, MATERIAL=STIFF")

    def surface(name, faces):
        d.add(f"*SURFACE, NAME={name}, TYPE=ELEMENT", *(f"{e}, S{f}" for e, f, _ in faces))

    reach = min(joint.head, joint.plate)
    surface("CUT", joint.faces("bolt", grip / 2, True))
    surface("HEADA", joint.faces("bolt", 0, False, HOLE))
    surface("HEADB", joint.faces("bolt", grip, True, HOLE))
    surface("LOWA", joint.faces("lower", 0, True, high=reach))
    surface("LOWB", joint.faces("lower", grip / 2, False))
    surface("UPA", joint.faces("upper", grip / 2, True))
    surface("UPB", joint.faces("upper", grip, False, high=reach))
    d.add(f"*PRE-TENSION SECTION, SURFACE=CUT, NODE={hold}")
    pairs = (("LOWA", "HEADA"), ("UPA", "LOWB"), ("UPB", "HEADB"))
    if meets == "tied":
        for at, (slave, master) in enumerate(pairs):
            d.add(f"*TIE, NAME=T{at}, POSITION TOLERANCE=0.01", f"{slave}, {master}")
    else:
        d.add("*SURFACE INTERACTION, NAME=DRY")
        if meets == "welded":
            d.add("*SURFACE BEHAVIOR, PRESSURE-OVERCLOSURE=TIED", num(slope))
        else:
            d.add("*SURFACE BEHAVIOR, PRESSURE-OVERCLOSURE=LINEAR", f"{num(slope)}, 1., 0.001" if meets.startswith("NODE") else num(slope))
        d.add("*FRICTION", f"{num(mu)}, {num(slope / 100)}")
        kind = "SURFACE TO SURFACE" if meets == "welded" else meets
        for slave, master in pairs:
            d.add(f"*CONTACT PAIR, INTERACTION=DRY, TYPE={kind}{', SMALL SLIDING' if kind.startswith('NODE') else ''}, ADJUST=0.001", f"{slave}, {master}")
    # The bolt held at three nodes, as little as stops it moving whole.
    low, high = (0, 0, -joint.thick), (0, 0, grip + joint.thick)
    a, b, c = joint.nearest("bolt", low), joint.nearest("bolt", high), joint.nearest("bolt", (joint.head, 0, -joint.thick))
    turn = 2 if abs(joint.xyz[c][0]) > abs(joint.xyz[c][1]) else 1
    d.add("*BOUNDARY", f"{a}, 1, 3", f"{b}, 1, 2", f"{c}, {turn}, {turn}")
    if guided:
        # The plates too, in their own plane, where nothing by hand depends on it.
        for body, z in (("lower", 0), ("upper", grip)):
            p, q = (joint.nearest(body, (s * joint.plate * math.cos(0.7853981634), s * joint.plate * math.sin(0.7853981634), z)) for s in (1, -1))
            d.add(f"{p}, 1, 2", f"{q}, {2 if abs(joint.xyz[q][0]) >= abs(joint.xyz[q][1]) - 1e-6 else 1}")
    prints = ["*NODE PRINT, NSET=HOLD", "U", "*NODE PRINT, NSET=HOLD", "RF"]
    if meets != "tied":
        for slave, master in pairs:
            prints += [f"*CONTACT PRINT, SLAVE={slave}, MASTER={master}", "CF"]
    files = ["*NODE FILE", "U", "*EL FILE", "S"]
    static = ["*STATIC", step] if meets != "tied" else ["*STATIC"]
    d.add("*STEP, INC=200", *(["*RESTART, WRITE, OVERLAY"] if keep else []), *static, "*CLOAD", f"{hold}, 1, {num(preload)}", *prints[:4], *prints[4:], *files, "*END STEP")
    up = joint.faces("upper", grip, False, *load_to)
    down = joint.faces("lower", 0, True, *load_to)
    for at, service in enumerate(services):
        d.add("*STEP, INC=200", *static)
        if at == 0:
            d.add("*BOUNDARY, FIXED", f"{hold}, 1, 1")
        d.add("*CLOAD, OP=NEW")
        pull = [(n, f) for n, f in joint.spread(up, service).items()] + [(n, -f) for n, f in joint.spread(down, service).items()]
        d.add(*(f"{n}, 3, {num(f)}" for n, f in pull), "*END STEP")
    return d.text()


def told(ran):
    """What each step ended with: the hold node's displacement and force, and each contact's
    normal force, from the .dat file's last block for each time."""
    with open(ran.path(".dat"), errors="replace") as f:
        text = f.read()
    steps = {}
    for title, time, body in re.findall(r"^ (displacements|forces|statistics)([^\n]*and time +[-+.\dE]+)\n(.*?)(?=^ (?:displacements|forces|statistics)|\Z)", text, re.M | re.S):
        when = float(time.split()[-1])
        rows = [[float(x) for x in line.split()] for line in body.splitlines() if re.fullmatch(r"[\s\d.E+-]+", line) and line.strip()]
        entry = steps.setdefault(round(when, 6), {})
        if title == "statistics":
            slave = time.split("slave set")[1].split(",")[0].strip()
            entry[slave] = rows[0][2] if rows else None
        else:
            entry[title] = rows[0][1] if rows else None
    return steps


def iterations(ran):
    """Increments, attempts, and iterations, from the .sta file."""
    rows = []
    try:
        with open(ran.path(".sta")) as f:
            for line in f:
                if re.fullmatch(r"\s*\d+\s+\d+U?\s+\d+\s+\d+\s+.*", line):
                    rows.append(line.split())
    except OSError:
        return None
    return {"increments": len(rows), "iterations": sum(int(r[3]) for r in rows), "cut back": sum(r[1].endswith("U") or int(r[2]) > 1 for r in rows)}


def solve(ccx, name, joint, preload, services, share=None, threads=1, timeout=1500, **how):
    text = deck(joint, preload, services, **how)
    ran = run(ccx, text, threads=threads, timeout=timeout)
    row = {
        "joint": name, "nodes": len(joint.xyz), "threads": threads, "ended": ran.ended(), "finished": ran.finished(),
        "seconds": round(ran.seconds, 1), "peak MB": round(ran.peak / 1e6), "steps asked": 1 + len(services), "solver work": iterations(ran),
        "errors": [line.strip() for line in ran.said.splitlines() if "*ERROR" in line][:3],
        "warnings": sorted({line.strip() for line in ran.said.splitlines() if "*WARNING" in line})[:4],
    }
    try:
        steps = told(ran)
        whole = {round(t): v for t, v in steps.items() if abs(t - round(t)) < 1e-6}
        row["steps"] = []
        for step, got in sorted(whole.items()):
            service = 0 if step == 1 else services[step - 2]
            entry = {"service": service, **{k: round(v, 6) if v is not None else None for k, v in got.items()}}
            if share is not None and step > 1:
                parted = preload / (1 - share)
                entry["bolt by hand"] = round(preload + share * service if service < parted else service, 1)
                entry["clamp by hand"] = round(max(preload - (1 - share) * service, 0), 1)
            row["steps"].append(entry)
    except (OSError, ValueError, IndexError) as error:
        row["steps"] = f"unreadable: {error}"
    print(json.dumps(row), flush=True)
    if not ran.finished():
        print(json.dumps({"joint": name, "last said": ran.said.strip().splitlines()[-14:], "files": ran.files()}), flush=True)
    shutil.rmtree(ran.directory)
    return row


# Areas of the shank, and of the plates under a head as wide as they are.
BOLT, WASHER = math.pi * SHANK**2, math.pi * (10.0**2 - HOLE**2)
# Between heads a hundred times as stiff, over the same length of the same steel.
SHARE = BOLT / (BOLT + WASHER)


def collars(around=4, layers=4, kind="C3D10"):
    """Plates no wider than the head: squeezed evenly, their stiffness known exactly."""
    return Joint(plate=10.0, grip=24.0, head=10.0, thick=8.0, around=around, layers=layers, kind=kind)


def plates(around=4, layers=4, kind="C3D10"):
    """Plates 60 across under a head 17 across, pulled apart at their rims, all one steel."""
    return Joint(plate=30.0, grip=24.0, head=8.5, thick=8.0, around=around, layers=layers, kind=kind)


def check(ccx, threads):
    preload = 20000.0
    parted = preload / (1 - SHARE)
    pulls = [round(parted * part, 3) for part in (0.25, 0.5, 0.75, 0.95, 1.05, 1.25)]
    print(json.dumps({"share by hand": SHARE, "parts by hand at": parted, "preload stretch by hand": preload * 24 / STEEL * (1 / BOLT + 1 / WASHER)}))
    contact = "SURFACE TO SURFACE"
    joint = collars()
    base = dict(share=SHARE, threads=threads, stiff_heads=True, load_to=(HOLE, 10.0))
    for name, how in (
        ("tied", dict(meets="tied", guided=False)),
        ("tied, plates guided", dict(meets="tied", guided=True)),
        ("welded contact", dict(meets="welded", guided=False)),
        ("contact", dict(meets=contact, guided=True)),
        ("contact, plates free", dict(meets=contact, guided=False)),
        ("contact, slope 5 E", dict(meets=contact, guided=True, slope=5 * STEEL)),
        ("contact, slope 500 E", dict(meets=contact, guided=True, slope=500 * STEEL)),
        ("contact, slope 50000 E", dict(meets=contact, guided=True, slope=50000 * STEEL)),
        ("contact, a tenth of the step first", dict(meets=contact, guided=True, step="0.1, 1.")),
        ("contact, plates free, no friction to hold them", dict(meets=contact, guided=False, mu=1e-6)),
        ("node to surface", dict(meets="NODE TO SURFACE", guided=True)),
    ):
        solve(ccx, f"collars: {name}", joint, preload, pulls, **{**base, **how})
    # What it does when it can't converge: a preload of nothing, then both plates pulled off.
    solve(ccx, "collars: pulled with no preload", joint, 1.0, [30000.0], **{**base, "meets": contact, "guided": False})
    solve(ccx, "collars C3D8I: contact", collars(kind="C3D8I"), preload, pulls, **{**base, "meets": contact, "guided": True})
    wide = dict(threads=threads, stiff_heads=False, load_to=(17.0, 30.0))
    for name, how in (
        ("tied", dict(meets="tied", guided=False)),
        ("contact", dict(meets=contact, guided=True)),
        ("contact, plates free", dict(meets=contact, guided=False)),
    ):
        solve(ccx, f"plates: {name}", plates(), preload, [5000.0, 10000.0, 15000.0, 20000.0], **wide, **how)
    fine = collars(6, 6)
    for name, how in (("tied", dict(meets="tied", guided=False)), ("contact", dict(meets=contact, guided=True))):
        solve(ccx, f"collars, finer: {name}", fine, preload, [pulls[1], pulls[5]], **{**base, **how})


def records_apart(one, other):
    """Which records of two restart files differ: each one's place, bytes, and largest
    difference over its largest value, read as doubles."""
    if [len(r) for r in one] != [len(r) for r in other]:
        return "records of other lengths"
    found = {}
    for at, (a, b) in enumerate(zip(one, other)):
        if a != b:
            gap = None
            if len(a) % 8 == 0:
                p, q = doubles(a), doubles(b)
                peak = max(map(abs, p))
                gap = max(abs(x - y) for x, y in zip(p, q)) / peak if 0 < peak < 1e30 else None
            found[at - len(one)] = [len(a), gap]
    return found


def repeat(ccx, threads, out):
    os.makedirs(out, exist_ok=True)
    joint = collars()
    pulls = [round(20000.0 / (1 - SHARE) * part, 3) for part in (0.5, 0.95, 1.25)]
    how = dict(meets="SURFACE TO SURFACE", guided=True, stiff_heads=True, load_to=(HOLE, 10.0), keep=True)
    text = deck(joint, 20000.0, pulls, **how)
    print(json.dumps({"deck": hashlib.sha256(text.encode()).hexdigest()}))
    single = None
    for way, env, times in (
        ("1 thread", environment(1), 5),
        (f"{threads} threads", environment(threads), 10),
        (f"{threads} threads, 1 solving", environment(threads, CCX_NPROC_EQUATION_SOLVER=1), 5),
    ):
        seen, went, seconds, first, gaps = {}, {}, [], None, []
        for _ in range(times):
            ran = run(ccx, text, env=env, timeout=1500)
            seconds.append(round(ran.seconds, 1))
            path = json.dumps([ran.ended(), iterations(ran)])
            went[path] = went.get(path, 0) + 1
            if not ran.finished():
                shutil.rmtree(ran.directory)
                continue
            with open(ran.path(".dat"), "rb") as f:
                dat = f.read()
            got = {"frd": b"".join(frd_lines(ran.path(".frd"))), "dat": dat, "rout": rout_records(ran.path(".rout"))}
            shutil.rmtree(ran.directory)
            first = first or got
            for part, raw in got.items():
                raw = raw if isinstance(raw, bytes) else b"".join(raw)
                seen.setdefault(part, set()).add(hashlib.sha256(raw).hexdigest())
            if got["rout"] != first["rout"]:
                gaps.append(records_apart(first["rout"], got["rout"]))
        single = single or first
        print(json.dumps({
            "way": way, "runs": times, "seconds": seconds, "different files": {p: len(h) for p, h in seen.items()},
            "ways it went": went, "restart records apart": gaps[:3],
            "from 1 thread's": records_apart(single["rout"], first["rout"]) if single and first else None,
        }), flush=True)
        if first:
            for part in ("frd", "dat"):
                with open(os.path.join(out, f"bolted.{way.replace(', ', '-').replace(' ', '-')}.{part}"), "wb") as f:
                    f.write(first[part])


if __name__ == "__main__":
    ccx = shutil.which(sys.argv[2]) or os.path.abspath(sys.argv[2])
    if sys.argv[1] == "check":
        check(ccx, int(sys.argv[3]) if len(sys.argv) > 3 else 1)
    else:
        repeat(ccx, int(sys.argv[3]), sys.argv[4])
