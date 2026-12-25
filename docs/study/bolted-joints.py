"""The meshed joints of docs/study/bolted-joints.md, section 5: `python3 bolted-joints.py` prints
its tables. It needs numpy alone, and takes some minutes.

Two small models, both elastic, with dry contact: `Round`, a joint and its load the same all round
the screw's axis, and `Strip`, two equal plates cut along the line from the screw to a load at one
side, in plane stress, each part as wide at each x as it is, so the screw's area and its bending
are right and the spread of the force across the plate isn't. Eight-node quadrilaterals, contact
from node to node, and the screw cut across its middle, where its sides are drawn past each other.
Forces are in newtons and lengths in millimetres. A share is what the screw gains over the load.
"""

from math import ceil, log, pi, sqrt

import numpy as np

STEEL, ALUMINIUM = 210_000.0, 70_000.0
GAUSS = ((-sqrt(0.6), 5 / 9), (0.0, 8 / 9), (sqrt(0.6), 5 / 9))
CORNERS = ((-1, -1), (1, -1), (1, 1), (-1, 1))
SIDES = ((0, -1), (1, 0), (0, 1), (-1, 0))
# Joint B's screw, an M10: its preload, its root's radius, and where its head and washers bear.
PRELOAD = 33_558.0
ROOT, HEAD, NUT, WASHER = 4.08, 7.665, 7.3, (5.25, 10.0, 2.0)


def shapes(x, y):
    """An eight-node element's shape functions, and their slopes along x and y."""
    n, dx, dy = [], [], []
    for a, b in CORNERS:
        n.append((1 + a * x) * (1 + b * y) * (a * x + b * y - 1) / 4)
        dx.append(a * (1 + b * y) * (2 * a * x + b * y) / 4)
        dy.append(b * (1 + a * x) * (a * x + 2 * b * y) / 4)
    for a, b in SIDES:
        if a == 0:
            n.append((1 - x * x) * (1 + b * y) / 2)
            dx.append(-x * (1 + b * y))
            dy.append(b * (1 - x * x) / 2)
        else:
            n.append((1 - y * y) * (1 + a * x) / 2)
            dx.append(a * (1 - y * y) / 2)
            dy.append(-y * (1 + a * x))
    return np.array(n), np.array(dx), np.array(dy)


def between(marks, size, grow=0.0):
    """Every one of `marks`, and enough between them for elements of `size`, or, with `grow`, of
    as much more as they're farther than 15 from the axis."""
    marks = sorted(set(marks))
    out = marks[:1]
    for a, b in zip(marks, marks[1:]):
        parts = max(1, ceil((b - a) / (size * max(1.0, grow * abs(a) / 15)) - 1e-9))
        out += [a + (b - a) * i / parts for i in range(1, parts + 1)]
    return out


