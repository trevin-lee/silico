"""Meshes, decks, runs, and readers for checking CalculiX (docs/study/simulation-solver.md).

Python's standard library only. Lengths are in millimetres, forces in newtons, stresses in
megapascals, and masses in tonnes, unless a case says otherwise.
"""

import itertools
import math
import os
import resource
import signal
import struct
import subprocess
import sys
import tempfile
import time

# Each element's nodes past its corners, as the pair of corners each lies between.
TET_MIDS = [(0, 1), (1, 2), (2, 0), (0, 3), (1, 3), (2, 3)]
HEX_MIDS = [
    (0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7),
]
# Each element's faces in CalculiX's order (P1, P2, ...), as corners.
TET_FACES = [(0, 1, 2), (0, 3, 1), (1, 3, 2), (2, 3, 0)]
HEX_FACES = [(0, 1, 2, 3), (4, 7, 6, 5), (0, 4, 5, 1), (1, 5, 6, 2), (2, 6, 7, 3), (3, 7, 4, 0)]
HEX_CORNERS = [(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0), (0, 0, 1), (1, 0, 1), (1, 1, 1), (0, 1, 1)]


def is_tet(kind):
    return kind in ("C3D4", "C3D10", "C3D10T")


def is_quadratic(kind):
    return kind not in ("C3D4", "C3D8", "C3D8R", "C3D8I")


