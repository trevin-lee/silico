"""A preloaded bolted joint in CalculiX against a hand calculation
(docs/study/simulation-bolted-joint.md).

`python3 bolted.py small CCX`: docs/study/bolted-joints.md's six elements, whose answers are
exact. Run it first.
`python3 bolted.py m10 CCX [THREADS [ONLY]]`: that note's joint B, an M10 through two washers and two
plates, meshed; or those of its cases ONLY, a regular expression, finds.
`python3 bolted.py check CCX [THREADS [ONLY]]`: every other joint, or those with ONLY in their
names, against its values by hand. The bolt's force is taken twice in every step, from the
stress in a layer of its shank and from *SECTION PRINT at its cut, and the script fails if one
is missing, 0, or unlike the other.
`python3 bolted.py beams CCX`: a bolt of beam elements, and each way of joining it to a face.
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

from fea import Deck, cross, doubles, environment, frd_lines, norm, num, number, read_frd, rout_records, run, sub, triple

STEEL = 210000.0
SHANK, HOLE = 5.0, 5.5
CORNERS = {"C3D10": 4, "C3D15": 6, "C3D8": 8, "C3D8I": 8, "C3D20R": 8}
# Between which corners an element's midnodes are, in ccx's order.
EDGES = {
    "C3D10": [(0, 1), (1, 2), (2, 0), (0, 3), (1, 3), (2, 3)],
    "C3D15": [(0, 1), (1, 2), (2, 0), (3, 4), (4, 5), (5, 3), (0, 3), (1, 4), (2, 5)],
    "C3D20R": [(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7)],
}
BRICK = [(0, 1, 2, 3), (4, 7, 6, 5), (0, 4, 5, 1), (1, 5, 6, 2), (2, 6, 7, 3), (3, 7, 4, 0)]
SIDES = {
    "C3D10": [(0, 1, 2, 4, 5, 6), (0, 3, 1, 7, 8, 4), (1, 3, 2, 8, 9, 5), (2, 3, 0, 9, 7, 6)],
    "C3D15": [(0, 1, 2), (3, 4, 5), (0, 1, 4, 3), (1, 2, 5, 4), (2, 0, 3, 5)],
    "C3D8": BRICK, "C3D8I": BRICK, "C3D20R": BRICK,
}


class Joint:
    """The joint's mesh, body by body: node numbers are shared inside a body alone, so the
    plates and the bolt meet only through ties or contact."""

    def __init__(self, plate, grip, head, thick, around=4, layers=4, kind="C3D10", cut="wedges", shank=SHANK, hole=HOLE, nut=None, washer=None, bracket=None, counterbore=None, sharp=0, ringed=None, relief=None):
        # Radii: the `plate`'s, the `head`'s, the `nut`'s at the other end (or as the head's),
        # the `shank`'s, and the `hole`'s. `washer`, if any, is (bore, outside, thickness), one
        # under each head and inside the `grip`; the plates share the rest of it evenly.
        # `around` divides a quarter turn. `cut` is how the
        # shank is cut at mid-grip. *PRE-TENSION SECTION parts only the elements with a face on
        # the cut, so every element that touches it from above must have one: bricks do, and of
        # tetrahedra some always touch it by an edge or a corner (`naive`). `wedges` puts one
        # layer of C3D15 over it; `equations` parts the tetrahedra itself and ties them by
        # *EQUATION as the card would.
        # `bracket` (reach, far, line, back) makes both plates rectangles: `reach` to both sides of
        # the axis, `back` behind it, `far` in front, with a row of nodes across them at x = `line`.
        # `counterbore` (radius, left, ring, foot) lets the head down into the plate under it, which
        # has `left` of its thickness below the head and no washer there; a circle of nodes is at
        # `ring`. With `foot`, for a web thin enough to bend over the head, circles of nodes are at
        # the head's edge too, and `sharp` divides that plate's rings there, at its hole, and at the
        # counterbore's foot.
        # `ringed` puts a circle of nodes at that radius of the plates, for a load that starts there.
        # `relief` (radius, depth) cuts the first plate back where it meets the second, from its hole
        # out to that radius, less than the washer's.
        # `sharp` halves the ring of elements beside each edge that bears when a joint pries (the
        # hole's, the head's and nut's, the washers') that many times: what presses there is a
        # ring a few tenths of a millimetre wide.
        self.plate, self.grip, self.head, self.thick, self.kind = plate, grip, head, thick, kind
        self.radius, self.hole, self.nut, self.washer = shank, hole, nut or head, washer
        self.bore, seat, under = (washer[0], washer[1], washer[2]) if washer else (hole, head, 0)
        self.numbers, self.xyz, self.elements, self.bodies = {}, {}, [], []
        self.kinds, self.cuts, self.cut = [], {}, cut if kind == "C3D10" else "bricks"
        self.around, self.layers, self.sharp = around, layers, sharp
        half, split = grip / 2, counterbore[1] if counterbore else grip / 2
        self.split, self.line = split, bracket and bracket[2]
        # Where the plates' outer faces are, and the washers.
        self.outer = (split - (grip - under - split), grip - under) if counterbore else (under, grip - under)
        self.ends = () if not washer else ("nut",) if counterbore else ("head", "nut")
        rows = lambda low, high, n: [low + (high - low) * i / n for i in range(n + 1)]
        heads = max(2, layers // 2)
        whole = rows(-thick, 0, heads)[:-1] + rows(0, grip, 2 * layers) + rows(grip, grip + thick, heads)[1:]
        core = self.core(around)
        size = shank * math.pi / 2 / around
        if self.cut == "wedges":
            # First, so the tetrahedra on both sides cut the faces they share as it does.
            at = whole.index(half)
            self.stack("bolt", core, whole[at : at + 2], "C3D15")
        self.stack("bolt", core, whole, skip=half if self.cut == "wedges" else None)
        for out, low in ((head, -thick), (self.nut, grip)):
            collar = self.ring([shank, self.bore, *self.edged(self.grade(self.bore, out, size), out)[1:]], around)
            self.stack("bolt", collar, rows(low, low + thick, heads))
        radii = self.edged(self.grade(hole, seat, size), hole, seat)
        if relief:
            radii = self.edged(self.grade(hole, relief[0], size), hole, relief[0]) + self.edged(self.grade(relief[0], seat, size), relief[0], seat)[1:]
        if bracket:
            wall = self.ring(radii, around) + self.square(seat, *bracket, around, size)
        elif plate > seat:
            to = [seat, *([ringed] if ringed else []), plate]
            wall = self.ring(radii + [r for a, b in zip(to, to[1:]) for r in self.grade(a, b, size)[1:]], around)
        else:
            wall = self.ring(radii, around)
        if counterbore:
            deep, _, ring, foot = counterbore
            wall = self.ring(radii + self.grade(seat, ring, size)[1:] + self.grade(ring, plate, size)[1:], around)
            past, web = self.grade(deep, ring, size), self.grade(hole, deep, size)
            if foot:
                past = self.edged(past, deep)
                web = self.edged(self.grade(hole, head, size), hole, head) + self.edged(self.grade(head, deep, size), head, deep)[1:]
            wide = self.ring(past + self.grade(ring, plate, size)[1:], around)
            wall_low = self.ring(web, around) + wide
            self.stack("lower", wide, rows(self.outer[0], 0, layers))
            self.stack("lower", wall_low, rows(0, split, layers))
            self.stack("upper", wall, rows(split, grip - under, layers))
        else:
            deep = half - relief[1] if relief else half
            self.stack("lower", wall, rows(under, deep, layers))
            if relief:
                left = [cell for cell in wall if min(math.hypot(*p) for p in cell) > relief[0] - 1e-9]
                self.stack("lower", left, rows(deep, half, 2))
            self.stack("upper", wall, rows(half, grip - under, layers))
        for body, out, low in (("washer", head, 0), ("nut washer", self.nut, grip - under)):
            if body.split()[0].replace("washer", "head") in self.ends:
                disc = self.edged(self.grade(self.bore, out, size), self.bore, out) + self.edged(self.grade(out, seat, size), seat)[1:]
                self.stack(body, self.ring(disc, around), rows(low, low + under, 2))
        self.finish()

    def contacts(self):
        """Where two bodies meet, from the head to the nut: the slave surface's name and faces,
        then the master's."""
        grip, under, out = self.grip, self.washer[2] if self.washer else 0, self.washer[1] if self.washer else min(self.head, self.plate)
        found = [("LOWA", self.faces("lower", 0 if "head" not in self.ends else under, True, high=self.head if self.ends == ("nut",) else out), "HEADA", self.faces("bolt", 0, False, self.bore))]
        found.append(("UPA", self.faces("upper", self.split, True), "LOWB", self.faces("lower", self.split, False)))
        found.append(("UPB", self.faces("upper", grip - under, False, high=out), "HEADB", self.faces("bolt", grip, True, self.bore)))
        if self.washer:
            low, high = found[0], found[2]
            found[2] = (*high[:2], "NUTWASHA", self.faces("nut washer", grip - under, True))
            if "head" in self.ends:
                found[0] = (*low[:2], "WASHB", self.faces("washer", under, False))
                found.insert(0, ("WASHA", self.faces("washer", 0, True, high=self.head), *low[2:]))
            found.append(("NUTWASHB", self.faces("nut washer", grip, False, high=self.nut), *high[2:]))
        return found

    @staticmethod
    def grade(low, high, size):
        """Radii from `low` to `high`, in steps growing with the arc they make."""
        n = max(1, round(math.log(high / low) / math.log(1 + size / SHANK)))
        return [low * (high / low) ** (i / n) for i in range(n + 1)]

    def edged(self, radii, *edges):
        """`radii` with the step beside each of `edges`, their first or last, halved toward it."""
        more = []
        for edge in edges:
            step = radii[1] - radii[0] if edge == radii[0] else radii[-2] - radii[-1]
            more += [edge + step / 2**i for i in range(1, self.sharp + 1)]
        # One step between two such edges has one middle.
        found = sorted([*radii, *more])
        return [found[0], *(q for p, q in zip(found, found[1:]) if q - p > 1e-6)]

    def core(self, around):
        """The shank's section: a square inside a ring, each cell as four points."""
        n, m = around, max(2, around // 2)
        a = 0.45 * self.radius
        square = lambda i, j: (a * (2 * i / n - 1), a * (2 * j / n - 1))
        cells = [[square(i, j), square(i + 1, j), square(i + 1, j + 1), square(i, j + 1)] for i in range(n) for j in range(n)]
        rim = [(i, 0) for i in range(n)] + [(n, j) for j in range(n)] + [(n - i, n) for i in range(n)] + [(0, n - j) for j in range(n)]
        for at in range(4 * n):
            pair = []
            for k in (at, (at + 1) % (4 * n)):
                inner, angle = square(*rim[k]), (k / n - 1.5) * math.pi / 2
                outer = (self.radius * math.cos(angle), self.radius * math.sin(angle))
                pair.append([tuple(p + (q - p) * s / m for p, q in zip(inner, outer)) for s in range(m + 1)])
            cells += [[pair[0][s], pair[0][s + 1], pair[1][s + 1], pair[1][s]] for s in range(m)]
        return cells

    def ring(self, radii, around):
        spot = lambda r, k: (r * math.cos((k / around - 1.5) * math.pi / 2), r * math.sin((k / around - 1.5) * math.pi / 2))
        return [
            [spot(p, k), spot(q, k), spot(q, (k + 1) % (4 * around)), spot(p, (k + 1) % (4 * around))]
            for p, q in zip(radii, radii[1:]) for k in range(4 * around)
        ]

    def square(self, seat, reach, far, line, back, around, size):
        """From the circle `seat` out to a square `reach` each way, then on in x to `far`, and to
        `back` behind."""
        turns = [(k / around - 1.5) * math.pi / 2 for k in range(4 * around)]
        n = max(2, len(self.grade(seat, reach, size)) - 1)
        rim = lambda t: (reach * math.cos(t) / max(abs(math.cos(t)), abs(math.sin(t))), reach * math.sin(t) / max(abs(math.cos(t)), abs(math.sin(t))))
        spot = lambda i, k: tuple(p + (q - p) * i / n for p, q in zip((seat * math.cos(turns[k]), seat * math.sin(turns[k])), rim(turns[k])))
        cells = [[spot(i, k), spot(i + 1, k), spot(i + 1, (k + 1) % len(turns)), spot(i, (k + 1) % len(turns))] for i in range(n) for k in range(len(turns))]
        # The square's side in front is a quarter of its rim, from the corner at -45 degrees.
        side = [rim(turns[k])[1] for k in range(around, 2 * around + 1)]
        ends = [reach, line, far] if line > reach + 1e-9 else [reach, far]
        columns = [reach]
        for a, b in zip(ends, ends[1:]):
            steps = max(2, round((b - a) / (reach / 4)))
            columns += [a + (b - a) * i / steps for i in range(1, steps + 1)]
        steps = round((back - reach) / (reach / 4))
        behind = [-back + (back - reach) * i / steps for i in range(steps + 1)] if steps else []
        spans = [*zip(columns, columns[1:]), *zip(behind, behind[1:])]
        return cells + [[(a, p), (b, p), (b, q), (a, q)] for a, b in spans for p, q in zip(side, side[1:])]

    def across(self, body, height, total, line):
        """`total` as an even line load across a face of `body` at x = `line`: the forces on its nodes."""
        used = {n for of, element in zip(self.bodies, self.elements) if of == body for n in element}
        on = sorted((self.xyz[n][1], n) for n in used if abs(self.xyz[n][2] - height) < 1e-6 and abs(self.xyz[n][0] - line) < 1e-6)
        step, parts = (1, (0.5, 0.5)) if self.kind == "C3D8I" else (2, (1 / 6, 4 / 6, 1 / 6))
        forces, wide = {}, on[-1][0] - on[0][0]
        for at in range(0, len(on) - 1, step):
            piece = on[at : at + step + 1]
            for (_, n), part in zip(piece, parts):
                forces[n] = forces.get(n, 0.0) + total * part * (piece[-1][0] - piece[0][0]) / wide
        return forces

    def number(self, body, point):
        key = (body, *(round(c, 7) + 0.0 for c in point))
        if key not in self.numbers:
            self.numbers[key] = len(self.numbers) + 1
            self.xyz[self.numbers[key]] = point
        return self.numbers[key]

    def halves(self, quad):
        """A brick's face as two triangles, cut from its least node or as it was cut before."""
        key = frozenset(quad)
        turn = quad.index(self.cuts.get(key, min(quad)))
        q = quad[turn:] + quad[:turn]
        return (q[0], q[1], q[2]), (q[0], q[2], q[3])

    def stack(self, body, cells, heights, kind=None, skip=None):
        kind = kind or self.kind

        def add(element):
            self.elements.append(element)
            self.bodies.append(body)
            self.kinds.append(kind)

        for low, high in zip(heights, heights[1:]):
            if low == skip:
                continue
            for cell in cells:
                hexa = [self.number(body, (*p, low)) for p in cell] + [self.number(body, (*p, high)) for p in cell]
                if kind == "C3D15":
                    from_ = hexa.index(min(hexa[:4]))
                    self.cuts[frozenset(hexa[:4])] = hexa[from_]
                    self.cuts[frozenset(hexa[4:])] = hexa[from_ + 4]
                    up = dict(zip(hexa[:4], hexa[4:]))
                    for tri in self.halves(hexa[:4]):
                        add([*tri, *(up[n] for n in tri)])
                elif kind == "C3D10":
                    # Twelve tetrahedra about the cell's middle.
                    middle = self.number(body, tuple(sum(self.xyz[n][c] for n in hexa) / 8 for c in range(3)))
                    for face in ((0, 1, 2, 3), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)):
                        for tri in self.halves([hexa[c] for c in face]):
                            add([*tri, middle])
                else:
                    add(hexa)

    def finish(self):
        mids, rounds = {}, (self.radius, self.hole, self.bore, self.head, self.nut, self.plate, *(self.washer or ())[:2])
        for kind, element in zip(self.kinds, self.elements):
            if kind == "C3D10":
                p = [self.xyz[n] for n in element]
                if triple(sub(p[1], p[0]), sub(p[2], p[0]), sub(p[3], p[0])) < 0:
                    element[1], element[2] = element[2], element[1]
            for i, j in EDGES.get(kind, ()):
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
        self.pairs = {}
        if self.cut == "equations":
            half = self.grip / 2
            for number, (body, element) in enumerate(zip(self.bodies, self.elements)):
                if body == "bolt" and self.middle(number) > half:
                    for at, n in enumerate(element):
                        if abs(self.xyz[n][2] - half) < 1e-6:
                            if n not in self.pairs:
                                self.pairs[n] = len(self.xyz) + 1
                                self.xyz[self.pairs[n]] = self.xyz[n]
                            element[at] = self.pairs[n]

    def middle(self, at):
        corners = self.elements[at][: CORNERS[self.kinds[at]]]
        return sum(self.xyz[n][2] for n in corners) / len(corners)

    def shank(self):
        """The elements of one layer of the shank between the cut and the upper head, and the
        layer's height: the stress in them gives the bolt's force."""
        step = self.grip / 2 / self.layers
        low = self.grip / 2 + step * (self.layers // 2)
        inside = lambda at: self.bodies[at] == "bolt" and low < self.middle(at) < low + step
        return [at + 1 for at in range(len(self.elements)) if inside(at)], step

    def faces(self, body, height, above, low=0.0, high=math.inf):
        """The element faces of `body` flat at `height`, of elements over it (`above`) or
        under it, whose middles are from `low` to `high` off the axis: element, face number,
        and corner nodes, a tetrahedron's midnodes after them."""
        found = []
        for at, (of, kind, element) in enumerate(zip(self.bodies, self.kinds, self.elements)):
            if of != body or (self.middle(at) > height) != above:
                continue
            for face, side in enumerate(SIDES[kind], 1):
                corners = 3 if len(side) in (3, 6) else 4
                on = [element[c] for c in side]
                if all(abs(self.xyz[n][2] - height) < 1e-6 for n in on[:corners]):
                    x, y = (sum(self.xyz[n][c] for n in on[:corners]) / corners for c in range(2))
                    if low <= math.hypot(x, y) <= high:
                        found.append((at + 1, face, on))
        return found

    def spread(self, faces, total):
        """`total` as even traction over flat faces: the forces on their nodes."""
        forces, area = {}, 0.0
        for _, _, on in faces:
            if len(on) == 6:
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


def loaded(joint, load_to):
    """The faces the service load pulls on, up and down: from one radius to another of the
    plates' outer faces, or of the washers' the part round the heads (`washers`) or the part
    under them (`under`), or the heads' own outer faces (`heads`)."""
    grip = joint.grip
    if load_to == "heads":
        return joint.faces("bolt", grip + joint.thick, False), joint.faces("bolt", -joint.thick, True)
    if load_to == "washers":
        return joint.faces("nut washer", grip, False, joint.nut), joint.faces("washer", 0, True, joint.head)
    if load_to == "under":
        return joint.faces("nut washer", grip, False, high=joint.nut), joint.faces("washer", 0, True, high=joint.head)
    return joint.faces("upper", joint.outer[1], False, *load_to), joint.faces("lower", joint.outer[0], True, *load_to)


def pulls_on(joint, load_to, total):
    """The service load's forces on the nodes of its two sides, up and down; `across`, on the
    line a bracket's mesh has for it; `couple`, there and as much the other way 20 nearer."""
    sides = ("upper", joint.outer[1]), ("lower", joint.outer[0])
    if load_to == "across":
        return tuple(joint.across(*side, total, joint.line) for side in sides)
    if load_to == "couple":
        return tuple({**joint.across(*side, total, joint.line), **joint.across(*side, -total, joint.line - 20)} for side in sides)
    return tuple(joint.spread(faces, total) for faces in loaded(joint, load_to))


def deck(joint, preload, services, meets, stiff_heads, guided, load_to, slope=50 * STEEL, mu=0.2, keep=False, step="1., 1.", tight=None, plates=None, look=False):
    """The joint's deck. `meets` is `tied` (by *TIE), `SURFACE TO SURFACE` or `NODE TO
    SURFACE` (contact with friction), or `welded` contact (`TIED` contact springs). `load_to` is
    where the service load comes in, as `loaded` has it. `tight` is how far the forces and the
    movement may be from settled, where ccx's own test is 0.005 and 0.01. `plates` is the plates'
    E, if it isn't the bolt's. `look` writes the contact pressures to the results file."""
    grip = joint.grip
    d = Deck()
    d.add("*NODE, NSET=NALL", *(f"{n}, {num(x)}, {num(y)}, {num(z)}" for n, (x, y, z) in joint.xyz.items()))
    hold = len(joint.xyz) + 1
    d.add(f"{hold}, 0, 0, {num(grip / 2)}")
    part = lambda at, body: "HEADS" if body == "bolt" and not 0 < joint.middle(at) < grip else "PLATES" if plates and body in ("lower", "upper") else "SOFT"
    for name in ("SOFT", "HEADS", *(["PLATES"] if plates else [])):
        for kind in sorted(set(joint.kinds)):
            d.add(f"*ELEMENT, TYPE={kind}, ELSET={name}")
            for at, (body, of, e) in enumerate(zip(joint.bodies, joint.kinds, joint.elements)):
                if of == kind and part(at, body) == name:
                    fields = [str(n) for n in (at + 1, *e)]
                    d.add(*(", ".join(fields[k : k + 12]) + ("," if k + 12 < len(fields) else "") for k in range(0, len(fields), 12)))
    d.add("*ELSET, ELSET=LAYER", *(f"{e}," for e in joint.shank()[0]))
    d.add("*NSET, NSET=HOLD", f"{hold},")
    d.add("*MATERIAL, NAME=STEEL", "*ELASTIC", f"{num(STEEL)}, 0.3", "*MATERIAL, NAME=STIFF", "*ELASTIC", f"{num(STEEL * (100 if stiff_heads else 1))}, 0.3")
    d.add("*SOLID SECTION, ELSET=SOFT, MATERIAL=STEEL", "*SOLID SECTION, ELSET=HEADS, MATERIAL=STIFF")
    if plates:
        d.add("*MATERIAL, NAME=PLATE", "*ELASTIC", f"{num(plates)}, 0.3", "*SOLID SECTION, ELSET=PLATES, MATERIAL=PLATE")

    def surface(name, faces):
        d.add(f"*SURFACE, NAME={name}, TYPE=ELEMENT", *(f"{e}, S{f}" for e, f, _ in faces))

    surface("CUT", joint.faces("bolt", grip / 2, True))
    meet = joint.contacts()
    for name, faces in sorted({**{m[2]: m[3] for m in meet}, **{m[0]: m[1] for m in meet}}.items()):
        surface(name, faces)
    if joint.cut == "equations":
        # As the card has it: the hold node's movement is how far the cut's sides overlap.
        for low, high in joint.pairs.items():
            d.add("*EQUATION", "2", f"{high}, 1, 1., {low}, 1, -1.", "*EQUATION", "2", f"{high}, 2, 1., {low}, 2, -1.")
            d.add("*EQUATION", "3", f"{high}, 3, 1., {low}, 3, -1., {hold}, 1, 1.")
    else:
        d.add(f"*PRE-TENSION SECTION, SURFACE=CUT, NODE={hold}")
    pairs = [(slave, master) for slave, _, master, _ in meet]
    if meets == "tied":
        for at, (slave, master) in enumerate(pairs):
            d.add(f"*TIE, NAME=T{at}, POSITION TOLERANCE=0.01", f"{slave}, {master}")
    else:
        d.add("*SURFACE INTERACTION, NAME=DRY")
        if meets == "welded":
            d.add("*SURFACE BEHAVIOR, PRESSURE-OVERCLOSURE=TIED", num(slope))
        else:
            d.add("*SURFACE BEHAVIOR, PRESSURE-OVERCLOSURE=LINEAR", f"{num(slope)}, 1., 0.001" if meets.startswith("NODE") else num(slope))
        if mu:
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
        held = [("lower", joint.plate, joint.outer[0]), ("upper", joint.plate, joint.outer[1])]
        held += [("washer", joint.washer[1], 0)] if "head" in joint.ends else []
        held += [("nut washer", joint.washer[1], grip)] if joint.washer else []
        for body, r, z in held:
            p, q = (joint.nearest(body, (s * r * math.cos(0.7853981634), s * r * math.sin(0.7853981634), z)) for s in (1, -1))
            d.add(f"{p}, 1, 2", f"{q}, {2 if abs(joint.xyz[q][0]) >= abs(joint.xyz[q][1]) - 1e-6 else 1}")
    prints = [
        "*NODE PRINT, NSET=HOLD", "U", "*NODE PRINT, NSET=HOLD", "RF",
        "*SECTION PRINT, SURFACE=CUT, NAME=BOLT", "SOF", "*EL PRINT, ELSET=LAYER", "S",
    ]
    if meets != "tied":
        for slave, master in pairs:
            prints += [f"*CONTACT PRINT, SLAVE={slave}, MASTER={master}", "CF"]
    files = ["*NODE FILE", "U", "*EL FILE", "S"]
    if look and meets != "tied":
        files += ["*CONTACT FILE", "CDIS, CSTR"]
    static = ["*STATIC", step] if meets != "tied" else ["*STATIC"]
    if tight:
        d.add("*CONTROLS, PARAMETERS=FIELD", f"{num(tight)}, {num(tight)}, , , {num(tight)}")
    d.add("*STEP, INC=200", *(["*RESTART, WRITE, OVERLAY"] if keep else []), *static, "*CLOAD", f"{hold}, 1, {num(preload)}", *prints, *files, "*END STEP")
    for at, service in enumerate(services):
        d.add("*STEP, INC=200", *static)
        if at == 0:
            d.add("*BOUNDARY, FIXED", f"{hold}, 1, 1")
        d.add("*CLOAD, OP=NEW")
        up, down = pulls_on(joint, load_to, service)
        pull = [*up.items(), *((n, -f) for n, f in down.items())]
        d.add(*(f"{n}, 3, {num(f)}" for n, f in pull), "*END STEP")
    return d.text()


def pressed(rows):
    """A contact's normal force from its *CONTACT PRINT, + pressing. Where nothing touches,
    ccx prints a total force of 0 but a normal force of NaN."""
    return -rows[-1][1] if math.isfinite(rows[-1][1]) else norm(rows[0][:3])


def told(ran):
    """What each step ended with, from the .dat file's last block for each time: the hold
    node's movement and RF, the pull on the cut by *SECTION PRINT, each contact's normal
    force (+ pressing), and the stresses in the shank's layer."""
    with open(ran.path(".dat"), errors="replace") as f:
        text = f.read()
    steps, kinds = {}, "displacements|forces|statistics|stresses"
    for title, about, body in re.findall(rf"^ ({kinds})([^\n]*and time +[-+.\dE]+)\n(.*?)(?=^ (?:{kinds})|\Z)", text, re.M | re.S):
        rows = [[float(x) for x in line.split()] for line in body.splitlines() if re.fullmatch(r"[-+\s\d.EINFinfNa]+", line) and line.strip()]
        entry = steps.setdefault(round(float(about.split()[-1]), 6), {})
        if not rows:
            continue
        if title == "stresses":
            entry["layer"] = rows
        elif "surface set" in about:
            entry["cut"] = rows[-1][1]
        elif "slave set" in about:
            entry[about.split("slave set")[1].split(",")[0].strip()] = pressed(rows)
        else:
            entry[title] = rows[0][1]
    return steps


def shape(kind, x, y, z):
    """An element's shape functions at a point of it."""
    if kind == "C3D10":
        a = 1 - x - y - z
        c = (a, x, y, z)
        return [t * (2 * t - 1) for t in c] + [4 * c[i] * c[j] for i, j in EDGES[kind]]
    at = [(-1, -1), (1, -1), (1, 1), (-1, 1)]
    corners = [(i, j, k) for k in (-1, 1) for i, j in at]
    if kind != "C3D20R":
        return [(1 + i * x) * (1 + j * y) * (1 + k * z) / 8 for i, j, k in corners]
    values = [(1 + i * x) * (1 + j * y) * (1 + k * z) * (i * x + j * y + k * z - 2) / 8 for i, j, k in corners]
    for p, q in EDGES[kind]:
        i, j, k = ((s + t) / 2 for s, t in zip(corners[p], corners[q]))
        values.append((1 - x * x if i == 0 else 1 + i * x) * (1 - y * y if j == 0 else 1 + j * y) * (1 - z * z if k == 0 else 1 + k * z) / 4)
    return values


def pull_in(joint, rows):
    """The bolt's force from the axial stress at the integration points of one layer of its
    shank, and its bending moment about y: the integrals over the layer of the stress and of the
    stress by x, over its height. A solve in balance makes both exact, whatever the mesh, since
    nothing loads the shank there, across it either while there's no friction."""
    elements, height = joint.shank()
    seen, total, bent = set(), 0.0, 0.0
    near, far, g = 0.138196601125011, 0.585410196624968, 1 / math.sqrt(3)
    for number, point, _, _, axial, *_ in rows:
        number, point = int(number), int(point)
        kind, nodes = joint.kinds[number - 1], joint.elements[number - 1]
        if kind == "C3D10":
            spot, weight = [near] * 3, 1 / 24
            if point > 1:
                spot[point - 2] = far
        else:
            spot, weight = [g if (point - 1) >> axis & 1 else -g for axis in range(3)], 1.0
        h, columns = 0.01, []
        for axis in range(3):
            # A central difference of a quadratic is its derivative.
            sides = [shape(kind, *(s + sign * h * (axis == k) for k, s in enumerate(spot))) for sign in (1, -1)]
            columns.append([sum((p - q) * joint.xyz[n][c] for p, q, n in zip(*sides, nodes)) / (2 * h) for c in range(3)])
        pull = axial * weight * triple(*columns)
        total += pull
        bent += pull * sum(p * joint.xyz[n][0] for p, n in zip(shape(kind, *spot), nodes))
        seen.add(number)
    if seen != set(elements):
        raise ValueError(f"stresses for {len(seen)} of the shank layer's {len(elements)} elements")
    return total / height, bent / height


def parted(ran, joint):
    """How the cut's two sides ended: how far each node's twin moved from it along the bolt,
    least and greatest (+ apart), and the most any pair moved sideways of each other."""
    moved = read_frd(ran.path(".frd"))[0]["DISP"]
    pairs = joint.pairs
    if not pairs:
        low = {tuple(round(c, 4) for c in joint.xyz[n]): n for at, e in enumerate(joint.elements) if joint.bodies[at] == "bolt" and joint.middle(at) < joint.grip / 2 for n in e}
        pairs = {}
        with open(ran.path(".frd"), errors="replace") as f:
            for line in f:
                if line.startswith(" -3"):
                    break
                if line.startswith(" -1") and int(line[3:13]) > len(joint.xyz) + 1:
                    twin = low.get(tuple(round(float(line[at : at + 12]), 4) for at in (13, 25, 37)))
                    if twin:
                        pairs[twin] = int(line[3:13])
    gaps = [[p - q for p, q in zip(moved[high], moved[low])] for low, high in pairs.items() if low in moved and high in moved]
    if not gaps:
        return None
    along = [g[2] for g in gaps]
    return {"pairs": len(gaps), "apart, least": min(along), "apart, greatest": max(along), "sideways": max(math.hypot(*g[:2]) for g in gaps)}


def seen(ran, joint, load_to):
    """By step, from the results file: how far apart the loaded faces have moved, weighted as
    the load is; and, where the contact's pressures were written, from and to what radius each
    pair still presses, more than a hundredth of its most."""
    sides = pulls_on(joint, load_to, 1.0)
    slaves = {slave: sorted({n for _, _, on in faces for n in on}) for slave, faces, *_ in joint.contacts()}
    steps, step, block = {}, None, None
    with open(ran.path(".frd"), errors="replace") as f:
        for line in f:
            if line.startswith("    1PSTEP"):
                step = int(line.split()[3])
            elif line.startswith(" -4") and step:
                block = steps.setdefault(step, {})[line[5:13].strip()] = {}
            elif line.startswith(" -3"):
                block = None
            elif line.startswith(" -1") and block is not None and int(line[3:13]) <= len(joint.xyz):
                block[int(line[3:13])] = [number(line[at : at + 12]) for at in range(13, len(line.rstrip()), 12)]
    out = {}
    for step, got in steps.items():
        up, down = (sum(w * got["DISP"][n][2] for n, w in side.items()) for side in sides)
        out[step] = {"loaded faces apart": up - down}
        if "CONTACT" in got:
            out[step]["presses"] = {}
            for slave, nodes in slaves.items():
                by = {n: got["CONTACT"][n][3] for n in nodes if n in got["CONTACT"]}
                most = max(by.values(), default=0)
                at = [math.hypot(*joint.xyz[n][:2]) for n, p in by.items() if p > 0.01 * most > 0]
                out[step]["presses"][slave] = [round(min(at), 2), round(max(at), 2)] if at else None
                if joint.line and slave == "UPA" and at:
                    x = [joint.xyz[n][0] for n, p in by.items() if p > 0.01 * most]
                    out[step]["plates press from x"] = [round(min(x), 2), round(max(x), 2)]
    return out


def iterations(ran):
    """Increments, attempts, and iterations, from the .sta file."""
    rows = []
    try:
        with open(ran.path(".sta")) as f:
            for line in f:
                if re.match(r"\s*\d+\s+\d+\s+\d+U?\s+\d+\s", line):
                    rows.append(line.split())
    except OSError:
        return None
    lost = sum(r[2].endswith("U") for r in rows)
    return {"increments": len(rows) - lost, "iterations": sum(int(r[3]) for r in rows), "cut back": lost}


def solve(ccx, name, joint, preload, services, share=None, between=None, foreseen=None, threads=1, timeout=1500, sound=True, **how):
    """Solves a joint and prints what came of it. `wrong` in the row lists what can't stand:
    a step or a force missing or 0, the bolt's force unlike itself taken two ways, the preload
    unlike what was asked for, or the bolt's share of the first load outside `between`. `sound` says
    the solve is meant to end well."""
    text = deck(joint, preload, services, **how)
    ran = run(ccx, text, threads=threads, timeout=timeout)
    row = {
        "joint": name, "nodes": len(joint.xyz), "threads": threads, "ended": ran.ended(), "finished": ran.finished(),
        "seconds": round(ran.seconds, 1), "peak MB": round(ran.peak / 1e6), "steps asked": 1 + len(services), "solver work": iterations(ran),
        "errors": [line.strip() for line in ran.said.splitlines() if "*ERROR" in line][:3],
        "warnings": sorted({line.strip() for line in ran.said.splitlines() if "*WARNING" in line})[:4],
    }
    wrong, rows, first = [], [], None
    try:
        whole = {round(t): v for t, v in told(ran).items() if abs(t - round(t)) < 1e-6}
        if len(whole) != 1 + len(services):
            wrong.append(f"{len(whole)} steps of {1 + len(services)}")
        for step, got in sorted(whole.items()):
            service = 0 if step == 1 else services[step - 2]
            (bolt, bent), cut = pull_in(joint, got["layer"]), got.get("cut")
            entry = {
                "service": service, "bolt, from the shank": round(bolt, 2), "bolt, *SECTION PRINT": cut and round(cut, 2),
                "RF on the hold node": got.get("forces"), "hold node moved": got.get("displacements"),
                "clamps": {slave: round(got[slave], 2) for slave, *_ in joint.contacts() if slave in got},
            }
            if joint.line and service:
                # On one plate, with nothing across it: the load up, the screw down where its pull
                # and its bending put it, and the other plate up at the heel.
                turn = service * sum(f * joint.xyz[n][0] for n, f in pulls_on(joint, how["load_to"], 1.0)[0].items())
                press = entry["clamps"].get("UPA")
                entry["screw bent, N mm"], entry["its pull off its axis"] = round(bent), round(bent / bolt, 3)
                entry["heel at x"] = round((bent - turn) / press, 2) if press else None
            first = bolt if first is None else first
            if service:
                entry["share"] = round((bolt - first) / service, 5)
                if between and step == 2 and not between[0] <= entry["share"] <= between[1]:
                    wrong.append(f"step {step}: the bolt takes {entry['share']} of the load, not {between[0]} to {between[1]}")
            if service and foreseen:
                entry["bolt by another model"] = foreseen[step - 2]
                if abs(bolt - foreseen[step - 2]) > 0.02 * service:
                    wrong.append(f"step {step}: the bolt holds {bolt:.0f}, not {foreseen[step - 2]:.0f} within 0.02 of the load")
            if not bolt or not cut:
                wrong.append(f"step {step}: a bolt force missing or 0")
            elif abs(bolt - cut) > 0.03 * abs(bolt):
                wrong.append(f"step {step}: the bolt's force is {bolt:.1f} or {cut:.1f}")
            if step == 1 and abs(bolt - preload) > 0.001 * preload:
                wrong.append(f"preloaded to {bolt:.1f}, not {preload}")
            if share is not None and step > 1:
                apart = preload / (1 - share)
                # Tied plates never part.
                together = service < apart or how["meets"] in ("tied", "welded")
                entry["bolt by hand"] = round(preload + share * service if together else service, 1)
                entry["clamp by hand"] = round(preload - (1 - share) * service if together else 0, 1)
            rows.append(entry)
        row["cut"] = parted(ran, joint)
        for step, more in seen(ran, joint, how["load_to"]).items() if how.get("look") else ():
            rows[step - 1].update(more)
        if how.get("look") and services:
            # By reciprocity: while nothing opens, the bolt takes of a load what the loaded faces
            # came together by at preload, over what the bolt was stretched.
            row["share by the preload step"] = round(-rows[0]["loaded faces apart"] / rows[0]["hold node moved"], 5)
    except (OSError, KeyError, ValueError, IndexError) as error:
        wrong.append(f"unreadable: {type(error).__name__} {error}")
    row.update(steps=rows, wrong=wrong if sound else None, **({} if sound else {"not meant to end well": wrong}))
    print(json.dumps(row), flush=True)
    if not ran.finished():
        print(json.dumps({"joint": name, "last said": ran.said.strip().splitlines()[-14:], "files": ran.files()}), flush=True)
    shutil.rmtree(ran.directory)
    return not (sound and wrong)


# Areas of the shank, and of the plates under a head as wide as they are.
BOLT, WASHER = math.pi * SHANK**2, math.pi * (10.0**2 - HOLE**2)
# Between heads a hundred times as stiff, over the same length of the same steel.
SHARE = BOLT / (BOLT + WASHER)


def collars(around=4, layers=4, kind="C3D10", cut="wedges"):
    """Plates no wider than the head: squeezed evenly, their stiffness known exactly."""
    return Joint(plate=10.0, grip=24.0, head=10.0, thick=8.0, around=around, layers=layers, kind=kind, cut=cut)


def plates(around=4, layers=4, kind="C3D10"):
    """Plates 60 across under a head 17 across, pulled apart at their rims, all one steel."""
    return Joint(plate=30.0, grip=24.0, head=8.5, thick=8.0, around=around, layers=layers, kind=kind)


def check(ccx, threads, only=""):
    """Every joint whose name has `only` in it."""
    preload = 20000.0
    parted = preload / (1 - SHARE)
    pulls = [round(parted * part, 3) for part in (0.25, 0.5, 0.75, 0.95, 1.05, 1.25)]
    print(json.dumps({"share by hand": SHARE, "parts by hand at": parted, "preload stretch by hand": preload * 24 / STEEL * (1 / BOLT + 1 / WASHER)}))
    contact, good = "SURFACE TO SURFACE", True
    one = lambda name, *rest, **how: only not in name or solve(ccx, name, *rest, **how)
    joint = collars()
    base = dict(share=SHARE, threads=threads, stiff_heads=True, load_to=(HOLE, 10.0))
    for name, how in (
        ("tied", dict(meets="tied", guided=False)),
        ("tied, plates guided", dict(meets="tied", guided=True)),
        ("welded contact", dict(meets="welded", guided=False)),
        ("contact", dict(meets=contact, guided=True)),
        ("contact, tight", dict(meets=contact, guided=True, tight=1e-6)),
        ("contact, plates free", dict(meets=contact, guided=False)),
        ("contact, slope 5 E", dict(meets=contact, guided=True, slope=5 * STEEL)),
        ("contact, slope 500 E", dict(meets=contact, guided=True, slope=500 * STEEL)),
        ("contact, slope 50000 E", dict(meets=contact, guided=True, slope=50000 * STEEL)),
        ("contact, a tenth of the step first", dict(meets=contact, guided=True, step="0.1, 1.")),
        ("contact, plates free, no friction to hold them", dict(meets=contact, guided=False, mu=1e-6)),
        ("node to surface", dict(meets="NODE TO SURFACE", guided=True)),
    ):
        good &= one(f"collars: {name}", joint, preload, pulls, **{**base, **how})
    for cut, name in (("equations", "cut by *EQUATION"), ("naive", "cut through tetrahedra")):
        for how in (dict(meets="tied", guided=False), dict(meets=contact, guided=True)):
            good &= one(f"collars, {name}: {how['meets']}", collars(cut=cut), preload, pulls, **{**base, **how}, sound=cut != "naive")
    # Next to no preload, then both plates pulled off.
    one("collars: pulled with no preload", joint, 1.0, [30000.0], **{**base, "meets": contact, "guided": False}, sound=False)
    for kind in ("C3D8I", "C3D20R"):
        for how in (dict(meets="tied", guided=False), dict(meets=contact, guided=True)):
            good &= one(f"collars {kind}: {how['meets']}", collars(kind=kind), preload, pulls, **{**base, **how})
        good &= one(f"collars {kind}: contact, tight", collars(kind=kind), preload, pulls, **{**base, "meets": contact, "guided": True, "tight": 1e-6})
    wide = dict(threads=threads, stiff_heads=False, load_to=(17.0, 30.0))
    for name, how in (
        ("tied", dict(meets="tied", guided=False)),
        ("contact", dict(meets=contact, guided=True)),
        ("contact, plates free", dict(meets=contact, guided=False)),
    ):
        good &= one(f"plates: {name}", plates(), preload, [5000.0, 10000.0, 15000.0, 20000.0], **wide, **how)
    fine = collars(6, 6)
    for name, how in (("tied", dict(meets="tied", guided=False)), ("contact", dict(meets=contact, guided=True))):
        good &= one(f"collars, finer: {name}", fine, preload, [pulls[1], pulls[5]], **{**base, **how})
    return good


def m10(ccx, threads, only=""):
    """docs/study/bolted-joints.md's joint B: an M10 as a plain shank 8.160 across, tied whole to
    its head and nut; washers 20 across, 10.5 inside, and 2 thick; plates of 12 mm with holes of
    11, here 40 across where that note's are 40 wide; every face without friction. A load that
    comes in under its head and nut puts 0.196 of it in the screw by a model of another kind
    (axisymmetric, the bolted-joints study's), and 0.152 or 0.166 by formula, which is a tied
    joint's. What it takes of a load anywhere else is only told.

    `pried` is the same screw and washers through two plates of 5 mm, 80 across, pulled apart 20
    to 40 mm from its middle."""
    preload, good = 33558.0, True
    made = lambda around, layers, plate=20.0, thick=12.0, **how: Joint(plate, 4 + 2 * thick, 7.665, 10.0, around, layers, shank=4.08, nut=7.3, washer=(5.25, 10.0, 2.0), **how)
    coarse, fine, tets, edges = made(6, 6, kind="C3D8I"), made(10, 10, kind="C3D8I"), made(4, 4), made(6, 6, kind="C3D8I", sharp=3)
    how = dict(meets="SURFACE TO SURFACE", guided=True, stiff_heads=False, mu=0, threads=threads, tight=1e-6, look=True)
    tied = dict(meets="tied", guided=False)
    pulls = [8000.0, 16000.0, 24000.0, 32000.0, 36000.0]
    for load_to in ("under", "washers", "heads", (10.0, 20.0)):
        place = load_to if isinstance(load_to, str) else "plates"
        how.update(load_to=load_to, between=(0.18, 0.21) if load_to == "under" else None)
        tied["between"] = (0.14, 0.17) if load_to == "under" else None
        for name, joint, services, more in (
            ("C3D8I, coarse", coarse, pulls, {}), ("C3D8I, fine", fine, pulls[:1], {}), ("C3D10", tets, pulls, {}),
            ("C3D10, ccx's own test", tets, pulls, {"tight": None}), ("C3D8I, edges", edges, pulls, {}),
            ("C3D10, slope 5 E", tets, pulls[:1], {"slope": 5 * STEEL}), ("C3D10, slope 500 E", tets, pulls[:1], {"slope": 500 * STEEL}),
            ("C3D8I, coarse, tied", coarse, pulls[:1], tied), ("C3D10, tied", tets, pulls[:1], tied),
        ):
            good &= not re.search(only, f"{place}: {name}") or solve(ccx, f"M10, load on its {place}: {name}", joint, preload, services, **{**how, **more})
    how.update(load_to=(20.0, 40.0), between=None, timeout=3000)
    services = [round(preload * part, 1) for part in (0.5, 0.75, 1.0)]
    # By the same other model, with rings of 0.1 to 0.2 mm at the hole's edge and the head's.
    for of, young, shares in (("steel", None, (0.207, 0.372, 0.479)), ("aluminium", 70000.0, (0.579, 0.836, 0.983))):
        foreseen = [preload + part * service for part, service in zip(shares, services)]
        for mesh, kind, around, layers, sharp in (
            ("C3D8I", "C3D8I", 6, 6, 0), ("C3D10", "C3D10", 4, 4, 0), ("C3D8I, edges", "C3D8I", 6, 6, 3),
            ("C3D8I, edges, fine", "C3D8I", 8, 6, 4), ("C3D10, edges", "C3D10", 4, 4, 3),
        ):
            name = f"pried, {of}: {mesh}"
            if re.search(only, name):
                good &= solve(ccx, f"M10, {name}", made(around, layers, 40.0, 5.0, kind=kind, sharp=sharp), preload, services, plates=young, foreseen=foreseen if sharp else None, **how)
    # Those meshes have no circle of nodes at 20, so their load starts at the next one out, 22.1;
    # these have it. ccx finds contact on the parts as they've moved, so what presses turns with
    # the plates; at a tenth of every force it hardly turns, and a joint that never turned would
    # share both alike. Foreseen by the same other model, whose contact never turns.
    ringed = made(6, 6, 40.0, 5.0, kind="C3D8I", sharp=3, ringed=20.0)
    for part, what in ((1.0, "whole"), (0.1, "a tenth of every force")):
        name = f"from 20, steel: C3D8I, edges, {what}"
        if re.search(only, name):
            forces = [round(part * service, 2) for service in services]
            told_of = [part * preload + share * force for share, force in zip((0.209, 0.377, 0.481), forces)]
            good &= solve(ccx, f"M10, pried {name}", ringed, part * preload, forces, foreseen=told_of, **how)
    return good


def pry(ccx, threads, only=""):
    """The same screw where docs/study/bolted-joints.md's rule on prying was a guess: a bracket of
    two rectangular plates pulled apart along a line on one side of it, and a 15 mm plate
    counterbored to leave 6.4 under its head, against one of 15 whole.

    The counterbored plate's forces were worked first by a model of another kind (axisymmetric
    elements and contact by active set, the bolted-joints study's), to 0.01 of the load; the
    bracket's by ECSS-E-HB-32-23A section 8.2 until one side opens, and then by statics."""
    preload, good = 33558.0, True
    base = dict(shank=4.08, nut=7.3, washer=(5.25, 10.0, 2.0))
    how = dict(meets="SURFACE TO SURFACE", guided=True, stiff_heads=False, mu=0, threads=threads, look=True, timeout=3000)
    parts = (0.1, 0.25, 0.5, 0.75, 1.0)
    services = [round(preload * part, 1) for part in parts]
    meshes = [("C3D8I, edges", "C3D8I", 6, 6, 3), ("C3D8I", "C3D8I", 6, 6, 0), ("C3D10", "C3D10", 4, 4, 0), ("C3D10, edges", "C3D10", 4, 4, 3), ("C3D8I, edges, fine", "C3D8I", 8, 6, 4)]
    for mesh, kind, around, layers, sharp in meshes:
        made = dict(around=around, layers=layers, kind=kind, sharp=sharp, **base)
        for thick, line in ((10.0, 40.0), (10.0, 20.0), (5.0, 40.0), (5.0, 20.0), (15.0, 40.0), (15.0, 20.0)):
            name = f"bracket {thick:g} thick, load at {line:g}: {mesh}"
            if re.search(only, name) and (mesh == "C3D8I, edges" or (thick, line) == (10.0, 40.0)):
                good &= solve(ccx, name, Joint(20.0, 4 + 2 * thick, 7.665, 10.0, bracket=(20.0, line + 10, line, 20.0), **made), preload, services, load_to="across", **how)
        # What could show the joints study's rule wrong: a heel at the far edge of a plate that
        # reaches far behind the screw, and a screw that gains from a small load on thin plates.
        name = f"bracket 10 thick, reaching 60 back, load at 40: {mesh}"
        if re.search(only, name) and mesh in ("C3D8I, edges", "C3D8I, edges, fine"):
            good &= solve(ccx, name, Joint(20.0, 24.0, 7.665, 10.0, bracket=(20.0, 50.0, 40.0, 60.0), **made), preload, services, load_to="across", **how)
        name = f"bracket 10 thick, a couple: {mesh}"
        if re.search(only, name) and mesh in ("C3D8I, edges", "C3D8I, edges, fine"):
            couples = [6292.0, 12584.0, 18876.0, 25169.0, 50337.0]
            good &= solve(ccx, name, Joint(20.0, 24.0, 7.665, 10.0, bracket=(20.0, 50.0, 40.0, 20.0), **made), preload, couples, load_to="couple", **how)
        for line, small in ((40.0, (0.014, 0.03)), (20.0, (0.025, 0.045))):
            name = f"bracket 5 thick, small loads at {line:g}: {mesh}"
            if re.search(only, name) and mesh in ("C3D8I, edges", "C3D8I, edges, fine"):
                good &= solve(ccx, name, Joint(20.0, 14.0, 7.665, 10.0, bracket=(20.0, line + 10, line, 20.0), **made), preload, [round(preload * part, 1) for part in small], load_to="across", **how)
        # A plate `whole` thick, sunk to leave `left` under the head over a radius `deep`, on one as
        # thick; and what the other model gives.
        one, two, finer = ("C3D8I, edges",), ("C3D8I, edges", "C3D10"), ("C3D8I, edges", "C3D8I, edges, fine")
        for what, whole, left, deep, foot, on, by_model in (
            ("counterbored", 15.0, 6.4, 9.0, False, two, [33478.0, 33402.0, 33486.0, 34007.0, 35274.0]),
            ("counterbored to 2.5", 15.0, 2.5, 9.0, True, two, [33538.0, 33611.0, 34080.0, 35192.0, 37471.0]),
            ("counterbored to 2.5, 23 across", 15.0, 2.5, 11.4975, True, (*finer, "C3D10"), [33514.0, 33574.0, 34248.0, 36500.0, 40550.0]),
            ("counterbored to 1.5", 15.0, 1.5, 9.0, True, one, [33571.0, 33732.0, 34416.0, 35779.0, 39768.0]),
            ("counterbored to 4, 23 across", 15.0, 4.0, 11.4975, True, one, [33500.0, 33484.0, 33833.0, 34902.0, 37003.0]),
            ("counterbored to 4, 23 across, 10 thick", 10.0, 4.0, 11.4975, True, finer, [33358.0, 33211.0, 33717.0, 35338.0, 38172.0]),
            ("counterbored to 2.5, 10 thick", 10.0, 2.5, 9.0, True, one, [33443.0, 33414.0, 33978.0, 35588.0, 38624.0]),
        ):
            name = f"{what}: {mesh}"
            if re.search(only, name) and mesh in on:
                joint = Joint(40.0, 2 + left + whole, 7.665, 10.0, counterbore=(deep, left, 20.0, foot), **made)
                good &= solve(ccx, name, joint, preload, services, load_to=(20.0, 40.0), foreseen=by_model, **how)
        name = f"counterbored to 4, 23 across, 10 thick, aluminium: {mesh}"
        if re.search(only, name) and mesh in finer:
            joint = Joint(40.0, 2 + 4.0 + 10.0, 7.665, 10.0, counterbore=(11.4975, 4.0, 20.0, True), **made)
            good &= solve(ccx, name, joint, preload, services, load_to=(20.0, 40.0), plates=70000.0, foreseen=[33173.0, 32948.0, 34111.0, 37599.0, 42792.0], **how)
        # Joint B with a relief where its plates meet, and without, under a load where the formula
        # has it and one on the plates themselves.
        for what, relief, under, out in (("whole", None, (0.196, 0.1961, 0.1964), (-0.0053, 0.0039, 0.0205)), ("relieved", (9.0, 2.0), (0.2226, 0.2226, 0.2229), (-0.0142, -0.0091, -0.0001))):
            for place, load_to, shares in (("under its head", "under", under), ("on its plates", (14.0, 20.0), out)):
                name = f"joint B {what}, load {place}: {mesh}"
                if re.search(only, name) and mesh == "C3D8I, edges":
                    joint, pulls = Joint(20.0, 28.0, 7.665, 10.0, ringed=14.0, relief=relief, **made), services[1:4]
                    good &= solve(ccx, name, joint, preload, pulls, load_to=load_to, foreseen=[preload + share * pull for share, pull in zip(shares, pulls)], **how)
        name = f"round, 5 thick, small loads: {mesh}"
        if re.search(only, name) and mesh == "C3D8I, edges":
            joint, small = Joint(40.0, 14.0, 7.665, 10.0, ringed=20.0, **made), [round(preload * part, 1) for part in (0.05, 0.095, 0.15, 0.2)]
            good &= solve(ccx, name, joint, preload, small, load_to=(20.0, 40.0), foreseen=[33247.0, 33053.0, 32988.0, 33112.0], **how)
    return good


def small(ccx):
    """Six bricks as bars, with exact answers (small-joint.inp says whose, and how)."""
    here = os.path.dirname(os.path.abspath(__file__))
    with open(os.path.join(here, "small-joint.inp")) as f:
        text = f.read()
    by_hand = [
        # Bolt, between the plates, node 99's movement, and node 9's up.
        (30000.0, 30000.0, 0.09003, -0.03003),
        (35003.332222592, 20003.332222592, 0.09003, -0.020023336),
        (32504.165278241, 17504.165278241, 0.09003, -0.025021669),
        (50000.0, 0.0, 0.09003, 0.00997),
        (30000.0, 30000.0, 0.09003, -0.03003),
    ]
    good = True
    for name, deck_ in (
        ("as written", text),
        # The same, asked for the hold node's reaction as well.
        ("RF asked for", text.replace("*NODE PRINT, NSET=HOLD\nU\n", "*NODE PRINT, NSET=HOLD\nU\n*NODE PRINT, NSET=HOLD\nRF\n")),
        # The cut's surface as a face of the element above it. The normal is that face's, out of
        # its element: with the one the deck gives, up, ccx pushes where it should pull.
        ("cut named from above, normal down", text.replace("NAME=CUT\n1, S2", "NAME=CUT\n2, S1").replace("NODE=99\n0, 0, 1", "NODE=99\n0, 0, -1")),
        ("cut named from above, no normal", text.replace("NAME=CUT\n1, S2", "NAME=CUT\n2, S1").replace("NODE=99\n0, 0, 1\n", "NODE=99\n")),
        ("no normal", text.replace("NODE=99\n0, 0, 1\n", "NODE=99\n")),
    ):
        ran = run(ccx, deck_, timeout=60)
        row = {"small joint": name, "ended": ran.ended(), "finished": ran.finished(), "seconds": round(ran.seconds, 2), "solver work": iterations(ran)}
        wrong = [line.strip() for line in ran.said.splitlines() if "*ERROR" in line]
        try:
            with open(ran.path(".dat"), errors="replace") as f:
                said = f.read()
            steps = {}
            kinds = "displacements|forces|statistics|stresses"
            for title, about, body in re.findall(rf"^ ({kinds})([^\n]*and time +[-+.\dE]+)\n(.*?)(?=^ (?:{kinds})|\Z)", said, re.M | re.S):
                rows = [[float(x) for x in line.split()] for line in body.splitlines() if re.fullmatch(r"[-+\s\d.EINFinfNa]+", line) and line.strip()]
                time = float(about.split()[-1])
                if abs(time - round(time)) < 1e-6 and rows:
                    of = re.search(r"(?:for set|surface set|slave set) (\w+)", about)
                    steps.setdefault(round(time), {})[(title, of and of.group(1))] = rows
            row["steps"] = []
            if len(steps) != len(by_hand):
                wrong.append(f"{len(steps)} steps of {len(by_hand)}")
            for (step, got), (bolt, clamp, held, up) in zip(sorted(steps.items()), by_hand):
                axial = [r[4] for r in got[("stresses", "BOLT")]]
                found = {
                    "bolt, from its stress": (100 * sum(axial) / len(axial), bolt),
                    "bolt, *SECTION PRINT": (got[("statistics", "CUT")][-1][1], bolt),
                    "between the plates": (pressed(got[("statistics", "UPPER")]), clamp),
                    "node 99": (got[("displacements", "HOLD")][0][1], held),
                    "node 9 up": ({int(r[0]): r for r in got[("displacements", "NALL")]}[9][3], up),
                }
                row["steps"].append({k: v for k, (v, _) in found.items()} | {"axial stress, least and most": [min(axial), max(axial)], "RF on node 99": got.get(("forces", "HOLD"))})
                for what, (value, want) in found.items():
                    # Six digits are printed of each. *SECTION PRINT adds up nodal stresses, which
                    # ccx carries out to the nodes by constants of five digits.
                    if abs(value - want) > (5e-5 * want if "SECTION" in what else 2e-6 * (30000.0 if abs(want) > 1 or want == 0 else 0.03)):
                        wrong.append(f"step {step}: {what} is {value:.8g}, not {want:.8g}")
        except (OSError, KeyError, IndexError, ValueError) as error:
            wrong.append(f"unreadable: {type(error).__name__} {error}")
        row["wrong"] = wrong
        good &= not wrong
        print(json.dumps(row), flush=True)
        if wrong:
            print(json.dumps({"last said": ran.said.strip().splitlines()[-14:]}), flush=True)
        shutil.rmtree(ran.directory)
    # That face with the deck's own normal: the bolt pushes, nothing holds the plates together,
    # and there's no answer to converge to.
    ran = run(ccx, text.replace("NAME=CUT\n1, S2", "NAME=CUT\n2, S1"), timeout=60)
    errors = [line.strip() for line in ran.said.splitlines() if "*ERROR" in line]
    print(json.dumps({"small joint": "pushed, not pulled", "ended": ran.ended(), "finished": ran.finished(), "solver work": iterations(ran), "errors": errors, "files": ran.files()}), flush=True)
    shutil.rmtree(ran.directory)
    return good and ran.code == 201 and bool(errors)


def beam_deck(beams, joined, preload, services):
    """A block 20 x 20 x 24 squeezed by a bolt 10 x 10 of `beams` B31 elements down its middle,
    everything of one steel with no Poisson's ratio and moving along the bolt alone, so each is
    a spring of EA/L. The bolt's foot is held, as the block's is; its top is `joined` to the
    block's; the pre-tension is in its middle element."""
    size, grip, layers = 20.0, 24.0, 4
    d = Deck()
    at = [(x, y) for y in (0, size) for x in (0, size)]
    number = lambda layer, k: 4 * layer + k + 1
    d.add("*NODE, NSET=NALL")
    d.add(*(f"{number(l, k)}, {num(x)}, {num(y)}, {num(grip * l / layers)}" for l in range(layers + 1) for k, (x, y) in enumerate(at)))
    bolt = [101 + i for i in range(beams + 1)]
    d.add(*(f"{n}, 10, 10, {num(grip * i / beams)}" for i, n in enumerate(bolt)), "200, 0, 0, 0", "300, 10, 10, 24")
    d.add("*ELEMENT, TYPE=C3D8I, ELSET=BLOCK")
    ring = (0, 1, 3, 2)
    d.add(*(f"{l + 1}, " + ", ".join(str(number(l + up, k)) for up in (0, 1) for k in ring) for l in range(layers)))
    d.add("*ELEMENT, TYPE=B31, ELSET=BOLT", *(f"{11 + i}, {a}, {b}" for i, (a, b) in enumerate(zip(bolt, bolt[1:]))))
    foot, top = [number(0, k) for k in range(4)], [number(layers, k) for k in range(4)]
    for name, nodes in (("HOLD", [200]), ("FOOT", foot), ("TOP", top), ("SHANK", bolt), ("BOLTFOOT", bolt[:1]), ("BOLTTOP", bolt[-1:]), ("TOPANDBOLT", [*top, bolt[-1]])):
        d.nodes(name, nodes)
    d.add("*MATERIAL, NAME=M", "*ELASTIC", f"{num(STEEL)}, 0", "*SOLID SECTION, ELSET=BLOCK, MATERIAL=M")
    d.add("*BEAM SECTION, ELSET=BOLT, MATERIAL=M, SECTION=RECT", "10., 10.", "1., 0., 0.")
    d.add("*SURFACE, NAME=LID, TYPE=ELEMENT", f"{layers}, S2")
    d.add(f"*PRE-TENSION SECTION, ELEMENT={11 + beams // 2}, NODE=200", "0., 0., 1.")
    last = bolt[-1]
    if joined == "equations":
        d.add(*(line for n in top for line in ("*EQUATION", "2", f"{n}, 3, 1., {last}, 3, -1.")))
    elif joined in ("distributing", "kinematic"):
        d.add(f"*COUPLING, REF NODE={last}, SURFACE=LID, CONSTRAINT NAME=C", f"*{joined.upper()}", "3, 3" if joined == "kinematic" else "1, 3")
    elif joined == "distributing coupling":
        d.add("*ELEMENT, TYPE=DCOUP3D, ELSET=SPREAD", "50, 300", "*DISTRIBUTING COUPLING, ELSET=SPREAD", "TOP, 1.")
        d.add("*EQUATION", "2", f"300, 3, 1., {last}, 3, -1.")
    elif joined == "rigid body about it":
        d.add(f"*RIGID BODY, NSET=TOP, REF NODE={last}")
    elif joined == "rigid body with it":
        d.add("*RIGID BODY, NSET=TOPANDBOLT, REF NODE=300")
    d.add("*BOUNDARY", "FOOT, 1, 3", "BOLTFOOT, 1, 6")
    if not joined.startswith("rigid"):
        d.add(*(f"{n}, 1, 2" for n in bolt[1:]), *(f"{n}, 4, 6" for n in bolt[1:]))
    prints = [line for name in ("HOLD", "BOLTTOP", "TOP") for line in (f"*NODE PRINT, NSET={name}", "U")]
    prints += [line for name in ("HOLD", "FOOT", "BOLTFOOT") for line in (f"*NODE PRINT, NSET={name}, TOTALS=ONLY", "RF")]
    d.add("*STEP", "*STATIC", "*CLOAD", f"200, 1, {num(preload)}", *prints, "*END STEP")
    for at, service in enumerate(services):
        d.add("*STEP", "*STATIC", *(["*BOUNDARY, FIXED", "200, 1, 1"] if at == 0 else []), "*CLOAD, OP=NEW", f"TOP, 3, {num(service / 4)}", "*END STEP")
    return d.text()


def beams(ccx):
    """By hand, in a bolt of n elements one of which *PRE-TENSION SECTION takes away: locked,
    kb = EA / (L (n - 1)/n), so a load F takes f F through the bolt, f = kb/(kb + kc). Were
    nothing taken away, f would be 100/(100 + 400) = 0.2 for every n. Where n = 1 there's no
    bolt left, and locked it's as stiff as its one constraint, which should take all of F; ccx
    loses F, which reaches neither support. A `distributing` coupling doesn't hold what it's
    given to, and the bolt flies off."""
    preload, service, good = 10000.0, 4000.0, True
    ways = [(n, "equations") for n in (1, 2, 4, 8)]
    ways += [(4, how) for how in ("distributing", "kinematic", "distributing coupling", "rigid body about it", "rigid body with it")]
    for n, joined in ways:
        ran = run(ccx, beam_deck(n, joined, preload, [service]), timeout=60)
        block = 400 / 24
        bolt = 100 / (24 * (n - 1) / n) if n > 1 else math.inf
        row = {"beams": n, "joined by": joined, "ended": ran.ended(), "finished": ran.finished(), "share by hand": bolt / (bolt + block) if n > 1 else 1.0}
        row["errors"] = [line.strip() for line in ran.said.splitlines() if "*ERROR" in line][:3]
        try:
            with open(ran.path(".dat"), errors="replace") as f:
                text = f.read()
            steps = {}
            for title, name, time, body in re.findall(r"^ (displacements|forces|total force)[^\n]*for set (\w+) and time +([-+.\dE]+)\n(.*?)(?=^ (?:displacements|forces|total force)|\Z)", text, re.M | re.S):
                values = [[float(x) for x in line.split()] for line in body.splitlines() if re.fullmatch(r"[-+\s\d.E]+", line) and line.strip()]
                steps.setdefault(float(time), {})[f"{'U' if title == 'displacements' else 'RF'} {name}"] = values
            for time, got in sorted(steps.items()):
                pulled = 0 if time == 1 else service
                in_bolt, in_block = -got["RF BOLTFOOT"][0][2], got["RF FOOT"][0][2]
                row[f"step {time:g}"] = {
                    "bolt": in_bolt, "block": in_block, "miss of balance": in_bolt - in_block - pulled, "RF on the hold node": got.get("RF HOLD"),
                    "hold node moved": got["U HOLD"][0][1], "bolt's top moved": got["U BOLTTOP"][0][3], "block's top moved": [u[3] for u in got["U TOP"]],
                }
            if len(steps) == 2:
                row["share found"] = (row["step 2"]["bolt"] - row["step 1"]["bolt"]) / service
                row["as by hand"] = abs(row["share found"] - row["share by hand"]) < 1e-4 and abs(row["step 1"]["bolt"] - preload) < 1e-3 * preload
                good &= row["as by hand"] == (n > 1 and joined != "distributing")
        except (OSError, KeyError, IndexError, ValueError) as error:
            row["unreadable"] = f"{type(error).__name__} {error}"
        print(json.dumps(row), flush=True)
        if not ran.finished():
            print(json.dumps({"last said": ran.said.strip().splitlines()[-10:]}), flush=True)
        shutil.rmtree(ran.directory)
    return good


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
    threads = int(sys.argv[3]) if len(sys.argv) > 3 else 1
    if sys.argv[1] == "check":
        sys.exit(not check(ccx, threads, *sys.argv[4:]))
    elif sys.argv[1] == "m10":
        sys.exit(not m10(ccx, threads, *sys.argv[4:]))
    elif sys.argv[1] == "pry":
        sys.exit(not pry(ccx, threads, *sys.argv[4:]))
    elif sys.argv[1] == "small":
        sys.exit(not small(ccx))
    elif sys.argv[1] == "beams":
        sys.exit(not beams(ccx))
    else:
        repeat(ccx, threads, sys.argv[4])