class Joint:
    """Bodies in dry contact, held by a screw that's cut across. `self.faces` are the pairs of
    nodes that may press on each other, face by face from the head, each (below, above), below
    None for a plane that doesn't move; `self.cut` the pairs across the screw's cut."""

    def __init__(self, tied=False, thread=0.0):
        self.nodes, self.at, self.elements = [], {}, []
        self.faces, self.cut = [], []
        self.tied, self.thread = tied, thread
        self.condensed = None

    def node(self, body, x, z):
        key = (body, round(x, 9), round(z, 9))
        if key not in self.at:
            self.at[key] = len(self.nodes)
            self.nodes.append((x, z))
        return self.at[key]

    def block(self, body, xs, zs, modulus, wide=None):
        for x0, x1 in zip(xs, xs[1:]):
            for z0, z1 in zip(zs, zs[1:]):
                xm, zm = (x0 + x1) / 2, (z0 + z1) / 2
                corners = [
                    (x0, z0),
                    (x1, z0),
                    (x1, z1),
                    (x0, z1),
                    (xm, z0),
                    (x1, zm),
                    (xm, z1),
                    (x0, zm),
                ]
                self.elements.append(([self.node(body, *at) for at in corners], modulus, wide))

    def along(self, body, z):
        """The nodes of `body` at the height `z`, by their x."""
        return {x: n for (b, x, at), n in self.at.items() if b == body and at == round(z, 9)}

    def stiffness(self):
        size = 2 * len(self.nodes)
        whole = np.zeros((size, size))
        for nodes, modulus, wide in self.elements:
            at = np.array([self.nodes[n] for n in nodes])
            half = (at.max(axis=0) - at.min(axis=0)) / 2
            part = np.zeros((16, 16))
            for x, wx in GAUSS:
                for y, wy in GAUSS:
                    n, dx, dy = shapes(x, y)
                    slopes, width = self.strains(n, dx / half[0], dy / half[1], n @ at[:, 0], wide)
                    part += (
                        slopes.T
                        @ self.law(modulus)
                        @ slopes
                        * (width * half[0] * half[1] * wx * wy)
                    )
            dofs = [d for n in nodes for d in (2 * n, 2 * n + 1)]
            whole[np.ix_(dofs, dofs)] += part
        return whole

    def condense(self):
        """What the solver keeps: the nodes that may press, the cut's, and the pinned. The rest
        is solved once."""
        whole = self.stiffness()
        pairs = [pair for face in self.faces for pair in face] + self.cut
        fixed = self.fixed()
        keep = {d for pair in pairs for n in pair if n is not None for d in (2 * n, 2 * n + 1)}
        keep = sorted(keep - fixed)
        rest = sorted(set(range(len(whole))) - set(keep) - fixed)
        inverse = np.linalg.solve(whole[np.ix_(rest, rest)], np.eye(len(rest)))
        to_kept = whole[np.ix_(keep, rest)] @ inverse
        kept = whole[np.ix_(keep, keep)] - to_kept @ whole[np.ix_(rest, keep)]
        self.condensed = keep, rest, to_kept, kept

    def solve(self, load=None, preload=None, drawn=None, pressing=None):
        """The joint under `load`, a force at each degree of freedom: with the screw drawn up to
        `preload`, or, that done, with its cut kept `drawn` as far."""
        if self.condensed is None:
            self.condense()
        keep, rest, to_kept, kept = self.condensed
        place = {d: i for i, d in enumerate(keep)}
        size = len(keep)
        force = np.zeros(size)
        if load is not None:
            force = load[keep] - to_kept @ load[rest]
        pairs = [(face, pair) for face, all in enumerate(self.faces) for pair in all]
        pressing = set(range(len(pairs))) if pressing is None or self.tied else set(pressing)

        def moves(pair, way, sign=1.0):
            below, above = pair
            row = {place[2 * above + way]: -sign}
            if below is not None:
                row[place[2 * below + way]] = sign
            return row

        for turn in range(600):
            rows = [{**moves(pair, 1), size: -1.0} for pair in self.cut]
            shut = sorted(pressing)
            rows += [moves(pairs[i][1], 1) for i in shut]
            sideways = [pair for pair in self.cut if pair[0] is not None]
            sideways += [pairs[i][1] for i in shut] if self.tied else []
            rows += [moves(pair, 0) for pair in sideways if 2 * pair[1] in place]
            whole = np.zeros((size + 1 + len(rows),) * 2)
            whole[:size, :size] = kept
            for i, row in enumerate(rows):
                for d, value in row.items():
                    whole[size + 1 + i, d] = whole[d, size + 1 + i] = value
            known = np.zeros(len(whole))
            known[:size] = force
            if preload is not None:
                known[size] = preload
            else:
                # The thread between the cut and the plates gives as the screw is pulled.
                whole[size] = 0.0
                whole[size, size] = 1.0
                whole[size, size + 1 : size + 1 + len(self.cut)] = -self.thread
                known[size] = drawn
            found = np.linalg.solve(whole, known)
            pulls = -found[size + 1 :]
            screw = pulls[: len(self.cut)].sum()
            presses = {i: -pulls[len(self.cut) + k] for k, i in enumerate(shut)}
            if self.tied:
                break
            lifted = [i for i in shut if presses[i] < -1e-7]
            met = [
                i
                for i in range(len(pairs))
                if i not in pressing
                and sum(found[d] * v for d, v in moves(pairs[i][1], 1).items()) > 1e-13
            ]
            if not lifted and not met:
                break
            # All at once, and then, if that goes round in circles, one by one.
            if turn < 40:
                pressing = (pressing - set(lifted)) | set(met)
            elif lifted:
                pressing = pressing - {min(lifted, key=presses.get)}
            else:
                pressing = pressing | {met[0]}
        else:
            raise RuntimeError("the contact doesn't settle")
        faces = [[] for _ in self.faces]
        for i, value in presses.items():
            face, (_, above) = pairs[i]
            faces[face].append((self.nodes[above][0], value))
        gap = found[size] + (self.thread * screw if preload is not None else 0.0)
        return Answer(screw, gap, faces, pressing)

    def pulled(self, loads, pull, preload=PRELOAD):
        """The answer under each of `loads` in turn, `pull` giving the load's forces."""
        tight = self.solve(preload=preload)
        last, answers = tight, []
        for load in loads:
            last = self.solve(pull(load), drawn=tight.drawn, pressing=last.pressing)
            answers.append(last)
        return tight, answers


class Answer:
    def __init__(self, screw, drawn, faces, pressing):
        self.screw, self.drawn, self.faces, self.pressing = screw, drawn, faces, pressing

    def presses(self, face):
        return sum(value for _, value in self.faces[face])

    def touches(self, face):
        at = [x for x, value in self.faces[face] if value > 1e-7]
        return (min(at), max(at)) if at else None