class Mesh:
    """A block of `cells` hexahedra, each kept or cut into six tetrahedra (Kuhn's cut, whose
    face diagonals agree between neighbours).

    A node is found by its place on a grid of half cells, `at[(i, j, k)]`, and stands at
    `place(u, v, w)`, each of u, v, and w from 0 to 1 across the block. With `straight`, a
    node between two corners stands at their mean instead.
    """

    def __init__(self, cells, place, kind, straight=False):
        self.cells, self.kind = cells, kind
        nx, ny, nz = cells
        step = 1 if is_quadratic(kind) else 2
        self.at, self.xyz, self.elements = {}, {}, []
        corners, mids = [], {}
        for cell in itertools.product(range(nx), range(ny), range(nz)):
            hexa = [tuple(2 * (c + d) for c, d in zip(cell, corner)) for corner in HEX_CORNERS]
            if is_tet(kind):
                for axes in itertools.permutations(range(3)):
                    path = [hexa[0]]
                    for axis in axes:
                        point = list(path[-1])
                        point[axis] += 2
                        path.append(tuple(point))
                    corners.append(path)
            else:
                corners.append(hexa)
        pairs = (TET_MIDS if is_tet(kind) else HEX_MIDS) if step == 1 else []

        def spot(g):
            return place(g[0] / (2 * nx), g[1] / (2 * ny), g[2] / (2 * nz))

        used = set()
        for path in corners:
            if is_tet(kind):
                a, b, c, d = map(spot, path)
                if triple(sub(b, a), sub(c, a), sub(d, a)) < 0:
                    path[1], path[2] = path[2], path[1]
            grid = list(path)
            for p, q in pairs:
                g = tuple((s + t) // 2 for s, t in zip(path[p], path[q]))
                mids[g] = (path[p], path[q])
                grid.append(g)
            used.update(grid)
            self.elements.append(grid)
        for number, g in enumerate(sorted(used), 1):
            self.at[g] = number
            if straight and g in mids:
                p, q = mids[g]
                self.xyz[number] = tuple((s + t) / 2 for s, t in zip(spot(p), spot(q)))
            else:
                self.xyz[number] = spot(g)
        self.elements = [[self.at[g] for g in grid] for grid in self.elements]

    def plane(self, axis, end):
        """The nodes on one side of the block: `end` 0 or 1 along `axis` 0, 1, or 2."""
        there = end * 2 * self.cells[axis]
        return [n for g, n in self.at.items() if g[axis] == there]

    def faces(self, nodes):
        """Each element's face whose corners are all among `nodes`: its element, its number
        in CalculiX's order (1 is P1), and its nodes, corners first."""
        nodes = set(nodes)
        tet = is_tet(self.kind)
        found = []
        for number, element in enumerate(self.elements, 1):
            for face, corners in enumerate(TET_FACES if tet else HEX_FACES, 1):
                if all(element[c] in nodes for c in corners):
                    on = [element[c] for c in corners]
                    if is_quadratic(self.kind):
                        pairs = TET_MIDS if tet else HEX_MIDS
                        first = 4 if tet else 8
                        for p, q in zip(corners, corners[1:] + corners[:1]):
                            mid = pairs.index((p, q)) if (p, q) in pairs else pairs.index((q, p))
                            on.append(element[first + mid])
                    found.append((number, face, on))
        return found

    def shared(self, nodes, total):
        """`total`, spread evenly over the flat side `nodes` as the forces on them its shape
        functions give, node by node. Tetrahedra only, or C3D8."""
        forces = {}
        area = 0.0
        for _, _, on in self.faces(nodes):
            if is_tet(self.kind):
                a, b, c = (self.xyz[n] for n in on[:3])
                size = norm(cross(sub(b, a), sub(c, a))) / 2
                takes = on[3:] if is_quadratic(self.kind) else on
            elif self.kind.startswith("C3D8"):
                a, b, c, d = (self.xyz[n] for n in on)
                size = norm(cross(sub(c, a), sub(d, b))) / 2
                takes = on
            else:
                raise ValueError(f"no forces for {self.kind}")
            area += size
            for n in takes:
                forces[n] = forces.get(n, 0.0) + size / len(takes)
        return {n: total * share / area for n, share in sorted(forces.items())}

    def weighed(self, by_volume):
        """A body force of `by_volume` as the forces on the nodes its shape functions give:
        a straight C3D10's midnodes take a fifth of its own each, and its corners a twentieth
        the other way."""
        if self.kind != "C3D10":
            raise ValueError(f"no weight for {self.kind}")
        forces = {}
        for element in self.elements:
            a, b, c, d = (self.xyz[n] for n in element[:4])
            volume = triple(sub(b, a), sub(c, a), sub(d, a)) / 6
            for at, n in enumerate(element):
                forces[n] = forces.get(n, 0.0) + by_volume * volume * (-1 / 20 if at < 4 else 1 / 5)
        return forces


def num(value):
    """A number for a deck: at most 20 characters, since CalculiX reads no more of one, and
    "1.234567890123456e-05", 21, would be read as 1.23. Thirteen digits also put two
    platforms' sines, a last bit apart, in the same deck."""
    return f"{value + 0.0:.13g}"


def sub(a, b):
    return tuple(p - q for p, q in zip(a, b))


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def norm(a):
    return math.sqrt(sum(p * p for p in a))


def triple(a, b, c):
    return sum(p * q for p, q in zip(cross(a, b), c))


class Deck:
    """A CalculiX input deck, written card by card."""

    def __init__(self, mesh=None):
        self.lines = []
        if mesh is not None:
            self.mesh(mesh)

    def add(self, *lines):
        self.lines += lines
        return self

    def mesh(self, mesh):
        self.add("*NODE, NSET=NALL")
        self.add(*(f"{n}, {num(x)}, {num(y)}, {num(z)}" for n, (x, y, z) in mesh.xyz.items()))
        self.add(f"*ELEMENT, TYPE={mesh.kind}, ELSET=EALL")
        for number, element in enumerate(mesh.elements, 1):
            fields = [str(n) for n in [number, *element]]
            # A line takes sixteen entries at most, and one that ends in a comma goes on.
            for at in range(0, len(fields), 12):
                more = "," if at + 12 < len(fields) else ""
                self.add(", ".join(fields[at : at + 12]) + more)
        return self

    def nodes(self, name, nodes):
        self.add(f"*NSET, NSET={name}")
        return self.add(*(f"{n}," for n in sorted(nodes)))

    def material(self, young, poisson, density=None):
        self.add("*MATERIAL, NAME=M", "*ELASTIC", f"{num(young)}, {num(poisson)}")
        if density is not None:
            self.add("*DENSITY", num(density))
        return self.add("*SOLID SECTION, ELSET=EALL, MATERIAL=M")

    def text(self):
        return "\n".join(self.lines) + "\n"


class Run:
    """What one run of ccx left: how it ended, what it said, and its files."""

    def __init__(self, directory, code, signalled, seconds, peak, said, errors, timed_out):
        self.directory, self.code, self.signalled = directory, code, signalled
        self.seconds, self.peak = seconds, peak
        self.said, self.errors, self.timed_out = said, errors, timed_out

    def path(self, ending):
        return os.path.join(self.directory, "job" + ending)

    def files(self):
        return {f: os.path.getsize(os.path.join(self.directory, f)) for f in sorted(os.listdir(self.directory))}

    def ended(self):
        if self.timed_out:
            return "timed out"
        return f"signal {self.signalled}" if self.signalled else f"exit {self.code}"

    def finished(self):
        return "Job finished" in self.said

    def sound(self):
        """Whether it ended as a solve that worked does, by all ccx says of one."""
        return self.code == 0 and self.finished() and "*ERROR" not in self.said and "*WARNING" not in self.said


def environment(threads, **more):
    """Only what ccx reads: how many threads, and nothing of the caller's that would change it."""
    kept = {k: v for k, v in os.environ.items() if k in ("PATH", "HOME", "TMPDIR", "DYLD_LIBRARY_PATH", "LD_LIBRARY_PATH")}
    kept.update(OMP_NUM_THREADS=str(threads), OPENBLAS_NUM_THREADS="1", LC_ALL="C")
    kept.update({k: str(v) for k, v in more.items()})
    return kept


def run(ccx, deck, directory=None, threads=1, timeout=600, memory=None, env=None, name="job"):
    """Runs `deck` (its text, or its bytes) as job.inp in a directory of its own."""
    directory = directory or tempfile.mkdtemp(prefix="ccx-")
    if deck is not None:
        with open(os.path.join(directory, "job.inp"), "wb") as f:
            f.write(deck if isinstance(deck, bytes) else deck.encode())

    def limits():
        resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
        if memory and sys.platform.startswith("linux"):
            resource.setrlimit(resource.RLIMIT_AS, (memory, memory))

    with tempfile.TemporaryFile() as said, tempfile.TemporaryFile() as errors:
        start = time.monotonic()
        child = subprocess.Popen(
            [ccx, "-i", name], cwd=directory, stdin=subprocess.DEVNULL, stdout=said, stderr=errors,
            env=env or environment(threads), preexec_fn=limits, start_new_session=True,
        )
        timed_out = False
        while True:
            pid, status, usage = os.wait4(child.pid, os.WNOHANG)
            if pid:
                break
            if time.monotonic() - start > timeout and not timed_out:
                timed_out = True
                os.kill(child.pid, signal.SIGKILL)
            time.sleep(0.005 if time.monotonic() - start < 5 else 0.05)
        seconds = time.monotonic() - start
        child.returncode = os.waitstatus_to_exitcode(status)
        said.seek(0)
        errors.seek(0)
        # Kilobytes on Linux, bytes on macOS.
        peak = usage.ru_maxrss * (1024 if sys.platform.startswith("linux") else 1)
        code = child.returncode
        return Run(
            directory, code if code >= 0 else None, -code if code < 0 else None, seconds, peak,
            said.read().decode(errors="replace"), errors.read().decode(errors="replace"), timed_out,
        )


def read_frd(path):
    """An ASCII .frd file's nodal results: for each step's result (`DISP`, `STRESS`, ...) its
    values by node, and whether the file reached its end mark. The last step's win."""
    results, block, ended = {}, None, False
    with open(path, errors="replace") as f:
        for line in f:
            mark = line[:5].strip()
            if mark == "-4":
                block = results[line[5:13].strip()] = {}
            elif mark == "-3":
                block = None
            elif mark == "9999":
                ended = True
            elif line.startswith(" -1") and block is not None:
                body = line.rstrip("\n")
                block[int(body[3:13])] = [number(body[at : at + 12]) for at in range(13, len(body), 12)]
    return results, ended


def read_frd_doubles(path):
    """What `read_frd` reads, from the file `*NODE OUTPUT, DOUBLE` makes: lines of text, and
    between them records of 4-byte integers and doubles with nothing to mark their end."""
    nodes_of = {1: 8, 2: 6, 3: 4, 4: 20, 5: 15, 6: 10, 11: 2, 12: 3}
    results, ended, name, stored, count = {}, False, None, 0, 0
    with open(path, "rb") as f:
        while line := f.readline():
            mark = line[:5].strip()
            if line.startswith((b"    2C", b"    3C")):
                records = int(line[24:36])
                for _ in range(records if mark == b"3C" else 0):
                    head = struct.unpack("<4i", f.read(16))
                    f.seek(4 * nodes_of[head[1]], 1)
                f.seek(28 * records if mark == b"2C" else 0, 1)
            elif line.startswith(b"  100C"):
                count = int(line[24:36])
                if line[74:75] != b"3":
                    raise ValueError("results that aren't doubles")
            elif mark == b"-4":
                name, components, stored = line[5:13].strip().decode(), int(line[13:18]), 0
            elif mark == b"-5" and name:
                components -= 1
                # A length worked out by whoever reads the file, named but not written.
                stored += line[5:13].strip() != b"ALL"
                if not components:
                    size = 4 + 8 * stored
                    raw = f.read(size * count)
                    if len(raw) < size * count:
                        break
                    results[name] = {n: list(v) for n, *v in struct.iter_unpack(f"<i{stored}d", raw)}
                    name = None
            elif mark == b"9999":
                ended = True
    return results, ended


def asked(deck):
    """What a static deck asks for, in the numbers ccx reads there: each node's place, each
    element's nodes, the modulus and Poisson's ratio, the *CLOADs by node, and what's held, as
    pairs of a node and an axis."""
    nodes, elements, elastic, loads, held, sets, card = {}, [], None, {}, set(), {}, ""
    for line in deck.splitlines():
        fields = [f.strip() for f in line.split(",")]
        if line.startswith("*"):
            card = fields[0].upper()
            name = next((f.split("=")[1].strip() for f in fields if f.upper().startswith("NSET=")), None)
        elif card == "*NODE":
            nodes[int(fields[0])] = tuple(map(float, fields[1:]))
        elif card == "*ELEMENT":
            elements.append([int(f) for f in fields[1:] if f])
        elif card == "*ELASTIC":
            elastic = tuple(map(float, fields))
        elif card == "*NSET":
            sets.setdefault(name, []).extend(int(f) for f in fields if f)
        elif card in ("*BOUNDARY", "*CLOAD"):
            for n in sets.get(fields[0]) or [int(fields[0])]:
                if card == "*CLOAD":
                    loads.setdefault(n, [0.0, 0.0, 0.0])[int(fields[1]) - 1] += float(fields[2])
                else:
                    held.update((n, axis) for axis in range(int(fields[1]) - 1, int(fields[2] or fields[1]) if len(fields) > 2 else int(fields[1])))
    return nodes, elements, elastic, loads, held


def balance(deck, results, more=None):
    """How far a static solve is from holding its loads, from the deck's *CLOADs, the loads by
    node it has besides them (`more`: a pressure's, or a weight's), and what `RF` gave: the
    largest miss at a free degree of freedom, where RF is the load itself, and of the held
    nodes' total against the loads', each over the loads' greatest total; and what the supports
    hold in all, each force without its sign, over the same."""
    _, _, _, given, held = asked(deck)
    forces, none, loads = results["FORC"], [0.0, 0.0, 0.0], {n: list(f) for n, f in (more or {}).items()}
    for n, force in given.items():
        loads[n] = [a + b for a, b in zip(loads.get(n, none), force)]
    total = [sum(f[axis] for f in loads.values()) for axis in range(3)]
    scale = max(sum(abs(f[axis]) for f in loads.values()) for axis in range(3))
    miss = max((abs(f[axis] - loads.get(n, none)[axis]) for n, f in forces.items() for axis in range(3) if (n, axis) not in held), default=0.0)
    pushed = [sum(forces[n][axis] - loads.get(n, none)[axis] for n, a in held if a == axis) for axis in range(3)]
    return {
        "free nodes miss by": miss / scale, "supports miss by": max(abs(p + t) for p, t in zip(pushed, total)) / scale,
        "supports hold": sum(abs(forces[n][axis] - loads.get(n, none)[axis]) for n, axis in held) / scale,
    }


# The most a rounding is of the number it rounds, one part in 2^52.
ROUNDING = 2.0**-52
XYZ = range(3)


def plus(numbers):
    """Their sum, in their order: `sum` rounds otherwise from Python 3.12 on."""
    total = 0.0
    for number in numbers:
        total += number
    return total


def worked(nodes, elements, young, poisson, moves):
    """The force each node's `moves` come to in C3D10s, and the size of what it's a difference
    of, first as the movements bring it and then as the shape does. A rounding of one part in
    2^52 can change the force by 2^-52 of the two sizes together.

    docs/design/simulation.md, 7.3 and 7.4, from the formulas there and nothing of ccx's, so
    that it says what ccx solved and not what ccx says it did.
    """
    lam, mu = young * poisson / ((1 + poisson) * (1 - 2 * poisson)), young / (2 * (1 + poisson))
    near, far = (5 + 3 * math.sqrt(5)) / 20, (5 - math.sqrt(5)) / 20
    corners = [(-1.0, -1.0, -1.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)]
    points = []
    for point in range(4):
        at = [near if corner == point else far for corner in range(4)]
        points.append(
            [[(4 * at[i] - 1) * corners[i][k] for k in XYZ] for i in range(4)]
            + [[4 * (at[i] * corners[j][k] + at[j] * corners[i][k]) for k in XYZ] for i, j in TET_MIDS])
    sizes = lambda rows: [[abs(v) for v in row] for row in rows]
    outer = lambda a, b: [[plus(p[i] * q[j] for p, q in zip(a, b)) for j in XYZ] for i in XYZ]
    times = lambda row, m: [row[0] * m[0][k] + row[1] * m[1][k] + row[2] * m[2][k] for k in XYZ]

    def stress(lam, g):
        all_round = lam * (g[0][0] + g[1][1] + g[2][2])
        return [[(all_round if i == j else 0.0) + mu * (g[i][j] + g[j][i]) for j in XYZ] for i in XYZ]

    forces, moving, shaping = ({n: [0.0, 0.0, 0.0] for n in nodes} for _ in range(3))
    for element in elements:
        if len(element) != 10:
            raise ValueError("an element that isn't a C3D10")
        places, moved = [nodes[n] for n in element], [moves[n] for n in element]
        for slopes in points:
            j = outer(places, slopes)
            minor = [[j[a - 2][b - 2] * j[a - 1][b - 1] - j[a - 2][b - 1] * j[a - 1][b - 2] for b in XYZ] for a in XYZ]
            det = j[0][0] * minor[0][0] + j[0][1] * minor[0][1] + j[0][2] * minor[0][2]
            back = [[minor[b][a] / det for b in XYZ] for a in XYZ]
            by = [times(slope, back) for slope in slopes]
            g = outer(moved, by)
            s = stress(lam, g)
            # The sizes: H(sum |u| |G|); P, how far the Jacobian can be out carried to a gradient,
            # and its trace; H(|g| P); and the stress's own.
            by_size, s_size = sizes(by), sizes(s)
            by_moving = stress(abs(lam), outer(sizes(moved), by_size))
            carried = [times(row, sizes(back)) for row in outer(sizes(places), sizes(slopes))]
            trace = carried[0][0] + carried[1][1] + carried[2][2]
            by_shape = stress(abs(lam), [times(row, carried) for row in sizes(g)])
            for n, slope, size in zip(element, by, by_size):
                force, of_moving, of_strain = times(slope, s), times(size, by_moving), times(size, by_shape)
                of_slope, of_volume = times(times(size, carried), s_size), times(size, s_size)
                for k in XYZ:
                    forces[n][k] += det / 24 * force[k]
                    moving[n][k] += det / 24 * of_moving[k]
                    shaping[n][k] += det / 24 * (of_strain[k] + of_slope[k] + trace * of_volume[k])
    return forces, moving, shaping


def misses(deck, results):
    """How far a static solve in doubles is from what `deck` asked for, its loads all *CLOADs, in
    what rounding is worth in each force (`worked`, and the load's own): the worst of the free
    degrees of freedom, and the worst axis of the supports' total. Roundings that have nothing
    to do with one another add as their squares do, so that total's worth is the root of the sum
    of every node's squared. Each is given twice, from ccx's `RF` and from its movements alone,
    since RF is of whatever ccx solved. Then what's held, whose movements should be 0: a movement
    there is 2^52 of its own roundings. And `rounding`, what the movements' own is worth over all
    that's free, against the load there."""
    if not all(math.isfinite(v) for block in ("DISP", "FORC") for row in results[block].values() for v in row):
        raise ValueError("a result that isn't finite")
    nodes, elements, (young, poisson), loads, held = asked(deck)
    forces, moving, shaping = worked(nodes, elements, young, poisson, results["DISP"])
    none, worst = [0.0, 0.0, 0.0], {}
    worth = {n: [ROUNDING * (moving[n][k] + shaping[n][k] + abs(loads.get(n, none)[k])) for k in XYZ] for n in nodes}
    for name, found in (("RF", results["FORC"]), ("movements", forces)):
        miss = {n: [found[n][k] - loads.get(n, none)[k] for k in XYZ] for n in nodes}
        # 0 where nothing moves and nothing pushes.
        worst["free nodes", name] = max(abs(miss[n][k]) / worth[n][k] if miss[n][k] else 0.0 for n in nodes for k in XYZ if (n, k) not in held)
        worst["supports", name] = max(
            abs(plus(miss[n][k] for n in nodes if (n, k) in held) + plus(f[k] for f in loads.values()))
            / math.sqrt(plus(worth[n][k] ** 2 for n in nodes))
            for k in XYZ)
    worst["held nodes", "movements"] = max(abs(results["DISP"][n][k]) and 1 / ROUNDING for n, k in held)
    free = [[k for k in XYZ if (n, k) not in held] for n in nodes]
    loaded = plus(math.sqrt(plus(loads[n][k] ** 2 for k in on)) for n, on in zip(nodes, free) if n in loads)
    worst["rounding"] = ROUNDING * math.sqrt(plus(moving[n][k] ** 2 for n, on in zip(nodes, free) for k in on)) / loaded
    return worst


def least_jacobian(points):
    """The least of a C3D10's Jacobian determinants at its ten nodes, over what a straight one
    of its corners would have everywhere. CalculiX looks only at four points inside."""
    corners = [(0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)]
    spots = corners + [tuple((corners[i][k] + corners[j][k]) / 2 for k in range(3)) for i, j in TET_MIDS]
    slopes = [(-1, -1, -1), (1, 0, 0), (0, 1, 0), (0, 0, 1)]
    straight = triple(*(sub(p, points[0]) for p in points[1:4]))
    least = math.inf
    for spot in spots:
        at = (1 - sum(spot), *spot)
        by = [[(4 * at[i] - 1) * s for s in slopes[i]] for i in range(4)]
        by += [[4 * (at[i] * slopes[j][k] + at[j] * slopes[i][k]) for k in range(3)] for i, j in TET_MIDS]
        columns = [[sum(d[k] * p[c] for d, p in zip(by, points)) for c in range(3)] for k in range(3)]
        least = min(least, triple(*columns) / abs(straight))
    return least


def number(text):
    """A number as Fortran or C prints one, an exponent past two digits without its E too."""
    text = text.strip()
    try:
        return float(text)
    except ValueError:
        for sign in "+-":
            head, found, tail = text[1:].rpartition(sign)
            if found and head and head[-1].isdigit():
                return float(f"{text[0]}{head}E{sign}{tail}")
        raise


def frd_lines(path):
    """An .frd file's lines but its header's, which hold the date, the time, and the build."""
    with open(path, "rb") as f:
        return [line for line in f if not line.startswith(b"    1U")]


def read_dat(path):
    """A .dat file's rows of numbers, in order."""
    rows = []
    with open(path, errors="replace") as f:
        for line in f:
            try:
                rows.append([number(field) for field in line.split()])
            except (ValueError, IndexError):
                continue
    return [row for row in rows if row]


def rout_records(path):
    """The records of a restart file, as bytes, in `restartwrite.f`'s order."""
    with open(path, "rb") as f:
        data = f.read()
    records, at = [], 0
    while at < len(data):
        whole = b""
        while True:
            # gfortran cuts a record past 2 GiB into parts, all but the last marked negative.
            (size,) = struct.unpack_from("<i", data, at)
            whole += data[at + 4 : at + 4 + abs(size)]
            at += abs(size) + 8
            if size >= 0:
                break
        records.append(whole)
    return records


def read_rout(path):
    """A linear static step's displacements and stresses as CalculiX held them, in full: the
    bytes of `vold` and of `sti` in the restart file."""
    records = rout_records(path)
    # The end of a step's records: vold, sti, eme, ctrl, qaold, output, ttime, irstrt.
    displacements, stresses = records[-8], records[-7]
    if len(stresses) != len(records[-6]) or len(records[-5]) != 480:
        raise ValueError("not a linear static step's restart file")
    return displacements, stresses


def doubles(raw):
    return struct.unpack(f"<{len(raw) // 8}d", raw)