class Round(Joint):
    """A joint the same all round. `layers` are what the screw clamps, from the head, each (inner
    radius, outer radius, thickness, modulus), a washer as any; `below` is more of the first,
    past the head's seat: (inner radius, outer radius, thickness)."""

    strains = staticmethod(
        lambda n, dx, dz, r, wide: (
            np.array(
                [
                    np.stack([dx, 0 * n], 1).ravel(),
                    np.stack([0 * n, dz], 1).ravel(),
                    np.stack([n / r, 0 * n], 1).ravel(),
                    np.stack([dz, dx], 1).ravel(),
                ]
            ),
            2 * pi * r,
        )
    )

    @staticmethod
    def law(modulus, nu=0.3):
        return (
            modulus
            / ((1 + nu) * (1 - 2 * nu))
            * np.array(
                [
                    [1 - nu, nu, nu, 0],
                    [nu, 1 - nu, nu, 0],
                    [nu, nu, 1 - nu, 0],
                    [0, 0, 0, (1 - 2 * nu) / 2],
                ]
            )
        )

    def __init__(
        self,
        layers,
        rings=(),
        size=1.2,
        head=HEAD,
        nut=NUT,
        root=ROOT,
        thick=10.0,
        below=None,
        tapped=None,
        screw=STEEL,
        washer=WASHER,
        on=None,
        **how,
    ):
        super().__init__(**how)
        self.thick, self.washer, self.on = thick, washer, on
        self.layers, self.head, self.nut, self.below = layers, head, nut, below
        # A plate the screw is tied into, for a nut: (outer radius, thickness, modulus).
        self.far = tapped or (nut, thick, screw)
        self.grip = sum(layer[2] for layer in layers)
        far, deep, modulus = self.far
        extra = below[:2] if below else ()
        marks = {
            0.0,
            root,
            head,
            nut,
            far,
            *extra,
            *(r for ring in rings for r in ring),
            *(r for layer in layers for r in layer[:2]),
        }
        self.radii = between(marks, size, 1.0)
        across, middle = lambda t: between([0.0, t], max(size, t / 8)), self.grip / 2
        up = lambda z, t: [z + part for part in across(t)]
        cut = self.within
        self.block("head", cut(0, head), up(-thick, thick), screw)
        self.block("head", cut(0, root), between([0.0, middle], size), screw)
        self.block("nut", cut(0, root), between([middle, self.grip], size), screw)
        self.block("nut", cut(0, root), up(self.grip, deep), screw)
        self.block("nut", cut(root, far), up(self.grip, deep), modulus)
        z, tops = 0.0, []
        for i, (inner, outer, thickness, its) in enumerate(layers):
            self.block(i, cut(inner, outer), up(z, thickness), its)
            z += thickness
            tops.append(z)
        if below:
            inner, outer, depth = below
            self.block(0, cut(inner, outer), up(-depth, depth), layers[0][3])
        self.middle = middle
        self.head_end = self.node("head", 0.0, -thick)
        self.cut = self.meets("head", "nut", middle)
        self.faces = [[p for p in self.meets("head", 0, 0.0) if self.nodes[p[0]][0] > root]]
        self.faces += [self.meets(i, i + 1, tops[i]) for i in range(len(layers) - 1)]
        last = self.meets(len(layers) - 1, "nut", self.grip)
        self.faces.append([p for p in last if self.nodes[p[0]][0] > root])

    def within(self, a, b):
        return [r for r in self.radii if a - 1e-9 <= r <= b + 1e-9]

    def meets(self, below, above, z):
        low, high = self.along(below, z), self.along(above, z)
        return [(low[r], high[r]) for r in sorted(low) if r in high]

    def fixed(self):
        axis = {2 * i for i, (r, _) in enumerate(self.nodes) if r == 0.0}
        return axis | {2 * self.head_end + 1}

    def even(self, body, a, b, z, total):
        """`total` along the axis as an even pressure on the face of `body` from `a` to `b`."""
        force, nodes = np.zeros(2 * len(self.nodes)), self.along(body, z)
        radii = self.within(a, b)
        for r0, r1 in zip(radii, radii[1:]):
            for x, w in GAUSS:
                r = (r0 + r1) / 2 + x * (r1 - r0) / 2
                parts = total / (b * b - a * a) * r * w * (r1 - r0)
                for at, n in (
                    (r0, x * (x - 1) / 2),
                    ((r0 + r1) / 2, 1 - x * x),
                    (r1, x * (x + 1) / 2),
                ):
                    force[2 * nodes[round(at, 9)] + 1] += n * parts
        return force

    def apart(self, where):
        """The load as a function of its size: on the `heads`, on the first and last layers
        `under` them, or on a ring of the plates' own outer faces."""
        top = len(self.layers) - 1
        if where == "heads":
            ends = (
                ("nut", 0, self.nut, self.grip + self.far[1]),
                ("head", 0, self.head, -self.thick),
            )
        elif where == "under":
            ends = (
                (top, self.layers[top][0], self.nut, self.grip),
                (0, self.layers[0][0], self.head, 0.0),
            )
        elif where == "washers":
            ends = (
                (top, self.nut, self.layers[top][1], self.grip),
                (0, self.head, self.layers[0][1], 0.0),
            )
        else:
            ends = tuple((body, *where, z) for body, z in self.outer())
        (up, *a), (down, *b) = ends
        return lambda total: self.even(up, *a, total) - self.even(down, *b, total)

    def outer(self):
        """Where a ring of load pulls: the outer faces of the two plates it's `on`, or of the
        first and the last; washers are left out."""
        plates = [i for i, layer in enumerate(self.layers) if layer[:3] != self.washer]
        z = lambda i: sum(layer[2] for layer in self.layers[:i])
        first, last = [plates[i] for i in self.on or (0, -1)]
        low = (first, -self.below[2] if self.below else z(first))
        if self.far[0] > 2 * self.nut:
            return ("nut", self.grip + self.far[1]), low
        return (last, z(last + 1)), low


class Strip(Joint):
    """One of two equal steel plates `thick`, `wide` across, reaching `back` past the screw's axis
    and `front` past a load `off` it, a line across the plate, or with `less`, a couple: the load
    there, and as much the other way that far off. The plane it presses on is the face the two
    share, by symmetry. The head bears on its washer past the hole alone; where it bears all along,
    as the ring's sides would let it, the plates press up to 11% nearer."""

    @staticmethod
    def strains(n, dx, dz, x, wide):
        nothing = 0 * n
        return np.array(
            [
                np.stack([dx, nothing], 1).ravel(),
                np.stack([nothing, dz], 1).ravel(),
                np.stack([dz, dx], 1).ravel(),
            ]
        ), max(wide(x), 0.05)

    @staticmethod
    def law(modulus, nu=0.3):
        return modulus / (1 - nu * nu) * np.array([[1, nu, 0], [nu, 1, 0], [0, 0, (1 - nu) / 2]])

    def __init__(self, thick, off, wide=40.0, back=20.0, front=10.0, hole=5.5, size=1.0, less=None):
        super().__init__()
        chord = lambda r: lambda x: 2 * sqrt(max(r * r - x * x, 0.0))
        inner, outer, washer = WASHER
        bears = (HEAD + NUT) / 2
        marks = {-back, 0.0, less or 0.0, off, off + front}
        marks |= {s * r for s in (-1, 1) for r in (outer, bears, hole, ROOT)}
        xs = between(marks, size)
        cut = lambda a, b: [x for x in xs if a - 1e-9 <= x <= b + 1e-9]
        top = thick + washer
        self.block(
            "plate",
            cut(-back, off + front),
            between([0.0, thick], max(size, thick / 6)),
            STEEL,
            lambda x: wide - chord(hole)(x),
        )
        self.block(
            "washer",
            cut(-outer, outer),
            between([thick, top], 1.0),
            STEEL,
            lambda x: chord(outer)(x) - chord(inner)(x),
        )
        self.block("screw", cut(-ROOT, ROOT), between([0.0, top], size), STEEL, chord(ROOT))
        self.block(
            "screw", cut(-bears, bears), between([top, top + 10.0], size), STEEL, chord(bears)
        )
        plate, washer = (lambda z: self.along("plate", z)), (lambda z: self.along("washer", z))
        head = self.along("screw", top)
        self.cut = [(None, n) for _, n in sorted(self.along("screw", 0.0).items())]
        self.faces = [
            [(None, n) for _, n in sorted(plate(0.0).items())],
            [(plate(thick)[x], n) for x, n in sorted(washer(thick).items())],
            [(n, head[x]) for x, n in sorted(washer(top).items()) if x in head and abs(x) > inner],
        ]
        self.held = {2 * plate(0.0)[0.0], 2 * washer(thick)[0.0], 2 * self.along("screw", 0.0)[0.0]}
        self.pulled_at = [(2 * plate(thick)[off] + 1, 1.0)]
        if less:
            self.pulled_at.append((2 * plate(thick)[less] + 1, -1.0))

    def fixed(self):
        return self.held

    def apart(self, total):
        force = np.zeros(2 * len(self.nodes))
        for at, part in self.pulled_at:
            force[at] = part * total
        return force


def formula(layers, head=HEAD, screw=STEEL, diameter=10.0, root_area=52.3, tapped=None):
    """[ecss]'s give of the screw, its two heads' part of that, its thread's, and the plates'. With
    a `tapped` plate one cone runs to it, and it gives for a nut."""
    grip = sum(layer[2] for layer in layers)
    x, y = grip / (2 * head), max(layer[1] for layer in layers) / head
    slope = 0.362 + 0.032 * log(x / 2) + 0.153 * log(y)
    if tapped:
        slope = 0.348 + 0.013 * log(x) + 0.193 * log(y)
    plates, below, slices = 0.0, 0.0, 4000
    for inner, outer, thickness, modulus in layers:
        for i in range(slices):
            z = below + thickness * (i + 0.5) / slices
            spread = min(2 * head + 2 * slope * (z if tapped else min(z, grip - z)), 2 * outer)
            plates += thickness / slices / (modulus * pi / 4 * (spread**2 - 4 * inner**2))
        below += thickness
    far = 0.33 / tapped[2] if tapped else 0.4 / screw
    heads = (0.4 / screw + far) * diameter / (pi / 4 * diameter**2)
    thread = 0.5 * diameter / (root_area * screw)
    return grip / (root_area * screw) + heads + thread, heads, thread, plates


def pair(thickness, modulus, radius, washers=True, second=None):
    """Two plates and a washer at each end, or none."""
    plates = [(5.5, radius, t, modulus) for t in (thickness, second or thickness)]
    return [(*WASHER, STEEL), *plates, (*WASHER, STEEL)] if washers else plates


def overtakes(joint, where, share, preload=PRELOAD):
    """The least load, over the preload, at which the screw has more than the formula has it, for
    a load of all of the share, and of half of it: in steps of 0.01 to 0.2, then 0.025 to 1."""
    tight = joint.solve(preload=preload)
    last, first = tight, {1.0: None, 0.5: None}
    pull = joint.apart(where)
    for load in [0.01 * i for i in range(1, 21)] + [0.2 + 0.025 * i for i in range(1, 33)]:
        last = joint.solve(pull(load * preload), drawn=tight.drawn, pressing=last.pressing)
        for entry, found in first.items():
            if found is None and last.screw / preload > max(1 + entry * share * load, load) + 1e-9:
                first[entry] = load
        if first[1.0]:
            break
    return first


def line(*cells):
    print("| " + " | ".join(str(cell) for cell in cells) + " |", flush=True)


def joint_b():
    print("\nJoint B, by where its load comes in: the screw's share at 8, 16, 24, 32, and 36 kN")
    loads = [8e3, 16e3, 24e3, 32e3, 36e3]
    for tied in (False, True):
        plates = (10.0, 20.0)
        joint = Round(pair(12.0, STEEL, 20.0), [plates], size=0.9, tied=tied)
        for where in ("under", "washers", "heads", plates):
            tight, answers = joint.pulled(loads[:1] if tied else loads, joint.apart(where))
            shares = [(a.screw - PRELOAD) / load for a, load in zip(answers, loads)]
            line(
                "tied" if tied else "contact",
                where,
                f"{tight.drawn:.5f}",
                *(f"{s:.3f}" for s in shares),
            )
            if where == "washers" and not tied:
                line(
                    "the head on its washer, the washer on its plate, the plates: touching",
                    *(
                        " ".join("{:.1f}-{:.1f}".format(*a.touches(i)) for i in range(3))
                        for a in [tight, *answers]
                    ),
                )


def five_mm():
    print(
        "\nTwo 5 mm plates 80 across, loaded on their faces from 20 to 40 out, steel and aluminium:"
        " the screw's force at 0.5, 0.75, and 1 of the preload"
    )
    for modulus in (STEEL, ALUMINIUM):
        joint = Round(pair(5.0, modulus, 40.0), [(20.0, 40.0)])
        loads = [f * PRELOAD for f in (0.25, 0.5, 0.75, 1.0)]
        _, answers = joint.pulled(loads, joint.apart((20.0, 40.0)))
        line(int(modulus), *(f"{a.screw:.0f}" for a in answers[1:]))


def under_the_heads():
    print("\nThe load under the heads, and on the heads: by formula and meshed")
    for washers in (False, True):
        for thickness, second, modulus, radius in (
            (12, None, STEEL, 20),
            (5, None, STEEL, 20),
            (5, None, STEEL, 40),
            (25, None, STEEL, 20),
            (4, 20, STEEL, 20),
            (12, None, ALUMINIUM, 20),
            (5, None, ALUMINIUM, 40),
        ):
            layers = pair(float(thickness), modulus, float(radius), washers, second)
            screw, heads, thread, plates = formula(layers)
            joint = Round(layers, nut=HEAD, thread=thread)
            meshed = []
            for where in ("under", "heads"):
                _, (answer,) = joint.pulled([0.1 * PRELOAD], joint.apart(where))
                meshed.append((answer.screw - PRELOAD) / (0.1 * PRELOAD))
            whole = screw + plates
            line(
                f"{thickness} + {second or thickness}",
                int(modulus),
                radius,
                washers,
                f"{plates / whole:.3f}",
                f"{meshed[0]:.3f}",
                f"{(plates + heads) / whole:.3f}",
                f"{meshed[1]:.3f}",
            )


def thin_plates():
    print(
        "\nThe least load, over the preload, at which the screw has more than the formula, for all"
        " of the share and for half of it, by the ring the load is on"
    )
    for tenths in (1, 2, 3, 4, 5, 6, 7, 8.5, 10):
        for modulus in (STEEL, ALUMINIUM):
            cells = []
            for radius, rings in (
                (40.0, ((12.0, 16.0), (28.0, 32.0))),
                (100.0, ((58.0, 62.0), (93.0, 97.0))),
            ):
                layers = pair(float(tenths), modulus, radius)
                screw, _, thread, plates = formula(layers)
                joint = Round(layers, rings, size=1.4, nut=HEAD, thread=thread)
                for ring in rings:
                    first = overtakes(joint, ring, plates / (screw + plates))
                    cells.append(" / ".join(f"{f:.3f}" if f else "-" for f in first.values()))
            line(tenths / 10, int(modulus), *cells)


def counterbored():
    print(
        "\nA 15 mm plate sunk to leave 6.4 under the head, on a whole one; then a whole one, and one"
        " of 6.4: the screw's share at 0.1, 0.25, 0.5, 0.75, and 1 of the preload"
    )
    plate, washer = (5.5, 40.0, 15.0, STEEL), (*WASHER, STEEL)
    for first, below in (
        ((5.5, 40.0, 6.4, STEEL), (9.0, 40.0, 8.6)),
        (plate, None),
        ((5.5, 40.0, 6.4, STEEL), None),
    ):
        joint = Round([first, plate, washer], [(20.0, 40.0)], below=below)
        loads = [f * PRELOAD for f in (0.1, 0.25, 0.5, 0.75, 1.0)]
        _, answers = joint.pulled(loads, joint.apart((20.0, 40.0)))
        line(
            first[2],
            below,
            *(f"{(a.screw - PRELOAD) / load:.3f}" for a, load in zip(answers, loads)),
        )


def thin_webs():
    parts = (0.1, 0.25, 0.5, 0.75, 1.0)
    print(
        "\nTwo like plates, one sunk to leave a web under the head: the screw's force in CalculiX,"
        " in ours, and the most the formula gives, at a load of",
        *parts,
        "of the preload",
    )
    for thick, web, across, forces in (
        (15.0, 6.4, 18.0, (33476, 33396, 33465, 33981, 35326)),
        (15.0, 4.0, 22.995, (33566, 33552, 33905, 34978, 37079)),
        (15.0, 2.5, 18.0, (33602, 33677, 34168, 35271, 37554)),
        (15.0, 1.5, 18.0, (33569, 33732, 34422, 35776, 39854)),
        (15.0, 2.5, 22.995, (33582, 33658, 34372, 36664, 40778)),
        (10.0, 4.0, 22.995, (33427, 33278, 33795, 35497, 38382)),
        (10.0, 2.5, 18.0, (33445, 33407, 34013, 35593, 38704)),
    ):
        layers = [(5.5, 40.0, web, STEEL), (5.5, 40.0, thick, STEEL), (*WASHER, STEEL)]
        screw, _, _, plates = formula(layers, head=NUT)
        share = plates / (screw + plates)
        joint = Round(layers, [(20.0, 40.0)], below=(across / 2, 40.0, thick - web))
        loads = [part * PRELOAD for part in parts]
        _, ours = joint.pulled(loads, joint.apart((20.0, 40.0)))
        line(
            thick,
            web,
            across,
            ", ".join(str(force) for force in forces),
            ", ".join(f"{answer.screw:.0f}" for answer in ours),
            ", ".join(f"{max(PRELOAD + share * load, load):.0f}" for load in loads),
        )


def thin_elsewhere():
    print(
        "\nA thin plate in other places, as the last table: steel, then aluminium; the load on rings at"
        " 12 to 16 and 28 to 32, or, under a wider plate between two, at 28 to 32 and 40 to 44"
    )
    washer, near = (*WASHER, STEEL), ((12.0, 16.0), (28.0, 32.0))
    for modulus in (STEEL, ALUMINIUM):
        for first, second in ((12.0, 4.0), (4.0, 12.0), (12.0, 12.0)):
            layers = [washer, (5.5, 40.0, first, modulus)]
            crossings(
                f"{first:.0f} over a tapped {second:.0f}",
                modulus,
                layers,
                near,
                tapped=(40.0, second, modulus),
            )
        for thickness, middle in ((4.0, modulus), (4.0, 3000.0), (2.0, modulus), (1.0, modulus)):
            layers = [
                washer,
                (5.5, 20.0, 12.0, modulus),
                (5.5, 50.0, thickness, middle),
                (5.5, 50.0, 12.0, modulus),
                washer,
            ]
            crossings(
                f"12, {thickness:.0f} of {middle / 1000:.0f} GPa, 12, on the last two",
                modulus,
                layers,
                ((28.0, 32.0), (40.0, 44.0)),
                on=(1, 2),
            )
        layers = [
            washer,
            (5.5, 40.0, 4.0, modulus),
            (5.5, 50.0, 12.0, modulus),
            (5.5, 50.0, 12.0, modulus),
            washer,
        ]
        crossings("4, 12, 12, on the last two", modulus, layers, ((42.0, 46.0),), on=(1, 2))
        small = (3.2, 6.0, 1.6)
        for thickness in (3.0, 6.0):
            plate = (3.3, 24.0, thickness, modulus)
            crossings(
                f"an M6, {thickness:.0f} + {thickness:.0f}, its load at 17 to 19",
                modulus,
                [(*small, STEEL), plate, plate, (*small, STEEL)],
                ((17.0, 19.0),),
                size=0.8,
                head=4.69,
                nut=4.69,
                root=2.3865,
                thick=6.0,
                washer=small,
                screw_is=(6.0, 17.894),
            )


def crossings(
    name, modulus, layers, rings, screw_is=(10.0, 52.3), size=1.4, head=HEAD, nut=HEAD, **how
):
    screw, _, thread, plates = formula(
        layers, head=head, diameter=screw_is[0], root_area=screw_is[1], tapped=how.get("tapped")
    )
    joint = Round(layers, rings, size=size, head=head, nut=nut, thread=thread, **how)
    cells = []
    for ring in rings:
        first = overtakes(joint, ring, plates / (screw + plates))
        cells.append(" / ".join(f"{f:.3f}" if f else "-" for f in first.values()))
    line(name, int(modulus), *cells)


def bracket():
    print(
        "\nA bracket loaded at one side, thick and its load's way off: the screw's force over the"
        " preload at 0.1, 0.25, 0.5, 0.75, and 1 of it; and how far from the axis the plates press"
        " by the balance, from 0.25"
    )
    loads = [f * PRELOAD for f in (0.1, 0.25, 0.5, 0.75, 1.0)]
    for thick in (5.0, 10.0, 15.0):
        for off in (20.0, 40.0):
            joint = Strip(thick, off)
            _, answers = joint.pulled(loads, joint.apart)
            presses = [load * off / (a.screw - load) for load, a in zip(loads, answers)]
            line(
                thick,
                off,
                *(f"{a.screw / PRELOAD:.3f}" for a in answers),
                *(f"{at:.1f}" for at in presses[1:]),
            )


def moments():
    print(
        "\nA moment alone, thick, reaching behind the screw: the screw's force over the preload where"
        " the moment over the lesser of 1.5 thicknesses and the edge is 0.25, 0.5, 0.75, 1, 1.5, and"
        " 2 of it; by the rule; and how far from the axis the plates press at the last"
    )
    pulls = (0.25, 0.5, 0.75, 1.0, 1.5, 2.0)
    for thick, back in ((5.0, 20.0), (10.0, 20.0), (15.0, 20.0), (10.0, 60.0)):
        heel = min(20.0, 1.5 * thick)
        plates = [(5.5, 20.0, thick, STEEL)] * 2
        screw, _, _, give = formula([(*WASHER, STEEL), *plates, (*WASHER, STEEL)])
        joint = Strip(thick, 40.0, back=back, less=20.0)
        _, answers = joint.pulled([f * PRELOAD * heel / 20.0 for f in pulls], joint.apart)
        line(
            thick,
            back,
            " ".join(f"{a.screw / PRELOAD:.3f}" for a in answers),
            " ".join(f"{max(1 + give / (screw + give) * f, f):.3f}" for f in pulls),
            f"{pulls[-1] * PRELOAD * heel / answers[-1].screw:.1f}",
        )


def heels():
    print(
        "\nHow far from the axis a bracket presses, by the balance of the plate at a load of the preload,"
        " and over its thickness: thick, across, behind the screw, the load's way off"
    )
    for thick, wide, back, off in (
        (2, 40, 60, 20),
        (2, 40, 60, 40),
        (3, 40, 60, 40),
        (5, 40, 20, 40),
        (5, 40, 60, 40),
        (5, 24, 60, 40),
        (5, 80, 60, 40),
        (10, 40, 20, 40),
        (10, 40, 60, 10),
        (10, 40, 60, 40),
        (10, 40, 60, 80),
        (10, 24, 60, 40),
        (10, 80, 60, 40),
        (15, 40, 20, 40),
        (15, 40, 60, 40),
        (15, 80, 60, 40),
        (20, 40, 60, 40),
    ):
        joint = Strip(float(thick), float(off), wide=float(wide), back=float(back), size=1.5)
        _, (*_, last) = joint.pulled(
            [f * PRELOAD for f in (0.05, 0.1, 0.25, 0.5, 1.0)], joint.apart
        )
        heel = PRELOAD * off / (last.screw - PRELOAD)
        line(thick, wide, back, off, f"{heel:.1f}", f"{heel / thick:.2f}")


def rule(thick, edge):
    """The share that the lever's rule gives two equal steel plates and two washers, and its heel."""
    plate = (5.5, edge, float(thick), STEEL)
    screw, _, _, plates = formula([(*WASHER, STEEL), plate, plate, (*WASHER, STEEL)])
    return plates / (screw + plates), min(edge, 1.5 * thick)


def in_calculix():
    parts = (0.1, 0.25, 0.5, 0.75, 1.0)
    print(
        "\nBrackets 40 across, in CalculiX, by the lever's rule at an entry of 1, and by ours: the"
        " screw's force over the preload, at a load of",
        *parts,
        "of it",
    )
    for thick, back, off, forces in (
        (5, 20, 20, (33930, 38996, 56156, 77609, 97385)),
        (5, 20, 40, (33404, 52783, 90353, 124452, 158458)),
        (10, 20, 20, (33500, 34473, 42624, 55395, 69256)),
        (10, 20, 40, (33786, 39458, 58637, 80451, 103271)),
        (10, 60, 40, (33779, 39397, 57956, 78344, 99318)),
        (15, 20, 20, (33539, 33846, 38094, 51101, 67014)),
        (15, 20, 40, (33636, 35752, 52159, 76390, 99980)),
    ):
        share, heel = rule(thick, 20.0)
        pulls = [part * (1 + off / heel) for part in parts]
        joint = Strip(float(thick), float(off), wide=40.0, back=float(back))
        _, ours = joint.pulled([part * PRELOAD for part in parts], joint.apart)
        line(
            thick,
            back,
            off,
            *(
                ", ".join(f"{screw:.3f}" for screw in row)
                for row in (
                    [force / PRELOAD for force in forces],
                    [max(1 + share * pull, pull) for pull in pulls],
                    [answer.screw / PRELOAD for answer in ours],
                )
            ),
        )


def levers():
    print(
        "\nThe lever's rule against the same brackets, and against a moment alone, for an entry of 1 and of a half:"
        " the least pull, over the preload, from which the screw has more than the rule gives; how many times as much"
        " it has at a pull of 0.6, at most under a pull of 1, and at most; and, whatever the entry, the"
        " least, and at pulls of 2 and 3"
    )
    pulls = [0.02 * i for i in range(5, 60)] + [1.2 + 0.2 * i for i in range(10)]
    for thick, wide, back, off in (
        (10, 40, 20, 10),
        (10, 40, 20, 20),
        (10, 40, 20, 40),
        (10, 40, 20, 80),
        (12, 40, 20, 40),
        (15, 40, 20, 20),
        (15, 40, 20, 40),
        (10, 40, 60, 40),
        (15, 40, 60, 40),
        (20, 40, 60, 40),
        (10, 24, 12, 40),
        (10, 40, 20, None),
        (12, 40, 20, None),
        (15, 40, 20, None),
        (10, 40, 60, None),
        (20, 40, 60, None),
        (10, 24, 12, None),
    ):
        edge = min(wide / 2, back)
        share, heel = rule(thick, edge)
        joint = Strip(
            float(thick),
            off or 40.0,
            wide=float(wide),
            back=float(back),
            size=1.5,
            less=None if off else 20.0,
        )
        load = lambda pull: pull / (1 + off / heel) if off else pull * heel / 20.0
        _, answers = joint.pulled([load(pull) * PRELOAD for pull in pulls], joint.apart)
        cells = []
        for entry in (1.0, 0.5):
            # The part along the screw comes in at the entry, and the lever's part wherever that is.
            most = [
                max(1 + share * (pull - (1 - entry) * (load(pull) if off else 0)), pull)
                for pull in pulls
            ]
            over = [(a.screw / PRELOAD / rule, pull) for a, rule, pull in zip(answers, most, pulls)]
            first = next((pull for ratio, pull in over if ratio > 1.0005), None)
            at = next(ratio for ratio, pull in over if abs(pull - 0.6) < 1e-6)
            under = max(ratio for ratio, pull in over if pull < 1 - 1e-6)
            cells.append(
                f"{first:.2f}, {at:.3f}, {under:.3f}, {max(over)[0]:.3f}" if first else "never"
            )
        past = [next(ratio for ratio, pull in over if abs(pull - at) < 1e-6) for at in (2.0, 3.0)]
        line(
            thick,
            wide,
            back,
            off or "a moment",
            *cells,
            ", ".join(f"{ratio:.3f}" for ratio in (min(over)[0], *past)),
        )


def eases():
    print(
        "\nThe most a load on the plates eases the screw by, over the preload, and at what load: rings at 12 to 16 and"
        " 28 to 32 on plates 80 across, and 58 to 62 and 93 to 97 on plates 200 across"
    )
    for thickness in (2.0, 4.0, 5.0, 6.0, 7.0, 8.5, 10.0, 12.0, 15.0, 25.0):
        for modulus in (STEEL, ALUMINIUM):
            cells = []
            for radius, rings in (
                (40.0, ((12.0, 16.0), (28.0, 32.0))),
                (100.0, ((58.0, 62.0), (93.0, 97.0))),
            ):
                layers = pair(thickness, modulus, radius)
                joint = Round(layers, rings, size=1.6, nut=HEAD, thread=formula(layers)[2])
                tight = joint.solve(preload=PRELOAD)
                for ring in rings:
                    last, most, pull = tight, (0.0, 0.0), joint.apart(ring)
                    for load in (0.025 * i for i in range(1, 41)):
                        last = joint.solve(
                            pull(load * PRELOAD), drawn=tight.drawn, pressing=last.pressing
                        )
                        eased = 1 - last.screw / PRELOAD
                        most = max(most, (eased, load))
                        if eased < most[0] - 0.01:
                            break
                    cells.append(f"{most[0]:.3f} at {most[1]:.2f}")
            line(f"{thickness:g}", int(modulus), *cells)


if __name__ == "__main__":
    for table in (
        joint_b,
        five_mm,
        under_the_heads,
        counterbored,
        thin_webs,
        bracket,
        heels,
        moments,
        in_calculix,
        levers,
        eases,
        thin_plates,
        thin_elsewhere,
    ):
        table()
